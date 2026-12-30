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
            elif lean[1] is None and lean[2] == "findings":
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
