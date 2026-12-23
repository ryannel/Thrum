"""Submitted depth and query controls paired with the surveyed counter replay."""
from collections import Counter
import hashlib
from pathlib import Path
import re
import subprocess

from valley_replay import require

GUARDS = ("submitted_depth_tracks_running_water_in_calm",
          "submitted_calm_surface_and_mailbox_follow_the_current")
RECIPES = (("portable", "portable", "Portable"), ("apple-tile", "native", "AppleTile"))


def check_output(text, recipe):
    """Require both hardware checks, including controls for the offscreen mailbox."""
    rows = re.findall(r"water guard (\w+) (\w+) (\w+)$", text, flags=re.MULTILINE)
    expect = {("depth", recipe, "Full"): 1, ("depth", recipe, "Play"): 1,
              ("query", recipe, "Full"): 3, ("query", recipe, "Play"): 1}
    require(Counter(rows) == expect and "test result: ok. 2 passed; 0 failed; 0 ignored;" in text,
            f"missing or incorrect {recipe} depth or query guard")


def record(directory, program, config, root):
    records = []
    digest = hashlib.sha256(Path(program).read_bytes()).hexdigest()
    for setting, water, actual in RECIPES:
        env = dict(config, THRUM_REQUIRE_GPU="1", THRUM_RECIPE=setting, THRUM_WATER_RECIPE=water)
        result = subprocess.run([program, "--nocapture", "--exact", "--test-threads=1",
                                 *(f"flow_bands_gpu::{name}" for name in GUARDS)],
                                cwd=root / "examples/water", env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT)
        output = result.stdout
        (directory / (setting + ".log")).write_bytes(output)
        print(output.decode())
        result.check_returncode()
        check_output(output.decode(), actual)
        records.append(dict(name=setting, digest=hashlib.sha256(output).hexdigest()))
    return dict(binary=digest, cases=list(GUARDS), runs=records)


def verify(directory, record):
    require(record["cases"] == list(GUARDS) and re.fullmatch("[0-9a-f]{64}", record["binary"]),
            "device guard binary or case selection")
    require([r["name"] for r in record["runs"]] == [t[0] for t in RECIPES], "device guard recipes")
    for row, (setting, _, actual) in zip(record["runs"], RECIPES, strict=True):
        output = (directory / (setting + ".log")).read_bytes()
        require(hashlib.sha256(output).hexdigest() == row["digest"], "changed device guard output")
        check_output(output.decode(), actual)
        print(actual, "submitted depth and query guards passed at Full and Play")
