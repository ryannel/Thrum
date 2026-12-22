#!/usr/bin/env python3
"""Verify that foreground engine actions complete while a bake worker is stopped, killed, or out of scratch.

Usage:
    python3 scripts/bake_isolation.py foreground --target mac-metal [--record <dir>]

Run under the repository's `gpu` lock because the headless game reload and offscreen T2 capture
open a Metal device.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
ACTION_TIMEOUT_S = 90
REQUESTER_TIMEOUT_S = 15
FRAME_BYTES_1080P = 1920 * 1080 * 4


def run_checked(
    cmd: list[str],
    *,
    env: dict[str, str] | None = None,
    timeout: float = ACTION_TIMEOUT_S,
    capture_binary_stdout: bool = False,
) -> tuple[subprocess.CompletedProcess[bytes] | subprocess.CompletedProcess[str], float]:
    start = time.monotonic()
    if capture_binary_stdout:
        proc = subprocess.run(
            cmd,
            cwd=ROOT,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout,
            check=False,
        )
    else:
        proc = subprocess.run(
            cmd,
            cwd=ROOT,
            env=env,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout,
            check=False,
        )
    elapsed_ms = round((time.monotonic() - start) * 1000.0, 2)
    if proc.returncode != 0:
        stderr = (
            proc.stderr.decode("utf-8", errors="replace")
            if isinstance(proc.stderr, bytes)
            else proc.stderr
        )
        stdout = (
            f"<{len(proc.stdout)} bytes>"
            if isinstance(proc.stdout, bytes)
            else proc.stdout
        )
        raise RuntimeError(
            f"command failed (exit {proc.returncode}): {' '.join(cmd)}\n"
            f"stdout: {stdout}\nstderr: {stderr}"
        )
    return proc, elapsed_ms


def build_binaries() -> dict[str, Path]:
    """Build the worker, cooker, v1-game proving binary, and headless reload test binary."""
    proc, _ = run_checked(
        [
            "cargo",
            "build",
            "--locked",
            "--offline",
            "-p",
            "thrum-lightbake",
            "--bin",
            "thrum-lightbake-worker",
            "-p",
            "thrum-cook",
            "--bin",
            "thrum-cook",
            "-p",
            "v1-game",
            "--features",
            "proving",
            "--bin",
            "v1-game",
            "--message-format=json",
        ],
        timeout=600,
    )
    bins: dict[str, Path] = {}
    assert isinstance(proc.stdout, str)
    for line in proc.stdout.splitlines():
        if not line.startswith("{"):
            continue
        msg = json.loads(line)
        if msg.get("reason") == "compiler-artifact" and msg.get("executable"):
            name = msg["target"]["name"]
            if name in ("thrum-lightbake-worker", "thrum-cook", "v1-game"):
                bins[name] = Path(msg["executable"])

    proc_test, _ = run_checked(
        [
            "cargo",
            "test",
            "--locked",
            "--offline",
            "-p",
            "v1-game",
            "--test",
            "cooked_assets_gpu",
            "--no-run",
            "--message-format=json",
        ],
        timeout=600,
    )
    assert isinstance(proc_test.stdout, str)
    for line in proc_test.stdout.splitlines():
        if not line.startswith("{"):
            continue
        msg = json.loads(line)
        if (
            msg.get("reason") == "compiler-artifact"
            and msg.get("executable")
            and msg["target"]["name"] == "cooked_assets_gpu"
        ):
            bins["cooked_assets_gpu"] = Path(msg["executable"])

    missing = [
        k
        for k in ("thrum-lightbake-worker", "thrum-cook", "v1-game", "cooked_assets_gpu")
        if k not in bins
    ]
    if missing:
        raise RuntimeError(f"failed to locate compiled executables: {missing}")
    return bins


def request_controlled_bake(
    worker_bin: Path,
    bake_store: Path,
    scene_id: str,
    mode: str,
    *,
    extra_args: list[str] | None = None,
) -> tuple[dict[str, object], float]:
    cmd = [
        str(worker_bin),
        "request-controlled",
        "--store",
        str(bake_store),
        "--scene",
        scene_id,
        "--mode",
        mode,
    ]
    if extra_args:
        cmd.extend(extra_args)
    proc, elapsed_ms = run_checked(cmd, timeout=REQUESTER_TIMEOUT_S)
    assert isinstance(proc.stdout, str)
    job_ref = json.loads(proc.stdout.strip())
    return job_ref, elapsed_ms


def query_status(worker_bin: Path, bake_store: Path, job_ref: dict[str, object]) -> dict[str, object]:
    cmd = [
        str(worker_bin),
        "status",
        "--store",
        str(bake_store),
        "--job",
        str(job_ref["job_id"]),
        "--scene",
        str(job_ref["scene_id"]),
        "--revision",
        str(job_ref["lighting_revision"]),
    ]
    if job_ref.get("worker_pid") is not None:
        cmd.extend(["--pid", str(job_ref["worker_pid"])])
    proc, _ = run_checked(cmd, timeout=REQUESTER_TIMEOUT_S)
    assert isinstance(proc.stdout, str)
    return json.loads(proc.stdout.strip())


def wait_for_pid_state(pid: int, expected_char: str, timeout_s: float = 5.0) -> str:
    deadline = time.monotonic() + timeout_s
    last_state = ""
    while time.monotonic() < deadline:
        proc = subprocess.run(
            ["ps", "-o", "state=", "-p", str(pid)],
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
        )
        last_state = proc.stdout.strip()
        if expected_char in last_state:
            return last_state
        time.sleep(0.02)
    raise RuntimeError(
        f"worker pid {pid} did not enter state '{expected_char}' within {timeout_s}s (last: {last_state!r})"
    )


def wait_for_pid_gone(pid: int, timeout_s: float = 5.0) -> None:
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.02)
    raise RuntimeError(f"worker pid {pid} still alive after {timeout_s}s")


def run_ordinary_cook(cook_bin: Path, work_dir: Path) -> dict[str, object]:
    source = work_dir / "cook-source"
    store = work_dir / "cook-store"
    _, demo_ms = run_checked([str(cook_bin), "demo", str(source)])
    cook_proc, cook_ms = run_checked(
        [str(cook_bin), "cook", str(source), str(store), "--json"]
    )
    assert isinstance(cook_proc.stdout, str)
    cook_report = json.loads(cook_proc.stdout.strip())
    if cook_report.get("status") != "success":
        raise RuntimeError(f"ordinary cook failed: {cook_report}")
    pub_proc, pub_ms = run_checked([str(cook_bin), "read-publication", str(store)])
    assert isinstance(pub_proc.stdout, str)
    return {
        "demo_ms": demo_ms,
        "cook_ms": cook_ms,
        "read_publication_ms": pub_ms,
        "generation": cook_report["published"]["generation"],
        "publication": pub_proc.stdout.strip(),
    }


def run_headless_game_reload(test_bin: Path) -> dict[str, object]:
    _, elapsed_ms = run_checked(
        [
            str(test_bin),
            "--exact",
            "cooked_edits_become_visible_in_the_game_with_its_lighting",
            "--nocapture",
        ]
    )
    return {
        "test": "cooked_edits_become_visible_in_the_game_with_its_lighting",
        "elapsed_ms": elapsed_ms,
    }


def run_offscreen_t2_capture(v1_bin: Path, work_dir: Path) -> dict[str, object]:
    out_dir = work_dir / "t2-capture"
    env = dict(os.environ)
    env["THRUM_CAPTURE_SCENE"] = str(out_dir)
    env["THRUM_SCENE"] = "sprites"
    env["THRUM_CAPTURE_MOTION_FRAMES"] = "1"
    proc, elapsed_ms = run_checked(
        [str(v1_bin)],
        env=env,
        capture_binary_stdout=True,
    )
    assert isinstance(proc.stdout, bytes)
    if len(proc.stdout) < FRAME_BYTES_1080P:
        raise RuntimeError(
            f"offscreen T2 capture returned {len(proc.stdout)} bytes, expected at least {FRAME_BYTES_1080P}"
        )
    frames_log = out_dir / "frames.jsonl"
    if not frames_log.is_file():
        raise RuntimeError(f"offscreen T2 capture did not write {frames_log}")
    lines = [json.loads(line) for line in frames_log.read_text().splitlines() if line.strip()]
    if len(lines) < 2:
        raise RuntimeError(f"expected header + 1 frame record in {frames_log}, got {len(lines)}")
    header = lines[0]
    if header.get("display_presented") is not False:
        raise RuntimeError(f"expected offscreen T2 capture (display_presented=false), got {header}")
    return {
        "elapsed_ms": elapsed_ms,
        "frame_bytes": len(proc.stdout),
        "records": len(lines) - 1,
        "extent": header.get("extent"),
    }


def wait_for_worker_pid(bake_store: Path, job_id: str, timeout_s: float = 5.0) -> int:
    pid_file = bake_store / "jobs" / job_id / "worker.pid"
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if pid_file.is_file():
            text = pid_file.read_text().strip()
            if text.isdigit():
                return int(text)
        time.sleep(0.02)
    raise RuntimeError(f"worker for {job_id} did not write {pid_file} within {timeout_s}s")


def run_scenario(scenario: str, bins: dict[str, Path]) -> dict[str, object]:
    work_dir = Path(tempfile.mkdtemp(prefix=f"thrum-bake-isolation-{scenario}-"))
    bake_store = work_dir / "bake-store"
    worker_pid: int | None = None
    supervisor_pid: int | None = None
    try:
        scene_id = f"isolation-{scenario}"
        if scenario == "stopped":
            job_ref, requester_ms = request_controlled_bake(
                bins["thrum-lightbake-worker"], bake_store, scene_id, "stall"
            )
            supervisor_pid = int(job_ref["worker_pid"])  # type: ignore[arg-type]
            worker_pid = wait_for_worker_pid(bake_store, str(job_ref["job_id"]))
            # Let the worker write its initial status before freezing it with SIGSTOP.
            time.sleep(0.1)
            os.kill(worker_pid, signal.SIGSTOP)
            ps_state = wait_for_pid_state(worker_pid, "T")
            # Confirm a second requester process also exits immediately while worker 1 is SIGSTOPped.
            _, second_requester_ms = request_controlled_bake(
                bins["thrum-lightbake-worker"],
                bake_store,
                scene_id,
                "complete",
                extra_args=["--chunks", "1"],
            )
            worker_observation: dict[str, object] = {
                "worker_pid": worker_pid,
                "supervisor_pid": supervisor_pid,
                "ps_state": ps_state,
                "second_requester_exit_ms": second_requester_ms,
            }
        elif scenario == "killed":
            job_ref, requester_ms = request_controlled_bake(
                bins["thrum-lightbake-worker"], bake_store, scene_id, "stall"
            )
            supervisor_pid = int(job_ref["worker_pid"])  # type: ignore[arg-type]
            worker_pid = wait_for_worker_pid(bake_store, str(job_ref["job_id"]))
            time.sleep(0.05)
            os.kill(worker_pid, signal.SIGKILL)
            wait_for_pid_gone(worker_pid)
            deadline = time.monotonic() + 5.0
            status: dict[str, object] = {}
            while time.monotonic() < deadline:
                status = query_status(bins["thrum-lightbake-worker"], bake_store, job_ref)
                if status.get("state") != "Running":
                    break
                time.sleep(0.03)
            if status.get("state") != "Failed":
                raise RuntimeError(f"killed worker status must be Failed, got {status}")
            expected_reason = {"WorkerCrashed": {"exit": {"Signal": int(signal.SIGKILL)}}}
            if status.get("failure_reason") != expected_reason:
                raise RuntimeError(
                    f"killed worker must report Signal({int(signal.SIGKILL)}), got {status}"
                )
            _, post_requester_ms = request_controlled_bake(
                bins["thrum-lightbake-worker"],
                bake_store,
                f"{scene_id}-after",
                "complete",
                extra_args=["--chunks", "1"],
            )
            worker_pid = None
            supervisor_pid = None
            worker_observation = {
                "status": status["state"],
                "failure_reason": status["failure_reason"],
                "post_failure_requester_exit_ms": post_requester_ms,
            }
        elif scenario == "scratch_exhausted":
            job_ref, requester_ms = request_controlled_bake(
                bins["thrum-lightbake-worker"],
                bake_store,
                scene_id,
                "exceed-scratch",
                extra_args=["--allowance", "10000", "--chunk", "4096", "--chunks", "6"],
            )
            deadline = time.monotonic() + 10.0
            status = {}
            while time.monotonic() < deadline:
                status = query_status(bins["thrum-lightbake-worker"], bake_store, job_ref)
                if status.get("state") != "Running":
                    break
                time.sleep(0.03)
            if status.get("state") != "Failed":
                raise RuntimeError(f"scratch-exhausted worker must fail, got {status}")
            reason = status.get("failure_reason")
            if not isinstance(reason, dict) or "ScratchAllowanceExceeded" not in reason:
                raise RuntimeError(f"expected ScratchAllowanceExceeded, got {status}")
            _, post_requester_ms = request_controlled_bake(
                bins["thrum-lightbake-worker"],
                bake_store,
                f"{scene_id}-after",
                "complete",
                extra_args=["--chunks", "1"],
            )
            worker_observation = {
                "status": status["state"],
                "failure_reason": reason,
                "scratch_bytes_peak": status.get("scratch_bytes_peak"),
                "post_failure_requester_exit_ms": post_requester_ms,
            }
        else:
            raise ValueError(f"unknown scenario: {scenario}")

        cook = run_ordinary_cook(bins["thrum-cook"], work_dir)
        game_reload = run_headless_game_reload(bins["cooked_assets_gpu"])
        t2_capture = run_offscreen_t2_capture(bins["v1-game"], work_dir)

        if scenario == "stopped":
            assert worker_pid is not None
            still_stopped = wait_for_pid_state(worker_pid, "T", timeout_s=1.0)
            worker_observation["ps_state_after_actions"] = still_stopped

        return {
            "scenario": scenario,
            "requester_exit_ms": requester_ms,
            "worker": worker_observation,
            "ordinary_cook": cook,
            "headless_game_reload": game_reload,
            "offscreen_t2_capture": t2_capture,
        }
    finally:
        for pid in (worker_pid, supervisor_pid):
            if pid is not None:
                try:
                    os.kill(pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                try:
                    wait_for_pid_gone(pid, timeout_s=2.0)
                except RuntimeError:
                    pass
        shutil.rmtree(work_dir, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    fg = subparsers.add_parser("foreground", help="Run foreground isolation checks")
    fg.add_argument("--target", required=True, choices=["mac-metal"])
    fg.add_argument("--record", type=Path, default=None, help="Optional directory to save JSON report")
    args = parser.parse_args()

    if args.command == "foreground":
        bins = build_binaries()
        results = [
            run_scenario(name, bins)
            for name in ("stopped", "killed", "scratch_exhausted")
        ]
        report = {
            "target": args.target,
            "scenarios": results,
            "passed": True,
        }
        payload = json.dumps(report, indent=2)
        if args.record is not None:
            args.record.mkdir(parents=True, exist_ok=True)
            (args.record / "isolation-report.json").write_text(payload + "\n")
        print(payload)
        return 0
    return 1


if __name__ == "__main__":
    sys.exit(main())
