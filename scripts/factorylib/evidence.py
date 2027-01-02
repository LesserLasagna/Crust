"""Strict result shapes; restored records never substitute for live verification."""

import json
import math
from pathlib import PurePosixPath
import re

from .contract import fields, STAGES, unique_object


IDENTITY = {"version", "repository", "issue", "slug", "head", "stage"}
RESULT_BYTES = 65536
SHA_RE = re.compile(r"[a-f0-9]{40}")


def load_result(path):
    if path.stat().st_size > RESULT_BYTES:
        raise ValueError("result exceeds 64 KiB")
    return json.loads(path.read_text(), object_pairs_hook=unique_object,
                      parse_constant=lambda value: reject("nonfinite JSON value"))


def reject(message):
    raise ValueError(message)


def strings(value, name, nonempty=False):
    if not isinstance(value, list) or len(value) > 100:
        reject(f"{name}: requires a bounded string list")
    if nonempty and not value:
        reject(f"{name}: missing evidence")
    for item in value:
        text(item, name, 2048)


def text(value, name, limit=200):
    if not isinstance(value, str) or not value.strip() or len(value) > limit:
        reject(f"{name}: requires bounded nonempty text")
    if any(ord(char) < 32 for char in value):
        reject(f"{name}: control characters are unsupported")


def sha(value):
    if not isinstance(value, str) or not SHA_RE.fullmatch(value):
        reject("invalid commit SHA")


def relative_path(value):
    text(value, "file", 500)
    path = PurePosixPath(value)
    if path.is_absolute() or ".." in path.parts or "\\" in value or value.startswith(".git"):
        reject("file escapes worker checkout")


def identity(value, expected):
    if type(value["version"]) is not int or value["version"] != 1:
        reject("unsupported result version")
    if type(value["issue"]) is not int or value["issue"] < 1:
        reject("invalid result issue")
    sha(value["head"])
    for key in ("repository", "issue", "slug", "head", "stage"):
        if value[key] != expected[key]:
            reject(f"result {key} does not match current execution")


def validate_result(kind, value, expected, require_approve=False):
    common = IDENTITY | {"verdict", "evidence", "findings"}
    extras = {"scorer", "score"} if kind == "scorer" else {"files"}
    fields(value, common | extras)
    identity(value, expected)
    if value["verdict"] not in ("approve", "revise", "block"):
        reject("invalid result verdict")
    strings(value["evidence"], "evidence", nonempty=True)
    strings(value["findings"], "findings")
    if kind == "scorer":
        if value["scorer"] != expected["scorer"]:
            reject("result scorer does not match independent context")
        score = value["score"]
        # Integer scores compare exactly; float conversion of huge integers overflows.
        if (type(score) not in (int, float) or type(score) is float and not math.isfinite(score)
                or not 0 <= score <= 1):
            reject("scorer score must be finite and within [0,1]")
        if require_approve and score < 0.8:
            reject("scorer score is below 0.8")
    else:
        strings(value["files"], "files", nonempty=True)
        for file in value["files"]:
            relative_path(file)
    if require_approve and (value["verdict"] != "approve" or value["findings"]):
        reject("approval requires approve verdict and resolved findings")
    return value


def validate_checkpoint(value, expected):
    # Checkpoints published before transition/verified records existed omit the optional fields.
    optional = set(value) & {"reason", "transition", "verified", "revision_findings"} if isinstance(value, dict) else set()
    fields(value, IDENTITY | optional | {"actor", "work_item", "base", "branch", "delivery_pr",
                                         "metadata_pr", "attempts", "evidence", "blocker", "revision"})
    if value.get("reason") is not None:
        text(value["reason"], "reason", 2048)
    rf = value.get("revision_findings")
    if rf is not None:
        fields(rf, {"head", "items"})
        sha(rf["head"])
        strings(rf["items"], "revision_findings")
    transition = value.get("transition")
    if transition is not None:
        fields(transition, {"from", "to", "head", "reason"})
        if transition["from"] not in STAGES or transition["to"] not in STAGES:
            reject("invalid checkpoint transition")
        sha(transition["head"])
        text(transition["reason"], "transition reason", 2048)
    verified = value.get("verified")
    if verified is not None:
        if not isinstance(verified, dict) or not set(verified).issubset({"implementation", "metadata"}):
            reject("invalid checkpoint verified evidence")
        for record in verified.values():
            fields(record, {"pr", "head", "base"})
            if type(record["pr"]) is not int or record["pr"] < 1:
                reject("invalid verified PR number")
            sha(record["head"])
            sha(record["base"])
    identity(value, expected)
    sha(value["base"])
    text(value["actor"], "actor")
    if not re.fullmatch(r"WI-[0-9]+", value["work_item"]):
        reject("invalid checkpoint work-item")
    if value["branch"] != f"feat/issue-{value['issue']}-{value['slug']}":
        reject("checkpoint branch does not match issue identity")
    if value["stage"] not in STAGES + ["done", "blocked"]:
        reject("invalid checkpoint stage")
    for key in ("delivery_pr", "metadata_pr"):
        if value[key] is not None and (type(value[key]) is not int or value[key] < 1):
            reject(f"invalid checkpoint {key}")
    fields(value["attempts"], {"revision", "main_refresh"})
    for attempt in value["attempts"].values():
        if type(attempt) is not int or not 0 <= attempt <= 3:
            reject("invalid checkpoint attempts")
    if type(value["revision"]) is not int or value["revision"] < 0:
        reject("invalid checkpoint revision")
    strings(value["evidence"], "evidence")
    if value["blocker"] is not None:
        text(value["blocker"], "blocker", 2048)
    return value
