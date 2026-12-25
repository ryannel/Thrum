"""Runs the tests of one suite in a few processes at a time, for a suite that waits far longer than it computes.

    def load_tests(loader, tests, pattern):
        return side_by_side.of(tests)

Every test then runs in a worker of its own turn, in that process's main thread. So a test may set a signal's
handler or the environment, but shares nothing with another: a class with `setUpClass` gets it once for each test.
"""
from concurrent.futures import ProcessPoolExecutor, as_completed
import importlib
import io
import multiprocessing
import os
from pathlib import Path
import sys
import unittest

# More than there are cores, because the tests wait.
WORKERS = 12
# Set in a worker, whose own loader must find the tests themselves.
INSIDE = "THRUM_TEST_WORKER"


def each(tests):
    for test in tests:
        if isinstance(test, unittest.TestSuite):
            yield from each(test)
        else:
            yield test


def begin(folder):
    os.environ[INSIDE] = "1"
    sys.path.insert(0, folder)


def one(module, case, method):
    """Run one test, and answer what it said: how it ended, the trace or the reason, and what it printed."""
    test = getattr(importlib.import_module(module), case)(method)
    result = unittest.TestResult()
    result.buffer = True
    unittest.TestSuite([test]).run(result)
    for kind in ("errors", "failures", "expectedFailures", "skipped"):
        if rows := getattr(result, kind):
            return kind, rows[0][1]
    return ("unexpectedSuccesses" if result.unexpectedSuccesses else "passed"), ""


def answered(asked, workers):
    """How each test ended and what it said, as its worker answers."""
    waiting = {workers.submit(one, *test): test for test in asked}
    for answer in as_completed(waiting):
        try:
            yield waiting[answer], *answer.result()
        except Exception as error:  # noqa: BLE001 - one worker that dies takes every test after it along
            yield waiting[answer], "errors", f"its worker ended: {error!r}"


class SideBySide(unittest.TestSuite):
    def run(self, result, debug=False):
        tests = list(each(self))
        if not tests:
            return result
        # A suite that was started by its own path is `__main__` here and has its file's name in a worker.
        file = Path(sys.modules[type(tests[0]).__module__].__file__).resolve()
        asked = {(file.stem, type(test).__name__, test._testMethodName): test for test in tests}

        def workers(count):
            return ProcessPoolExecutor(count, multiprocessing.get_context("spawn"), begin, (str(file.parent),))

        fell = []
        with workers(min(WORKERS, len(tests))) as beside:
            for name, kind, said in answered(asked, beside):
                if kind in ("failures", "errors"):
                    fell.append(name)
                else:
                    self.report(result, asked[name], kind, said)
        # What fell while others were running may only have been late, so what it does by itself counts.
        for name in fell:
            with workers(1) as alone:
                for _, kind, said in answered([name], alone):
                    self.report(result, asked[name], kind, said)
                    if kind == "passed":
                        print(f"\n{asked[name]} failed beside the others and passed by itself", file=sys.stderr)
        return result

    def report(self, result, test, kind, said):
        result.startTest(test)
        if kind == "passed":
            result.addSuccess(test)
        elif kind == "skipped":
            result.addSkip(test, said)
        elif kind == "unexpectedSuccesses":
            result.addUnexpectedSuccess(test)
        else:
            # The trace was made where the test ran.
            getattr(result, kind).append((test, said))
            stream = getattr(result, "stream", None) or io.StringIO()
            if getattr(result, "showAll", False):
                stream.writeln(kind)
            elif getattr(result, "dots", False):
                stream.write("F" if kind == "failures" else "E" if kind == "errors" else "x")
                stream.flush()
        result.stopTest(test)


def of(tests):
    """The tests of a suite, to run side by side, or as they are inside a worker or where one is chosen."""
    if os.environ.get(INSIDE) or sum(1 for _ in each(tests)) < 2:
        return tests
    return SideBySide(each(tests))
