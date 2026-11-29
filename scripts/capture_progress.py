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
    # The T2 wrapper owns an engine and can also own a load sampler. Reap the
    # wrapper and stop its whole process group if it fails or is interrupted.
    with subprocess.Popen(command, start_new_session=True, **options) as process:
        returncode = None
        try:
            deadline = ProgressDeadline(name, seconds, steps)
            while True:
                try:
                    returncode = process.wait(timeout=0.25)
                    return returncode
                except subprocess.TimeoutExpired:
                    deadline.check()
        finally:
            if returncode != 0:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
