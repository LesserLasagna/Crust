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


def is_unaddressed(finding_idx: int, addressed_idx: int | None) -> bool:
    """Return True when no later addressed marker clears the finding at finding_idx."""
    return addressed_idx is None or addressed_idx <= finding_idx


def latest_lean_and_addressed(
    comments: list[dict[str, object]], head_sha: str, base_sha: str | None = None
) -> tuple[tuple[int, str, str] | None, int | None]:
    """Return ((idx, status, url) for latest matching trusted lean-review, latest trusted addressed idx)."""
    latest_lean: tuple[int, str, str] | None = None
    latest_addressed: int | None = None
    for idx, comment in enumerate(comments):
        lean = parse_lean_marker(comment)
        if lean and lean[0] == head_sha and (base_sha is None or lean[1] == base_sha or (lean[1] is None and lean[2] == "findings")):
            latest_lean = (idx, lean[2], str(comment.get("html_url") or ""))
        addressed = parse_addressed_marker(comment)
        if addressed == head_sha:
            latest_addressed = idx
    return latest_lean, latest_addressed


def unaddressed_lean_review(
    comments: list[dict[str, object]], head_sha: str, base_sha: str | None = None
) -> bool:
    """Return True when the latest trusted matching lean-review has unaddressed findings."""
    latest_lean, latest_addressed = latest_lean_and_addressed(comments, head_sha, base_sha)
    if latest_lean is None or latest_lean[1] != "findings":
        return False
    return is_unaddressed(latest_lean[0], latest_addressed)
