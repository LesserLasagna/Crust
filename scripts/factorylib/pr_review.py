"""Shared input parsing, marker authentication, and PR-review policy helpers."""

from __future__ import annotations

import os
import re

from .forge import Forge

DEFAULT_REPO = "LesserLasagna/Crust"
TRUSTED_ASSOCIATIONS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})
TRUSTED_FALLBACK_BOTS = frozenset({"github-actions[bot]", "factory-droid[bot]"})
LEAN_MARKER_LINE_RE = re.compile(
    r"<!--\s*crust-lean-review:v1\s+head=([a-f0-9]{40})(?:\s+base=([a-f0-9]{40}))?\s+status=(clean|findings)\s*-->"
)
ADDRESSED_MARKER_LINE_RE = re.compile(
    r"<!--\s*crust-review-addressed:v1\s+head=([a-f0-9]{40})\s*-->"
)
VERDICT_LINE_RE = re.compile(r"(?i)^verdict\s*:\s*(clean|findings)$")
FALLBACK_MARKER_LINE_RE = re.compile(
    r"<!--\s*crust-claude-fallback:v1\s+head=([a-f0-9]{40})\s+status=(clean|findings)\s*-->"
)
DEPENDABOT_REVIEW_MARKER_RE = re.compile(
    r"<!--\s*crust-dependabot-review:v1\s+head=([a-f0-9]{40})\s*-->"
)
DEPENDABOT_REBASE_MARKER_RE = re.compile(
    r"<!--\s*crust-dependabot-rebase:v1\s+head=([a-f0-9]{40})\s+base=([a-f0-9]{40})\s*-->"
)
CONFLICT_MARKER_RE = re.compile(
    r"<!--\s*crust-in-review-conflict:v1\s+head=([a-f0-9]{40})\s+base=([a-f0-9]{40})\s*-->"
)
FALLBACK_HEAD_RE = re.compile(r"(?m)^##\s+Claude Automated Review \(Fallback\)\s*$")
FALLBACK_COMMIT_RE = re.compile(r"(?m)^-\s+\*\*Head commit\*\*:\s*`([a-f0-9]{40})`\s*$")
BLOCKING_SECTION_RE = re.compile(
    r"(?ims)^###\s+Blocking Findings[^\n]*\n(.*?)(?=^###\s+|\Z)"
)
CLEAN_BLOCKING_LINE_RE = re.compile(
    r"(?i)^(?:(?:none|n/?a)(?:\s*[.:—-]\s*(?:no blocking (?:findings|issues)[^.\n]*\.?)?)?"
    r"|no blocking (?:findings|issues)(?:\s+(?:were\s+)?(?:found|identified|detected))?(?:\s+in\s+this\s+(?:diff|pr|change))?)\.?$"
)
CONTRAST_RE = re.compile(r"(?i)\b(?:except|however|but|although|aside from|other than)\b")
CONTROL_CHARS_RE = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")


def default_repo() -> str:
    return os.environ.get("FACTORY_REPO", DEFAULT_REPO)


def normalize_pr(raw: str) -> int:
    text = raw.removeprefix("#")
    if not re.fullmatch(r"[0-9]+", text) or len(text) > 9:
        raise ValueError(f"invalid PR number: {raw}")
    value = int(text)
    if value < 1:
        raise ValueError(f"invalid PR number: {raw}")
    return value


def validate_repo(repo: str) -> tuple[str, str]:
    Forge(repo)
    owner, name = repo.split("/", 1)
    return owner, name


def first_line(body: str) -> str:
    stripped = body.lstrip()
    if not stripped:
        return ""
    return stripped.splitlines()[0].strip()


def is_trusted_marker_author(comment: dict[str, object]) -> bool:
    assoc = str(comment.get("author_association") or "").upper()
    return assoc in TRUSTED_ASSOCIATIONS


def is_trusted_fallback_author(comment: dict[str, object]) -> bool:
    user = comment.get("user")
    login = str(user.get("login") or "") if isinstance(user, dict) else ""
    return login in TRUSTED_FALLBACK_BOTS


def parse_lean_marker(comment: dict[str, object]) -> tuple[str, str | None, str] | None:
    if not is_trusted_marker_author(comment):
        return None
    header = first_line(str(comment.get("body") or ""))
    match = LEAN_MARKER_LINE_RE.fullmatch(header)
    if not match:
        return None
    return match.group(1), match.group(2), match.group(3)


def parse_addressed_marker(comment: dict[str, object]) -> str | None:
    if not is_trusted_marker_author(comment):
        return None
    header = first_line(str(comment.get("body") or ""))
    match = ADDRESSED_MARKER_LINE_RE.fullmatch(header)
    if not match:
        return None
    return match.group(1)


def classify_verdict(review_text: str) -> str:
    """Return 'clean' only when the sole verdict line is the final non-empty line and equals CLEAN."""
    lines = [line.strip() for line in review_text.splitlines() if line.strip()]
    if not lines:
        return "findings"
    matches = [(idx, m.group(1).lower()) for idx, line in enumerate(lines) if (m := VERDICT_LINE_RE.fullmatch(line))]
    if len(matches) != 1 or matches[0][0] != len(lines) - 1:
        return "findings"
    return "clean" if matches[0][1] == "clean" else "findings"


def parse_fallback_marker(comment: dict[str, object]) -> tuple[str, str] | None:
    if not is_trusted_fallback_author(comment):
        return None
    header = first_line(str(comment.get("body") or ""))
    match = FALLBACK_MARKER_LINE_RE.fullmatch(header)
    if not match:
        return None
    return match.group(1), match.group(2)


def blocking_section_is_clean(section_text: str) -> bool:
    """Return True only when Blocking Findings contains a single unambiguous clean line."""
    lines = [line.strip() for line in section_text.splitlines() if line.strip()]
    while lines and VERDICT_LINE_RE.fullmatch(lines[-1]):
        lines.pop()
    if len(lines) != 1:
        return False
    cleaned = re.sub(r"^[\s\-*•_`]+", "", lines[0])
    cleaned = re.sub(r"[*_`]+$", "", cleaned).strip()
    return bool(
        len(cleaned) <= 160
        and not CONTRAST_RE.search(cleaned)
        and CLEAN_BLOCKING_LINE_RE.fullmatch(cleaned)
    )


def validate_fallback_review(review_text: str) -> str:
    """Validate structured fallback review output before publishing; return 'clean' or 'findings'."""
    for heading in (r"(?im)^###\s+Standards\b", r"(?im)^###\s+Spec\b", r"(?im)^###\s+Blocking Findings\b"):
        if not re.search(heading, review_text):
            raise ValueError("fallback review missing required section heading")
    lines = [line.strip() for line in review_text.splitlines() if line.strip()]
    matches = [(idx, m.group(1).lower()) for idx, line in enumerate(lines) if (m := VERDICT_LINE_RE.fullmatch(line))]
    if len(matches) != 1 or matches[0][0] != len(lines) - 1:
        raise ValueError("fallback review must end with a single Verdict: CLEAN or Verdict: FINDINGS line")
    verdict = matches[0][1]
    match = BLOCKING_SECTION_RE.search(review_text)
    if not match:
        raise ValueError("fallback review missing Blocking Findings section body")
    if verdict == "clean" and not blocking_section_is_clean(match.group(1)):
        raise ValueError("fallback review Verdict: CLEAN conflicts with Blocking Findings section")
    return verdict


def has_blocking_fallback_findings(body: str) -> bool:
    """Fail closed: a fallback review is clean only with an explicit clean Blocking Findings section."""
    lines = [line.strip() for line in body.splitlines() if line.strip()]
    if any(VERDICT_LINE_RE.fullmatch(line) for line in lines) and classify_verdict(body) != "clean":
        return True
    match = BLOCKING_SECTION_RE.search(body)
    if not match:
        return True
    return not blocking_section_is_clean(match.group(1))


def is_unaddressed(finding_idx: int, addressed_idx: int | None) -> bool:
    """Return True when no later addressed marker clears the finding at finding_idx."""
    return addressed_idx is None or addressed_idx <= finding_idx


def latest_lean_and_addressed(
    comments: list[dict[str, object]], head_sha: str, base_sha: str
) -> tuple[tuple[int, str, str] | None, tuple[int, str, str] | None, int | None]:
    """Return (exact_lean, latest_lean_including_legacy_findings, latest_addressed_idx)."""
    exact_lean: tuple[int, str, str] | None = None
    latest_lean: tuple[int, str, str] | None = None
    latest_addressed: int | None = None
    for idx, comment in enumerate(comments):
        lean = parse_lean_marker(comment)
        if lean and lean[0] == head_sha:
            entry = (idx, lean[2], str(comment.get("html_url") or ""))
            if lean[1] == base_sha:
                exact_lean = entry
                latest_lean = entry
            elif lean[2] == "findings":
                latest_lean = entry
        addressed = parse_addressed_marker(comment)
        if addressed == head_sha:
            latest_addressed = idx
    return exact_lean, latest_lean, latest_addressed


def unaddressed_lean_review(
    comments: list[dict[str, object]], head_sha: str, base_sha: str
) -> bool:
    """Return True when the latest trusted matching lean-review has unaddressed findings."""
    _exact_lean, latest_lean, latest_addressed = latest_lean_and_addressed(comments, head_sha, base_sha)
    if latest_lean is None or latest_lean[1] != "findings":
        return False
    return is_unaddressed(latest_lean[0], latest_addressed)


def is_dependabot_author(author: object) -> bool:
    """Return True only when author is a verified GitHub Bot identity for dependabot."""
    if not isinstance(author, dict):
        return False
    login = str(author.get("login") or "").strip().lower()
    # Real `gh pr view --json author` shape: {"is_bot": true, "login": "app/dependabot"}.
    if author.get("is_bot") is True:
        return login in ("app/dependabot", "dependabot", "dependabot[bot]")
    if author.get("__typename") == "Bot":
        return login in ("dependabot", "dependabot[bot]", "app/dependabot")
    if author.get("type") == "Bot":
        return login in ("dependabot[bot]", "app/dependabot")
    return False


def format_dependabot_review_comment(head_sha: str) -> str:
    return (
        f"<!-- crust-dependabot-review:v1 head={head_sha} -->\n"
        "@droid review\n\n"
        "Required CI checks passed for this Dependabot update head."
    )


def has_dependabot_review_trigger(comments: list[dict[str, object]], head_sha: str) -> bool:
    for comment in comments:
        if not is_trusted_marker_author(comment):
            continue
        match = DEPENDABOT_REVIEW_MARKER_RE.fullmatch(first_line(str(comment.get("body") or "")))
        if match and match.group(1) == head_sha:
            return True
    return False


def format_dependabot_rebase_comment(head_sha: str, base_sha: str) -> str:
    return (
        f"<!-- crust-dependabot-rebase:v1 head={head_sha} base={base_sha} -->\n"
        "@dependabot rebase\n\n"
        "Merge conflicts detected against `main`; requesting a bounded rebase."
    )


def dependabot_rebase_state(
    comments: list[dict[str, object]], head_sha: str, base_sha: str
) -> tuple[bool, int]:
    """Return (already_requested_for_pair, total_trusted_rebase_requests)."""
    requested_pair = False
    total = 0
    for comment in comments:
        if not is_trusted_marker_author(comment):
            continue
        match = DEPENDABOT_REBASE_MARKER_RE.fullmatch(first_line(str(comment.get("body") or "")))
        if match:
            total += 1
            if match.group(1) == head_sha and match.group(2) == base_sha:
                requested_pair = True
    return requested_pair, total


def format_conflict_notice_comment(head_sha: str, base_sha: str) -> str:
    return (
        f"<!-- crust-in-review-conflict:v1 head={head_sha} base={base_sha} -->\n"
        f"Merge conflicts detected between `{head_sha[:7]}` and `main` (`{base_sha[:7]}`). "
        "Rebase this branch cleanly without force-pushing `main` and re-run `just gate`."
    )


def has_conflict_notice(comments: list[dict[str, object]], head_sha: str, base_sha: str) -> bool:
    for comment in comments:
        if not is_trusted_marker_author(comment):
            continue
        match = CONFLICT_MARKER_RE.fullmatch(first_line(str(comment.get("body") or "")))
        if match and match.group(1) == head_sha and match.group(2) == base_sha:
            return True
    return False


def _sanitize_untrusted_excerpt(text: str, limit: int) -> str:
    cleaned = CONTROL_CHARS_RE.sub("", text)
    collapsed = " ".join(cleaned.split())
    if len(collapsed) > limit:
        return collapsed[: max(0, limit - 3)].rstrip() + "..."
    return collapsed


def extract_lean_review_findings(
    comments: list[dict[str, object]],
    head_sha: str,
    base_sha: str,
    *,
    max_items: int = 12,
    max_chars: int = 400,
) -> list[str]:
    """Extract bounded untrusted finding excerpts from the latest unaddressed lean-review comment."""
    _exact_lean, latest_lean, latest_addressed = latest_lean_and_addressed(comments, head_sha, base_sha)
    if latest_lean is None or latest_lean[1] != "findings":
        return []
    if not is_unaddressed(latest_lean[0], latest_addressed):
        return []
    raw_body = str(comments[latest_lean[0]].get("body") or "")
    lines = raw_body.splitlines()
    if lines and LEAN_MARKER_LINE_RE.fullmatch(lines[0].strip()):
        lines = lines[1:]
    # Prefer structured bullet/numbered finding lines; fall back to a bounded single excerpt.
    candidates: list[str] = []
    for line in lines:
        stripped = line.strip()
        if not stripped or VERDICT_LINE_RE.fullmatch(stripped):
            continue
        if re.match(r"^(?:[-*+]\s+|\d+[.)]\s+|###+\s+)", stripped):
            item = _sanitize_untrusted_excerpt(re.sub(r"^(?:[-*+]\s+|\d+[.)]\s+|###+\s+)", "", stripped), max_chars)
            if item and not re.fullmatch(r"(?i)(?:none|n/?a)\.?", item):
                candidates.append(item)
        if len(candidates) >= max_items:
            break
    if candidates:
        return candidates
    body_text = "\n".join(line for line in lines if not VERDICT_LINE_RE.fullmatch(line.strip()))
    fallback = _sanitize_untrusted_excerpt(body_text, max_chars)
    return [fallback or f"Unaddressed Claude lean-review findings on head {head_sha[:7]}"]


def has_clean_claude_fallback_review(comments: list[dict[str, object]], head_sha: str) -> bool:
    """Return True only when the latest trusted Claude fallback review for head_sha is clean."""
    latest: tuple[bool, str] | None = None
    for comment in comments:
        if not is_trusted_fallback_author(comment):
            continue
        body = str(comment.get("body") or "")
        marker = parse_fallback_marker(comment)
        if marker is not None:
            if marker[0] != head_sha:
                continue
            latest = (marker[1] == "clean" and not has_blocking_fallback_findings(body), body)
            continue
        if not FALLBACK_HEAD_RE.search(body):
            continue
        commit_match = FALLBACK_COMMIT_RE.search(body)
        if not commit_match or commit_match.group(1) != head_sha:
            continue
        latest = (not has_blocking_fallback_findings(body), body)
    return latest is not None and latest[0]
