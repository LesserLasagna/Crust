"""Bounded forge reads with no credential-bearing output in diagnostics."""

import base64
import contextlib
from datetime import datetime, timedelta
import json
import os
import re
import subprocess
import time

from .process import run

PER_PAGE = 100
MAX_PAGES = 10


def _split_http_envelope(output, error_message):
    match = re.search(r"\r?\n\r?\n", output)
    if not match:
        raise ValueError(error_message)
    return output[:match.start()], output[match.end():]


class Forge:
    def __init__(self, repository, execute=None):
        if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repository):
            raise ValueError("invalid repository")
        self.repository = repository
        self.binary = os.environ.get("FACTORY_GH_BIN", "gh")
        self.execute = execute or run
        self._deadline = None

    @contextlib.contextmanager
    def bounded(self, deadline):
        previous = self._deadline
        self._deadline = min(previous, deadline) if previous is not None else deadline
        try:
            yield
        finally:
            self._deadline = previous

    def _effective_timeout(self):
        default = 30
        if self._deadline is None:
            return default
        remaining = self._deadline - time.monotonic()
        if remaining <= 0:
            raise ValueError("external wait budget exhausted during forge read; resume this PR")
        return min(default, remaining)

    def _check_deadline_exhausted(self):
        self._effective_timeout()

    def _execute(self, argv):
        try:
            return self.execute(argv, timeout=self._effective_timeout())
        except subprocess.TimeoutExpired as exc:
            self._check_deadline_exhausted()
            raise ValueError("forge read timed out; retry") from exc

    def read(self, *args):
        code, output = self._execute([self.binary, *args])
        if code:
            self._check_deadline_exhausted()
            raise ValueError("forge read failed; verify effective token access")
        return json.loads(output)

    def api(self, suffix):
        return self.read("api", f"repos/{self.repository}/{suffix}")

    def fetch_issue_comments(self, pr_number):
        """Read bounded issue comments for a PR or issue; fail closed if truncated or malformed."""
        data = self.api(f"issues/{pr_number}/comments?per_page={PER_PAGE}")
        if not isinstance(data, list):
            raise ValueError("unexpected issue comments response")
        if len(data) >= PER_PAGE:
            raise ValueError("review comment readback exceeds its bound")
        return data

    def fetch_pr_diff_raw(self, pr_number):
        """Fetch raw unified PR diff stdout from GitHub API without mixing stderr diagnostics."""
        cmd = [
            self.binary,
            "api",
            f"repos/{self.repository}/pulls/{pr_number}",
            "-H",
            "Accept: application/vnd.github.v3.diff",
        ]
        if self.execute is run:
            code, output = run(cmd, timeout=60, separate_stderr=True)
        else:
            code, output = self.execute(cmd, timeout=60)
        if code:
            raise ValueError("forge PR diff read failed; verify effective token access")
        return output

    def read_paginated(self, path):
        """Enumerate a list endpoint within strict internal page bounds; fail closed if truncated."""
        items = []
        separator = "&" if "?" in path else "?"
        for page in range(1, MAX_PAGES + 1):
            code, output = self._execute(
                [self.binary, "api", f"{path}{separator}per_page={PER_PAGE}&page={page}", "--include"],
            )
            if code:
                self._check_deadline_exhausted()
                raise ValueError("forge read failed; verify effective token access")
            headers, body = _split_http_envelope(output, "forge paginated response headers unavailable")
            batch = json.loads(body)
            if not isinstance(batch, list):
                raise ValueError("forge paginated readback is malformed")
            items.extend(batch)
            link = re.search(r"^link:\s*(.*)$", headers, re.I | re.M)
            has_next = bool(link and 'rel="next"' in link.group(1))
            if not link and len(batch) >= PER_PAGE:
                has_next = True
            if not has_next:
                return items
        raise ValueError("forge paginated readback exceeds its bound")

    def main_rules(self):
        return self.read_paginated(f"repos/{self.repository}/rules/branches/main")

    def file(self, path, ref="main"):
        value = self.api(f"contents/{path}?ref={ref}")
        if value.get("encoding") != "base64":
            raise ValueError("remote workflow content unavailable")
        return base64.b64decode(value["content"]).decode("utf-8")

    def capabilities(self):
        code, output = self._execute(
            [self.binary, "api", f"repos/{self.repository}", "--include"],
        )
        if code:
            self._check_deadline_exhausted()
            raise ValueError("repository access unavailable")
        headers, body = _split_http_envelope(output, "repository capability headers unavailable")
        scopes = re.search(r"^x-oauth-scopes:\s*(.*)$", headers, re.I | re.M)
        return json.loads(body), set(scopes.group(1).strip().split(", ")) if scopes else set()


def valid_findings(findings, *, require_resolved=True):
    if not isinstance(findings, list):
        return False
    allowed_states = ("resolved", "dismissed") if require_resolved else ("open", "resolved", "dismissed")
    for entry in findings:
        if not isinstance(entry, dict) or entry.get("state") not in allowed_states:
            return False
        finding = entry.get("finding")
        if finding is not None:
            if not isinstance(finding, dict):
                return False
            nested_state = finding.get("state")
            if nested_state is not None and nested_state != entry.get("state"):
                return False
            identifier = finding.get("id")
            severity = finding.get("severity")
            if severity is None:
                severity = finding.get("sev")
            if finding.get("sev") is not None and finding.get("sev") != severity:
                return False
            if entry.get("id") is not None and entry.get("id") != identifier:
                return False
            if entry.get("sev") is not None and entry.get("sev") != severity:
                return False
        else:
            identifier, severity = entry.get("id"), entry.get("sev")
        if not isinstance(identifier, str) or not identifier or severity not in ("P0", "P1", "P2"):
            return False
    return True


def _clean_review_text(value, limit):
    if not isinstance(value, str):
        return ""
    cleaned = re.sub(r"<!--.*?-->", " ", value, flags=re.S)
    cleaned = re.sub(r"[\x00-\x1f\x7f]+", " ", cleaned)
    cleaned = re.sub(r"\s+", " ", cleaned).strip()
    return cleaned[:limit]


TRUSTED_REVIEW_BOT_LOGINS = ("github-actions", "factory-droid")
TRUSTED_REVIEW_BOT_REST_LOGINS = tuple(f"{login}[bot]" for login in TRUSTED_REVIEW_BOT_LOGINS)
MAX_OPEN_REVIEW_FINDINGS = 12


def open_review_findings(state):
    """Extract bounded untrusted finding summaries from validated droid-review state."""
    if not isinstance(state, dict) or not isinstance(state.get("findings"), list):
        return []
    summaries = []
    seen = set()
    for entry in state["findings"]:
        if not isinstance(entry, dict) or entry.get("state") != "open":
            continue
        detail = entry.get("finding")
        if not isinstance(detail, dict):
            detail = entry
        finding_id = _clean_review_text(detail.get("id") or entry.get("id") or "", 120)
        severity = detail.get("severity") or detail.get("sev") or entry.get("sev") or ""
        title = _clean_review_text(detail.get("title"), 240)
        body = _clean_review_text(detail.get("body"), 800)
        if not title and not body:
            continue
        path = _clean_review_text(detail.get("path"), 240)
        line = detail.get("line")
        location = f"{path}:{line}" if path and isinstance(line, int) and line > 0 else path
        key = (finding_id or title, location)
        if key in seen:
            continue
        seen.add(key)
        parts = [f"[{severity}]" if severity in ("P0", "P1", "P2") else "[finding]"]
        if finding_id:
            parts.append(f"({finding_id})")
        if location:
            parts.append(location)
        if title:
            parts.append(title)
        prefix = " ".join(parts)
        text = f"{prefix}: {body}" if body else prefix
        summaries.append(text[:1200])
        if len(summaries) >= MAX_OPEN_REVIEW_FINDINGS:
            break
    return summaries


def review_finding_states(state):
    """Map each validated finding ID in droid-review state to its recorded status."""
    if not isinstance(state, dict) or not isinstance(state.get("findings"), list):
        return {}
    states = {}
    for entry in state["findings"]:
        if not isinstance(entry, dict):
            continue
        status = entry.get("state")
        if status not in ("open", "resolved", "dismissed"):
            continue
        detail = entry.get("finding")
        identifier = (detail.get("id") or entry.get("id")) if isinstance(detail, dict) else entry.get("id")
        if isinstance(identifier, str) and identifier:
            if states.get(identifier) == "dismissed":
                continue
            states[identifier] = status
    return states


class ReviewEvidenceMissing(ValueError):
    """Raised only when no trusted non-skipped current-head review summary exists."""


class ReviewEvidencePending(ValueError):
    """Raised when a matching current-head review summary exists for an unfinished Actions run."""


class ReviewEvidenceFailed(ValueError):
    """Raised when a trusted current-head review run failed or was skipped operationally."""


PENDING_RUN_STATUSES = frozenset({"queued", "in_progress", "pending", "waiting", "requested"})
REVIEW_WORKFLOW_PATH = ".github/workflows/droid-review.yml"
REVIEW_WORKFLOW_NAME = REVIEW_WORKFLOW_PATH.rsplit("/", 1)[-1]
_REQUIRED_DROID_STEPS = frozenset({"Run Droid Auto Review", "Verify the pinned review environment"})
_ISO_UTC_RE = re.compile(r"^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.(\d+))?Z$")


def _parse_iso_utc(raw):
    match = _ISO_UTC_RE.fullmatch(raw) if isinstance(raw, str) else None
    if not match:
        return None
    frac = (match.group(2) or "")[:6].ljust(6, "0")
    try:
        return datetime.fromisoformat(f"{match.group(1)}.{frac}+00:00")
    except ValueError:
        return None


def _session_order_key(run, run_id, attempt_num):
    """Order review sessions chronologically by ISO UTC start time before (run_id, attempt)."""
    dt = _parse_iso_utc(run.get("run_started_at") if isinstance(run, dict) else None)
    stamp = (dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second, dt.microsecond) if dt is not None else None
    return (stamp, run_id, attempt_num)


def _session_known_cmp(left, right):
    """Compare session orders when unambiguous; return None for mixed dated/undated run IDs."""
    if left[1:] == right[1:]:
        return 0
    if left[0] is not None and right[0] is not None:
        left_key = (left[0], left[1], left[2])
        right_key = (right[0], right[1], right[2])
        return -1 if left_key < right_key else (1 if left_key > right_key else 0)
    if left[0] is None and right[0] is None:
        left_id = (left[1], left[2])
        right_id = (right[1], right[2])
        return -1 if left_id < right_id else (1 if left_id > right_id else 0)
    if left[1] == right[1]:
        return -1 if left[2] < right[2] else 1
    return None


def _is_known_not_newer(left, right):
    cmp_val = _session_known_cmp(left, right)
    return cmp_val is not None and cmp_val <= 0


def _is_known_strictly_older(left, right):
    cmp_val = _session_known_cmp(left, right)
    return cmp_val is not None and cmp_val < 0


def _latest_session_winners(entries, order_of):
    """Return entries whose session order is known to be at least as new as every other entry."""
    return [
        entry for entry in entries
        if all(_is_known_not_newer(order_of(other), order_of(entry)) for other in entries)
    ]


def fetch_head_check_runs(forge, head_sha):
    """Fetch bounded exact-head check runs from GitHub REST API; fail closed if truncated."""
    payload = forge.api(f"commits/{head_sha}/check-runs?per_page={PER_PAGE}")
    if not isinstance(payload, dict) or not isinstance(payload.get("check_runs"), list):
        raise ValueError("required CI readback is malformed")
    runs = payload["check_runs"]
    total = payload.get("total_count")
    if len(runs) >= PER_PAGE or (isinstance(total, int) and total > len(runs)):
        raise ValueError("required CI readback exceeds its bound")
    return runs


def select_latest_check_run(runs, *, context, head_sha, integration_id=None, app_slug=None):
    """Return the highest-id check run matching context, head SHA, and optional app identity."""
    matching = [
        run for run in runs
        if isinstance(run, dict)
        and run.get("name") == context
        and run.get("head_sha") == head_sha
        and (app_slug is None or (isinstance(run.get("app"), dict) and run["app"].get("slug") == app_slug))
        and (integration_id is None or (isinstance(run.get("app"), dict) and run["app"].get("id") == integration_id))
    ]
    if not matching:
        return None
    matching.sort(key=lambda run: run.get("id") if isinstance(run.get("id"), int) else 0, reverse=True)
    return matching[0]


def fetch_head_commit_statuses(forge, head_sha):
    """Fetch bounded exact-head author-bearing commit statuses from GitHub REST API."""
    payload = forge.api(f"commits/{head_sha}/statuses?per_page={PER_PAGE}")
    if not isinstance(payload, list):
        raise ValueError("commit status readback is malformed")
    if len(payload) >= PER_PAGE:
        raise ValueError("commit status readback exceeds its bound")
    return payload


def _jobs_have_succeeded_droid_steps(jobs):
    return (
        isinstance(jobs, list)
        and len(jobs) < 100
        and any(
            isinstance(job, dict)
            and job.get("status") == "completed"
            and job.get("conclusion") == "success"
            and isinstance(job.get("steps"), list)
            and _REQUIRED_DROID_STEPS.issubset({
                step.get("name")
                for step in job["steps"]
                if isinstance(step, dict)
                and step.get("status") == "completed"
                and step.get("conclusion") == "success"
            })
            for job in jobs
        )
    )


def _fetch_attempt_jobs(forge, run_id, attempt_num):
    if not isinstance(attempt_num, int) or attempt_num <= 0:
        return None
    jobs_payload = forge.api(f"actions/runs/{run_id}/attempts/{attempt_num}/jobs?per_page=100")
    return jobs_payload.get("jobs") if isinstance(jobs_payload, dict) else None


def _has_succeeded_droid_review_steps(forge, run_id, attempt_num):
    return _jobs_have_succeeded_droid_steps(_fetch_attempt_jobs(forge, run_id, attempt_num))


def _any_attempt_has_droid_steps(forge, run_id, max_attempt):
    if not isinstance(max_attempt, int) or max_attempt <= 0:
        return False
    return any(
        _has_succeeded_droid_review_steps(forge, run_id, attempt)
        for attempt in range(max_attempt, 0, -1)
    )


def _parse_single_state_marker(top_level):
    state_markers = _standalone_markers(top_level, r"droid-review-state:v1 (\{.*?\})")
    if len(state_markers) != 1:
        return None
    try:
        parsed_state = json.loads(state_markers[0][1])
    except ValueError:
        return None
    return parsed_state if isinstance(parsed_state, dict) else None


def _strip_embedded_summary_blocks(body):
    """Strip fenced code blocks and collapsed details so embedded examples cannot shadow session markers."""
    lines = []
    fence_char = None
    fence_len = 0
    for line in body.splitlines(keepends=True):
        if fence_char is None:
            match = re.match(r"^[ \t]*(`{3,}|~{3,})", line)
            if match:
                fence_char = match.group(1)[0]
                fence_len = len(match.group(1))
                continue
            lines.append(line)
        elif re.match(rf"^[ \t]*{re.escape(fence_char)}{{{fence_len},}}[ \t]*\r?\n?$", line):
            fence_char = None
            fence_len = 0
    stripped = "".join(lines)
    stripped = re.sub(r"<details\b[^>]*>.*?</details>", "", stripped, flags=re.I | re.S)
    return re.split(r"<details\b", stripped, maxsplit=1, flags=re.I)[0]


def _standalone_markers(top_level_body, inner_pattern):
    return list(re.finditer(rf"(?m)^[ \t]*<!-- {inner_pattern} -->[ \t]*$", top_level_body))


def _matches_trusted_review_run(forge, run, head, pr_number, base_ref, base_sha, *,
                                workflow_match_cache, workflow_ref="main"):
    if (not isinstance(run, dict)
            or run.get("event") != "pull_request" or run.get("head_sha") != head
            or run.get("path") != REVIEW_WORKFLOW_PATH):
        return False
    if (not isinstance(base_ref, str) or not base_ref
            or not isinstance(base_sha, str) or not re.fullmatch(r"[a-f0-9]{40}", base_sha)
            or not any(pr.get("number") == pr_number
                       and pr.get("base", {}).get("ref") == base_ref
                       and pr.get("base", {}).get("sha") == base_sha
                       for pr in run.get("pull_requests", []))):
        return False
    # A head that edits the review workflow could attest to its own review.
    key = (head, workflow_ref)
    if key not in workflow_match_cache:
        workflow_match_cache[key] = (
            forge.file(REVIEW_WORKFLOW_PATH, ref=head) == forge.file(REVIEW_WORKFLOW_PATH, ref=workflow_ref)
        )
    return workflow_match_cache[key]


def _authenticate_ancestor_base(forge, run, head, pr_number, base_ref, base_sha, candidate_base, *,
                                is_trusted_ancestor, workflow_match_cache):
    if (is_trusted_ancestor is None or candidate_base == base_sha
            or not _matches_trusted_review_run(
                forge, run, head, pr_number, base_ref, candidate_base,
                workflow_ref=candidate_base, workflow_match_cache=workflow_match_cache)):
        return "unmatched"
    return "trusted" if is_trusted_ancestor(candidate_base, base_sha) else "rejected"


def _authenticate_run_base(forge, run, head, pr_number, base_ref, base_sha, *,
                           workflow_ref, is_trusted_ancestor, workflow_match_cache):
    if _matches_trusted_review_run(
            forge, run, head, pr_number, base_ref, base_sha,
            workflow_ref=workflow_ref, workflow_match_cache=workflow_match_cache):
        return "trusted"
    if is_trusted_ancestor is None or not isinstance(run, dict):
        return "unmatched"
    saw_rejected = False
    for pr in run.get("pull_requests", []):
        if (not isinstance(pr, dict) or pr.get("number") != pr_number
                or not isinstance(pr.get("base"), dict)
                or pr["base"].get("ref") != base_ref):
            continue
        status = _authenticate_ancestor_base(
            forge, run, head, pr_number, base_ref, base_sha, pr["base"].get("sha"),
            is_trusted_ancestor=is_trusted_ancestor,
            workflow_match_cache=workflow_match_cache,
        )
        if status == "trusted":
            return "trusted"
        if status == "rejected":
            saw_rejected = True
    return "rejected" if saw_rejected else "unmatched"


def completed_review_details(forge, comments, head, pr_number, base_ref, base_sha, *,
                             require_resolved=True, workflow_ref="main",
                             is_trusted_ancestor=None):
    if is_trusted_ancestor is not None and not callable(is_trusted_ancestor):
        raise ValueError("stale-base review verification requires a trusted ancestry verifier")
    clean_security = r"security review:\s*no findings\."
    any_security = r"security review:\s*(?:no findings\.|[1-9][0-9]*\s+(?:open\s+|security\s+)?findings?\b)"
    security_pattern = clean_security if require_resolved else any_security
    saw_current_head_review = False
    saw_rejected_provenance = False
    pending_sessions = []
    failed_sessions = []
    provenance_failed_orders = []
    unresolved_completed_orders = []
    skipped_sessions = []
    older_unobserved_runs = []
    superseded_rerun_keys = set()
    completed_by_key = {}
    observed_completed_sessions = set()
    unobserved_success_sessions = {}
    workflow_match_cache = {}

    def _record_unobserved_success(key, order):
        existing = unobserved_success_sessions.get(key)
        if existing is None or (existing[0] is None and order[0] is not None):
            unobserved_success_sessions[key] = order
        elif (existing[0] is not None and order[0] is not None
                and _session_known_cmp(order, existing) == 1):
            unobserved_success_sessions[key] = order

    def _record_live_session(run_obj, session_run_id, session_attempt, *,
                             mark_failed_as_reviewed, superseding=False):
        nonlocal saw_current_head_review
        session_key = (session_run_id, session_attempt)
        session_order = _session_order_key(run_obj, session_run_id, session_attempt)
        status = run_obj.get("status")
        conclusion = run_obj.get("conclusion")
        if status in PENDING_RUN_STATUSES and conclusion is None:
            pending_sessions.append(session_order)
        elif status == "completed" and conclusion == "success":
            _record_unobserved_success(session_key, session_order)
            if superseding:
                superseded_rerun_keys.add(session_key)
        else:
            if mark_failed_as_reviewed:
                saw_current_head_review = True
            failed_sessions.append(session_order)

    for comment in comments:
        if comment.get("user", {}).get("login") not in TRUSTED_REVIEW_BOT_REST_LOGINS:
            continue
        body = comment.get("body", "")
        top_level = _strip_embedded_summary_blocks(body)
        has_summary_marker = bool(_standalone_markers(top_level, r"droid-review-summary:v1"))
        if not has_summary_marker:
            continue
        for active_marker in _standalone_markers(
            top_level,
            r"droid-review-active:v1 head=([a-f0-9]{40}) run=([0-9]+)(?: attempt=([0-9]+))?",
        ):
            if active_marker[1] != head:
                continue
            active_run_id = int(active_marker[2])
            active_attempt = int(active_marker[3]) if active_marker[3] is not None else None
            active_run = forge.api(f"actions/runs/{active_run_id}")
            auth = _authenticate_run_base(
                forge, active_run, head, pr_number, base_ref, base_sha,
                workflow_ref=workflow_ref, is_trusted_ancestor=is_trusted_ancestor,
                workflow_match_cache=workflow_match_cache,
            )
            if auth == "rejected":
                saw_current_head_review = True
                saw_rejected_provenance = True
                continue
            if auth != "trusted":
                continue
            live_attempt = active_run.get("run_attempt")
            if active_attempt is not None:
                if not isinstance(live_attempt, int) or live_attempt < active_attempt:
                    continue
                session_attempt = live_attempt
            else:
                session_attempt = live_attempt if isinstance(live_attempt, int) else 0
            _record_live_session(
                active_run, active_run_id, session_attempt,
                mark_failed_as_reviewed=True,
                superseding=(active_attempt is not None and live_attempt > active_attempt),
            )
        completed_markers = _standalone_markers(
            top_level,
            r"droid-review-completed:v1 head=([a-f0-9]{40}) run=([0-9]+) attempt=([0-9]+)",
        )
        matching_completed = [m for m in completed_markers if m[1] == head]
        if not matching_completed:
            continue
        distinct_sessions = sorted({(int(m[2]), int(m[3])) for m in matching_completed})
        if len(distinct_sessions) > 1:
            for dup_run_id, dup_attempt in distinct_sessions:
                dup_run = forge.api(f"actions/runs/{dup_run_id}")
                auth = _authenticate_run_base(
                    forge, dup_run, head, pr_number, base_ref, base_sha,
                    workflow_ref=workflow_ref, is_trusted_ancestor=is_trusted_ancestor,
                    workflow_match_cache=workflow_match_cache,
                )
                if auth == "rejected":
                    saw_current_head_review = True
                    saw_rejected_provenance = True
                    continue
                if auth != "trusted":
                    continue
                live_attempt = dup_run.get("run_attempt")
                if not isinstance(live_attempt, int) or live_attempt < dup_attempt:
                    continue
                saw_current_head_review = True
                if live_attempt > dup_attempt:
                    _record_live_session(
                        dup_run, dup_run_id, live_attempt,
                        mark_failed_as_reviewed=True, superseding=True,
                    )
                    continue
                observed_completed_sessions.add((dup_run_id, dup_attempt))
                dup_order = _session_order_key(dup_run, dup_run_id, dup_attempt)
                failed_sessions.append(dup_order)
                provenance_failed_orders.append(dup_order)
            continue
        marker = matching_completed[0]
        # Inspect only visible top-level summary text outside HTML comments, collapsed
        # <details> blocks, and any trailing Previous review section so persisted finding
        # JSON cannot trip the skip check and a skipped rerun cannot inherit historical verdicts.
        summary_body = re.sub(r"<!--.*?-->", "", top_level, flags=re.S)
        summary_body = re.split(r"(?im)^\s*#{1,6}\s+previous\s+review\b", summary_body, maxsplit=1)[0]
        if re.search(
            r"(?im)^(?:\s*#{1,6}\s+[^\n]*\breview\s+skipped\b|\s*(?:>\s*)?\*\*review\s+skipped:?\*\*)",
            summary_body,
        ):
            skip_run_id = int(marker[2])
            skip_attempt = int(marker[3])
            skip_run = forge.api(f"actions/runs/{skip_run_id}")
            auth = _authenticate_run_base(
                forge, skip_run, head, pr_number, base_ref, base_sha,
                workflow_ref=workflow_ref, is_trusted_ancestor=is_trusted_ancestor,
                workflow_match_cache=workflow_match_cache,
            )
            if auth == "rejected":
                saw_current_head_review = True
                saw_rejected_provenance = True
                continue
            if auth != "trusted":
                continue
            live_attempt = skip_run.get("run_attempt")
            if not isinstance(live_attempt, int) or live_attempt < skip_attempt:
                continue
            if live_attempt > skip_attempt:
                _record_live_session(
                    skip_run, skip_run_id, live_attempt,
                    mark_failed_as_reviewed=True, superseding=True,
                )
                continue
            skip_key = (skip_run_id, skip_attempt)
            skip_order = _session_order_key(skip_run, skip_run_id, skip_attempt)
            if skip_run.get("status") in PENDING_RUN_STATUSES and skip_run.get("conclusion") is None:
                pending_sessions.append(skip_order)
            else:
                observed_completed_sessions.add(skip_key)
                retained_state = _parse_single_state_marker(top_level)
                has_same_head_state = (
                    isinstance(retained_state, dict)
                    and (retained_state.get("head") == head
                         or retained_state.get("securityReviewedHead") == head)
                )
                skipped_sessions.append((skip_order, skip_run_id, skip_attempt, has_same_head_state))
            continue
        value = _parse_single_state_marker(top_level)
        reviewed_base = value.get("securityReviewedBase") if isinstance(value, dict) else None
        stale_base_match = (
            isinstance(value, dict)
            and value.get("head") == head
            and value.get("securityReviewedHead") == head
            and isinstance(reviewed_base, str)
            and re.fullmatch(r"[a-f0-9]{40}", reviewed_base) is not None
            and reviewed_base != base_sha
        )
        run_id = int(marker[2])
        attempt_num = int(marker[3])
        run = forge.api(f"actions/runs/{run_id}")
        # Authenticate the run's actual PR base before classifying a different-base receipt as stale,
        # so a current-base run carrying a conflicting receipt fails verification instead of being skipped.
        target_base_sha = None
        effective_workflow_ref = None
        if _matches_trusted_review_run(
                forge, run, head, pr_number, base_ref, base_sha,
                workflow_ref=workflow_ref, workflow_match_cache=workflow_match_cache):
            target_base_sha = base_sha
            effective_workflow_ref = workflow_ref
        elif stale_base_match:
            ancestor_status = _authenticate_ancestor_base(
                forge, run, head, pr_number, base_ref, base_sha, reviewed_base,
                is_trusted_ancestor=is_trusted_ancestor,
                workflow_match_cache=workflow_match_cache,
            )
            if ancestor_status == "trusted":
                target_base_sha = reviewed_base
                effective_workflow_ref = reviewed_base
            elif ancestor_status == "rejected":
                saw_current_head_review = True
                saw_rejected_provenance = True
                continue
        if target_base_sha is None:
            auth = _authenticate_run_base(
                forge, run, head, pr_number, base_ref, base_sha,
                workflow_ref=workflow_ref, is_trusted_ancestor=is_trusted_ancestor,
                workflow_match_cache=workflow_match_cache,
            )
            if auth == "rejected":
                saw_current_head_review = True
                saw_rejected_provenance = True
                continue
            if auth != "trusted":
                continue
        live_attempt = run.get("run_attempt")
        if not isinstance(live_attempt, int) or live_attempt < attempt_num:
            continue
        saw_current_head_review = True
        status = run.get("status")
        conclusion = run.get("conclusion")
        if live_attempt > attempt_num:
            # A newer rerun attempt of this workflow run supersedes the completed marker's attempt.
            _record_live_session(run, run_id, live_attempt, mark_failed_as_reviewed=False, superseding=True)
            continue
        session_key = (run_id, attempt_num)
        session_order = _session_order_key(run, run_id, attempt_num)
        observed_completed_sessions.add(session_key)
        if status in PENDING_RUN_STATUSES and conclusion is None:
            pending_sessions.append(session_order)
            continue
        if status == "completed" and conclusion == "success":
            payload_valid = (
                target_base_sha is not None
                and isinstance(value, dict)
                and value.get("head") == head
                and value.get("securityReviewedHead") == head
                and value.get("securityReviewedBase") == target_base_sha
                and valid_findings(value.get("findings"), require_resolved=require_resolved)
                and bool(re.search(security_pattern, summary_body, re.I))
            )
            if not payload_valid:
                failed_sessions.append(session_order)
                provenance_failed_orders.append(session_order)
                continue
            jobs = _fetch_attempt_jobs(forge, run_id, attempt_num)
            # Re-read the run after fetching attempt-scoped jobs so a rerun starting mid-verification
            # is treated as retryable pending instead of a terminal failure or mixed-attempt acceptance.
            run_after = forge.api(f"actions/runs/{run_id}")
            if not _matches_trusted_review_run(
                    forge, run_after, head, pr_number, base_ref, target_base_sha,
                    workflow_ref=effective_workflow_ref, workflow_match_cache=workflow_match_cache):
                failed_sessions.append(session_order)
                provenance_failed_orders.append(session_order)
                continue
            live_attempt_after = run_after.get("run_attempt")
            if not isinstance(live_attempt_after, int) or live_attempt_after < attempt_num:
                failed_sessions.append(session_order)
                provenance_failed_orders.append(session_order)
                continue
            if live_attempt_after > attempt_num:
                _record_live_session(run_after, run_id, live_attempt_after, mark_failed_as_reviewed=False, superseding=True)
                continue
            if not _jobs_have_succeeded_droid_steps(jobs):
                failed_sessions.append(session_order)
                continue
            is_resolved = (
                valid_findings(value.get("findings"), require_resolved=True)
                and bool(re.search(clean_security, summary_body, re.I))
            )
            existing_record = completed_by_key.get(session_key)
            if existing_record is None:
                completed_by_key[session_key] = (session_order, value, is_resolved)
                if not is_resolved:
                    unresolved_completed_orders.append(session_order)
            elif existing_record[1:] != (value, is_resolved):
                failed_sessions.append(session_order)
                provenance_failed_orders.append(session_order)
        else:
            failed_sessions.append(session_order)
    # Discover newer matching workflow runs that may be queued or running before the action
    # publishes its active summary marker, failing closed if discovery exceeds its page bound.
    runs_payload = forge.api(
        f"actions/workflows/{REVIEW_WORKFLOW_NAME}/runs?head_sha={head}&event=pull_request&per_page=100"
    )
    workflow_runs = runs_payload.get("workflow_runs") if isinstance(runs_payload, dict) else None
    total_runs = runs_payload.get("total_count") if isinstance(runs_payload, dict) else None
    if (not isinstance(workflow_runs, list)
            or len(workflow_runs) >= 100
            or (isinstance(total_runs, int) and total_runs > len(workflow_runs))):
        raise ValueError("review workflow run discovery exceeds its bound")
    for listed_run in workflow_runs:
        if not isinstance(listed_run, dict) or not isinstance(listed_run.get("id"), int):
            continue
        auth = _authenticate_run_base(
            forge, listed_run, head, pr_number, base_ref, base_sha,
            workflow_ref=workflow_ref, is_trusted_ancestor=is_trusted_ancestor,
            workflow_match_cache=workflow_match_cache,
        )
        if auth == "rejected":
            saw_current_head_review = True
            saw_rejected_provenance = True
            continue
        if auth != "trusted":
            continue
        listed_id = listed_run["id"]
        listed_attempt = listed_run.get("run_attempt")
        listed_session_attempt = listed_attempt if isinstance(listed_attempt, int) else 0
        superseded_keys = [
            key for key in completed_by_key
            if key[0] == listed_id and key[1] < listed_session_attempt
        ]
        for superseded_key in superseded_keys:
            completed_by_key.pop(superseded_key)
        listed_key = (listed_id, listed_session_attempt)
        listed_order = _session_order_key(listed_run, listed_id, listed_session_attempt)
        listed_status = listed_run.get("status")
        listed_conclusion = listed_run.get("conclusion")
        if superseded_keys:
            if listed_status == "completed" and listed_conclusion == "success":
                superseded_rerun_keys.add(listed_key)
            elif listed_status == "completed" and listed_conclusion in ("skipped", "neutral"):
                failed_sessions.append(listed_order)
        if listed_status in PENDING_RUN_STATUSES and listed_conclusion is None:
            pending_sessions.append(listed_order)
        elif listed_status == "completed" and listed_conclusion == "success":
            _record_unobserved_success(listed_key, listed_order)
        elif listed_status == "completed" and listed_conclusion in ("skipped", "neutral"):
            older_unobserved_runs.append((listed_order, listed_id, listed_session_attempt))
        elif listed_status == "completed":
            saw_current_head_review = True
            failed_sessions.append(listed_order)
    for session_key, session_order in unobserved_success_sessions.items():
        if session_key in observed_completed_sessions:
            continue
        if any(_is_known_not_newer(session_order, s[0]) for s in skipped_sessions):
            older_unobserved_runs.append((session_order, session_key[0], session_key[1]))
            continue
        if any(_is_known_not_newer(session_order, c[0]) for c in completed_by_key.values()):
            continue
        if any(_is_known_not_newer(session_order, f) for f in failed_sessions):
            continue
        if any(_is_known_not_newer(session_order, p) for p in pending_sessions):
            continue
        if _has_succeeded_droid_review_steps(forge, session_key[0], session_key[1]):
            pending_sessions.append(session_order)
        elif session_key in superseded_rerun_keys and (saw_current_head_review or completed_by_key):
            failed_sessions.append(session_order)
    if any(
        all(not _is_known_not_newer(p, c[0]) for c in completed_by_key.values())
        and all(not _is_known_not_newer(p, f) for f in failed_sessions)
        and all(not _is_known_not_newer(p, s[0]) for s in skipped_sessions)
        for p in pending_sessions
    ):
        raise ReviewEvidencePending("current-head code/security review run is still in progress")
    has_unremediated_findings = any(
        all(not _is_known_strictly_older(u, c[0]) for c in completed_by_key.values() if c[2])
        for u in unresolved_completed_orders
    )
    active_failures = [
        f for f in failed_sessions
        if all(not _is_known_strictly_older(f, c[0]) for c in completed_by_key.values())
    ]
    if active_failures:
        if (not saw_rejected_provenance
                and not has_unremediated_findings
                and all(f not in provenance_failed_orders for f in active_failures)):
            raise ReviewEvidenceFailed("current-head code/security review failed verification")
        raise ValueError("current-head code/security review failed verification")
    blocking_skips = [
        s for s in skipped_sessions
        if all(not _is_known_strictly_older(s[0], c[0]) for c in completed_by_key.values())
    ]
    if blocking_skips:
        if not saw_current_head_review:
            sticky_blocking = [s for s in blocking_skips if s[3]]
            if sticky_blocking and (
                any(_any_attempt_has_droid_steps(forge, s[1], s[2] - 1) for s in sticky_blocking)
                or any(
                    _any_attempt_has_droid_steps(forge, rid, att)
                    for order, rid, att in older_unobserved_runs
                    if any(_is_known_strictly_older(order, s[0]) for s in sticky_blocking)
                )
            ):
                saw_current_head_review = True
        if saw_current_head_review:
            if not saw_rejected_provenance and not has_unremediated_findings:
                raise ReviewEvidenceFailed("current-head code/security review failed verification")
            raise ValueError("current-head code/security review failed verification")
        raise ReviewEvidenceMissing("no trusted current-head completed code/security review")
    if completed_by_key:
        winners = _latest_session_winners(list(completed_by_key.items()), lambda item: item[1][0])
        if not winners:
            raise ValueError("current-head code/security review failed verification")
        winner_key, winner_rec = winners[0]
        return winner_key[0], winner_rec[1], winner_rec[2]
    if saw_current_head_review:
        raise ValueError("current-head code/security review failed verification")
    raise ReviewEvidenceMissing("no trusted current-head completed code/security review")


def completed_review(forge, comments, head, pr_number, base_ref, base_sha, *,
                     require_resolved=True, workflow_ref="main"):
    run_id, _, _ = completed_review_details(
        forge, comments, head, pr_number, base_ref, base_sha,
        require_resolved=require_resolved, workflow_ref=workflow_ref,
    )
    return run_id


TAGGED_REVIEW_WORKFLOW_PATH = ".github/workflows/droid.yml"
TAGGED_REVIEW_WORKFLOW_NAME = "droid.yml"


def _find_succeeded_step(jobs, step_name):
    if not isinstance(jobs, list) or not jobs:
        return None
    for job in jobs:
        if not (isinstance(job, dict) and job.get("status") == "completed" and job.get("conclusion") == "success"):
            continue
        for step in (job.get("steps") or []):
            if (
                isinstance(step, dict)
                and step.get("name") == step_name
                and step.get("status") == "completed"
                and step.get("conclusion") == "success"
            ):
                return step
    return None


def _jobs_have_succeeded_step(jobs, step_name):
    return _find_succeeded_step(jobs, step_name) is not None


def _read_workflow_runs(forge, workflow_name, query=""):
    """Enumerate GitHub Actions workflow runs envelope within bounded pages; fail closed if truncated."""
    items = []
    sep = f"{query}&" if query else ""
    for page in range(1, MAX_PAGES + 1):
        payload = forge.api(
            f"actions/workflows/{workflow_name}/runs?{sep}per_page={PER_PAGE}&page={page}"
        )
        if not isinstance(payload, dict) or not isinstance(payload.get("workflow_runs"), list):
            raise ValueError("workflow runs readback is malformed")
        batch = payload["workflow_runs"]
        items.extend(batch)
        total = payload.get("total_count")
        if len(batch) < PER_PAGE:
            if isinstance(total, int) and total > len(items):
                raise ValueError("workflow runs readback is truncated")
            return items
        if isinstance(total, int) and len(items) >= total:
            return items
    raise ValueError("workflow runs readback exceeds its bound")


def completed_claude_fallback_review(
    forge, comments, head, pr_number, base_ref, base_sha, *, is_trusted_ancestor=None
):
    """Return True only when a clean fallback comment binds to the latest trusted droid-review.yml run."""
    from .pr_review import latest_fallback_review

    latest = latest_fallback_review(comments, head)
    if latest is None or latest[1]:
        return False
    comment = comments[latest[0]]
    created_ts = _parse_iso_utc(comment.get("created_at"))
    if created_ts is None:
        return False
    updated_raw = comment.get("updated_at")
    if updated_raw:
        updated_ts = _parse_iso_utc(updated_raw)
        if updated_ts is None or updated_ts != created_ts:
            return False
    runs = _read_workflow_runs(forge, REVIEW_WORKFLOW_NAME, f"head_sha={head}&event=pull_request")
    cache = {}
    matched = []
    for run in runs:
        if not isinstance(run, dict) or not isinstance(run.get("id"), int):
            continue
        auth = _authenticate_run_base(
            forge, run, head, pr_number, base_ref, base_sha,
            workflow_ref="main", is_trusted_ancestor=is_trusted_ancestor,
            workflow_match_cache=cache,
        )
        if auth == "rejected":
            return False
        if auth != "trusted":
            continue
        att = run.get("run_attempt")
        session_att = att if isinstance(att, int) else 0
        matched.append((_session_order_key(run, run["id"], session_att), run, run["id"], session_att))
    if not matched:
        return False
    winners = _latest_session_winners(matched, lambda entry: entry[0])
    if len(winners) != 1:
        return False
    _order, winner, rid, att = winners[0]
    if winner.get("status") != "completed" or winner.get("conclusion") != "success":
        return False
    step = _find_succeeded_step(_fetch_attempt_jobs(forge, rid, att), "Run Claude Code Review Fallback")
    if step is None:
        return False
    run_after = forge.api(f"actions/runs/{rid}")
    if (
        not isinstance(run_after, dict)
        or run_after.get("run_attempt") != att
        or run_after.get("status") != "completed"
        or run_after.get("conclusion") != "success"
        or _authenticate_run_base(
            forge, run_after, head, pr_number, base_ref, base_sha,
            workflow_ref="main", is_trusted_ancestor=is_trusted_ancestor,
            workflow_match_cache=cache,
        ) != "trusted"
    ):
        return False
    step_start = _parse_iso_utc(step.get("started_at"))
    step_end = _parse_iso_utc(step.get("completed_at"))
    if step_start is None or step_end is None:
        return False
    start_floor = step_start.replace(microsecond=0)
    end_ceil = step_end if step_end.microsecond == 0 else (step_end.replace(microsecond=0) + timedelta(seconds=1))
    return start_floor <= created_ts <= end_ceil


def completed_tagged_dependabot_review(forge, comments, head, base_ref):
    """Return (status, state) for Dependabot @droid review backed by default-branch droid.yml runs."""
    from .pr_review import DEPENDABOT_REVIEW_MARKER_RE, first_line, is_trusted_marker_author

    trigger_created = None
    for comment in comments:
        if not is_trusted_marker_author(comment):
            continue
        match = DEPENDABOT_REVIEW_MARKER_RE.fullmatch(first_line(str(comment.get("body") or "")))
        if match and match.group(1) == head:
            trigger_created = str(comment.get("created_at") or "")
    if trigger_created is None:
        return "missing", None
    query = "event=issue_comment"
    if trigger_created:
        query = f"{query}&created=>={trigger_created}"
    runs = _read_workflow_runs(forge, TAGGED_REVIEW_WORKFLOW_NAME, query)
    matching_runs = {}
    for run in runs:
        if not isinstance(run, dict):
            continue
        if run.get("path") != TAGGED_REVIEW_WORKFLOW_PATH or run.get("head_branch") != base_ref:
            continue
        created = str(run.get("created_at") or "")
        if trigger_created and created and created < trigger_created:
            continue
        rid = run.get("id")
        if isinstance(rid, int):
            matching_runs[rid] = run
    # Inspect all trusted summary comments so in-place sticky updates created before rebase stay visible.
    pending_sessions = []
    failed_orders = []
    unresolved_history = []
    completed_by_key = {}
    for comment in comments:
        user = comment.get("user")
        login = str(user.get("login") or "") if isinstance(user, dict) else ""
        if login not in TRUSTED_REVIEW_BOT_REST_LOGINS:
            continue
        top_level = _strip_embedded_summary_blocks(str(comment.get("body") or ""))
        for active in _standalone_markers(
            top_level, r"droid-review-active:v1 head=([a-f0-9]{40}) run=([0-9]+)(?: attempt=([0-9]+))?"
        ):
            if active.group(1) != head:
                continue
            rid = int(active.group(2))
            active_att = int(active.group(3)) if active.group(3) is not None else None
            run_obj = matching_runs.get(rid)
            if not run_obj:
                continue
            live_att = run_obj.get("run_attempt")
            if active_att is not None and (not isinstance(live_att, int) or live_att < active_att):
                continue
            session_att = live_att if isinstance(live_att, int) else 0
            session_order = _session_order_key(run_obj, rid, session_att)
            if (
                (run_obj.get("status") in PENDING_RUN_STATUSES and run_obj.get("conclusion") is None)
                or (active_att is not None and isinstance(live_att, int) and live_att > active_att and run_obj.get("status") != "completed")
            ):
                pending_sessions.append(session_order)
            elif run_obj.get("status") == "completed" and (
                run_obj.get("conclusion") != "success"
                or (active_att is not None and isinstance(live_att, int) and live_att > active_att)
            ):
                superseded_att = active_att if (active_att is not None and isinstance(live_att, int) and live_att > active_att) else session_att
                failed_orders.append(_session_order_key(run_obj, rid, superseded_att))
        for done in _standalone_markers(
            top_level, r"droid-review-completed:v1 head=([a-f0-9]{40}) run=([0-9]+) attempt=([0-9]+)"
        ):
            if done.group(1) != head:
                continue
            rid, att = int(done.group(2)), int(done.group(3))
            run_obj = matching_runs.get(rid)
            if not run_obj:
                continue
            live_att = run_obj.get("run_attempt")
            if isinstance(live_att, int) and att < live_att:
                if run_obj.get("status") != "completed":
                    pending_sessions.append(_session_order_key(run_obj, rid, live_att))
                else:
                    att_order = _session_order_key(run_obj, rid, att)
                    failed_orders.append(att_order)
                    if _jobs_have_succeeded_step(_fetch_attempt_jobs(forge, rid, att), "Run Droid Exec"):
                        state = _parse_single_state_marker(top_level)
                        if not state or state.get("head") != head or not valid_findings(state.get("findings"), require_resolved=True):
                            payload = state if (
                                state and state.get("head") == head
                                and valid_findings(state.get("findings"), require_resolved=False)
                            ) else None
                            unresolved_history.append((att_order, "findings", payload))
                continue
            session_order = _session_order_key(run_obj, rid, att)
            if run_obj.get("status") in PENDING_RUN_STATUSES and run_obj.get("conclusion") is None:
                pending_sessions.append(session_order)
                continue
            if run_obj.get("status") != "completed" or run_obj.get("conclusion") != "success":
                failed_orders.append(session_order)
                continue
            if not _jobs_have_succeeded_step(_fetch_attempt_jobs(forge, rid, att), "Run Droid Exec"):
                failed_orders.append(session_order)
                continue
            state = _parse_single_state_marker(top_level)
            if not state or state.get("head") != head or not valid_findings(state.get("findings"), require_resolved=False):
                verdict = ("findings", state)
            else:
                verdict = ("clean" if valid_findings(state.get("findings"), require_resolved=True) else "findings", state)
            session_key = (rid, att)
            existing = completed_by_key.get(session_key)
            if existing is None:
                completed_by_key[session_key] = (session_order, verdict[0], verdict[1])
            elif existing[1:] != verdict:
                completed_by_key[session_key] = (session_order, "findings", existing[2] or verdict[1])
    if any(
        all(not _is_known_not_newer(p, rec[0]) for rec in completed_by_key.values())
        and all(not _is_known_not_newer(p, f) for f in failed_orders)
        for p in pending_sessions
    ):
        return "pending", None
    if any(all(not _is_known_strictly_older(f, rec[0]) for rec in completed_by_key.values()) for f in failed_orders):
        open_findings = [
            rec for rec in (*completed_by_key.values(), *unresolved_history)
            if rec[1] == "findings"
            and all(not _is_known_strictly_older(rec[0], c[0]) for c in completed_by_key.values() if c[1] == "clean")
        ]
        if open_findings:
            latest_open = _latest_session_winners(open_findings, lambda rec: rec[0])
            target = latest_open[0] if latest_open else open_findings[-1]
            return "findings", target[2]
        return "missing", None
    if completed_by_key:
        winners = _latest_session_winners(list(completed_by_key.values()), lambda rec: rec[0])
        if len(winners) != 1:
            return "missing", None
        return winners[0][1], winners[0][2]
    return "missing", None
