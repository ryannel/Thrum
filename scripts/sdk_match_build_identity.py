#!/usr/bin/env python3
"""Prove two SDK collision builds negotiate over the real Mac carrier."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from sdk_outside_game import ROOT, process, wait_for
from rust_compiler import CHANNEL

SWEEP = "crates/thrum-sim2d/src/sweep.rs"
# The other build takes the normal at an entered segment from the place it touched, as every build did once. A segment's
# lower side then answers for its upper one.
FACE = "(radius == N::ZERO).then_some(normal)"
NO_FACE = "None"
TEST = "game::multiplayer::tests::build_identity::the_collision_build_is_part_of_negotiation"


def build(tree, target, binary):
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_BUILD_BUILD_DIR=str(target),
               CARGO_PROFILE_TEST_DEBUG="0", CARGO_PROFILE_DEV_DEBUG="0", CARGO_INCREMENTAL="0",
               RUSTC_WRAPPER="")
    output = subprocess.check_output(
        ["rustup", "run", CHANNEL, "cargo", "test", "--locked", "--offline",
         "-p", "thrum-engine", "--lib", "--features", "multiplayer,dev", "--no-run",
         "--message-format=json"], cwd=tree, env=env, text=True)
    (executable,) = [row["executable"] for row in map(json.loads, output.splitlines())
                     if row["reason"] == "compiler-artifact" and row.get("executable")]
    shutil.copyfile(executable, binary)
    binary.chmod(0o755)
    return [binary, "--exact", TEST, "--nocapture"]


def line(log, prefix):
    return next((row[len(prefix):] for row in log.read_text().splitlines()
                 if row.startswith(prefix)), None)


def join(binary, mode, ticket, log):
    completed = subprocess.run(binary, env=dict(os.environ, THRUM_MATCH_BUILD_PROBE=mode,
                                               THRUM_MATCH_BUILD_TICKET=ticket),
                               stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=30)
    log.write_text(completed.stdout)
    completed.check_returncode()
    return line(log, "build ").split()


def samples(log):
    return {int(tick): (int(seats), int(surface), digest)
            for record in log.read_text().splitlines() if record.startswith("sample ")
            for _, tick, seats, surface, digest in [record.split()]}


def verify(work, evidence):
    tree = work / "engine"
    subprocess.run(["git", "clone", "--quiet", "--shared", str(ROOT), str(tree)], check=True)
    target = work / "target"
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=tree, text=True).strip()
    stock = build(tree, target, work / "stock")
    sweep = (tree / SWEEP).read_text()
    assert sweep.count(FACE) == 1, f"{SWEEP} no longer reads {FACE} once: choose another change to its answers"
    (tree / SWEEP).write_text(sweep.replace(FACE, NO_FACE))
    alternate = build(tree, target, work / "alternate")
    host_log, denied_log, joined_log = (evidence / f"{name}.log" for name in
                                        ("collision-host", "collision-refused", "collision-matching"))
    host_log.unlink(missing_ok=True)
    with process(host_log, stock, tree, dict(os.environ, THRUM_MATCH_BUILD_PROBE="host")) as host_process:
        def announced():
            if host_process.poll() is not None:
                raise RuntimeError(f"collision host exited {host_process.returncode}: {host_log.read_text()}")
            return line(host_log, "Match ticket serve/")
        ticket = wait_for(announced, "collision host ticket", timeout=30)
        different = join(alternate, "refused", ticket, denied_log)
        assert line(denied_log, "refused ") == "RuleSet with no seat, baseline, or committed tick"
        assert set(row[0] for row in samples(host_log).values()) == {0}, "host seated the mismatched guest"
        matching = join(stock, "matching", ticket, joined_log)
        assert line(host_log, "build ").split() == matching
        assert matching[0] == different[0] and matching[1] != different[1], (matching, different)
        assert matching[2:4] == ["1", "-1"] and different[2:4] == ["-1", "-1"]
        assert matching[4] != different[4]
        host, peer = samples(host_log), samples(joined_log)
        common = sorted(host.keys() & peer.keys())
        assert len(peer) == 20 and len(common) >= 12
        assert all(host[tick] == peer[tick] for tick in common)
    proof = (f"Candidate {revision}\nRules {matching[0]}\nStock build {matching[1]}\nOther build {different[1]}\n"
             f"Downward normal {matching[2]} vs {different[2]}, upward control {matching[3]} for both.\n"
             f"Solo digest {matching[4]} vs {different[4]}. Other build received Refusal::RuleSet "
             "with no seat, baseline or tick.\n"
             f"Matching guest advanced through {len(common)} common confirmed ticks "
             f"({common[0]} to {common[-1]}) with equal digests and surface reads.\n")
    (evidence / "collision-build-proof.txt").write_text(proof)
    print(proof, end="")


def main():
    scratch = ROOT / "tmp" / "wp5-build-identity"
    scratch.mkdir(parents=True, exist_ok=True)
    evidence = ROOT / ".orchestrate" / "evidence" / "GAME-SDK" / "WP5" / "build-admission"
    evidence.mkdir(parents=True, exist_ok=True)
    (evidence / "collision-build-proof.txt").unlink(missing_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch) as work:
        verify(Path(work), evidence)


if __name__ == "__main__":
    main()
