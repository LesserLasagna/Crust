"""Bounded forge reads with no credential-bearing output in diagnostics."""

import base64
import json
import os
import re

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

    def read(self, *args):
        code, output = self.execute([self.binary, *args], timeout=30)
        if code:
            raise ValueError("forge read failed; verify effective token access")
        return json.loads(output)

    def api(self, suffix):
        return self.read("api", f"repos/{self.repository}/{suffix}")

    def read_paginated(self, path):
        """Enumerate a list endpoint within strict internal page bounds; fail closed if truncated."""
        items = []
        separator = "&" if "?" in path else "?"
        for page in range(1, MAX_PAGES + 1):
            code, output = self.execute(
                [self.binary, "api", f"{path}{separator}per_page={PER_PAGE}&page={page}", "--include"],
                timeout=30)
            if code:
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
        code, output = self.execute([self.binary, "api", f"repos/{self.repository}", "--include"], timeout=30)
        if code:
            raise ValueError("repository access unavailable")
        headers, body = _split_http_envelope(output, "repository capability headers unavailable")
        scopes = re.search(r"^x-oauth-scopes:\s*(.*)$", headers, re.I | re.M)
        return json.loads(body), set(scopes.group(1).strip().split(", ")) if scopes else set()


def resolved_findings(findings):
    if not isinstance(findings, list):
        return False
    for entry in findings:
        if not isinstance(entry, dict) or entry.get("state") not in ("resolved", "dismissed"):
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


def completed_review(forge, comments, head, pr_number, base_ref, base_sha,
                     *, allow_merged_empty_prs=False, head_ref=None):
    for comment in comments:
        if comment.get("user", {}).get("login") not in ("github-actions[bot]", "factory-droid[bot]"):
            continue
        body = comment.get("body", "")
        marker = re.search(r"<!-- droid-review-completed:v1 head=([a-f0-9]{40}) run=([0-9]+) attempt=([0-9]+) -->", body)
        state = re.search(r"<!-- droid-review-state:v1 (\{.*?\}) -->", body)
        if not marker or marker[1] != head or not state or "<!-- droid-review-summary:v1 -->" not in body:
            continue
        value = json.loads(state[1])
        if (not isinstance(value, dict) or value.get("head") != head
                or value.get("securityReviewedHead") != head
                or value.get("securityReviewedBase") != base_sha
                or not resolved_findings(value.get("findings"))):
            continue
        if not re.search(r"security review:\s*no findings\.", body, re.I):
            continue
        run = forge.api(f"actions/runs/{marker[2]}")
        if (run.get("status") == "completed" and run.get("conclusion") == "success"
                and run.get("event") == "pull_request" and run.get("head_sha") == head
                and run.get("path") == ".github/workflows/droid-review.yml"
                and run.get("run_attempt") == int(marker[3])):
            if not isinstance(base_ref, str) or not base_ref or not isinstance(base_sha, str) or not re.fullmatch(r"[a-f0-9]{40}", base_sha):
                continue
            run_prs = run.get("pull_requests")
            used_empty_merged_fallback = False
            if isinstance(run_prs, list) and run_prs:
                if not any(pr.get("number") == pr_number
                           and pr.get("base", {}).get("ref") == base_ref
                           and pr.get("base", {}).get("sha") == base_sha
                           for pr in run_prs):
                    continue
            # GitHub empties run.pull_requests after a PR merges and its branch is deleted;
            # readiness may accept that only for never-retargeted merged-to-main PRs whose
            # base, head_branch, and immutable reviewed-base workflow all match.
            elif (allow_merged_empty_prs and isinstance(run_prs, list) and len(run_prs) == 0
                  and value.get("base") == base_sha
                  and isinstance(head_ref, str) and head_ref
                  and run.get("head_branch") == head_ref):
                events = forge.api(f"issues/{pr_number}/events?per_page=100")
                if (not isinstance(events, list) or len(events) >= 100
                        or any(not isinstance(event, dict) or event.get("event") == "base_ref_changed"
                               for event in events)):
                    continue
                used_empty_merged_fallback = True
            else:
                continue
            # A head that edits the review workflow could attest to its own review; for merged
            # PRs current main may already include the PR's edits, so also check base_sha.
            workflow = ".github/workflows/droid-review.yml"
            main_workflow = forge.file(workflow)
            if forge.file(workflow, ref=head) != main_workflow:
                continue
            if used_empty_merged_fallback and forge.file(workflow, ref=base_sha) != main_workflow:
                continue
            jobs = forge.api(f"actions/runs/{marker[2]}/jobs?per_page=100")["jobs"]
            if len(jobs) >= 100:
                continue
            required = {"Run Droid Auto Review", "Verify the pinned review environment"}
            if not any(job.get("status") == "completed" and job.get("conclusion") == "success"
                       and required.issubset({step.get("name") for step in job.get("steps", [])
                                            if step.get("status") == "completed"
                                            and step.get("conclusion") == "success"}) for job in jobs):
                continue
            return int(marker[2])
    raise ValueError("no trusted current-head completed code/security review")
