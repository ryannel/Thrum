"""Bound fixed capture stalls using the files the capture already writes."""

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
