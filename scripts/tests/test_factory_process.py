"""Bounded command execution with descriptor-table pressure."""

import fcntl
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from factorylib.process import run  # noqa: E402


class FactoryProcessTests(unittest.TestCase):
    @unittest.skipUnless(hasattr(os, "pidfd_open"), "Linux pidfds required")
    def waits_with_a_high_numbered_pidfd(self):
        real_open = os.pidfd_open
        descriptors = []

        def high_pidfd(pid):
            descriptor = real_open(pid)
            try:
                high = fcntl.fcntl(descriptor, fcntl.F_DUPFD, 1024)
                descriptors.append(high)
                return high
            finally:
                os.close(descriptor)

        with patch.object(os, "pidfd_open", side_effect=high_pidfd):
            self.assertEqual(run([sys.executable, "-c",
                                  "import time; time.sleep(0.05); print('completed')"], timeout=5),
                             (0, "completed\n"))
        self.assertGreaterEqual(descriptors[0], 1024)
        with self.assertRaises(OSError):
            os.fstat(descriptors[0])

    def passes_stdin_text_and_kills_descendant_on_timeout(self):
        self.assertEqual(
            run([sys.executable, "-c", "import sys; print(sys.stdin.read())"], stdin_text="hello", timeout=5),
            (0, "hello\n"),
        )
        with tempfile.TemporaryDirectory() as tmp:
            pidfile = Path(tmp) / "child.pid"
            script = (
                "import os, subprocess, sys, time; "
                "p = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)']); "
                f"open({str(pidfile)!r}, 'w').write(str(p.pid)); "
                "time.sleep(60)"
            )
            with self.assertRaises(subprocess.TimeoutExpired):
                run([sys.executable, "-c", script], stdin_text="payload", timeout=0.35)
            deadline = time.monotonic() + 2.0
            child_pid = int(pidfile.read_text(encoding="utf-8").strip())
            alive = True
            while time.monotonic() < deadline:
                try:
                    os.kill(child_pid, 0)
                    time.sleep(0.05)
                except ProcessLookupError:
                    alive = False
                    break
            self.assertFalse(alive, f"descendant pid {child_pid} survived timeout")


def load_tests(loader, tests, pattern):
    return unittest.TestSuite([
        FactoryProcessTests("waits_with_a_high_numbered_pidfd"),
        FactoryProcessTests("passes_stdin_text_and_kills_descendant_on_timeout"),
    ])
