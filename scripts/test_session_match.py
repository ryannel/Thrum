"""Exercise game selection and digest rejection through the match command."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("session_match.py")
CHILD_SHIM = Path(__file__).with_name("child_fixture_exec.sh").resolve()


@unittest.skipUnless(os.name == "posix", "the Mac program fixture uses an executable script")
class GameSelection(unittest.TestCase):
    def test_selects_the_requested_program_and_rejects_a_divergent_replica(self):
        with tempfile.TemporaryDirectory() as scratch:
            directory = Path(scratch)
            program = directory / "game-match"
            body = directory / "game-match.body"
            output = directory / "proof.json"
            program.symlink_to(CHILD_SHIM)
            body.write_text("""#!/usr/bin/env python3
import json
import sys
assert sys.argv[1:] == ["memory", "harsh", "2"]
world = {"tick": 2, "rule_set": "fe" * 32, "digests": [[1, "first"], [2, "second"]]}
print(json.dumps({"digest_interval": 1, "host": world, "players": [world]}))
""")
            command = [sys.executable, SCRIPT, "memory", "game", "--program", program,
                       "--profile", "harsh", "--ticks", "2", "--output", output]
            env = dict(os.environ, THRUM_CHILD_SHIM_BODY=str(body))
            subprocess.run(command, check=True, capture_output=True, text=True, env=env)
            proof = json.loads(output.read_text())
            self.assertEqual(proof["match"]["host"]["rule_set"], "fe" * 32)
            self.assertEqual(proof["program"], str(program.resolve()))

            output.unlink()
            body.write_text(body.read_text().replace(
                "[world]", "[dict(world, digests=[[1, 'first'], [2, 'different']])]"))
            rejected = subprocess.run(command, capture_output=True, text=True, env=env)
            self.assertNotEqual(rejected.returncode, 0)
            self.assertIn("replica did not match the host", rejected.stderr)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
