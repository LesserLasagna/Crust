"""Shared stub helpers and payload builders for delivery unit and review tests."""

from __future__ import annotations

import contextlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from factorylib.delivery import Delivery  # noqa: E402

HEAD_A = "a" * 40
BASE_B = "b" * 40
DEFAULT_WORKFLOW = "same-workflow"


def droid_jobs(*, concluded="success", step_conclusion="success"):
    steps = [{"name": n, "status": "completed", "conclusion": step_conclusion}
             for n in ("Verify the pinned review environment", "Run Droid Auto Review")]
    return {"jobs": [{"status": "completed", "conclusion": concluded, "steps": steps}]}


def review_run(pr_number, head=HEAD_A, base=BASE_B, *, status="completed",
               conclusion="success", run_attempt=1, base_ref="main"):
    return {"status": status, "conclusion": conclusion, "event": "pull_request",
            "head_sha": head, "path": ".github/workflows/droid-review.yml",
            "run_attempt": run_attempt,
            "pull_requests": [{"number": pr_number, "base": {"ref": base_ref, "sha": base}}]}


def summary_comment(run_id, findings, *, head=HEAD_A, base=BASE_B, attempt=1,
                    security_line="Security review: no findings.", author="github-actions[bot]"):
    state = json.dumps({"head": head, "securityReviewedHead": head,
                        "securityReviewedBase": base, "findings": findings})
    return {"user": {"login": author},
            "body": (f"<!-- droid-review-summary:v1 -->\n"
                     f"<!-- droid-review-completed:v1 head={head} run={run_id} attempt={attempt} -->\n"
                     f"<!-- droid-review-state:v1 {state} -->\n{security_line}\n")}


def active_comment(run_id, *, head=HEAD_A, attempt=1, author="github-actions[bot]"):
    return {"user": {"login": author},
            "body": (f"<!-- droid-review-summary:v1 -->\n"
                     f"<!-- droid-review-active:v1 head={head} run={run_id} attempt={attempt} -->\n"
                     "Review in progress.\n")}


def pr_view(number=42, *, head=HEAD_A, base=BASE_B, state="OPEN", is_draft=False, base_ref="main"):
    return {"number": number, "state": state, "isDraft": is_draft,
            "baseRefName": base_ref, "headRefOid": head, "baseRefOid": base}


def bot_thread(thread_id, finding_id, *, head=HEAD_A, sev="P2", title="Fix finding",
               resolved=False, extra_comments=()):
    payload = json.dumps({"id": finding_id, "sev": sev, "cat": "correctness",
                          "head": head, "title": title})
    root = {"author": {"__typename": "Bot", "login": "github-actions"},
            "body": (f"{title}.\n<!-- droid-finding:v1 {payload} -->\n"
                     "<!-- factory-pr-inline-comment: run-type=droid-review -->")}
    return {"id": thread_id, "isResolved": resolved,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [root, *extra_comments]}}


class StubBudget:
    def __init__(self, remain=60):
        self.remain = remain

    def remaining(self, requested):
        return min(self.remain, requested)


class StubForge:
    """Minimal Forge stub supporting bounded(), api(), fetch_issue_comments(), read(), and file()."""

    repository = "LesserLasagna/Crust"

    def __init__(self, *, comments_fn=None, runs=None, jobs_fn=None, read_fn=None,
                 workflow_runs_fn=None, workflow_text=DEFAULT_WORKFLOW):
        self.comments_fn = comments_fn or (lambda _pr: [])
        self.runs = runs or {}
        self.jobs_fn = jobs_fn or (lambda _run_id, _attempt: droid_jobs())
        self.read_fn = read_fn
        self.workflow_runs_fn = workflow_runs_fn or (lambda _ep: {"total_count": 0, "workflow_runs": []})
        self.workflow_text = workflow_text
        self.deadlines = []

    @contextlib.contextmanager
    def bounded(self, deadline):
        self.deadlines.append(deadline)
        yield

    def fetch_issue_comments(self, pr_number):
        comments = self.comments_fn(pr_number)
        if not isinstance(comments, list) or len(comments) >= 100:
            raise ValueError("review comment readback exceeds its bound")
        return comments

    def api(self, endpoint):
        if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
            return self.fetch_issue_comments(int(endpoint.split("/")[1]))
        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
            return self.workflow_runs_fn(endpoint)
        if endpoint.startswith("actions/runs/") and "/attempts/" in endpoint and "/jobs?" in endpoint:
            parts = endpoint.split("/")
            return self.jobs_fn(int(parts[2]), int(parts[4]))
        if endpoint.startswith("actions/runs/"):
            run_id = int(endpoint.split("/")[2])
            if run_id in self.runs:
                value = self.runs[run_id]
                return value() if callable(value) else value
        raise AssertionError(f"unexpected endpoint: {endpoint}")

    def read(self, *args):
        if self.read_fn is not None:
            return self.read_fn(*args)
        raise AssertionError(f"unexpected read call: {args}")

    def file(self, _path, ref="main"):
        del ref
        return self.workflow_text


class StubController:
    repository = "LesserLasagna/Crust"
    issue_number = 42

    def __init__(self, forge, *, head=HEAD_A, base=BASE_B, branch="feat/issue-42-demo",
                 wait_seconds=5, revision_attempts=2):
        self.forge = forge
        self.main_sha = base
        self.policy = {"external_wait_seconds": wait_seconds, "revision_attempts": revision_attempts}
        self.budget = StubBudget()
        self.state = {"branch": branch, "work_item": "WI-042", "slug": "demo", "head": head,
                      "evidence": [], "attempts": {"revision": 0, "main_refresh": 0}, "reason": None}
        self.consumed, self.workers, self.saves, self.publishes = [], [], [], 0

    def consume_revision_attempt(self, *, reason=None):
        self.consumed.append(reason)
        self.state["attempts"]["revision"] += 1
        self.state["reason"] = reason

    def git(self, *args, **kwargs):
        del kwargs
        if args[:2] == ("ls-remote", "--heads"):
            return f"{self.state['head']}\trefs/heads/{self.state['branch']}"
        if args[:2] == ("ls-remote", "origin"):
            return f"{self.main_sha}\trefs/heads/main"
        return self.main_sha if args == ("rev-parse", "origin/main") else ""

    def head_needs_push(self, branch=None):
        target = branch or self.state["branch"]
        remote = self.git("ls-remote", "--heads", "origin", f"refs/heads/{target}").split()
        return len(remote) != 2 or remote[0] != self.state["head"]

    def save(self):
        self.saves.append(dict(self.state))

    def publish(self):
        self.publishes += 1

    def worker(self, *args, **kwargs):
        self.workers.append((args, kwargs))
        raise AssertionError("worker must not launch")

    def revision_feedback(self, findings, *, handoff=False, source="scorers"):
        del handoff
        return f"{source}: {findings}"


def make_delivery(forge, *, pr_number=42, head=HEAD_A, base=BASE_B, prs_fn=None,
                  view_fn=None, threads_fn=None, **ctrl_kwargs):
    ctrl = StubController(forge, head=head, base=base, **ctrl_kwargs)
    delivery = Delivery(ctrl, {"number": pr_number, "title": "demo", "body": ""})
    delivery.prs = prs_fn or (lambda _b: [{"number": pr_number, "state": "OPEN", "isDraft": False}])
    delivery.view = view_fn or (lambda num: pr_view(num, head=head, base=base))
    if threads_fn is not None:
        delivery.read_pr_threads = threads_fn
    return ctrl, delivery
