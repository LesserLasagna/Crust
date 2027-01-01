"""Bounded external commands with owned process-group cleanup."""

import contextlib
import os
import select
import signal
import subprocess
import tempfile
import time


class Cancelled(ValueError):
    """Execution cancellation must prohibit every subsequent mutation."""


class BudgetExhausted(ValueError):
    """Total execution deadline exhaustion must propagate immediately."""


class Budget:
    def __init__(self, seconds):
        self.started = time.monotonic()
        self.deadline = self.started + seconds
        self.cancelled = False

    def remaining(self, maximum):
        if self.cancelled:
            raise Cancelled("execution cancelled; resume the same issue")
        remaining = self.deadline - time.monotonic()
        if remaining <= 0:
            raise BudgetExhausted("total execution deadline exhausted; resume the same issue")
        return min(maximum, remaining)


OWNED = "FACTORY_OWNED_PROCESS_GROUP"
LIMIT = 1048576


def _terminate_process(number, _frame):
    # Unwinding runs owned-resource cleanup; a repeated signal must not interrupt it.
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    raise SystemExit(128 + number)


def install_termination_handlers():
    signal.signal(signal.SIGTERM, _terminate_process)
    signal.signal(signal.SIGHUP, _terminate_process)


def run(argv, cwd=None, env=None, timeout=60, budget=None, pass_fds=(), *, separate_stderr=False, stdin_text=None):
    if budget:
        timeout = budget.remaining(timeout)
    # A helper already running inside an owned group keeps its children there,
    # so cancelling the outer owner also reaches them.
    nested = os.environ.get(OWNED) == "1"
    env = {**(os.environ if env is None else env), OWNED: "1"}
    with contextlib.ExitStack() as stack:
        output = stack.enter_context(tempfile.TemporaryFile())
        err_output = stack.enter_context(tempfile.TemporaryFile()) if separate_stderr else None
        stdin_handle = subprocess.DEVNULL
        if stdin_text is not None:
            stdin_file = stack.enter_context(tempfile.TemporaryFile())
            stdin_file.write(stdin_text.encode("utf-8"))
            stdin_file.seek(0)
            stdin_handle = stdin_file
        child = subprocess.Popen(
            argv,
            cwd=cwd,
            env=env,
            stdin=stdin_handle,
            stdout=output,
            stderr=err_output if err_output is not None else subprocess.STDOUT,
            start_new_session=not nested,
            pass_fds=pass_fds,
        )
        deadline = time.monotonic() + timeout
        pidfd = None
        try:
            try:
                pidfd = os.pidfd_open(child.pid)
            except (AttributeError, OSError):
                pass
            while True:
                if budget:
                    budget.remaining(timeout)
                # WNOWAIT pins the leader's PID until its owned group is stopped.
                status = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                if status:
                    break
                if os.fstat(output.fileno()).st_size > LIMIT or (
                    err_output is not None and os.fstat(err_output.fileno()).st_size > LIMIT
                ):
                    raise ValueError("command output exceeds 1 MiB")
                if time.monotonic() >= deadline:
                    raise subprocess.TimeoutExpired(argv, timeout)
                delay = min(0.02, max(0, deadline - time.monotonic()))
                if pidfd is None:
                    time.sleep(delay)
                else:
                    poller = select.poll()
                    poller.register(pidfd, select.POLLIN)
                    poller.poll(delay * 1000)
        finally:
            try:
                if nested:
                    child.kill()
                else:
                    os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            try:
                child.wait(timeout=5)
            finally:
                if pidfd is not None:
                    os.close(pidfd)
        code = child.returncode
        if budget:
            budget.remaining(timeout)
        if err_output is not None and os.fstat(err_output.fileno()).st_size > LIMIT:
            raise ValueError("command output exceeds 1 MiB")
        output.seek(0)
        body = output.read(LIMIT + 1)
        if len(body) > LIMIT:
            raise ValueError("command output exceeds 1 MiB")
        return code, body.decode("utf-8", errors="replace")
