"""Single deep module owning PR head admissibility and live review-state checks."""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum
import time

from .evidence import SHA_RE
from .forge import (
    REVIEW_WORKFLOW_PATH,
    ReviewEvidenceMissing,
    ReviewEvidencePending,
    completed_review,
    completed_review_details,
    open_review_findings,
    review_finding_states,
)
from .pr_review import extract_lean_review_findings, unaddressed_lean_review
from .process import BudgetExhausted, Cancelled

THREADS_BLOCKING_MSG = "review threads are unresolved or exceed bounded readback"
CHANGES_REQUESTED_MSG = "PR has requested changes; resolve before merging"
STATE_CHANGED_MSG = "PR target, head, or draft state changed while verifying review state"
LEAN_UNADDRESSED_MSG = (
    "unaddressed Claude lean-review findings on current head; fix or answer before merging"
)


class Pending(ValueError):
    """External verification can be retried within the configured deadline."""


class StaleBaseDuringReviewWait(ValueError):
    """Raised when main advances while awaiting review evidence for an unchanged PR head."""

    def __init__(self, stale_base, *, promoted=True):
        self.stale_base = stale_base
        self.promoted = bool(promoted)
        super().__init__(
            "main advanced while awaiting review; refresh PR against updated main and resume"
        )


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


class GateIntent(str, Enum):
    """Explicit caller intent for PR head admissibility verification."""

    ADOPT_EXISTING_PR = "adopt_existing_pr"
    PREPARE_WORKER = "prepare_worker"
    VERIFY_EXACT_HEAD = "verify_exact_head"
    VERIFY_POST_PUSH = "verify_post_push"
    VERIFY_REVIEW_REVISION = "verify_review_revision"


def _blocks_unaddressed_lean(intent: GateIntent) -> bool:
    return intent in (
        GateIntent.PREPARE_WORKER,
        GateIntent.VERIFY_EXACT_HEAD,
        GateIntent.VERIFY_POST_PUSH,
    )


@dataclass(frozen=True)
class AdmissibilityResult:
    """Explicit outcome returned by :meth:`ReviewGate.check_admissibility`."""

    verified_bot_ids: frozenset[str]
    admitted_stale_base: str | None = None


@dataclass(frozen=True)
class PrLiveSnapshot:
    """Validated live PR state and unresolved bot-thread IDs."""

    pr_number: int
    head_oid: str
    base_oid: str
    is_draft: bool
    bot_thread_ids: frozenset[str]


@dataclass(frozen=True)
class ReadinessEvidenceResult:
    """Non-mutating readiness scan outcome across open reviewable PRs."""

    status: str
    pr_number: int | None = None
    run_id: int | None = None


def _review_comment_signature(comments):
    """Project stable review-relevant comment fields so public reactions cannot cause drift."""
    return tuple(
        (c.get("id"), (c.get("user") or {}).get("login"), (c.get("user") or {}).get("type"),
         c.get("author_association"), c.get("body"))
        for c in comments
    )


def merge_review_findings(lean_findings, droid_findings):
    """Balance lean-review and Droid findings jointly (cap 16) so neither crowds out the other."""
    max_total = 16
    lean = list(lean_findings)
    droid = list(droid_findings)
    if not droid:
        return lean[:max_total]
    half = max_total // 2
    taken_lean = lean[: max(half, max_total - len(droid))]
    taken_droid = droid[: max_total - len(taken_lean)]
    return taken_lean + taken_droid


def verify_bot_thread_eligibility(thread_ids, review_state, is_resolved):
    """Allow bot-only unresolved threads solely when an unresolved review tracks each ID as open."""
    if not thread_ids:
        return frozenset()
    finding_states = review_finding_states(review_state)
    if is_resolved or any(finding_states.get(fid) != "open" for fid in thread_ids):
        raise ValueError(THREADS_BLOCKING_MSG)
    return thread_ids


def find_readiness_review_evidence(forge, open_reviewable, *, total_prs):
    """Scan open reviewable PRs for current-main review evidence or stale-workflow classification."""
    stale_workflow = None
    main_workflow = None
    for pr in open_reviewable:
        try:
            comments = forge.fetch_issue_comments(pr["number"])
            try:
                run_id = completed_review(
                    forge,
                    comments,
                    pr["headRefOid"],
                    pr["number"],
                    "main",
                    pr["baseRefOid"],
                    require_resolved=False,
                )
                return ReadinessEvidenceResult("passed", pr_number=pr["number"], run_id=run_id)
            except ValueError:
                if stale_workflow is not None or total_prs >= 10:
                    continue
                head_sha = pr.get("headRefOid")
                base_sha = pr.get("baseRefOid")
                if (
                    not isinstance(head_sha, str)
                    or not SHA_RE.fullmatch(head_sha)
                    or not isinstance(base_sha, str)
                    or not SHA_RE.fullmatch(base_sha)
                ):
                    continue
                if main_workflow is None:
                    main_workflow = forge.file(REVIEW_WORKFLOW_PATH)
                if forge.file(REVIEW_WORKFLOW_PATH, ref=head_sha) == main_workflow:
                    continue
                run_id = completed_review(
                    forge,
                    comments,
                    head_sha,
                    pr["number"],
                    "main",
                    base_sha,
                    require_resolved=False,
                    workflow_ref=base_sha,
                )
                comparison = forge.read(
                    "api",
                    f"repos/{forge.repository}/compare/{base_sha}...main",
                    "--jq",
                    "{status: .status}",
                )
                if isinstance(comparison, dict) and comparison.get("status") == "ahead":
                    stale_workflow = (pr["number"], run_id)
        except ValueError:
            continue
    if stale_workflow is not None and total_prs < 10:
        return ReadinessEvidenceResult("stale-workflow", pr_number=stale_workflow[0], run_id=stale_workflow[1])
    return ReadinessEvidenceResult("missing")


def _read_threads_checked(delivery, pr_number, *, allow_bot_threads=True):
    """Read live review threads and fail closed on blocking threads, bot threads, or veto."""
    _, pr_data, bot_threads, blocking_threads = delivery.read_pr_threads(pr_number)
    if blocking_threads or (not allow_bot_threads and bot_threads):
        raise ValueError(THREADS_BLOCKING_MSG)
    if pr_data.get("reviewDecision") == "CHANGES_REQUESTED":
        raise ValueError(CHANGES_REQUESTED_MSG)
    return frozenset(thread["finding_id"] for thread in bot_threads)


def _validate_admissibility_args(intent, expected_head, pre_push_verified_bot_ids):
    if not isinstance(intent, GateIntent):
        raise ValueError(f"unsupported gate intent: {intent!r}")
    if intent is GateIntent.VERIFY_POST_PUSH:
        if expected_head is None:
            raise ValueError("pre-push finding fallback requires an exact expected checkpoint head")
        if pre_push_verified_bot_ids is None:
            raise ValueError("VERIFY_POST_PUSH requires pre_push_verified_bot_ids")
    elif pre_push_verified_bot_ids is not None:
        raise ValueError("pre_push_verified_bot_ids is only valid with GateIntent.VERIFY_POST_PUSH")


class ReviewGate:
    """Owns PR live snapshotting, review-evidence polling, admissibility, and merge guards."""

    def __init__(self, delivery):
        self.delivery = delivery

    def snapshot_pr_state(
        self,
        pr_number,
        *,
        expected_head=None,
        expected_base=None,
        expected_draft=None,
        stale_base_on_move=False,
        head_mismatch_error=STATE_CHANGED_MSG,
        target_not_main_error=STATE_CHANGED_MSG,
        state_changed_error=STATE_CHANGED_MSG,
        deadline=None,
    ) -> PrLiveSnapshot:
        """Read live threads, review decision, and PR view; fail closed on any veto or drift."""
        d = self.delivery
        with d._bounded_forge(deadline):
            bot_thread_ids = _read_threads_checked(d, pr_number, allow_bot_threads=True)
            pr_view = d.view(pr_number)
            head_oid = pr_view.get("headRefOid") or ""
            base_oid = pr_view.get("baseRefOid") or ""
            if pr_view.get("state") != "OPEN":
                raise ValueError(state_changed_error)
            if pr_view.get("baseRefName") != "main":
                raise ValueError(target_not_main_error)
            if not SHA_RE.fullmatch(head_oid) or not SHA_RE.fullmatch(base_oid):
                raise ValueError(state_changed_error)
            is_draft = pr_view.get("isDraft") is True
            if expected_draft is not None and pr_view.get("isDraft") is not expected_draft:
                raise ValueError(state_changed_error)
            if expected_head is not None and head_oid != expected_head:
                raise ValueError(head_mismatch_error)
            if expected_base is not None and base_oid != expected_base:
                if stale_base_on_move:
                    raise StaleBaseDuringReviewWait(expected_base, promoted=expected_draft is not True)
                raise ValueError(state_changed_error)
            return PrLiveSnapshot(
                pr_number=pr_number,
                head_oid=head_oid,
                base_oid=base_oid,
                is_draft=is_draft,
                bot_thread_ids=bot_thread_ids,
            )

    def await_review_evidence(self, pr_number, expected_head, *, promote, expected_base):
        """Promote a draft PR when requested and wait for current-head trusted review evidence."""
        d = self.delivery
        if not isinstance(expected_base, str) or not SHA_RE.fullmatch(expected_base):
            raise ValueError("review wait requires a pinned expected base SHA")
        initial_remote_main = None
        if hasattr(d.c, "git"):
            initial_remote_main = d.remote_main()
            if initial_remote_main != expected_base:
                raise StaleBaseDuringReviewWait(expected_base, promoted=not promote)
        if promote:
            d.forge("pr", "ready", str(pr_number))
        deadline = time.monotonic() + d.c.policy["external_wait_seconds"]
        with d.c.forge.bounded(deadline):
            while True:
                if time.monotonic() >= deadline:
                    raise ValueError(
                        "external wait budget exhausted: trusted current-head code/security review "
                        "is pending after promoting draft PR; resume this PR"
                    )
                d.c.budget.remaining(1)
                self.snapshot_pr_state(
                    pr_number,
                    expected_head=expected_head,
                    expected_base=expected_base,
                    expected_draft=False,
                    stale_base_on_move=True,
                    head_mismatch_error="PR target, head, or draft state changed while awaiting review",
                    target_not_main_error="PR target, head, or draft state changed while awaiting review",
                    state_changed_error="PR target, head, or draft state changed while awaiting review",
                )
                if initial_remote_main is not None and d._bounded_remote_main(deadline) != initial_remote_main:
                    raise StaleBaseDuringReviewWait(expected_base)
                comments = d.c.forge.fetch_issue_comments(pr_number)
                try:
                    _, review_state, is_resolved = completed_review_details(
                        d.c.forge, comments, expected_head, pr_number, "main", expected_base,
                        require_resolved=False,
                    )
                except (Cancelled, BudgetExhausted):
                    raise
                except (ReviewEvidenceMissing, ReviewEvidencePending):
                    if initial_remote_main is not None and d._bounded_remote_main(deadline) != initial_remote_main:
                        raise StaleBaseDuringReviewWait(expected_base) from None
                    remaining = min(deadline - time.monotonic(), d.c.budget.remaining(5))
                    if remaining <= 0:
                        raise ValueError(
                            "external wait budget exhausted: trusted current-head code/security review "
                            "is pending after promoting draft PR; resume this PR"
                        ) from None
                    time.sleep(min(0.2, remaining))
                    continue
                comments_final = d.c.forge.fetch_issue_comments(pr_number)
                if unaddressed_lean_review(comments_final, expected_head, expected_base):
                    raise ValueError(LEAN_UNADDRESSED_MSG)
                if _review_comment_signature(comments_final) != _review_comment_signature(comments):
                    raise ValueError("PR comments changed during final review admission; retry")
                if time.monotonic() > deadline:
                    raise ValueError(
                        "external wait budget exhausted: trusted current-head code/security review "
                        "completed after wait deadline; resume this PR"
                    )
                refreshed = self.snapshot_pr_state(
                    pr_number,
                    expected_head=expected_head,
                    expected_base=expected_base,
                    expected_draft=False,
                    stale_base_on_move=True,
                )
                if time.monotonic() > deadline:
                    raise ValueError(
                        "external wait budget exhausted: trusted current-head code/security review "
                        "completed after wait deadline; resume this PR"
                    )
                return verify_bot_thread_eligibility(
                    refreshed.bot_thread_ids, review_state, is_resolved
                )

    def _snapshot_after_lean_check(self, intent, snap, *, expected_comments=None) -> PrLiveSnapshot:
        """Re-read bounded comments for late lean findings before the trailing live snapshot."""
        if _blocks_unaddressed_lean(intent):
            comments_after = self.delivery.c.forge.fetch_issue_comments(snap.pr_number)
            if unaddressed_lean_review(comments_after, snap.head_oid, snap.base_oid):
                raise ValueError(LEAN_UNADDRESSED_MSG)
            if expected_comments is not None and _review_comment_signature(comments_after) != _review_comment_signature(expected_comments):
                raise ValueError("PR comments changed during final review admission; retry")
        return self.snapshot_pr_state(snap.pr_number, expected_head=snap.head_oid, expected_base=snap.base_oid, expected_draft=snap.is_draft)

    def _finalize_completed(self, intent, snap, review_state, is_resolved) -> AdmissibilityResult:
        """Shared completed-review finalizer: lean check -> live snapshot -> thread verification."""
        refreshed = self._snapshot_after_lean_check(intent, snap)
        return AdmissibilityResult(verify_bot_thread_eligibility(refreshed.bot_thread_ids, review_state, is_resolved))

    def _admit_pre_push_pending(self, intent, snap, pre_push_verified_bot_ids) -> AdmissibilityResult:
        comments_classified = None
        if pre_push_verified_bot_ids is not None:
            comments_after = self.delivery.c.forge.fetch_issue_comments(snap.pr_number)
            try:
                _, review_state_after, is_resolved_after = completed_review_details(
                    self.delivery.c.forge, comments_after, snap.head_oid, snap.pr_number, "main", snap.base_oid, require_resolved=False,
                )
            except (Cancelled, BudgetExhausted):
                raise
            except (ReviewEvidenceMissing, ReviewEvidencePending):
                comments_classified = comments_after
            else:
                return self._finalize_completed(intent, snap, review_state_after, is_resolved_after)
        refreshed = self._snapshot_after_lean_check(intent, snap, expected_comments=comments_classified)
        if not refreshed.bot_thread_ids:
            return AdmissibilityResult(frozenset())
        if pre_push_verified_bot_ids is not None and refreshed.bot_thread_ids <= pre_push_verified_bot_ids:
            return AdmissibilityResult(refreshed.bot_thread_ids)
        raise ValueError(THREADS_BLOCKING_MSG)

    def _handle_missing_evidence(
        self, intent, snap, comments, *, pre_push_verified_bot_ids, refresh_kind
    ) -> AdmissibilityResult:
        d = self.delivery
        if intent is GateIntent.PREPARE_WORKER and snap.is_draft and snap.bot_thread_ids:
            refreshed = self.snapshot_pr_state(
                snap.pr_number,
                expected_head=snap.head_oid,
                expected_base=snap.base_oid,
                expected_draft=True,
            )
            if not refreshed.bot_thread_ids:
                refreshed = self._snapshot_after_lean_check(intent, snap)
                if not refreshed.bot_thread_ids:
                    return AdmissibilityResult(frozenset())
            try:
                verified = self.await_review_evidence(
                    snap.pr_number, snap.head_oid, promote=True, expected_base=snap.base_oid
                )
                return AdmissibilityResult(verified)
            except StaleBaseDuringReviewWait as moved:
                verified = d._refresh_promoted_draft_after_main_move(
                    snap.pr_number, snap.head_oid, moved.stale_base,
                    refresh_kind=refresh_kind, promote=not moved.promoted,
                )
                return AdmissibilityResult(verified)

        if (
            intent in (GateIntent.ADOPT_EXISTING_PR, GateIntent.PREPARE_WORKER)
            and not snap.is_draft
            and snap.bot_thread_ids
        ):
            try:
                _, stale_state, stale_resolved = completed_review_details(
                    d.c.forge, comments, snap.head_oid, snap.pr_number, "main", snap.base_oid,
                    require_resolved=False, is_trusted_ancestor=d._is_main_ancestor,
                )
            except (Cancelled, BudgetExhausted):
                raise
            except (ReviewEvidenceMissing, ReviewEvidencePending):
                stale_state, stale_resolved = None, True
            if stale_state is not None:
                refreshed = self.snapshot_pr_state(
                    snap.pr_number,
                    expected_head=snap.head_oid,
                    expected_base=snap.base_oid,
                    expected_draft=False,
                )
                verified = verify_bot_thread_eligibility(
                    refreshed.bot_thread_ids, stale_state, stale_resolved
                )
                if verified:
                    stale_base = stale_state.get("securityReviewedBase")
                    if intent is GateIntent.ADOPT_EXISTING_PR:
                        return AdmissibilityResult(verified, admitted_stale_base=stale_base)
                    refreshed_ids = d._refresh_promoted_draft_after_main_move(
                        snap.pr_number, snap.head_oid, stale_base, refresh_kind=refresh_kind
                    )
                    return AdmissibilityResult(refreshed_ids)
                if _blocks_unaddressed_lean(intent):
                    refreshed = self._snapshot_after_lean_check(intent, snap)
                    if refreshed.bot_thread_ids:
                        raise ValueError(THREADS_BLOCKING_MSG)
                return AdmissibilityResult(verified)

        refreshed = self.snapshot_pr_state(
            snap.pr_number,
            expected_head=snap.head_oid,
            expected_base=snap.base_oid,
            expected_draft=snap.is_draft,
        )
        if not refreshed.bot_thread_ids:
            refreshed = self._snapshot_after_lean_check(intent, snap)
            if not refreshed.bot_thread_ids:
                return AdmissibilityResult(frozenset())
        if intent is GateIntent.ADOPT_EXISTING_PR and snap.is_draft:
            return AdmissibilityResult(refreshed.bot_thread_ids)
        if (
            intent is GateIntent.VERIFY_POST_PUSH
            and refreshed.bot_thread_ids <= pre_push_verified_bot_ids
        ):
            return self._admit_pre_push_pending(intent, snap, pre_push_verified_bot_ids)
        raise ValueError(THREADS_BLOCKING_MSG)

    def check_admissibility(
        self,
        intent: GateIntent,
        *,
        existing=None,
        expected_head=None,
        pre_push_verified_bot_ids=None,
        expected_pr_number=None,
        refresh_kind=None,
        deadline=None,
    ) -> AdmissibilityResult:
        """Fail closed before any worker launch when an existing open PR has blocking review state."""
        _validate_admissibility_args(intent, expected_head, pre_push_verified_bot_ids)
        d = self.delivery
        with d._bounded_forge(deadline):
            prs = d.prs(d.c.state["branch"]) if existing is None else existing
            if not prs or prs[0].get("state") != "OPEN":
                if expected_pr_number is not None:
                    raise ValueError(STATE_CHANGED_MSG)
                return AdmissibilityResult(frozenset())
            pr = prs[0]
            if expected_pr_number is not None and pr.get("number") != expected_pr_number:
                raise ValueError(STATE_CHANGED_MSG)
            snap = self.snapshot_pr_state(
                pr["number"],
                expected_head=expected_head,
                head_mismatch_error="PR head changed after checkpoint push; resume after syncing branch",
                target_not_main_error="PR target is not main; resolve before merging",
            )
            comments = d.c.forge.fetch_issue_comments(snap.pr_number)
            try:
                _, review_state, is_resolved = completed_review_details(
                    d.c.forge, comments, snap.head_oid, snap.pr_number, "main", snap.base_oid,
                    require_resolved=False,
                )
            except (Cancelled, BudgetExhausted):
                raise
            except ReviewEvidencePending:
                fallback = (
                    pre_push_verified_bot_ids if intent is GateIntent.VERIFY_POST_PUSH else None
                )
                return self._admit_pre_push_pending(intent, snap, fallback)
            except ReviewEvidenceMissing:
                return self._handle_missing_evidence(
                    intent,
                    snap,
                    comments,
                    pre_push_verified_bot_ids=pre_push_verified_bot_ids,
                    refresh_kind=refresh_kind,
                )
            return self._finalize_completed(intent, snap, review_state, is_resolved)

    def evaluate_review_state(
        self, pr, bot_threads, blocking_threads, *, kind, pending_on_missing, deadline=None
    ):
        """Shared bounded review-evidence evaluation for resume and delivery wait paths."""
        if blocking_threads or (bot_threads and kind != "implementation"):
            raise ValueError(THREADS_BLOCKING_MSG)
        d = self.delivery
        c = d.c
        head = c.state["head"]
        base_oid = pr.get("baseRefOid") or ""
        with d._bounded_forge(deadline):
            comments = c.forge.fetch_issue_comments(pr["number"])
            lean_open = unaddressed_lean_review(comments, head, base_oid)
            if lean_open and kind != "implementation":
                raise ValueError(LEAN_UNADDRESSED_MSG)
            if lean_open:
                findings = extract_lean_review_findings(comments, head, base_oid)
                try:
                    _run_id, review_state, is_resolved = completed_review_details(
                        c.forge, comments, head, pr["number"], "main", base_oid,
                        require_resolved=False,
                    )
                except (Cancelled, BudgetExhausted):
                    raise
                except (ReviewEvidenceMissing, ReviewEvidencePending):
                    if bot_threads:
                        raise ValueError(THREADS_BLOCKING_MSG) from None
                else:
                    if not is_resolved:
                        verify_bot_thread_eligibility(
                            frozenset(thread["finding_id"] for thread in bot_threads),
                            review_state,
                            is_resolved,
                        )
                        findings = merge_review_findings(findings, open_review_findings(review_state))
                    elif bot_threads:
                        raise ValueError(THREADS_BLOCKING_MSG)
                return (
                    "revise",
                    ReviewRevisionNeeded(findings, source="lean-review", deadline=deadline),
                )
            try:
                run_id, review_state, is_resolved = completed_review_details(
                    c.forge, comments, head, pr["number"], "main", base_oid,
                    require_resolved=False,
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
            verify_bot_thread_eligibility(
                frozenset(thread["finding_id"] for thread in bot_threads),
                review_state,
                is_resolved,
            )
            findings = open_review_findings(review_state)
            if not findings:
                raise ValueError("trusted current-head code/security review has unresolved findings")
            return (
                "revise",
                ReviewRevisionNeeded(findings, source="droid-review", deadline=deadline),
            )
        return ("clean", run_id)

    def open_review_revision(self, pr, *, expected_source=None, deadline=None):
        """Return ReviewRevisionNeeded for current-head Droid or lean-review findings."""
        d = self.delivery
        c = d.c
        head = c.state["head"]
        base_oid = pr.get("baseRefOid") or ""
        if (
            pr.get("state") != "OPEN"
            or pr.get("isDraft")
            or pr.get("baseRefName") != "main"
            or pr.get("headRefOid") != head
            or not SHA_RE.fullmatch(base_oid)
        ):
            return None
        with d._bounded_forge(deadline):
            _, pr_data, bot_threads, blocking_threads = d.read_pr_threads(pr["number"])
            if pr_data.get("reviewDecision") == "CHANGES_REQUESTED":
                raise ValueError(CHANGES_REQUESTED_MSG)
            outcome = self.evaluate_review_state(
                pr, bot_threads, blocking_threads,
                kind="implementation", pending_on_missing=False,
            )
            if not outcome or outcome[0] != "revise":
                return None
            rev_source = outcome[1].source
            if expected_source is not None and rev_source != expected_source:
                return None
            self.snapshot_pr_state(
                pr["number"], expected_head=head, expected_base=base_oid, expected_draft=False
            )
            comments_after = c.forge.fetch_issue_comments(pr["number"])
            if rev_source == "lean-review":
                if not unaddressed_lean_review(comments_after, head, base_oid):
                    return None
                try:
                    _, fresh_state, fresh_resolved = completed_review_details(
                        c.forge, comments_after, head, pr["number"], "main", base_oid,
                        require_resolved=False,
                    )
                except (Cancelled, BudgetExhausted):
                    raise
                except (ReviewEvidenceMissing, ReviewEvidencePending):
                    fresh_state, fresh_resolved = None, True
                comments_confirm = c.forge.fetch_issue_comments(pr["number"])
                final = self.snapshot_pr_state(
                    pr["number"], expected_head=head, expected_base=base_oid, expected_draft=False
                )
                if not unaddressed_lean_review(comments_confirm, head, base_oid):
                    return None
                if _review_comment_signature(comments_confirm) != _review_comment_signature(comments_after):
                    raise ValueError("PR comments changed during final review admission; retry")
                fresh_findings = extract_lean_review_findings(comments_confirm, head, base_oid)
                if fresh_state is None:
                    if final.bot_thread_ids:
                        raise ValueError(THREADS_BLOCKING_MSG)
                else:
                    verify_bot_thread_eligibility(
                        final.bot_thread_ids, fresh_state, fresh_resolved
                    )
                    if not fresh_resolved:
                        fresh_findings = merge_review_findings(
                            fresh_findings, open_review_findings(fresh_state)
                        )
                return ReviewRevisionNeeded(
                    fresh_findings, source="lean-review", deadline=deadline
                )
            if unaddressed_lean_review(comments_after, head, base_oid):
                raise ValueError(LEAN_UNADDRESSED_MSG)
            try:
                _, fresh_state, fresh_resolved = completed_review_details(
                    c.forge, comments_after, head, pr["number"], "main", base_oid,
                    require_resolved=False,
                )
            except (Cancelled, BudgetExhausted):
                raise
            except (ReviewEvidenceMissing, ReviewEvidencePending):
                return None
            comments_confirm = c.forge.fetch_issue_comments(pr["number"])
            if unaddressed_lean_review(comments_confirm, head, base_oid):
                raise ValueError(LEAN_UNADDRESSED_MSG)
            if _review_comment_signature(comments_confirm) != _review_comment_signature(comments_after):
                raise ValueError("PR comments changed during final review admission; retry")
            final = self.snapshot_pr_state(
                pr["number"], expected_head=head, expected_base=base_oid, expected_draft=False
            )
            verify_bot_thread_eligibility(final.bot_thread_ids, fresh_state, fresh_resolved)
            if fresh_resolved:
                return None
            fresh_findings = open_review_findings(fresh_state)
            if not fresh_findings:
                raise ValueError(
                    "trusted current-head code/security review has unresolved findings"
                )
            return ReviewRevisionNeeded(
                fresh_findings, source="droid-review", deadline=deadline
            )

    def verify_merge_ready(self, pr_number, *, expected_head, expected_base):
        """Final TOCTOU guard before merge: no lean findings, no unresolved threads, no veto."""
        d = self.delivery
        final_comments = d.c.forge.fetch_issue_comments(pr_number)
        if unaddressed_lean_review(final_comments, expected_head, expected_base):
            raise ValueError(LEAN_UNADDRESSED_MSG)
        _read_threads_checked(d, pr_number, allow_bot_threads=False)
