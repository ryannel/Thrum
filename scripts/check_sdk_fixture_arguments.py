#!/usr/bin/env python3
"""Check SDK fixture diagnostics and rustc launch arguments in a crowded Cargo build tree."""

import json
import os
from pathlib import Path
import platform
import subprocess
import tempfile

from sdk_release_name import sdk_package_name
from rust_compiler import CHANNEL

ROOT = Path(__file__).resolve().parents[1]
STALE_UNITS = 6_363
CASES = (
    "level_content::refuses_raw_float_fields",
    "mistakes::compiler_names_forbidden_world_fields_and_missing_first_default",
    "mistakes_input::compile_time_input_mistakes_name_the_cause_and_repair",
    "mistakes_prefabs::required_input_is_a_compile_error",
    "mistakes_prefabs::other_spawn_overrides_do_not_satisfy_required_inputs",
    "numbers::a_float_literal_alone_cannot_initialize_a_num",
)

# The test's RUSTC override sees the OS arguments before rustc expands response
# files. Replace the wrapper with the real compiler to preserve its stdin and
# the diagnostics and exit status that the fixture checks.
RUSTC_PROBE = """#!/usr/bin/env python3
import json
import os
import sys

with open(os.environ["SDK_FIXTURE_ARGV_LOG"], "a", encoding="utf-8") as log:
    print(json.dumps(sys.argv[1:]), file=log)
compiler = os.environ["SDK_FIXTURE_REAL_RUSTC"]
os.execv(compiler, [compiler, *sys.argv[1:]])
"""


def build_test(scratch, rustc):
    command = ["rustup", "run", CHANNEL, "cargo", "test", "--offline", "--locked",
               "-p", sdk_package_name(), "--no-default-features", "--test", "it",
               "--no-run", "--message-format=json"]
    messages = subprocess.check_output(
        command, cwd=ROOT, text=True,
        env=dict(os.environ, RUSTC=str(rustc), RUSTC_WRAPPER="", RUSTC_WORKSPACE_WRAPPER="",
                 CARGO_INCREMENTAL="0", CARGO_TARGET_DIR=str(scratch / "target"),
                 CARGO_BUILD_BUILD_DIR=str(scratch / "intermediates")),
    )
    binary, = (
        Path(message["executable"]).resolve() for line in messages.splitlines()
        if (message := json.loads(line)).get("executable")
        and message["target"]["name"] == "it" and message["profile"]["test"]
    )
    # Match the layout the fixtures discover from current_exe().
    out, _, package, build = binary.parents[:4]
    if (out.name != "out" or package.name != sdk_package_name() or build.name != "build"
            or not build.is_relative_to(scratch)):
        raise RuntimeError(f"expected a test-owned per-unit Cargo build tree, got {binary}")
    return binary, build


def argument_size(arguments):
    return sum(len(os.fsencode(argument)) + 1 for argument in arguments)


def normalized_arguments(arguments):
    return [
        "@<response-file>" if argument.startswith("@") else
        "<fixture-output>" if index > 0 and arguments[index - 1] == "-o" else
        argument
        for index, argument in enumerate(arguments)
    ]


def record_launches(binary, env, log, label):
    runs = {}
    for case in CASES:
        log.unlink(missing_ok=True)
        result = subprocess.run(
            [binary, "--exact", case], cwd=ROOT / "crates/thrum", env=env,
            text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        )
        if result.returncode or "1 passed; 0 failed" not in result.stdout:
            raise RuntimeError(f"{label}: {case} failed\n{result.stdout}")
        if not log.is_file():
            raise RuntimeError(f"{label}: {case} did not launch rustc")
        launches = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()]
        runs[case] = [normalized_arguments(arguments) for arguments in launches]
        raw_sizes = [argument_size(arguments) for arguments in launches]
        normalized_sizes = [(len(arguments), argument_size(arguments)) for arguments in runs[case]]
        print(f"{label}: {case} passed, {len(launches)} launches, "
              f"raw argument bytes {raw_sizes}, normalized (count, bytes) {normalized_sizes}",
              flush=True)
    return runs


def main():
    rustc = Path(subprocess.check_output(
        ["rustup", "which", "--toolchain", CHANNEL, "rustc"], text=True).strip())
    print(platform.platform(), flush=True)
    subprocess.run([rustc, "--version"], check=True)

    scratch_root = ROOT / "tmp" / "sdk-fixture-arguments"
    scratch_root.mkdir(parents=True, exist_ok=True)
    # A space in the path also exercises rustc's literal response-file lines.
    with tempfile.TemporaryDirectory(prefix="cargo tree ", dir=scratch_root) as directory:
        scratch = Path(directory)
        binary, build = build_test(scratch, rustc)
        probe = scratch / "rustc-probe"
        probe.write_text(RUSTC_PROBE, encoding="utf-8")
        probe.chmod(0o700)
        log = scratch / "rustc-argv.jsonl"
        env = dict(os.environ, RUSTC=str(probe), TMPDIR=str(scratch),
                   SDK_FIXTURE_REAL_RUSTC=str(rustc), SDK_FIXTURE_ARGV_LOG=str(log))

        before = record_launches(binary, env, log, "before")
        for index in range(STALE_UNITS):
            (build / f"sdk-fixture-stale-{index // 64:03}" / f"{index:016x}" / "out").mkdir(parents=True)
        after = record_launches(binary, env, log, "after")

        for case in CASES:
            if before[case] != after[case]:
                raise RuntimeError(f"{case}: rustc launch arguments changed with {STALE_UNITS:,} stale units")
        print(f"All {len(CASES)} diagnostic tests passed with {STALE_UNITS:,} added stale units. "
              f"Normalized OS arguments matched for all {sum(map(len, after.values()))} rustc launches.")


if __name__ == "__main__":
    main()
