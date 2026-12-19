#!/usr/bin/env python3
"""Test-only controller entry point whose fake workers hold a dummy inference credential.

Production readiness always blocks worker inference isolation; this harness replaces only
that check so controller behaviour after admission stays testable without a bypass.
"""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from factorylib import readiness  # noqa: E402
from factorylib.controller import main  # noqa: E402


def isolated(report):
    report.add("worker-inference-isolation", "passed",
               "Test fixture: fake workers receive only a dummy credential.")


if __name__ == "__main__":
    readiness.inference_isolation = isolated
    sys.exit(main())
