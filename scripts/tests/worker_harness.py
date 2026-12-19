#!/usr/bin/env python3
"""Test-only harness that drives the worker service as one cancellable process."""

import argparse
import json
from pathlib import Path
import signal
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from factorylib.contract import read_contract  # noqa: E402
from factorylib.evidence import load_result, sha  # noqa: E402
from factorylib.process import Budget  # noqa: E402
from factorylib.worker import execute_worker, ROOT  # noqa: E402


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=["triage", "spec", "implement", "score"])
    parser.add_argument("--tree", required=True, type=Path)
    parser.add_argument("--issue-file", required=True, type=Path)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--issue", required=True, type=int)
    parser.add_argument("--slug", required=True)
    parser.add_argument("--wi", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--scorer", default="")
    args = parser.parse_args()
    expected = {"repository": args.repo, "issue": args.issue, "slug": args.slug,
                "head": args.head, "stage": args.stage}
    previous = {}
    try:
        sha(args.head)
        budget = Budget(read_contract(ROOT)["policy"]["total_seconds"])
        for sig in (signal.SIGTERM, signal.SIGINT):
            previous[sig] = signal.signal(sig, lambda signum, frame: setattr(budget, "cancelled", True))
        output = execute_worker(args.tree, expected, load_result(args.issue_file),
                                args.wi, args.scorer, budget=budget)
    except (ValueError, OSError) as error:
        print(f"worker-harness: blocked: {error}", file=sys.stderr)
        return 1
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)
    print(json.dumps({key: output.result[key] for key in
                      ("head", "stage", "verdict", "files") if key in output.result}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
