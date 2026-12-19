"""Bounded command execution with descriptor-table pressure."""

import fcntl
import os
from pathlib import Path
import sys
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


def load_tests(loader, tests, pattern):
    return unittest.TestSuite([FactoryProcessTests("waits_with_a_high_numbered_pidfd")])
