"""Bound fixed capture stalls using the files the capture already writes."""

import os
import signal
import subprocess
import time


def runtime_steps(output, spool):
    return {
        output / 'measurement-ready.txt': 'engine preparation',
        spool: 'encoded frame spool',
        output / 'runtime.json': 'engine capture record',
    }


class ProgressDeadline:
    def __init__(self, name, seconds, steps):
        self.name = name
        self.seconds = seconds
        self.steps = steps
        self.sizes = dict.fromkeys(steps, 0)
        self.last_step = 'child started'
        self.deadline = time.monotonic() + seconds

    def check(self):
        now = time.monotonic()
        for path, step in self.steps.items():
            try:
                size = path.stat().st_size
            except FileNotFoundError:
                continue
            if size > self.sizes[path]:
                self.sizes[path] = size
                self.last_step = f'{step} ({size} bytes in {path.name})'
                self.deadline = now + self.seconds
        if now >= self.deadline:
            raise TimeoutError(f'{self.name}: no capture progress for {self.seconds}s; '
                               f'last completed step: {self.last_step}')


def run_fixed_child(command, *, name, seconds, steps, **options):
    stop = None

    def request_stop(signum, _frame):
        nonlocal stop
        if stop is None:
            stop = signum

    # Own a separate group to stop the T2 wrapper and its descendants on a
    # stall. Defer caller-group signals across spawn and reap, then deliver
    # the original signal with the caller's disposition.
    previous = {}
    try:
        for signum in (signal.SIGTERM, signal.SIGINT):
            if signal.getsignal(signum) != signal.SIG_IGN:
                previous[signum] = signal.signal(signum, request_stop)
        if stop is None:
            # A scheduled verifier owns the whole session. Keep each stage in
            # its own group for the stall watchdog, and in that session so the
            # scheduler can still find it if this Python process is killed.
            scope = ({'process_group': 0} if os.environ.get('ORCHESTRATE_CAPTURE_SESSION') == '1'
                     else {'start_new_session': True})
            with subprocess.Popen(command, **scope, **options) as process:
                returncode = None
                try:
                    deadline = ProgressDeadline(name, seconds, steps)
                    while stop is None:
                        try:
                            returncode = process.wait(timeout=0.25)
                            return returncode
                        except subprocess.TimeoutExpired:
                            if stop is None:
                                deadline.check()
                finally:
                    if returncode != 0 or stop is not None:
                        try:
                            os.killpg(process.pid, signal.SIGKILL)
                        except ProcessLookupError:
                            pass
    finally:
        for signum, handler in previous.items():
            signal.signal(signum, handler)
        if stop is not None:
            signal.raise_signal(stop)
    raise InterruptedError(f'{name}: capture interrupted by {signal.Signals(stop).name}')
