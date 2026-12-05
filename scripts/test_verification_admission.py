"""Broad checks share capacity without changing their command or accepting stale work."""

import fcntl
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest

import verification_admission as admission


class Admission(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.events = self.root.parent / (self.root.name + "-events")
        self.addCleanup(lambda: self.events.unlink(missing_ok=True))
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.env = {k: v for k, v in os.environ.items()
                    if not k.startswith(("THRUM_", "ORCHESTRATE_"))}
        self.env.update(EVENTS=str(self.events), THRUM_MERGE_VERIFY="1")
        self.script = Path(admission.__file__).resolve()

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root, stderr=subprocess.PIPE)

    def program(self, body=None):
        body = body or "event('begin'); time.sleep(.2); event('end')"
        (self.root / "dev").write_text(f'''#!{sys.executable}
import json, os, time
from pathlib import Path
def event(kind):
 with Path(os.environ['EVENTS']).open('a') as f:
  f.write(json.dumps([kind, time.monotonic(), os.getpid()])+'\\n')
{body}
''')
        (self.root / "dev").chmod(0o755)
        self.git("add", "dev")
        self.git("commit", "-qm", "fixture")

    def launch(self):
        process = subprocess.Popen([sys.executable, str(self.script), "check"], cwd=self.root, env=self.env,
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.addCleanup(lambda: process.poll() is None and (process.kill(), process.wait()))
        return process

    def wait(self, predicate):
        until = time.monotonic() + 10
        while not predicate():
            self.assertLess(time.monotonic(), until)
            time.sleep(.01)

    def rows(self):
        return [json.loads(line) for line in self.events.read_text().splitlines()] if self.events.exists() else []

    def test_two_broad_checks_execute_in_arrival_order_without_overlap(self):
        self.program()
        first = self.launch()
        self.wait(lambda: self.rows())
        second = self.launch()
        for process in (first, second):
            out, err = process.communicate(timeout=10)
            self.assertEqual(process.returncode, 0, (out, err))
        self.assertEqual([row[0] for row in self.rows()], ["begin", "end", "begin", "end"])
        ledger = self.root / ".git/orchestrate/verification-admission.jsonl"
        rows = [json.loads(line) for line in ledger.read_text().splitlines()]
        self.assertGreater(rows[1]["waiting_s"], .05)
        self.assertTrue(all(row["command"] == "THRUM_MERGE_VERIFY=1 ./dev check" for row in rows))

    def test_changed_checkout_while_waiting_is_unjudged(self):
        self.program()
        first = self.launch()
        self.wait(lambda: self.rows())
        second = self.launch()
        tickets = self.root / ".git/orchestrate/verification-admission"
        self.wait(lambda: list(tickets.glob("*.ticket")))
        (self.root / "new-input").write_text("changed")
        first.communicate(timeout=10)
        out, err = second.communicate(timeout=10)
        self.assertEqual(second.returncode, 75, (out, err))
        self.assertEqual([row[0] for row in self.rows()], ["begin", "end"])

    def test_nested_entry_validates_the_inherited_lease(self):
        self.program(f'''import subprocess, sys
assert subprocess.call([sys.executable, {str(self.script)!r}, '--owns'],
 pass_fds=(int(os.environ['THRUM_VERIFICATION_FD']),)) == 0
event('nested')''')
        process = self.launch()
        out, err = process.communicate(timeout=10)
        self.assertEqual(process.returncode, 0, (out, err))
        self.assertEqual(self.rows()[0][0], "nested")

    def test_published_ticket_is_already_leased(self):
        folder = self.root / "tickets"
        folder.mkdir()
        path = folder / "one.ticket"
        with admission.create_ticket(folder, path):
            self.assertEqual(admission.live_tickets(folder), [path])
        self.assertEqual(admission.live_tickets(folder), [])

    def test_detached_descendant_retains_capacity_after_driver_dies(self):
        child = "import time; time.sleep(.4)"
        self.program(f'''import subprocess, sys
subprocess.Popen([sys.executable, '-c', {child!r}], start_new_session=True,
 pass_fds=(int(os.environ['THRUM_VERIFICATION_FD']),))
event('begin'); time.sleep(.1); event('end')''')
        first = self.launch()
        self.wait(lambda: self.rows())
        began = self.rows()[0][1]
        first.kill()
        first.communicate(timeout=10)
        second = self.launch()
        out, err = second.communicate(timeout=10)
        self.assertEqual(second.returncode, 0, (out, err))
        starts = [row[1] for row in self.rows() if row[0] == "begin"]
        self.assertGreater(starts[1] - began, .35)


if __name__ == "__main__":
    unittest.main()
