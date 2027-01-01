"""Exact-head protected delivery and nonterminal metadata finalization."""

import contextlib
import json
import os
from pathlib import Path
import re
from subprocess import TimeoutExpired
import time
import tempfile
import uuid

from .contract import STAGES
from .forge import (Forge, ReviewEvidenceMissing, ReviewEvidencePending,
                    TRUSTED_REVIEW_BOT_LOGINS, TRUSTED_REVIEW_BOT_REST_LOGINS,
                    completed_review_details, open_review_findings,
                    review_finding_states)
from .pr_review import extract_lean_review_findings, unaddressed_lean_review
from .quality import RevisionNeeded, SECRETS, remove_owned_containers
from .protection import (approval_requirements, classic_protection_selection,
                         main_classic_rules, required_checks, validated_connection)
from .process import BudgetExhausted, Cancelled, run
from .worker import exact_work_item, ROOT, tree_work_item_identity


PR_CHECKS_QUERY = (
    "query($owner:String!,$repo:String!,$number:Int!){repository(owner:$owner,name:$repo){"
    "pullRequest(number:$number){reviewDecision mergeStateStatus "
    "reviewThreads(first:100){pageInfo{hasNextPage}nodes{"
    "id isResolved resolvedBy{__typename login} "
    "comments(first:10){pageInfo{hasNextPage}nodes{author{__typename login}}}}}"
    "latestOpinionatedReviews(first:100){pageInfo{hasNextPage}nodes{state commit{oid}}}}"
    + classic_protection_selection()
    + "}}")

THREAD_COMMENTS_QUERY = (
    "query($ids:[ID!]!){nodes(ids:$ids){... on PullRequestReviewThread{"
    "id isResolved resolvedBy{__typename login} "
    "comments(first:10){pageInfo{hasNextPage}nodes{author{__typename login}body}}}}}"
)

THREAD_FETCH_BATCH = 10

DROID_INLINE_MARKER = "<!-- factory-pr-inline-comment: run-type=droid-review -->"
DROID_FINDING_RE = re.compile(r"<!-- droid-finding:v1 (\{.*?\}) -->")

REVISION_REASONS = {
    "scorers": "Independent scorers require a bounded revision",
    "droid-review": "Droid review findings require a bounded revision",
    "lean-review": "Claude lean-review findings require a bounded revision",
}


def _merge_review_findings(lean_findings, droid_findings, *, max_total=16):
    """Balance lean-review and Droid findings jointly so neither source crowds out the other."""
    lean = list(lean_findings)
    droid = list(droid_findings)
    if not droid:
        return lean[:max_total]
    half = max_total // 2
    taken_lean = lean[: max(half, max_total - len(droid))]
    taken_droid = droid[: max_total - len(taken_lean)]
    return taken_lean + taken_droid


CLOSING = re.compile(
    r"(?i)\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\b\s*:?\s*"
    r"(?:https://github\.com/[\w.-]+/[\w.-]+/issues/\d+|(?:[\w.-]+/[\w.-]+)?#\d+)")
HANDOFF = "- **Status**: `handoff`"
DONE = "- **Status**: `done`"


FEATURE_TESTS = "test-pipeline"
# Changes under these paths are covered by the offline pipeline suite, which `just gate` omits.
FEATURE_PATHS = ("scripts/factorylib/", "scripts/tests/", "factory/stages/", "factory/scorers/",
                 "factory/runners/", "scripts/factory-", "scripts/feature-pipeline",
                 "scripts/run-droid-pipeline", "scripts/test-feature-pipeline", "scripts/process-in-review",
                 "factory/factory.yaml", "factory/runtime-policy.json", ".github/workflows/feature-pipeline.yml")


def owned_prs(forge, repository, branch, fields):
    """Every non-closed same-repository PR for an owned branch; ambiguity and truncation fail closed."""
    values = forge.read("pr", "list", "--repo", repository, "--state", "all",
                        "--head", branch, "--limit", "100",
                        "--json", fields + ",headRefName,baseRefName,state,isCrossRepository")
    if len(values) >= 100:
        raise ValueError("owned PR readback exceeds its bound; verify recovery")
    # A fork can reuse the branch name; only same-repository PRs belong to this issue.
    # Closed, unmerged PRs are abandoned attempts.
    values = [value for value in values if value.get("state") != "CLOSED"
              and value.get("isCrossRepository") is False]
    if len(values) > 1:
        raise ValueError("multiple delivery PRs match this issue branch; ownership is ambiguous")
    for value in values:
        if value.get("headRefName") != branch or value.get("baseRefName") != "main":
            raise ValueError("delivery PR identity does not match the owned branch")
    return values

def delivery_marker(issue, kind):
    return f"<!-- crust-factory-delivery:v1 issue={issue} kind={kind} -->"


def finalized(body):
    """The only metadata change finalization may deliver."""
    if body.splitlines().count(HANDOFF) != 1 or re.findall(r"^- \*\*Status\*\*:", body, re.M) != ["- **Status**:"]:
        raise ValueError("code merged; finalization requires one handoff work-item status on main")
    return re.sub(r"(?m)^" + re.escape(HANDOFF) + r"(?=\r?$)", DONE, body, count=1)


def slug_work_items(work_items_dir, slug):
    """Work-item files claiming this exact slug, without matching suffix-sharing distinct slugs."""
    pattern = re.compile(rf"WI-[^-]+-{re.escape(slug)}\.md")
    return sorted(path for path in work_items_dir.glob(f"WI-*-{slug}.md")
                  if pattern.fullmatch(path.name))


def verify_done(tree, repository, issue, slug, execute=None):
    tree = Path(tree).resolve()
    if type(issue) is not int or issue < 1 or not re.fullmatch(r"[a-z0-9][a-z0-9-]*", slug):
        raise ValueError("invalid terminal delivery identity")
    env = {key: value for key, value in os.environ.items() if key not in SECRETS}
    git = os.environ.get("FACTORY_GIT_BIN", "git")
    # Strict validation reads working files, so they must be exactly the verified commit.
    code, status = (execute or run)([git, "status", "--porcelain", "--untracked-files=all"],
                                    cwd=tree, timeout=30, env=env)
    if code or status.strip():
        raise ValueError("done requires a clean checkout of the verified main commit")
    forge = Forge(repository, execute=execute)
    for kind, branch in (("implementation", f"feat/issue-{issue}-{slug}"),
                         ("metadata", f"meta/issue-{issue}-{slug}")):
        prs = owned_prs(forge, repository, branch, "number,mergedAt,mergeCommit,body")
        if len(prs) != 1 or delivery_marker(issue, kind) not in (prs[0].get("body") or ""):
            raise ValueError(f"done requires exactly one verified {kind} PR")
        pr = prs[0]
        if (pr.get("state") != "MERGED" or not pr.get("mergedAt")
                or pr.get("headRefName") != branch or pr.get("baseRefName") != "main"):
            raise ValueError(f"done requires merged {kind} delivery")
        oid = (pr.get("mergeCommit") or {}).get("oid", "")
        if not re.fullmatch(r"[a-f0-9]{40}", oid):
            raise ValueError(f"done requires a verified {kind} merge commit")
        comparison = forge.api(f"compare/{oid}...main")
        if comparison.get("status") not in ("identical", "ahead"):
            raise ValueError(f"done requires {kind} merge readback on main")
    code, head = (execute or run)([git, "rev-parse", "HEAD"], cwd=tree, timeout=30, env=env)
    main = forge.api("branches/main")["commit"]["sha"]
    if code or head.strip() != main:
        raise ValueError("done requires strict validation of the current main checkout")
    owner = env.get("RDC_OWNER") or uuid.uuid4().hex
    owned = not env.get("RDC_OWNER")
    env["RDC_OWNER"] = owner
    failure = None
    with tempfile.TemporaryDirectory(prefix="crust-factory-validation-") as directory:
        backend = Path(directory) / "backend"
        try:
            code, _ = (execute or run)([str(ROOT / "scripts/openspec"),
                                       "--backend-file", str(backend), "--tree", str(tree),
                                       "validate", "--all", "--strict", "--no-interactive"],
                                      cwd=tree, timeout=60, env=env)
            if code:
                raise ValueError("done requires strict OpenSpec validation of current main")
        except BaseException as error:
            failure = error
        finally:
            if owned and backend.exists() and backend.read_text().strip() == "docker":
                try:
                    remove_owned_containers(env.get("FACTORY_DOCKER_BIN", "docker"), owner, env=env, local=False)
                except (OSError, ValueError, TimeoutExpired) as error:
                    if failure:
                        failure.add_note(f"validation cleanup also failed: {error}")
                    else:
                        failure = error
        if failure:
            raise failure
    local = slug_work_items(Path(tree) / "factory/work-items", slug)
    match = re.fullmatch(rf"(WI-[0-9]+)-{re.escape(slug)}\.md", local[0].name) if len(local) == 1 else None
    if not match or local[0].is_symlink() or not local[0].is_file():
        raise ValueError("done requires one work-item with this issue identity")
    body = forge.file(local[0].relative_to(tree).as_posix(), ref=main)
    if body != local[0].read_text() or body.splitlines().count("- **Status**: `done`") != 1:
        raise ValueError("done requires finalized matching work-item metadata on main")
    exact_work_item(body, issue, f"feat/issue-{issue}-{slug}")
    if tree_work_item_identity(Path(tree), issue, label="main") != (slug, match[1]):
        raise ValueError("done requires unique work-item ownership for this issue")
    if forge.api("branches/main")["commit"]["sha"] != main:
        raise ValueError("main changed during terminal validation; validate the current main checkout")


class Pending(ValueError):
    """External verification can be retried within the configured deadline."""


class StaleBaseDuringReviewWait(ValueError):
    """Raised when main advances while awaiting review evidence for an unchanged PR head."""

    def __init__(self, stale_base, *, promoted=True):
        self.stale_base = stale_base
        self.promoted = bool(promoted)
        super().__init__("main advanced while awaiting review; refresh PR against updated main and resume")


class ReviewRevisionNeeded(ValueError):
    """Trusted current-head review reported open findings eligible for bounded revision."""

    def __init__(self, findings, *, source="droid-review", deadline=None):
        items = list(findings)
        if not items:
            raise ValueError("ReviewRevisionNeeded requires at least one finding")
        super().__init__(f"trusted current-head {source} reported open findings")
        self.findings = items
        self.source = source
        self.deadline = deadline


def _is_trusted_review_bot(author):
    return (
        isinstance(author, dict)
        and author.get("__typename") == "Bot"
        and author.get("login") in TRUSTED_REVIEW_BOT_LOGINS
    )


def _is_verified_human_resolver(resolver):
    if not isinstance(resolver, dict) or resolver.get("__typename") != "User":
        return False
    login = resolver.get("login")
    if not isinstance(login, str) or not login:
        return False
    return (
        login not in TRUSTED_REVIEW_BOT_LOGINS
        and login not in TRUSTED_REVIEW_BOT_REST_LOGINS
        and not login.endswith("[bot]")
    )


def _thread_comments_are_bot_only(node):
    """Return True only when comment history is complete, non-empty, and solely trusted-bot authored."""
    comments = node.get("comments")
    if not isinstance(comments, dict):
        return False
    try:
        comment_nodes = validated_connection(comments, "review thread comments")
    except ValueError:
        return False
    if not comment_nodes:
        return False
    return all(
        isinstance(item, dict) and _is_trusted_review_bot(item.get("author"))
        for item in comment_nodes
    )


def _is_resolved_thread_blocking(node):
    """Fail closed on any non-human-resolved thread carrying non-bot replies or truncated history."""
    if _is_verified_human_resolver(node.get("resolvedBy")):
        return False
    return not _thread_comments_are_bot_only(node)


def classify_unresolved_threads(thread_nodes, *, list_blocking_ids=frozenset()):
    """Partition PR threads into verified droid-review bot threads and blocking threads."""
    bot_threads = []
    blocking_threads = []
    for thread in thread_nodes:
        if not isinstance(thread, dict):
            blocking_threads.append(thread)
            continue
        thread_id = thread.get("id")
        if thread.get("isResolved") is True:
            if _is_verified_human_resolver(thread.get("resolvedBy")):
                continue
            if thread_id in list_blocking_ids or _is_resolved_thread_blocking(thread):
                blocking_threads.append(thread)
            continue
        if (not isinstance(thread_id, str) or not thread_id
                or thread_id in list_blocking_ids):
            blocking_threads.append(thread)
            continue
        comments = thread.get("comments")
        if not isinstance(comments, dict):
            blocking_threads.append(thread)
            continue
        try:
            comment_nodes = validated_connection(comments, "review thread comments")
        except ValueError:
            blocking_threads.append(thread)
            continue
        if not comment_nodes or not all(
            isinstance(item, dict) and _is_trusted_review_bot(item.get("author"))
            for item in comment_nodes
        ):
            blocking_threads.append(thread)
            continue
        root_body = comment_nodes[0].get("body")
        if not isinstance(root_body, str) or DROID_INLINE_MARKER not in root_body:
            blocking_threads.append(thread)
            continue
        match = DROID_FINDING_RE.search(root_body)
        if not match:
            blocking_threads.append(thread)
            continue
        try:
            marker = json.loads(match.group(1))
        except ValueError:
            blocking_threads.append(thread)
            continue
        if (not isinstance(marker, dict)
                or not isinstance(marker.get("id"), str) or not marker["id"]
                or not isinstance(marker.get("head"), str)
                or not re.fullmatch(r"[a-f0-9]{40}", marker["head"])
                or marker.get("sev") not in ("P0", "P1", "P2")
                or not isinstance(marker.get("title"), str) or not marker["title"]):
            blocking_threads.append(thread)
            continue
        bot_threads.append({"finding_id": marker["id"]})
    return bot_threads, blocking_threads


def _check_deadline(deadline, message="external wait budget exhausted; resume this PR"):
    if deadline is not None and time.monotonic() > deadline:
        raise ValueError(message)


class Delivery:
    def __init__(self, controller, issue):
        self.c = controller
        self.issue = issue
        self.work = f"factory/work-items/{controller.state['work_item']}-{controller.state['slug']}.md"
        self._pending_refresh_head = None

    def forge(self, *args):
        return self.c.call([self.c.forge.binary, *args, "--repo", self.c.repository])

    def view(self, number):
        return self.c.forge.read(
            "pr", "view", str(number), "--repo", self.c.repository, "--json",
            "number,title,headRefName,headRefOid,baseRefName,baseRefOid,isDraft,state,mergedAt,mergeCommit,body,url")

    def prs(self, branch):
        return owned_prs(self.c.forge, self.c.repository, branch,
                         "number,title,headRefOid,isDraft,mergedAt,mergeCommit,body,url")

    def openspec(self, *args):
        """Run the controller's OpenSpec launcher over the checkout, never the candidate's."""
        self.c.call([str(ROOT / "scripts/openspec"), "--tree", str(self.c.checkout), *args],
                    cwd=self.c.checkout, env=self.c.clean_env())

    def strict(self):
        self.openspec("validate", "--all", "--strict", "--no-interactive")

    def verify_active_change_tasks(self, change):
        tasks = change / "tasks.md"
        if tasks.is_symlink() or not tasks.is_file() or re.search(r"^\s*- \[ \]", tasks.read_text(), re.M):
            raise ValueError("implementation tasks remain incomplete; finish this change before handoff")

    def matching_archives(self):
        slug = self.c.state["slug"]
        pattern = re.compile(rf"[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}-{re.escape(slug)}")
        return sorted(path for path in (self.c.checkout / "openspec/changes/archive").glob(f"*-{slug}")
                      if pattern.fullmatch(path.name))

    def verify_archived_spec(self):
        archives = self.matching_archives()
        if len(archives) != 1 or not (archives[0] / "proposal.md").is_file():
            raise ValueError("delivery requires one archived specification for this issue")

    def verify_no_conflicting_archive(self):
        if self.matching_archives():
            raise ValueError("active change cannot coexist with an archived copy of the same slug")

    def verify_work_item_status(self, *, allowed=("handoff",),
                                error="handoff revision must keep work-item status at handoff"):
        work = self.c.checkout / self.work
        if not work.is_file() or work.is_symlink():
            raise ValueError("delivery requires the assigned work-item file")
        work_items_dir = self.c.checkout / "factory/work-items"
        matches = slug_work_items(work_items_dir, self.c.state["slug"])
        if matches != [work]:
            raise ValueError("delivery requires exactly one work-item file for this slug")
        id_matches = list(work_items_dir.glob(f"{self.c.state['work_item']}-*.md"))
        if id_matches != [work]:
            raise ValueError("delivery requires a unique work-item identifier")
        body = work.read_text()
        exact_work_item(body, self.c.issue_number, self.c.state["branch"])
        if tree_work_item_identity(self.c.checkout, self.c.issue_number, label="delivery") != (
                self.c.state["slug"], self.c.state["work_item"]):
            raise ValueError("delivery requires unique work-item ownership for this issue")
        statuses = re.findall(r"^- \*\*Status\*\*: `([^`]+)`$", body, re.M)
        if (len(statuses) != 1 or statuses[0] not in allowed
                or re.findall(r"^- \*\*Status\*\*:", body, re.M) != ["- **Status**:"]):
            raise ValueError(error)
        return work, body

    def prepare_implementation(self, adopting=False):
        change = self.c.checkout / "openspec/changes" / self.c.state["slug"]
        if change.exists():
            self.verify_active_change_tasks(change)
            self.openspec("archive", self.c.state["slug"], "--yes")
            if change.exists():
                raise ValueError("OpenSpec archive postcondition failed")
        self.verify_archived_spec()
        # The previous runner marked its unmerged draft done; adoption corrects that to handoff.
        allowed = tuple(STAGES) + (("done",) if adopting else ())
        work, body = self.verify_work_item_status(
            allowed=allowed, error="implementation work-item must remain nonterminal")
        work.write_text(re.sub(r"^- \*\*Status\*\*: `[^`]+`$", "- **Status**: `handoff`", body, flags=re.M))
        self.strict()
        if self.c.git("status", "--porcelain"):
            self.c.commit(f"docs(factory): archive issue-{self.c.issue_number} for handoff")

    def require_implementation_marker(self, pr):
        marker = delivery_marker(self.c.issue_number, "implementation")
        if marker not in (pr.get("body") or ""):
            raise ValueError("merged implementation PR is missing its factory delivery marker")

    def verify_handoff_invariants(self, *, require_handoff_status=True):
        change = self.c.checkout / "openspec/changes" / self.c.state["slug"]
        if change.exists():
            raise ValueError("handoff revision cannot recreate an active change directory")
        self.verify_archived_spec()
        allowed = ("handoff",) if require_handoff_status else STAGES
        error = (
            "handoff revision must keep work-item status at handoff"
            if require_handoff_status else "handoff revision must keep work-item status nonterminal"
        )
        self.verify_work_item_status(allowed=allowed, error=error)
        self.strict()

    def _bounded_forge(self, deadline=None):
        if deadline is None:
            return contextlib.nullcontext()
        _check_deadline(deadline)
        return self.c.forge.bounded(deadline)

    def _is_main_ancestor(self, ancestor_sha, descendant_sha):
        if not (re.fullmatch(r"[a-f0-9]{40}", ancestor_sha)
                and re.fullmatch(r"[a-f0-9]{40}", descendant_sha)):
            return False
        self.c.git("fetch", "origin", "main")
        code_pair, _ = self.c.execute(
            [self.c.git_binary, "merge-base", "--is-ancestor", ancestor_sha, descendant_sha],
            cwd=self.c.checkout, env=self.c.clean_env(),
        )
        if code_pair != 0:
            return False
        code_main, _ = self.c.execute(
            [self.c.git_binary, "merge-base", "--is-ancestor", descendant_sha, "origin/main"],
            cwd=self.c.checkout, env=self.c.clean_env(),
        )
        return code_main == 0

    def _bounded_remote_main(self, deadline):
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise ValueError(
                "external wait budget exhausted: trusted current-head code/security review "
                "is pending after promoting draft PR; resume this PR"
            )
        return self.remote_main(timeout=min(30, remaining))

    def _await_review_evidence(self, pr_number, expected_head, *, promote, expected_base):
        if not isinstance(expected_base, str) or not re.fullmatch(r"[a-f0-9]{40}", expected_base):
            raise ValueError("review wait requires a pinned expected base SHA")
        initial_remote_main = None
        if hasattr(self.c, "git"):
            initial_remote_main = self.remote_main()
            if initial_remote_main != expected_base:
                raise StaleBaseDuringReviewWait(expected_base, promoted=not promote)
        if promote:
            self.forge("pr", "ready", str(pr_number))
        deadline = time.monotonic() + self.c.policy["external_wait_seconds"]
        with self.c.forge.bounded(deadline):
            while True:
                if time.monotonic() >= deadline:
                    raise ValueError(
                        "external wait budget exhausted: trusted current-head code/security review "
                        "is pending after promoting draft PR; resume this PR"
                    )
                self.c.budget.remaining(1)
                _, pr_data, _, blocking_threads = self.read_pr_threads(pr_number)
                if blocking_threads:
                    raise ValueError("review threads are unresolved or exceed bounded readback")
                if pr_data.get("reviewDecision") == "CHANGES_REQUESTED":
                    raise ValueError("PR has requested changes; resolve before merging")
                pr_view = self.view(pr_number)
                head_oid = pr_view.get("headRefOid") or ""
                base_oid = pr_view.get("baseRefOid") or ""
                if (pr_view.get("state") != "OPEN" or pr_view.get("baseRefName") != "main"
                        or pr_view.get("isDraft") is not False
                        or head_oid != expected_head
                        or not re.fullmatch(r"[a-f0-9]{40}", base_oid)):
                    raise ValueError("PR target, head, or draft state changed while awaiting review")
                if base_oid != expected_base:
                    raise StaleBaseDuringReviewWait(expected_base)
                if initial_remote_main is not None and self._bounded_remote_main(deadline) != initial_remote_main:
                    raise StaleBaseDuringReviewWait(expected_base)
                comments = self.c.forge.fetch_issue_comments(pr_number)
                try:
                    _, review_state, is_resolved = completed_review_details(
                        self.c.forge, comments, head_oid, pr_number, "main", base_oid,
                        require_resolved=False,
                    )
                except (Cancelled, BudgetExhausted):
                    raise
                except (ReviewEvidenceMissing, ReviewEvidencePending):
                    if initial_remote_main is not None and self._bounded_remote_main(deadline) != initial_remote_main:
                        raise StaleBaseDuringReviewWait(expected_base) from None
                    remaining = min(deadline - time.monotonic(), self.c.budget.remaining(5))
                    if remaining <= 0:
                        raise ValueError(
                            "external wait budget exhausted: trusted current-head code/security review "
                            "is pending after promoting draft PR; resume this PR"
                        ) from None
                    time.sleep(min(0.2, remaining))
                    continue
                if is_resolved and unaddressed_lean_review(comments, head_oid, base_oid):
                    raise ValueError("unaddressed Claude lean-review findings on current head; fix or answer before merging")
                if time.monotonic() > deadline:
                    raise ValueError(
                        "external wait budget exhausted: trusted current-head code/security review "
                        "completed after wait deadline; resume this PR"
                    )
                thread_ids = self._refresh_live_pr_review_state(
                    pr_number, expected_head=expected_head, expected_base=expected_base,
                    expected_draft=False, stale_base_on_move=True,
                )
                if time.monotonic() > deadline:
                    raise ValueError(
                        "external wait budget exhausted: trusted current-head code/security review "
                        "completed after wait deadline; resume this PR"
                    )
                return self._verify_bot_thread_eligibility(thread_ids, review_state, is_resolved)

    @staticmethod
    def _verify_bot_thread_eligibility(thread_ids, review_state, is_resolved):
        if not thread_ids:
            return frozenset()
        finding_states = review_finding_states(review_state)
        if is_resolved or any(finding_states.get(fid) != "open" for fid in thread_ids):
            raise ValueError("review threads are unresolved or exceed bounded readback")
        return thread_ids

    def _refresh_live_pr_review_state(
        self, pr_number, *, expected_head, expected_base, expected_draft=None,
        stale_base_on_move=False, deadline=None,
    ):
        with self._bounded_forge(deadline):
            _, pr_after, threads_after, blocking_after = self.read_pr_threads(pr_number)
            if blocking_after:
                raise ValueError("review threads are unresolved or exceed bounded readback")
            if pr_after.get("reviewDecision") == "CHANGES_REQUESTED":
                raise ValueError("PR has requested changes; resolve before merging")
            view_after = self.view(pr_number)
            if (view_after.get("state") != "OPEN" or view_after.get("baseRefName") != "main"
                    or view_after.get("headRefOid") != expected_head
                    or (expected_draft is not None and view_after.get("isDraft") is not expected_draft)):
                raise ValueError("PR target, head, or draft state changed while verifying review state")
            after_base = view_after.get("baseRefOid") or ""
            if after_base != expected_base:
                if stale_base_on_move and re.fullmatch(r"[a-f0-9]{40}", after_base):
                    raise StaleBaseDuringReviewWait(expected_base, promoted=expected_draft is not True)
                raise ValueError("PR target, head, or draft state changed while verifying review state")
            return frozenset(thread["finding_id"] for thread in threads_after)

    def _refresh_promoted_draft_after_main_move(
        self, pr_number, promoted_head, stale_base, *, refresh_kind=None, promote=False,
    ):
        c = self.c
        if hasattr(c, "execute") and hasattr(c, "git_binary"):
            code, _ = c.execute(
                [c.git_binary, "merge-base", "--is-ancestor", promoted_head, "HEAD"],
                cwd=c.checkout, env=c.clean_env(),
            )
            if code != 0:
                raise ValueError(
                    "promoted PR head diverged from local checkout; resume after syncing branch"
                )
        if refresh_kind == "partial_handoff":
            kind, checkpoint_stage = "partial_handoff", "score"
        elif refresh_kind in ("active_change", "implementation"):
            kind, checkpoint_stage = refresh_kind, None
        else:
            kind = "active_change" if (c.checkout / "openspec/changes" / c.state["slug"]).exists() else "implementation"
            checkpoint_stage = None
        return self.refresh_stale_base_pr(
            c.state["branch"], pr_number, stale_base,
            kind=kind, checkpoint_stage=checkpoint_stage, promote=promote,
        )

    def ensure_no_blocking_pr_review_state(
        self, existing=None, *, expected_head=None, pre_push_verified_bot_ids=None,
        allow_pending_draft_bot_threads=False, promote_pending_draft=False,
        allow_stale_base_bot_threads=False, expected_pr_number=None,
        refresh_kind=None, deadline=None,
    ):
        """Fail closed before any worker launch when an existing open PR has blocking review state."""
        self._admitted_stale_base = None
        if pre_push_verified_bot_ids is not None and expected_head is None:
            raise ValueError("pre-push finding fallback requires an exact expected checkpoint head")
        with self._bounded_forge(deadline):
            prs = self.prs(self.c.state["branch"]) if existing is None else existing
            if not prs or prs[0].get("state") != "OPEN":
                if expected_pr_number is not None:
                    raise ValueError("PR target, head, or draft state changed while verifying review state")
                return frozenset()
            pr = prs[0]
            if expected_pr_number is not None and pr.get("number") != expected_pr_number:
                raise ValueError("PR target, head, or draft state changed while verifying review state")
            _, pr_data, bot_threads, blocking_threads = self.read_pr_threads(pr["number"])
            if blocking_threads:
                raise ValueError("review threads are unresolved or exceed bounded readback")
            if pr_data.get("reviewDecision") == "CHANGES_REQUESTED":
                raise ValueError("PR has requested changes; resolve before merging")
            pr_view = self.view(pr["number"])
            head_oid = pr_view.get("headRefOid") or ""
            base_oid = pr_view.get("baseRefOid") or ""
            if pr_view.get("state") != "OPEN":
                raise ValueError("PR target, head, or draft state changed while verifying review state")
            if pr_view.get("baseRefName") != "main":
                raise ValueError("PR target is not main; resolve before merging")
            if not re.fullmatch(r"[a-f0-9]{40}", head_oid) or not re.fullmatch(r"[a-f0-9]{40}", base_oid):
                raise ValueError("PR target, head, or draft state changed while verifying review state")
            if expected_head is not None and head_oid != expected_head:
                raise ValueError("PR head changed after checkpoint push; resume after syncing branch")
            thread_ids = frozenset(thread["finding_id"] for thread in bot_threads)
            comments = self.c.forge.fetch_issue_comments(pr_view["number"])
            try:
                _, review_state, is_resolved = completed_review_details(
                    self.c.forge, comments, head_oid, pr_view["number"], "main", base_oid,
                    require_resolved=False,
                )
            except (Cancelled, BudgetExhausted):
                raise
            except ReviewEvidencePending:
                refreshed_ids = self._refresh_live_pr_review_state(
                    pr_view["number"], expected_head=head_oid, expected_base=base_oid,
                )
                if not refreshed_ids:
                    return frozenset()
                raise ValueError("review threads are unresolved or exceed bounded readback") from None
            except ReviewEvidenceMissing:
                if promote_pending_draft and pr_view.get("isDraft") is True and thread_ids:
                    refreshed_ids = self._refresh_live_pr_review_state(
                        pr_view["number"], expected_head=head_oid, expected_base=base_oid,
                        expected_draft=True,
                    )
                    if not refreshed_ids:
                        return frozenset()
                    try:
                        return self._await_review_evidence(
                            pr_view["number"], head_oid, promote=True, expected_base=base_oid,
                        )
                    except StaleBaseDuringReviewWait as moved:
                        return self._refresh_promoted_draft_after_main_move(
                            pr_view["number"], head_oid, moved.stale_base,
                            refresh_kind=refresh_kind, promote=not moved.promoted,
                        )
                if ((allow_stale_base_bot_threads or promote_pending_draft)
                        and pr_view.get("isDraft") is False and thread_ids):
                    try:
                        _, stale_state, stale_resolved = completed_review_details(
                            self.c.forge, comments, head_oid, pr_view["number"], "main", base_oid,
                            require_resolved=False, is_trusted_ancestor=self._is_main_ancestor,
                        )
                    except (Cancelled, BudgetExhausted):
                        raise
                    except (ReviewEvidenceMissing, ReviewEvidencePending):
                        stale_state, stale_resolved = None, True
                    if stale_state is not None:
                        refreshed_ids = self._refresh_live_pr_review_state(
                            pr_view["number"], expected_head=head_oid, expected_base=base_oid,
                            expected_draft=False,
                        )
                        verified = self._verify_bot_thread_eligibility(
                            refreshed_ids, stale_state, stale_resolved,
                        )
                        if verified:
                            stale_base = stale_state.get("securityReviewedBase")
                            if allow_stale_base_bot_threads:
                                self._admitted_stale_base = stale_base
                                return verified
                            return self._refresh_promoted_draft_after_main_move(
                                pr_view["number"], head_oid, stale_base,
                                refresh_kind=refresh_kind,
                            )
                        return verified
                refreshed_ids = self._refresh_live_pr_review_state(
                    pr_view["number"], expected_head=head_oid, expected_base=base_oid,
                    expected_draft=pr_view.get("isDraft"),
                )
                if not refreshed_ids:
                    return frozenset()
                if allow_pending_draft_bot_threads and pr_view.get("isDraft") is True:
                    return refreshed_ids
                if (pre_push_verified_bot_ids is not None
                        and head_oid == expected_head
                        and refreshed_ids <= pre_push_verified_bot_ids):
                    comments_after = self.c.forge.fetch_issue_comments(pr_view["number"])
                    try:
                        _, review_state_after, is_resolved_after = completed_review_details(
                            self.c.forge, comments_after, head_oid, pr_view["number"], "main", base_oid,
                            require_resolved=False,
                        )
                    except (Cancelled, BudgetExhausted):
                        raise
                    except ReviewEvidenceMissing:
                        final_ids = self._refresh_live_pr_review_state(
                            pr_view["number"], expected_head=head_oid, expected_base=base_oid,
                            expected_draft=pr_view.get("isDraft"),
                        )
                        if not final_ids:
                            return frozenset()
                        if final_ids <= pre_push_verified_bot_ids:
                            return final_ids
                        raise ValueError("review threads are unresolved or exceed bounded readback") from None
                    except ReviewEvidencePending:
                        final_ids = self._refresh_live_pr_review_state(
                            pr_view["number"], expected_head=head_oid, expected_base=base_oid,
                            expected_draft=pr_view.get("isDraft"),
                        )
                        if not final_ids:
                            return frozenset()
                        raise ValueError("review threads are unresolved or exceed bounded readback") from None
                    final_ids = self._refresh_live_pr_review_state(
                        pr_view["number"], expected_head=head_oid, expected_base=base_oid,
                        expected_draft=pr_view.get("isDraft"),
                    )
                    return self._verify_bot_thread_eligibility(
                        final_ids, review_state_after, is_resolved_after,
                    )
                raise ValueError("review threads are unresolved or exceed bounded readback") from None
            refreshed_ids = self._refresh_live_pr_review_state(
                pr_view["number"], expected_head=head_oid, expected_base=base_oid,
            )
            return self._verify_bot_thread_eligibility(refreshed_ids, review_state, is_resolved)

    def revise_implementation(self, revision, *, source="scorers", expected_pr_number=None, deadline=None):
        reason = REVISION_REASONS.get(source)
        if reason is None:
            raise ValueError(f"unsupported revision source: {source!r}")
        c = self.c
        before_head = c.state["head"]
        branch = c.state["branch"]
        with self._bounded_forge(deadline):
            initial_prs = self.prs(branch)
            original_pr_number = (
                initial_prs[0]["number"]
                if initial_prs and initial_prs[0].get("state") == "OPEN" else None
            )
            if expected_pr_number is not None:
                if original_pr_number != expected_pr_number:
                    raise ValueError("PR target, head, or draft state changed while verifying review state")
                original_pr_number = expected_pr_number
            verified_bot_ids = self.ensure_no_blocking_pr_review_state(
                existing=initial_prs,
                expected_head=c.state["head"] if source in ("droid-review", "lean-review") else None,
                promote_pending_draft=(source == "scorers"),
                refresh_kind="implementation",
                expected_pr_number=expected_pr_number,
            )
            if c.state["head"] != before_head:
                return False
            if source in ("droid-review", "lean-review"):
                if original_pr_number is None:
                    raise ValueError("PR head changed or is not open; invalidate all delivery evidence")
                pr_view = self.view(original_pr_number)
                if (pr_view.get("state") != "OPEN"
                        or pr_view.get("headRefOid") != c.state["head"]
                        or pr_view.get("isDraft") is not False
                        or pr_view.get("baseRefName") != "main"):
                    raise ValueError("PR target, head, or draft state changed while verifying review state")
                current_revision = self.open_review_revision(
                    pr_view, expected_source=source, fail_on_source_drift=False,
                )
                if current_revision is None:
                    return False
                revision = current_revision
            previous_attempts = c.state["attempts"]["revision"]
            previous_reason = c.state.get("reason")
            c.consume_revision_attempt(reason=reason)

            def restore():
                c.state["attempts"]["revision"] = previous_attempts
                c.state["reason"] = previous_reason
                c.save()
                c.publish()

            try:
                pushed = c.head_needs_push(branch)
                if pushed:
                    self.push(branch, kind="implementation")
                else:
                    c.publish()
                self.ensure_no_blocking_pr_review_state(
                    expected_head=c.state["head"],
                    pre_push_verified_bot_ids=verified_bot_ids if pushed else None,
                    expected_pr_number=original_pr_number,
                )
                if source in ("droid-review", "lean-review"):
                    pr_final = self.view(original_pr_number)
                    if (pr_final.get("state") != "OPEN"
                            or pr_final.get("isDraft") is not False
                            or pr_final.get("baseRefName") != "main"
                            or pr_final.get("headRefOid") != c.state["head"]):
                        raise ValueError("PR target, head, or draft state changed while verifying review state")
                    final_revision = self.open_review_revision(
                        pr_final, expected_source=source, fail_on_source_drift=False,
                    )
                    if final_revision is None:
                        restore()
                        return False
                    revision = final_revision
                _check_deadline(deadline, "external wait budget exhausted before launching review revision")
            except (Cancelled, BudgetExhausted):
                raise
            except Exception:
                restore()
                raise
        feedback = c.revision_feedback(revision.findings, handoff=True, source=source)
        c.adopt(c.worker(self.issue, "implement", feedback=feedback))
        self.verify_handoff_invariants(require_handoff_status=True)
        c.commit(f"fix(factory): revise issue-{c.issue_number}")
        return True

    def fetch_unresolved_threads(self, thread_nodes):
        """Fetch comment bodies only for unresolved threads while auditing bot-resolved participants."""
        unresolved_ids = []
        list_blocking_ids = set()
        blocking = []
        for node in thread_nodes:
            if not isinstance(node, dict):
                blocking.append(node)
                continue
            if node.get("isResolved") is True:
                # Independent defense-in-depth: unless a verified human User resolved the thread,
                # any non-bot reply or truncated comment history must still block delivery.
                if _is_resolved_thread_blocking(node):
                    blocking.append(node)
                continue
            thread_id = node.get("id")
            if not isinstance(thread_id, str) or not thread_id:
                blocking.append(node)
                continue
            if "comments" in node and not _thread_comments_are_bot_only(node):
                list_blocking_ids.add(thread_id)
            unresolved_ids.append(thread_id)
        if not unresolved_ids:
            return [], blocking
        fetched = {}
        for index in range(0, len(unresolved_ids), THREAD_FETCH_BATCH):
            batch = unresolved_ids[index:index + THREAD_FETCH_BATCH]
            args = ["api", "graphql", "-f", f"query={THREAD_COMMENTS_QUERY}"]
            for thread_id in batch:
                args.extend(["-f", f"ids[]={thread_id}"])
            payload = self.c.forge.read(*args)
            nodes = (payload.get("data") or {}).get("nodes")
            if not isinstance(nodes, list) or len(nodes) != len(batch):
                raise ValueError("review threads are unresolved or exceed bounded readback")
            for expected_id, detail in zip(batch, nodes):
                if isinstance(detail, dict) and detail.get("id") == expected_id:
                    fetched[expected_id] = detail
                else:
                    blocking.append({"id": expected_id, "isResolved": False})
        bot_threads, extra_blocking = classify_unresolved_threads(
            [fetched[thread_id] for thread_id in unresolved_ids if thread_id in fetched],
            list_blocking_ids=frozenset(list_blocking_ids),
        )
        return bot_threads, blocking + extra_blocking

    def read_pr_threads(self, pr_number):
        owner, repo = self.c.repository.split("/")
        value = self.c.forge.read(
            "api", "graphql",
            "-f", f"query={PR_CHECKS_QUERY}",
            "-f", f"owner={owner}",
            "-f", f"repo={repo}",
            "-F", f"number={pr_number}",
        )
        repository = value["data"]["repository"]
        pr_data = repository["pullRequest"]
        thread_nodes = validated_connection(pr_data.get("reviewThreads"), "review threads")
        bot_threads, blocking_threads = self.fetch_unresolved_threads(thread_nodes)
        return repository, pr_data, bot_threads, blocking_threads

    def evaluate_review_state(
        self, pr, bot_threads, blocking_threads, *, kind, pending_on_missing, deadline=None,
    ):
        """Shared bounded review-evidence evaluation for resume and delivery wait paths."""
        if blocking_threads or (bot_threads and kind != "implementation"):
            raise ValueError("review threads are unresolved or exceed bounded readback")
        c = self.c
        head = c.state["head"]
        base_oid = pr.get("baseRefOid") or ""
        with self._bounded_forge(deadline):
            comments = c.forge.fetch_issue_comments(pr["number"])
            lean_open = unaddressed_lean_review(comments, head, base_oid)
            if lean_open and kind != "implementation":
                raise ValueError("unaddressed Claude lean-review findings on current head; fix or answer before merging")
            if lean_open:
                findings = extract_lean_review_findings(comments, head, base_oid)
                try:
                    _run_id, review_state, is_resolved = completed_review_details(
                        c.forge, comments, head, pr["number"], "main", base_oid, require_resolved=False,
                    )
                except (Cancelled, BudgetExhausted):
                    raise
                except (ReviewEvidenceMissing, ReviewEvidencePending):
                    if bot_threads:
                        raise ValueError("review threads are unresolved or exceed bounded readback") from None
                else:
                    if not is_resolved:
                        self._verify_bot_thread_eligibility(
                            frozenset(thread["finding_id"] for thread in bot_threads),
                            review_state,
                            is_resolved,
                        )
                        findings = _merge_review_findings(findings, open_review_findings(review_state))
                    elif bot_threads:
                        raise ValueError("review threads are unresolved or exceed bounded readback")
                return ("revise", ReviewRevisionNeeded(findings, source="lean-review", deadline=deadline))
            try:
                run_id, review_state, is_resolved = completed_review_details(
                    c.forge, comments, head, pr["number"], "main", base_oid, require_resolved=False,
                )
            except (Cancelled, BudgetExhausted):
                raise
            except (ReviewEvidenceMissing, ReviewEvidencePending):
                if pending_on_missing:
                    raise Pending("trusted current-head code/security review is pending") from None
                return None
        if not is_resolved:
            if kind != "implementation":
                raise ValueError("trusted current-head code/security review has unresolved findings")
            self._verify_bot_thread_eligibility(
                frozenset(thread["finding_id"] for thread in bot_threads),
                review_state,
                is_resolved,
            )
            findings = open_review_findings(review_state)
            if not findings:
                raise ValueError("trusted current-head code/security review has unresolved findings")
            return ("revise", ReviewRevisionNeeded(findings, source="droid-review", deadline=deadline))
        return ("clean", run_id)

    def apply_review_revision(self, *, source="droid-review", expected_pr_number=None, deadline=None):
        branch = self.c.state["branch"]
        if not self.revise_implementation(
            None, source=source, expected_pr_number=expected_pr_number, deadline=deadline,
        ):
            return False
        if not self.quality(branch=branch, kind="implementation"):
            self.push(branch, kind="implementation")
        return True

    def open_droid_review_revision(self, pr, *, deadline=None):
        """Return ReviewRevisionNeeded when an open implementation PR already has actionable Droid findings."""
        return self.open_review_revision(pr, expected_source="droid-review", deadline=deadline, fail_on_source_drift=True)

    def open_review_revision(self, pr, *, expected_source=None, deadline=None, fail_on_source_drift=False):
        """Return ReviewRevisionNeeded for current-head Droid or lean-review findings on an implementation PR."""
        c = self.c
        head = c.state["head"]
        base_oid = pr.get("baseRefOid") or ""
        if (pr.get("state") != "OPEN" or pr.get("isDraft")
                or pr.get("baseRefName") != "main" or pr.get("headRefOid") != head
                or not re.fullmatch(r"[a-f0-9]{40}", base_oid)):
            return None
        with self._bounded_forge(deadline):
            _, pr_data, bot_threads, blocking_threads = self.read_pr_threads(pr["number"])
            if pr_data.get("reviewDecision") == "CHANGES_REQUESTED":
                raise ValueError("PR has requested changes; resolve before merging")
            outcome = self.evaluate_review_state(
                pr, bot_threads, blocking_threads, kind="implementation",
                pending_on_missing=False,
            )
            if outcome and outcome[0] == "revise":
                rev_source = outcome[1].source
                if expected_source is not None and rev_source != expected_source:
                    if fail_on_source_drift and expected_source == "droid-review" and rev_source == "lean-review":
                        raise ValueError(
                            "unaddressed Claude lean-review findings on current head; fix or answer before merging"
                        )
                    return None
                self._refresh_live_pr_review_state(
                    pr["number"], expected_head=head, expected_base=base_oid,
                    expected_draft=False,
                )
                comments_after = c.forge.fetch_issue_comments(pr["number"])
                if rev_source == "lean-review":
                    if not unaddressed_lean_review(comments_after, head, base_oid):
                        return None
                    fresh_findings = extract_lean_review_findings(comments_after, head, base_oid)
                    try:
                        _, fresh_state, fresh_resolved = completed_review_details(
                            c.forge, comments_after, head, pr["number"], "main", base_oid,
                            require_resolved=False,
                        )
                    except (Cancelled, BudgetExhausted):
                        raise
                    except (ReviewEvidenceMissing, ReviewEvidencePending):
                        fresh_state, fresh_resolved = None, True
                    final_ids = self._refresh_live_pr_review_state(
                        pr["number"], expected_head=head, expected_base=base_oid,
                        expected_draft=False,
                    )
                    comments_final = c.forge.fetch_issue_comments(pr["number"])
                    if not unaddressed_lean_review(comments_final, head, base_oid):
                        return None
                    fresh_findings = extract_lean_review_findings(comments_final, head, base_oid)
                    if fresh_state is None:
                        if final_ids:
                            raise ValueError("review threads are unresolved or exceed bounded readback")
                    else:
                        self._verify_bot_thread_eligibility(final_ids, fresh_state, fresh_resolved)
                        if not fresh_resolved:
                            fresh_findings = _merge_review_findings(fresh_findings, open_review_findings(fresh_state))
                    return ReviewRevisionNeeded(fresh_findings, source="lean-review", deadline=deadline)
                # Re-verify the trusted summary/session after refreshing live PR state so a superseding
                # clean or pending same-head review arriving during Actions lookups never returns stale findings.
                if unaddressed_lean_review(comments_after, head, base_oid):
                    raise ValueError("unaddressed Claude lean-review findings on current head; fix or answer before merging")
                try:
                    _, fresh_state, fresh_resolved = completed_review_details(
                        c.forge, comments_after, head, pr["number"], "main", base_oid,
                        require_resolved=False,
                    )
                except (Cancelled, BudgetExhausted):
                    raise
                except (ReviewEvidenceMissing, ReviewEvidencePending):
                    return None
                # Re-verify live PR identity, review decision, and thread participants after the final
                # Actions lookup so a late maintainer veto arriving during evidence verification blocks launch.
                final_ids = self._refresh_live_pr_review_state(
                    pr["number"], expected_head=head, expected_base=base_oid,
                    expected_draft=False,
                )
                self._verify_bot_thread_eligibility(final_ids, fresh_state, fresh_resolved)
                if fresh_resolved:
                    return None
                fresh_findings = open_review_findings(fresh_state)
                if not fresh_findings:
                    raise ValueError("trusted current-head code/security review has unresolved findings")
                return ReviewRevisionNeeded(fresh_findings, source="droid-review", deadline=deadline)
        return None

    def quality(self, branch=None, kind=None):
        allow_revision = kind == "implementation" and branch == self.c.state["branch"]
        needs_push = False
        changed = False
        while True:
            self.c.quality().gate()
            if needs_push:
                self.push(branch, kind="implementation")
                needs_push = False
            try:
                self.c.quality().score(self.issue)
                break
            except RevisionNeeded as revision:
                if not allow_revision:
                    raise
                if not self.revise_implementation(revision):
                    # Admission refreshed main and already gated and pushed the new head;
                    # restart scoring without consuming a revision attempt.
                    changed = True
                    continue
                needs_push = True
                changed = True
        if changed:
            self.c.state["reason"] = "Both independent current-head scorer records approve"
            self.c.save()
            self.c.publish()
        self.c.quality().handoff()
        return changed

    def push(self, branch, kind=None, *, checkpoint_stage=None):
        self.c.git("push", "origin", f"HEAD:refs/heads/{branch}", timeout=self.c.budget.remaining(600))
        remote = self.c.git("ls-remote", "--heads", "origin", f"refs/heads/{branch}").split()
        if len(remote) != 2 or remote[0] != self.c.state["head"]:
            raise ValueError("push readback did not confirm the exact checkpoint head")
        if kind:
            self.c.state.setdefault("verified", {}).pop(kind, None)
            self.c.save()
        if checkpoint_stage is not None:
            self.c.publish(checkpoint_stage=checkpoint_stage)
        else:
            self.c.publish()

    def ensure_pr(self, branch, kind):
        found = self.prs(branch)
        if found:
            value = found[0]
            if value.get("isDraft"):
                self.forge("pr", "ready", str(value["number"]))
                value = self.view(value["number"])
        else:
            body = (f"Factory {kind} for #{self.c.issue_number}.\n\n"
                    f"Work item: {self.c.state['work_item']}\n"
                    f"{delivery_marker(self.c.issue_number, kind)}\n"
                    "The issue stays open until implementation and metadata merges are verified.\n")
            self.forge("pr", "create", "--head", branch, "--base", "main",
                       "--title", f"chore(factory): {kind} issue-{self.c.issue_number}", "--body", body)
            found = self.prs(branch)
            if len(found) != 1:
                raise ValueError("PR creation readback failed; resume the same branch")
            value = found[0]
        marker = delivery_marker(self.c.issue_number, kind)
        body = value.get("body") or ""
        if marker not in body or CLOSING.search(body):
            # Existing authorized handoff PRs are adopted without keeping an early closing reference.
            body = CLOSING.sub("Related issue", body)
            self.forge("pr", "edit", str(value["number"]), "--body",
                       body if marker in body else body + "\n" + marker)
            value = self.view(value["number"])
        if CLOSING.search(value.get("title") or ""):
            self.forge("pr", "edit", str(value["number"]), "--title",
                       f"chore(factory): {kind} issue-{self.c.issue_number}")
            value = self.view(value["number"])
        if CLOSING.search(value.get("body") or "") or CLOSING.search(value.get("title") or ""):
            raise ValueError("delivery PR still carries an early closing reference")
        if value.get("isDraft") or value.get("baseRefName") != "main":
            raise ValueError("delivery requires a non-draft PR targeting main")
        return value

    def checks(self, pr, *, kind=None, deadline=None):
        c = self.c
        head = c.state["head"]
        _check_deadline(deadline)
        if pr.get("headRefOid") != head or pr.get("state") != "OPEN":
            raise ValueError("PR head changed or is not open; invalidate all delivery evidence")
        base_oid = pr.get("baseRefOid") or ""
        if pr.get("baseRefName") != "main" or pr.get("isDraft") or not re.fullmatch(r"[a-f0-9]{40}", base_oid):
            raise ValueError("PR target or draft state changed; invalidate all delivery evidence")
        rules = c.forge.main_rules()
        if any(rule.get("type") == "required_signatures" for rule in rules):
            raise ValueError("required commit signatures cannot be bypassed by unsigned atomic delivery")
        required = required_checks(rules)
        runs = c.forge.api(f"commits/{head}/check-runs?per_page=100")["check_runs"]
        if len(runs) >= 100:
            raise ValueError("required CI readback exceeds its bound")
        changed = [path for path in c.git(
            "diff", "--no-renames", "--name-only", "-z", f"origin/main...{head}").split("\0") if path]
        if any(path.startswith(FEATURE_PATHS) for path in changed):
            # Branch protection need not list the feature suite; handoff still requires it.
            required = [*required, {"context": FEATURE_TESTS, "feature": True}]
        for requirement in required:
            matching = [run for run in runs if run.get("name") == requirement["context"]
                        and run.get("head_sha") == head
                        and run.get("app", {}).get("slug") == "github-actions"
                        and (not requirement.get("integration_id")
                             or run["app"].get("id") == requirement["integration_id"])]
            matching.sort(key=lambda run: run.get("id", 0), reverse=True)
            if not matching or matching[0].get("status") != "completed":
                raise Pending("required current-head CI is pending")
            if matching[0].get("conclusion") != "success":
                kind_name = "feature-specific test-pipeline" if requirement.get("feature") else "current-head CI"
                raise ValueError(f"required {kind_name} failed or was skipped")
        repository, pr_data, bot_threads, blocking_threads = self.read_pr_threads(pr["number"])
        if blocking_threads or (bot_threads and kind != "implementation"):
            raise ValueError("review threads are unresolved or exceed bounded readback")
        classic = main_classic_rules(repository.get("ref"))
        if any(rule.get("requiresCommitSignatures") is True for rule in classic):
            raise ValueError("classic required commit signatures cannot be bypassed by unsigned atomic delivery")
        needs_approval, needs_last_push, min_approvals = approval_requirements(rules, classic)
        decision = pr_data.get("reviewDecision")
        if decision == "CHANGES_REQUESTED":
            raise ValueError("PR has requested changes; resolve before merging")
        if kind != "implementation" and (decision == "REVIEW_REQUIRED" or (needs_approval and decision != "APPROVED")):
            raise ValueError("required PR approval is missing; cannot bypass approval rules")
        merge_state = pr_data.get("mergeStateStatus")
        if merge_state == "UNKNOWN":
            raise Pending("PR mergeability status is pending")
        if merge_state == "BEHIND":
            raise Pending("PR branch is behind main")
        allowed_states = ("CLEAN", "HAS_HOOKS", "BLOCKED") if kind == "implementation" else ("CLEAN", "HAS_HOOKS")
        if merge_state not in allowed_states:
            raise ValueError(f"PR is not mergeable under branch protection ({merge_state}); "
                             "cannot bypass protection")
        outcome = self.evaluate_review_state(
            pr, bot_threads, blocking_threads, kind=kind,
            pending_on_missing=True, deadline=deadline,
        )
        if outcome[0] == "revise":
            return outcome
        _, run_id = outcome
        if decision == "REVIEW_REQUIRED" or (needs_approval and decision != "APPROVED"):
            raise ValueError("required PR approval is missing; cannot bypass approval rules")
        if needs_approval:
            review_nodes = validated_connection(pr_data.get("latestOpinionatedReviews"), "PR review")
            approved = [item for item in review_nodes if item.get("state") == "APPROVED"]
            if len(approved) < min_approvals:
                raise ValueError("required PR approval count is not met; cannot bypass approval rules")
            if needs_last_push and not any((item.get("commit") or {}).get("oid") == head for item in approved):
                raise ValueError("required last-push PR approval is missing; cannot bypass approval rules")
        if bot_threads:
            raise ValueError("review threads are unresolved or exceed bounded readback")
        if merge_state not in ("CLEAN", "HAS_HOOKS"):
            raise ValueError(f"PR is not mergeable under branch protection ({merge_state}); "
                             "cannot bypass protection")
        return ("ready", base_oid, needs_approval, run_id)

    def remote_main(self, timeout=None):
        kwargs = {"timeout": timeout} if timeout is not None else {}
        remote = self.c.git("ls-remote", "origin", "refs/heads/main", **kwargs).split()
        if len(remote) != 2 or not re.fullmatch(r"[a-f0-9]{40}", remote[0]):
            raise ValueError("cannot read current main from origin")
        return remote[0]

    def main_moved(self):
        return self.remote_main() != self.c.git("rev-parse", "origin/main")

    def wait(self, number, *, kind=None, deadline=None):
        """Return (verified_base_oid, needs_approval), None on main move, or raise ReviewRevisionNeeded."""
        deadline = time.monotonic() + self.c.policy["external_wait_seconds"] if deadline is None else deadline
        while True:
            self.c.budget.remaining(1)
            try:
                with self._bounded_forge(deadline):
                    outcome = self.checks(self.view(number), kind=kind, deadline=deadline)
                if time.monotonic() > deadline:
                    raise ValueError("external wait budget exhausted during verification; resume this PR")
                if outcome[0] == "revise":
                    raise outcome[1]
                _, base_oid, needs_approval, run_id = outcome
                self.c.state["evidence"] = [f"https://github.com/{self.c.repository}/actions/runs/{run_id}"]
                self.c.save()
                return base_oid, needs_approval
            except Pending as error:
                # Main movement does not re-trigger review of an unchanged head, so waiting longer cannot help.
                if self.main_moved():
                    return None
                remaining = min(deadline - time.monotonic(), self.c.budget.remaining(5))
                if remaining <= 0:
                    raise ValueError(f"external wait budget exhausted: {error}; resume this PR") from None
                time.sleep(min(0.2, remaining))

    def _verify_refresh_invariants(self, kind, change_dir, had_change):
        if kind == "implementation":
            self.verify_handoff_invariants(require_handoff_status=True)
        elif kind == "metadata":
            self.verify_work_item_status(
                allowed=("done",), error="metadata refresh must keep work-item status at done")
        elif kind == "active_change":
            if not change_dir.exists():
                raise ValueError("active-change refresh cannot remove the active change directory")
            self.verify_work_item_status(
                allowed=STAGES, error="active-change refresh must keep work-item status nonterminal")
            self.verify_no_conflicting_archive()
            self.c.intake()
        elif kind == "partial_handoff":
            if had_change:
                if not change_dir.exists():
                    raise ValueError("active-change refresh cannot remove the active change directory")
                self.verify_work_item_status(
                    allowed=STAGES, error="handoff revision must keep work-item status nonterminal")
                self.verify_active_change_tasks(change_dir)
                self.verify_no_conflicting_archive()
                self.c.run_intake()
            else:
                self.verify_handoff_invariants(require_handoff_status=False)

    def _apply_main_refresh(self, stale_base=None, kind=None, *, checkpoint_stage=None):
        c = self.c
        c.git("fetch", "origin", "main")
        main = c.git("rev-parse", "origin/main")
        code, _ = c.execute([c.git_binary, "merge-base", "--is-ancestor", "origin/main", "HEAD"],
                            cwd=c.checkout, env=c.clean_env())
        if code == 0:
            if stale_base is None or main == stale_base:
                return None
            if c.state["attempts"]["main_refresh"] >= c.policy["main_refresh_attempts"]:
                raise ValueError("main-refresh budget exhausted; resume the existing PR after integration")
            c.state["attempts"]["main_refresh"] += 1
            c.save()
            if checkpoint_stage is not None:
                c.publish(checkpoint_stage=checkpoint_stage)
            else:
                c.publish()
            env = {**c.clean_env(), **self.identity_env("AUTHOR"), **self.identity_env("COMMITTER")}
            tree = c.git("rev-parse", "HEAD^{tree}")
            parent = c.git("rev-parse", "HEAD")
            code_ct, built = c.execute(
                [c.git_binary, "commit-tree", tree, "-p", parent,
                 "-m", f"chore(factory): refresh PR against updated main ({main[:12]})"],
                cwd=c.checkout, env=env)
            new_head = built.strip()
            if code_ct or not re.fullmatch(r"[a-f0-9]{40}", new_head):
                raise ValueError("cannot build refresh commit for updated main")
            c.git("reset", "--hard", new_head)
        elif code != 1:
            raise ValueError("cannot verify current main ancestry")
        else:
            if c.state["attempts"]["main_refresh"] >= c.policy["main_refresh_attempts"]:
                raise ValueError("main-refresh budget exhausted; resume the existing PR after integration")
            change_dir = c.checkout / "openspec/changes" / c.state["slug"]
            had_change = change_dir.exists()
            c.state["attempts"]["main_refresh"] += 1
            c.save()
            if checkpoint_stage is not None:
                c.publish(checkpoint_stage=checkpoint_stage)
            else:
                c.publish()
            c.git("merge", "--no-edit", "origin/main")
            self._verify_refresh_invariants(kind, change_dir, had_change)
        c.state["head"] = c.git("rev-parse", "HEAD")
        self._pending_refresh_head = c.state["head"]
        c.state["evidence"] = []
        c.save()
        return main

    def refresh_stale_base_pr(self, branch, pr_number, stale_base, *,
                              kind="implementation", checkpoint_stage=None, promote=False):
        """Refresh a stale-base PR through gate, push, and fresh review before any worker."""
        current_stale = stale_base
        needs_promote = promote
        c = self.c
        while True:
            refreshed_base = None
            # Only reuse an unpublished local checkpoint explicitly recorded by _apply_main_refresh
            # that still matches HEAD and integrates current origin/main; always re-verify invariants.
            pending_head = self._pending_refresh_head
            if (pending_head and pending_head == c.state["head"]
                    and hasattr(c, "execute") and hasattr(c, "git_binary") and hasattr(c, "head_needs_push")):
                c.git("fetch", "origin", "main")
                main_sha = c.git("rev-parse", "origin/main")
                local_head = c.git("rev-parse", "HEAD")
                code, _ = c.execute(
                    [c.git_binary, "merge-base", "--is-ancestor", "origin/main", "HEAD"],
                    cwd=c.checkout, env=c.clean_env(),
                )
                if local_head == pending_head and code == 0 and c.head_needs_push(branch):
                    change_dir = c.checkout / "openspec/changes" / c.state["slug"]
                    self._verify_refresh_invariants(kind, change_dir, change_dir.exists())
                    c.state["evidence"] = []
                    c.save()
                    refreshed_base = main_sha
            if refreshed_base is None:
                refreshed_base = self._apply_main_refresh(
                    stale_base=current_stale, kind=kind, checkpoint_stage=checkpoint_stage,
                )
            if not refreshed_base:
                raise ValueError("stale-base PR could not be refreshed against updated main")
            c.quality().gate()
            if checkpoint_stage is not None:
                self.push(branch, kind="implementation", checkpoint_stage=checkpoint_stage)
            else:
                self.push(branch, kind="implementation")
            self._pending_refresh_head = None
            try:
                if needs_promote:
                    pre_promote_ids = self._refresh_live_pr_review_state(
                        pr_number, expected_head=c.state["head"],
                        expected_base=refreshed_base, expected_draft=True,
                        stale_base_on_move=True,
                    )
                    if not pre_promote_ids:
                        return frozenset()
                return self._await_review_evidence(
                    pr_number, c.state["head"], promote=needs_promote, expected_base=refreshed_base,
                )
            except StaleBaseDuringReviewWait as moved:
                current_stale = moved.stale_base
                needs_promote = needs_promote and not moved.promoted

    def refresh(self, branch, stale_base=None, kind=None):
        if not self._apply_main_refresh(stale_base=stale_base, kind=kind):
            return False
        if not self.quality(branch=branch, kind=kind):
            self.push(branch, kind=kind)
        self._pending_refresh_head = None
        return True

    def merged(self, number, head):
        pr = self.view(number)
        merge = pr.get("mergeCommit") or {}
        if (pr.get("state") != "MERGED" or not pr.get("mergedAt") or pr.get("headRefOid") != head
                or pr.get("baseRefName") != "main"):
            raise ValueError("merge readback is unverified; preserve the existing PR")
        oid = merge.get("oid", "")
        if not re.fullmatch(r"[a-f0-9]{40}", oid):
            raise ValueError("merge commit readback is missing")
        self.c.git("fetch", "origin", "main")
        self.c.git("merge-base", "--is-ancestor", oid, "origin/main")
        return pr

    def recover_merged(self, pr, kind):
        record = (self.c.state.get("verified") or {}).get(kind)
        if not isinstance(record, dict) or record.get("pr") != pr.get("number"):
            raise ValueError(f"merged {kind} PR has no previously verified exact-head record")
        merged_pr = self.merged(record["pr"], record["head"])
        if merged_pr.get("baseRefOid") != record.get("base"):
            raise ValueError(f"merged {kind} PR base changed after exact-head verification")
        return merged_pr

    def merge(self, branch, pr, key, kind):
        c = self.c
        c.state[key] = pr["number"]
        c.save()
        if pr.get("state") == "MERGED":
            return self.recover_merged(pr, kind)
        # Preserve PR identity before any ref update so interrupted runs can always recover it.
        c.publish()
        stale_base = None
        wait_deadline = None
        while True:
            self.refresh(branch, stale_base=stale_base, kind=kind)
            stale_base = None
            c.quality().handoff()
            before_wait_main = c.git("rev-parse", "origin/main")
            try:
                verified = (
                    self.wait(pr["number"], kind=kind)
                    if wait_deadline is None
                    else self.wait(pr["number"], kind=kind, deadline=wait_deadline)
                )
            except ReviewRevisionNeeded as revision:
                if kind != "implementation":
                    raise ValueError("trusted current-head code/security review has unresolved findings") from None
                revised = self.apply_review_revision(
                    source=revision.source, expected_pr_number=pr["number"], deadline=revision.deadline,
                )
                wait_deadline = None if revised else revision.deadline
                continue
            wait_deadline = None
            if verified is None:
                stale_base = before_wait_main
                continue
            if self.refresh(branch, kind=kind):
                continue
            verified_base, needs_approval = verified
            current = c.forge.read(
                "pr", "view", str(pr["number"]), "--repo", c.repository, "--json",
                "headRefOid,baseRefName,baseRefOid,isDraft,state,closingIssuesReferences,"
                "reviewDecision,mergeStateStatus")
            if current.get("headRefOid") != c.state["head"]:
                raise ValueError("PR head changed before merge; revalidate before resuming")
            if (current.get("baseRefName") != "main"
                    or current.get("baseRefOid") != c.git("rev-parse", "origin/main")
                    or current.get("isDraft")):
                raise ValueError("PR target or state changed before merge; revalidate before resuming")
            links = current.get("closingIssuesReferences")
            if not isinstance(links, list) or links:
                raise ValueError("delivery PR is linked to close an issue; remove the link before merging")
            decision = current.get("reviewDecision")
            if decision in ("REVIEW_REQUIRED", "CHANGES_REQUESTED") or (
                    needs_approval and decision != "APPROVED"):
                raise ValueError("required PR approval is missing before merge; cannot bypass approval rules")
            if current.get("baseRefOid") != verified_base:
                stale_base = verified_base
                continue
            if current.get("state") == "MERGED":
                c.state.setdefault("verified", {})[kind] = {
                    "pr": pr["number"], "head": c.state["head"], "base": verified_base}
                c.save()
                c.publish()
                raise ValueError("PR target or state changed before merge; revalidate before resuming")
            if current.get("state") != "OPEN":
                raise ValueError("PR target or state changed before merge; revalidate before resuming")
            if current.get("mergeStateStatus") not in ("CLEAN", "HAS_HOOKS"):
                raise ValueError("PR mergeability changed before merge; revalidate before resuming")
            final_comments = c.forge.fetch_issue_comments(pr["number"])
            if unaddressed_lean_review(final_comments, c.state["head"], verified_base):
                raise ValueError("unaddressed Claude lean-review findings on current head; fix or answer before merging")
            _, final_pr_data, final_bot_threads, final_blocking_threads = self.read_pr_threads(pr["number"])
            if final_blocking_threads or final_bot_threads:
                raise ValueError("review threads are unresolved or exceed bounded readback")
            if final_pr_data.get("reviewDecision") == "CHANGES_REQUESTED":
                raise ValueError("PR has requested changes; resolve before merging")
            c.state.setdefault("verified", {})[kind] = {
                "pr": pr["number"], "head": c.state["head"], "base": verified_base}
            c.save()
            c.publish()
            merged = self.atomic_merge(branch, pr, verified_base)
            if merged is None:
                stale_base = verified_base
                continue
            return merged

    def identity_env(self, kind):
        """Explicit author/committer variables for plumbing that never consults global config."""
        try:
            line = self.c.git("-c", "user.useConfigOnly=true", "var", f"GIT_{kind}_IDENT")
        except (Cancelled, BudgetExhausted):
            raise
        except ValueError:
            raise ValueError("Git author identity is not configured; environment configuration failure") from None
        match = re.fullmatch(r"(.*) <([^>]+)> [0-9]+ [+-][0-9]{4}", line)
        if not match:
            raise ValueError("Git author identity is not configured; environment configuration failure")
        return {f"GIT_{kind}_NAME": match[1], f"GIT_{kind}_EMAIL": match[2]}

    def atomic_merge(self, branch, pr, verified_base):
        """Land exactly the verified head on refs/heads/main; None when the ref update lost a race.

        The merge commit is built locally from the verified head tree and verified main, so a
        concurrent retarget or head change cannot alter what lands. Pinning the expected old OID
        with --force-with-lease on a strict fast-forward descendant of verified_base enforces exact
        compare-and-swap against refs/heads/main even if main advances to an ancestor of HEAD.
        """
        c = self.c
        head = c.state["head"]
        if c.git("rev-parse", "HEAD") != head:
            raise ValueError("delivery checkout moved from the verified head; revalidate before merging")
        c.git("fetch", "origin", "main")
        code, _ = c.execute([c.git_binary, "merge-base", "--is-ancestor", "HEAD", "origin/main"],
                            cwd=c.checkout, env=c.clean_env())
        if code == 0:
            # Resume after a stop between the accepted ref update and the merged readback.
            return self.await_merged(pr["number"], head)
        if code != 1:
            raise ValueError("cannot verify whether the verified head already landed on main")
        main = c.git("rev-parse", "origin/main")
        if main != verified_base:
            return None
        code, _ = c.execute([c.git_binary, "merge-base", "--is-ancestor", "origin/main", "HEAD"],
                            cwd=c.checkout, env=c.clean_env())
        if code == 1:
            return None
        if code != 0:
            raise ValueError("cannot verify current main ancestry before atomic merge")
        if main == head:
            raise ValueError("delivery branch has no change beyond main; nothing to merge")
        tree = c.git("rev-parse", "HEAD^{tree}")
        env = {**c.clean_env(), **self.identity_env("AUTHOR"), **self.identity_env("COMMITTER")}
        owner = c.repository.split("/")[0]
        message = f"Merge pull request #{pr['number']} from {owner}/{branch}\n\n{pr.get('title', '')}"
        code, built = c.execute([c.git_binary, "commit-tree", tree, "-p", main, "-p", head,
                                 "-m", message], cwd=c.checkout, env=env)
        merge_commit = built.strip()
        if code or not re.fullmatch(r"[a-f0-9]{40}", merge_commit):
            raise ValueError("cannot build the local merge commit from the verified head")
        if (c.git("rev-parse", f"{merge_commit}^{{tree}}") != tree
                or c.git("rev-parse", f"{merge_commit}^1") != main):
            raise ValueError("local merge commit postcondition failed")
        code, output = c.execute(
            [c.git_binary, "push", f"--force-with-lease=refs/heads/main:{main}",
             "origin", f"{merge_commit}:refs/heads/main"],
            cwd=c.checkout, env=c.clean_env(),
            timeout=c.budget.remaining(600))
        if code:
            # Re-read remote main to distinguish server-side stale-ref races from bypass failures.
            if self.remote_main() != main:
                return None
            if re.search(r"non-fast-forward|fetch first|stale info", output):
                return None
            raise ValueError("atomic main ref update was rejected; verify the controller identity "
                             "bypass with online readiness before resuming")
        c.git("fetch", "origin", "main")
        c.git("merge-base", "--is-ancestor", merge_commit, "origin/main")
        return self.await_merged(pr["number"], head)

    def await_merged(self, number, head):
        """GitHub marks the PR merged asynchronously once its head reaches the base branch."""
        deadline = time.monotonic() + self.c.budget.remaining(
            min(60, self.c.policy["external_wait_seconds"]))
        while True:
            self.c.budget.remaining(1)
            try:
                return self.merged(number, head)
            except (Cancelled, BudgetExhausted):
                raise
            except ValueError:
                self.c.budget.remaining(1)
                if time.monotonic() >= deadline:
                    raise ValueError(
                        "merge landed only on refs/heads/main, but the PR merged readback stayed "
                        "unverified (possible concurrent retarget); reconcile the PR manually, "
                        "then resume: no other branch was modified") from None
                time.sleep(min(0.1, max(0, deadline - time.monotonic())))

    def blob(self, revision):
        """Exact work-item bytes and tree-entry mode; Controller.git strips output, so read raw."""
        c = self.c
        entry = c.git("ls-tree", revision, "--", self.work)
        match = re.fullmatch(r"(100644|100755) blob ([a-f0-9]{40})\t" + re.escape(self.work), entry)
        if not match:
            raise ValueError("metadata work-item is not a regular tracked file")
        code, body = c.execute([c.git_binary, "cat-file", "blob", match[2]], cwd=c.checkout, env=c.clean_env())
        if code:
            raise ValueError("cannot read exact metadata work-item bytes")
        return match[1], body

    def verify_metadata(self):
        c = self.c
        base = c.git("merge-base", "origin/main", "HEAD")
        if c.git("diff", "--no-renames", "--name-only", base, "HEAD").splitlines() != [self.work]:
            raise ValueError("existing metadata branch includes changes outside the assigned work-item")
        base_mode, base_body = self.blob(base)
        if self.blob("HEAD") != (base_mode, finalized(base_body)):
            raise ValueError("existing metadata branch changes more than the work-item status")

    def run(self):
        c = self.c
        branch = c.state["branch"]
        existing = self.prs(branch)
        if c.state["stage"] == "done" and (
                not existing or existing[0].get("state") != "MERGED"):
            raise ValueError("done labels cannot substitute for verified implementation delivery")
        if existing and existing[0].get("state") == "MERGED":
            self.require_implementation_marker(existing[0])
            implementation = self.recover_merged(existing[0], "implementation")
            c.state["delivery_pr"] = implementation["number"]
        else:
            admitted_stale_base = None
            if existing:
                # Reject blocking threads or CHANGES_REQUESTED on any existing PR (including drafts)
                # before preparation or quality checks can commit or launch a revision worker.
                # For a draft PR whose pushed head has no completed review yet (Droid skips drafts),
                # allow safe adoption toward ready-for-review while still rejecting completed-review
                # dismissed/unknown bot threads and still blocking revision workers on unverified threads.
                self.ensure_no_blocking_pr_review_state(
                    existing,
                    allow_pending_draft_bot_threads=True,
                    allow_stale_base_bot_threads=True,
                )
                admitted_stale_base = self._admitted_stale_base
                c.git("fetch", "origin", branch)
                c.git("merge", "--ff-only", f"origin/{branch}")
                c.state["head"] = c.git("rev-parse", "HEAD")
                c.state["evidence"] = []
            self.prepare_implementation(adopting=bool(existing))
            if admitted_stale_base is not None:
                self.refresh_stale_base_pr(branch, existing[0]["number"], admitted_stale_base)
            review_revision = None
            if existing and existing[0].get("state") == "OPEN" and not existing[0].get("isDraft"):
                pr_view = self.view(existing[0]["number"])
                if pr_view.get("headRefOid") == c.state["head"]:
                    review_revision = self.open_review_revision(pr_view)
            if review_revision is not None and self.apply_review_revision(
                source=review_revision.source,
                expected_pr_number=existing[0]["number"],
                deadline=review_revision.deadline,
            ):
                pass
            elif not self.quality(branch=branch, kind="implementation"):
                self.push(branch, kind="implementation")
            implementation = self.merge(branch, self.ensure_pr(branch, "implementation"),
                                        "delivery_pr", "implementation")
        metadata_branch = f"meta/issue-{c.issue_number}-{c.state['slug']}"
        found = self.prs(metadata_branch)
        c.git("fetch", "origin", "main")
        c.git("checkout", "-B", metadata_branch, "origin/main")
        c.state["head"] = c.git("rev-parse", "HEAD")
        c.state["evidence"] = []
        if found and found[0].get("state") == "MERGED":
            metadata = self.recover_merged(found[0], "metadata")
            c.state["metadata_pr"] = metadata["number"]
        else:
            # A pushed branch is reused whether or not its PR was opened before the stop.
            published = c.git("ls-remote", "--heads", "origin", f"refs/heads/{metadata_branch}").split()
            if published:
                c.git("fetch", "origin", metadata_branch)
                c.git("checkout", "-B", metadata_branch, "FETCH_HEAD")
                c.state["head"] = c.git("rev-parse", "HEAD")
                self.verify_metadata()
            else:
                path = c.checkout / self.work
                path.write_text(finalized(path.read_text()))
                changed = c.git("diff", "--name-only").splitlines()
                if changed != [self.work]:
                    raise ValueError("metadata finalization changed files outside the assigned work-item")
                self.strict()
                c.commit(f"docs(factory): finalize issue-{c.issue_number}")
            self.quality(branch=metadata_branch, kind="metadata")
            self.push(metadata_branch, kind="metadata")
            metadata = self.merge(metadata_branch, self.ensure_pr(metadata_branch, "metadata"),
                                  "metadata_pr", "metadata")
        c.git("checkout", "--detach", "origin/main")
        if (c.checkout / self.work).read_text().splitlines().count("- **Status**: `done`") != 1:
            raise ValueError("metadata merged but main work-item readback is not done")
        c.state["delivery_pr"] = implementation["number"]
        c.state["metadata_pr"] = metadata["number"]
        reason = "Both protected PR merges and current-main metadata are verified"
        c.pipeline("advance", "--to", "done", "--slug", c.state["slug"], "--reason", reason)
        _, stage = c.stage()
        if stage != "done":
            raise ValueError("terminal stage readback failed")
        c.state["stage"] = "done"
        c.state["reason"] = reason
        c.save()
        c.publish()
        value = c.forge.read("issue", "view", str(c.issue_number), "--repo", c.repository, "--json", "state")
        if value.get("state") != "CLOSED":
            self.forge("issue", "close", str(c.issue_number), "--reason", "completed")
            value = c.forge.read("issue", "view", str(c.issue_number), "--repo", c.repository, "--json", "state")
        if value.get("state") != "CLOSED":
            raise ValueError("issue closure readback failed; code and metadata remain delivered")
        env = c.pipeline_env()
        c.call([c.pipeline_binary, "audit-labels", "--all", "--state", "all",
                "--repo", c.repository], env=env)
        owner = c.repository.split("/")[0]
        c.call([c.pipeline_binary, "audit-project", "--owner", owner,
                "--project", str(c.contract["project"])], env=env)
        c.save()
