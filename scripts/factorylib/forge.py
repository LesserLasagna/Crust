"""Bounded forge reads with no credential-bearing output in diagnostics."""

import base64
import contextlib
from datetime import datetime
import json
import os
import re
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
        if self._deadline is not None and time.monotonic() >= self._deadline:
            raise ValueError("external wait budget exhausted during forge read; resume this PR")

    def read(self, *args):
        code, output = self.execute([self.binary, *args], timeout=self._effective_timeout())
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
            code, output = self.execute(
                [self.binary, "api", f"{path}{separator}per_page={PER_PAGE}&page={page}", "--include"],
                timeout=self._effective_timeout())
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
        code, output = self.execute(
            [self.binary, "api", f"repos/{self.repository}", "--include"],
            timeout=self._effective_timeout())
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


PENDING_RUN_STATUSES = frozenset({"queued", "in_progress", "pending", "waiting", "requested"})
REVIEW_WORKFLOW_PATH = ".github/workflows/droid-review.yml"
REVIEW_WORKFLOW_NAME = REVIEW_WORKFLOW_PATH.rsplit("/", 1)[-1]
_REQUIRED_DROID_STEPS = frozenset({"Run Droid Auto Review", "Verify the pinned review environment"})
_ISO_UTC_RE = re.compile(r"^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.(\d+))?Z$")


def _session_order_key(run, run_id, attempt_num):
    """Order review sessions chronologically by ISO UTC start time before (run_id, attempt)."""
    started = run.get("run_started_at") if isinstance(run, dict) else None
    stamp = None
    match = _ISO_UTC_RE.fullmatch(started) if isinstance(started, str) else None
    if match:
        frac = (match.group(2) or "")[:6].ljust(6, "0")
        try:
            dt = datetime.fromisoformat(f"{match.group(1)}.{frac}+00:00")
        except ValueError:
            stamp = None
        else:
            stamp = (dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second, dt.microsecond)
    return (stamp, run_id, attempt_num)


def _session_cmp(left, right):
    if left[0] is not None and right[0] is not None and left[0] != right[0]:
        return -1 if left[0] < right[0] else 1
    left_id = (left[1], left[2])
    right_id = (right[1], right[2])
    return -1 if left_id < right_id else (1 if left_id > right_id else 0)


def _session_gt(left, right):
    return _session_cmp(left, right) > 0


def _session_ge(left, right):
    return _session_cmp(left, right) >= 0


def _session_le(left, right):
    return _session_cmp(left, right) <= 0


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


def _has_succeeded_droid_review_steps(forge, run_id, attempt_num):
    if not isinstance(attempt_num, int) or attempt_num <= 0:
        return False
    jobs_payload = forge.api(f"actions/runs/{run_id}/attempts/{attempt_num}/jobs?per_page=100")
    jobs = jobs_payload.get("jobs") if isinstance(jobs_payload, dict) else None
    return _jobs_have_succeeded_droid_steps(jobs)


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


def completed_review_details(forge, comments, head, pr_number, base_ref, base_sha, *,
                             require_resolved=True, workflow_ref="main",
                             is_trusted_ancestor=None):
    if is_trusted_ancestor is not None and not callable(is_trusted_ancestor):
        raise ValueError("stale-base review verification requires a trusted ancestry verifier")
    clean_security = r"security review:\s*no findings\."
    any_security = r"security review:\s*(?:no findings\.|[1-9][0-9]*\s+(?:open\s+|security\s+)?findings?\b)"
    security_pattern = clean_security if require_resolved else any_security
    saw_current_head_review = False
    best_pending = None
    best_failed = None
    best_skipped = None
    best_completed = None
    observed_completed_sessions = set()
    unobserved_success_sessions = {}
    workflow_match_cache = {}

    def _record_unobserved_success(key, order):
        existing = unobserved_success_sessions.get(key)
        if existing is None or _session_gt(order, existing):
            unobserved_success_sessions[key] = order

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
            if not _matches_trusted_review_run(
                    forge, active_run, head, pr_number, base_ref, base_sha,
                    workflow_ref=workflow_ref, workflow_match_cache=workflow_match_cache):
                continue
            live_attempt = active_run.get("run_attempt")
            if active_attempt is not None:
                if not isinstance(live_attempt, int) or live_attempt < active_attempt:
                    continue
                session_attempt = live_attempt
            else:
                session_attempt = live_attempt if isinstance(live_attempt, int) else 0
            session_key = (active_run_id, session_attempt)
            session_order = _session_order_key(active_run, active_run_id, session_attempt)
            status = active_run.get("status")
            conclusion = active_run.get("conclusion")
            if status in PENDING_RUN_STATUSES and conclusion is None:
                if best_pending is None or _session_gt(session_order, best_pending):
                    best_pending = session_order
            elif status == "completed" and conclusion == "success":
                # Run finished between comment read and run lookup; defer until completed
                # markers are scanned so an observed failed/skipped completion is not masked.
                _record_unobserved_success(session_key, session_order)
            else:
                # Failed, cancelled, or otherwise terminal non-success run must fail closed.
                saw_current_head_review = True
                if best_failed is None or _session_gt(session_order, best_failed):
                    best_failed = session_order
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
                if _matches_trusted_review_run(
                        forge, dup_run, head, pr_number, base_ref, base_sha,
                        workflow_ref=workflow_ref, workflow_match_cache=workflow_match_cache):
                    saw_current_head_review = True
                    observed_completed_sessions.add((dup_run_id, dup_attempt))
                    dup_order = _session_order_key(dup_run, dup_run_id, dup_attempt)
                    if best_failed is None or _session_gt(dup_order, best_failed):
                        best_failed = dup_order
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
            if not _matches_trusted_review_run(
                    forge, skip_run, head, pr_number, base_ref, base_sha,
                    workflow_ref=workflow_ref, workflow_match_cache=workflow_match_cache):
                continue
            live_attempt = skip_run.get("run_attempt")
            if not isinstance(live_attempt, int) or live_attempt < skip_attempt:
                continue
            if live_attempt > skip_attempt:
                live_key = (skip_run_id, live_attempt)
                live_order = _session_order_key(skip_run, skip_run_id, live_attempt)
                status = skip_run.get("status")
                conclusion = skip_run.get("conclusion")
                if status in PENDING_RUN_STATUSES and conclusion is None:
                    if best_pending is None or _session_gt(live_order, best_pending):
                        best_pending = live_order
                elif status == "completed" and conclusion == "success":
                    _record_unobserved_success(live_key, live_order)
                else:
                    saw_current_head_review = True
                    if best_failed is None or _session_gt(live_order, best_failed):
                        best_failed = live_order
                continue
            skip_key = (skip_run_id, skip_attempt)
            skip_order = _session_order_key(skip_run, skip_run_id, skip_attempt)
            observed_completed_sessions.add(skip_key)
            if best_skipped is None or _session_gt(skip_order, best_skipped):
                best_skipped = skip_order
            continue
        state_markers = _standalone_markers(top_level, r"droid-review-state:v1 (\{.*?\})")
        value = None
        if len(state_markers) == 1:
            try:
                parsed_state = json.loads(state_markers[0][1])
            except ValueError:
                parsed_state = None
            if isinstance(parsed_state, dict):
                value = parsed_state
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
        if _matches_trusted_review_run(
                forge, run, head, pr_number, base_ref, base_sha,
                workflow_ref=workflow_ref, workflow_match_cache=workflow_match_cache):
            target_base_sha = base_sha
            effective_workflow_ref = workflow_ref
        elif (stale_base_match and is_trusted_ancestor is not None
                and _matches_trusted_review_run(
                    forge, run, head, pr_number, base_ref, reviewed_base,
                    workflow_ref=reviewed_base, workflow_match_cache=workflow_match_cache)):
            if not is_trusted_ancestor(reviewed_base, base_sha):
                saw_current_head_review = True
                continue
            target_base_sha = reviewed_base
            effective_workflow_ref = reviewed_base
        else:
            continue
        live_attempt = run.get("run_attempt")
        if not isinstance(live_attempt, int) or live_attempt < attempt_num:
            continue
        saw_current_head_review = True
        status = run.get("status")
        conclusion = run.get("conclusion")
        if live_attempt > attempt_num:
            # A newer rerun attempt of this workflow run supersedes the completed marker's attempt.
            live_key = (run_id, live_attempt)
            live_order = _session_order_key(run, run_id, live_attempt)
            if status in PENDING_RUN_STATUSES and conclusion is None:
                if best_pending is None or _session_gt(live_order, best_pending):
                    best_pending = live_order
            elif status == "completed" and conclusion == "success":
                _record_unobserved_success(live_key, live_order)
            else:
                if best_failed is None or _session_gt(live_order, best_failed):
                    best_failed = live_order
            continue
        session_key = (run_id, attempt_num)
        session_order = _session_order_key(run, run_id, attempt_num)
        observed_completed_sessions.add(session_key)
        if status in PENDING_RUN_STATUSES and conclusion is None:
            if best_pending is None or _session_gt(session_order, best_pending):
                best_pending = session_order
            continue
        if status == "completed" and conclusion == "success":
            payload_valid = (
                isinstance(value, dict)
                and value.get("head") == head
                and value.get("securityReviewedHead") == head
                and value.get("securityReviewedBase") == target_base_sha
                and valid_findings(value.get("findings"), require_resolved=require_resolved)
                and bool(re.search(security_pattern, summary_body, re.I))
            )
            if not payload_valid:
                if best_failed is None or _session_gt(session_order, best_failed):
                    best_failed = session_order
                continue
            jobs_payload = forge.api(
                f"actions/runs/{run_id}/attempts/{attempt_num}/jobs?per_page=100"
            )
            jobs = jobs_payload.get("jobs") if isinstance(jobs_payload, dict) else None
            # Re-read the run after fetching attempt-scoped jobs so a rerun starting mid-verification
            # is treated as retryable pending instead of a terminal failure or mixed-attempt acceptance.
            run_after = forge.api(f"actions/runs/{run_id}")
            if not _matches_trusted_review_run(
                    forge, run_after, head, pr_number, base_ref, target_base_sha,
                    workflow_ref=effective_workflow_ref, workflow_match_cache=workflow_match_cache):
                if best_failed is None or _session_gt(session_order, best_failed):
                    best_failed = session_order
                continue
            live_attempt_after = run_after.get("run_attempt")
            if not isinstance(live_attempt_after, int) or live_attempt_after < attempt_num:
                if best_failed is None or _session_gt(session_order, best_failed):
                    best_failed = session_order
                continue
            if live_attempt_after > attempt_num:
                live_key = (run_id, live_attempt_after)
                live_order = _session_order_key(run_after, run_id, live_attempt_after)
                status_after = run_after.get("status")
                conclusion_after = run_after.get("conclusion")
                if status_after in PENDING_RUN_STATUSES and conclusion_after is None:
                    if best_pending is None or _session_gt(live_order, best_pending):
                        best_pending = live_order
                elif status_after == "completed" and conclusion_after == "success":
                    _record_unobserved_success(live_key, live_order)
                else:
                    if best_failed is None or _session_gt(live_order, best_failed):
                        best_failed = live_order
                continue
            if not _jobs_have_succeeded_droid_steps(jobs):
                if best_failed is None or _session_gt(session_order, best_failed):
                    best_failed = session_order
                continue
            is_resolved = (
                valid_findings(value.get("findings"), require_resolved=True)
                and bool(re.search(clean_security, summary_body, re.I))
            )
            if best_completed is None or _session_gt(session_order, best_completed[0]):
                best_completed = (session_order, session_key, value, is_resolved)
            elif (session_key == best_completed[1]
                    and (value != best_completed[2] or is_resolved != best_completed[3])):
                if best_failed is None or _session_gt(session_order, best_failed):
                    best_failed = session_order
        else:
            if best_failed is None or _session_gt(session_order, best_failed):
                best_failed = session_order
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
        if not _matches_trusted_review_run(
                forge, listed_run, head, pr_number, base_ref, base_sha,
                workflow_ref=workflow_ref, workflow_match_cache=workflow_match_cache):
            continue
        listed_id = listed_run["id"]
        listed_attempt = listed_run.get("run_attempt")
        listed_session_attempt = listed_attempt if isinstance(listed_attempt, int) else 0
        listed_key = (listed_id, listed_session_attempt)
        listed_order = _session_order_key(listed_run, listed_id, listed_session_attempt)
        listed_status = listed_run.get("status")
        listed_conclusion = listed_run.get("conclusion")
        if listed_status in PENDING_RUN_STATUSES and listed_conclusion is None:
            if best_pending is None or _session_gt(listed_order, best_pending):
                best_pending = listed_order
        elif listed_status == "completed" and listed_conclusion == "success":
            _record_unobserved_success(listed_key, listed_order)
        elif (listed_status == "completed"
                and listed_conclusion not in ("success", "skipped", "neutral")):
            saw_current_head_review = True
            if best_failed is None or _session_gt(listed_order, best_failed):
                best_failed = listed_order
    for session_key, session_order in unobserved_success_sessions.items():
        if session_key in observed_completed_sessions:
            continue
        if best_skipped is not None and _session_le(session_order, best_skipped):
            continue
        if best_completed is not None and _session_le(session_order, best_completed[0]):
            continue
        if best_failed is not None and _session_le(session_order, best_failed):
            continue
        if best_pending is not None and _session_le(session_order, best_pending):
            continue
        if _has_succeeded_droid_review_steps(forge, session_key[0], session_key[1]):
            best_pending = session_order
    if (best_pending is not None
            and (best_completed is None or _session_gt(best_pending, best_completed[0]))
            and (best_failed is None or _session_gt(best_pending, best_failed))
            and (best_skipped is None or _session_gt(best_pending, best_skipped))):
        raise ReviewEvidencePending("current-head code/security review run is still in progress")
    if best_failed is not None and (best_completed is None or _session_ge(best_failed, best_completed[0])):
        raise ValueError("current-head code/security review failed verification")
    if best_skipped is not None and (best_completed is None or _session_ge(best_skipped, best_completed[0])):
        if saw_current_head_review:
            raise ValueError("current-head code/security review failed verification")
        raise ReviewEvidenceMissing("no trusted current-head completed code/security review")
    if best_completed is not None:
        return best_completed[1][0], best_completed[2], best_completed[3]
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
