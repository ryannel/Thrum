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


class SideBySide(unittest.TestSuite):
    def run(self, result, debug=False):
        tests = list(each(self))
        if not tests:
            return result
        # A suite that was started by its own path is `__main__` here and has its file's name in a worker.
        file = Path(sys.modules[type(tests[0]).__module__].__file__).resolve()
        with ProcessPoolExecutor(min(WORKERS, len(tests)), multiprocessing.get_context("spawn"), begin,
                                 (str(file.parent),)) as workers:
            asked = {workers.submit(one, file.stem, type(test).__name__, test._testMethodName): test
                     for test in tests}
            for answer in as_completed(asked):
                test = asked[answer]
                result.startTest(test)
                try:
                    kind, said = answer.result()
                except Exception as error:  # noqa: BLE001 - one worker that dies takes every test after it along
                    kind, said = "errors", f"its worker ended: {error!r}"
                if kind == "passed":
                    result.addSuccess(test)
                elif kind == "skipped":
                    result.addSkip(test, said)
                elif kind == "unexpectedSuccesses":
                    result.addUnexpectedSuccess(test)
                else:
                    # The trace was made where the test ran.
                    rows = getattr(result, kind)
                    rows.append((test, said))
                    stream = getattr(result, "stream", None) or io.StringIO()
                    if getattr(result, "showAll", False):
                        stream.writeln(kind)
                    elif getattr(result, "dots", False):
                        stream.write("F" if kind == "failures" else "E" if kind == "errors" else "x")
                        stream.flush()
                result.stopTest(test)
        return result


def of(tests):
    """The tests of a suite, to run side by side, or as they are inside a worker or where one is chosen."""
    if os.environ.get(INSIDE) or sum(1 for _ in each(tests)) < 2:
        return tests
    return SideBySide(each(tests))
