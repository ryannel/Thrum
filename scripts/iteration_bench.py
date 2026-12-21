#!/usr/bin/env python3
"""Iteration-speed benchmark driver for BENCHMARKS WP1.

Exercises only the public `thrum` and `thrum mcp` interfaces on projects created from
the 2D template in isolated scratch folders. Measures outer elapsed wait on one monotonic
clock from the real start action (`thrum new`, completed file save on disk, or loop
invocation) to the verified submitted `picture`, structured diagnostic reply, or playable
export, reading inner promotion spans strictly from the stamps the public tool reports.

No figure in the emitted record or report is a target, budget, or pass mark.
"""

from __future__ import annotations

import argparse
import base64
import ctypes
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parent.parent
DEFAULT_EVIDENCE_ROOT = REPO / ".orchestrate" / "evidence" / "BENCHMARKS" / "WP1"
SCENE_NAME = "2d-starter"

UNMEASURED_COLD_REASON = (
    "thrum new through thrum mcp start emits no separate inner stage stamps on this path"
)
UNMEASURED_SAVE_REASON = (
    "outer timer starts when the file save closes on disk; disk write itself is not stamped by the tool"
)
UNMEASURED_WATCHER_REASON = (
    "explicit thrum mcp reload does not emit a separate filesystem watcher stamp"
)
UNMEASURED_SUBMISSION_REASON = (
    "thrum mcp picture does not emit an internal render-to-submission stamp separate from outer total_ms"
)


def git_rev_head() -> str:
    return subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=REPO, text=True
    ).strip()


def make_solid_png(width: int, height: int, rgba: tuple[int, int, int, int]) -> bytes:
    """Encode a valid RGBA PNG using only Python stdlib."""
    r, g, b, a = rgba
    row = b"\x00" + bytes([r, g, b, a]) * width
    raw = row * height

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, level=6))
        + chunk(b"IEND", b"")
    )


_LIBPROC = None
_PROC_PIDTASKALLINFO = 2
_PROC_TASKALLINFO_SIZE = 232
_PBI_PPID_OFFSET = 16
_PTI_NUMRUNNING_OFFSET = 224


def _load_libproc() -> Any:
    global _LIBPROC
    if _LIBPROC is None:
        lib = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
        lib.proc_listallpids.argtypes = [ctypes.c_void_p, ctypes.c_int]
        lib.proc_listallpids.restype = ctypes.c_int
        lib.proc_pidinfo.argtypes = [
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_uint64,
            ctypes.c_void_p,
            ctypes.c_int,
        ]
        lib.proc_pidinfo.restype = ctypes.c_int
        _LIBPROC = lib
    return _LIBPROC


def sample_outside_runnable_threads(own_pid: int) -> int:
    """Count runnable threads outside `own_pid` and its descendants using macOS libproc.

    Matches GATE-TIME's definition in `tools/xtask/src/merge_retry.rs`: enumerates readable
    processes via `proc_listallpids` and reads `pbsd.pbi_ppid` and `ptinfo.pti_numrunning`
    from `proc_pidinfo(PROC_PIDTASKALLINFO)` without spawning subprocesses.
    """
    lib = _load_libproc()
    count = lib.proc_listallpids(None, 0)
    if count <= 0:
        return 0
    capacity = count + 64
    pids_buf = (ctypes.c_int * capacity)()
    written = lib.proc_listallpids(
        ctypes.byref(pids_buf), capacity * ctypes.sizeof(ctypes.c_int)
    )
    if written <= 0:
        return 0

    info_buf = ctypes.create_string_buffer(_PROC_TASKALLINFO_SIZE)
    parents: dict[int, int] = {}
    runnable_by_pid: dict[int, int] = {}
    for idx in range(min(written, capacity)):
        pid = int(pids_buf[idx])
        if pid <= 0:
            continue
        read = lib.proc_pidinfo(
            pid, _PROC_PIDTASKALLINFO, 0, info_buf, _PROC_TASKALLINFO_SIZE
        )
        if read == _PROC_TASKALLINFO_SIZE:
            raw = info_buf.raw
            ppid = struct.unpack_from("<I", raw, _PBI_PPID_OFFSET)[0]
            numrunning = struct.unpack_from("<i", raw, _PTI_NUMRUNNING_OFFSET)[0]
            parents[pid] = ppid
            if numrunning > 0:
                runnable_by_pid[pid] = numrunning

    def is_descendant_of_own(pid: int) -> bool:
        cur = pid
        seen = 0
        limit = len(parents) + 1
        while seen < limit:
            if cur == own_pid:
                return True
            parent = parents.get(cur)
            if parent is None or parent == cur:
                return False
            cur = parent
            seen += 1
        return False

    return sum(
        runnable
        for pid, runnable in runnable_by_pid.items()
        if not is_descendant_of_own(pid)
    )


class LoadSampler:
    """Background sampler for GATE-TIME's runnable-threads load measure during one observation."""

    def __init__(self, interval_s: float = 0.25) -> None:
        self._interval_s = interval_s
        self._own_pid = os.getpid()
        self._processors = os.cpu_count() or 1
        self._samples: list[int] = []
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run, daemon=True)

    def start(self) -> None:
        self._samples.append(sample_outside_runnable_threads(self._own_pid))
        self._thread.start()

    def _run(self) -> None:
        while not self._stop.wait(self._interval_s):
            self._samples.append(sample_outside_runnable_threads(self._own_pid))

    def finish(self) -> dict[str, Any]:
        self._stop.set()
        self._thread.join(timeout=2.0)
        if not self._samples:
            self._samples.append(sample_outside_runnable_threads(self._own_pid))
        mean_runnable = sum(self._samples) / len(self._samples)
        try:
            load_1m = os.getloadavg()[0]
        except OSError:
            load_1m = None
        return {
            "runnable_threads": round(mean_runnable, 3),
            "processors": self._processors,
            "samples": len(self._samples),
            "load_avg_1m": round(load_1m, 3) if load_1m is not None else None,
        }


def clean_scratch_env() -> dict[str, str]:
    """Environment for scratch game commands with no inherited workspace CARGO_TARGET_DIR."""
    env = dict(os.environ)
    env.pop("CARGO_TARGET_DIR", None)
    return env


def atomic_write_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.tmp-{os.getpid()}")
    with tmp.open("wb") as handle:
        handle.write(data)
        handle.flush()
        os.fsync(handle.fileno())
    os.replace(tmp, path)


def atomic_write_text(path: Path, text: str) -> None:
    atomic_write_bytes(path, text.encode("utf-8"))


class McpClient:
    """Minimal JSON-RPC client speaking to `thrum mcp` over stdio."""

    def __init__(self, thrum_bin: Path, game_dir: Path, log_path: Path) -> None:
        self._next_id = 0
        self._stderr_file = log_path.open("ab")
        self._proc = subprocess.Popen(
            [str(thrum_bin), "mcp"],
            cwd=game_dir,
            env=clean_scratch_env(),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self._stderr_file,
            text=True,
            bufsize=1,
        )

    def call_raw(self, tool: str, arguments: dict[str, Any]) -> dict[str, Any]:
        assert self._proc.stdin is not None and self._proc.stdout is not None
        self._next_id += 1
        req = {
            "jsonrpc": "2.0",
            "id": self._next_id,
            "method": "tools/call",
            "params": {"name": tool, "arguments": arguments},
        }
        self._proc.stdin.write(json.dumps(req) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            code = self._proc.poll()
            raise RuntimeError(f"thrum mcp exited unexpectedly (code={code}) during {tool}")
        reply = json.loads(line)
        if "error" in reply:
            raise RuntimeError(f"MCP RPC error on {tool}: {reply['error']}")
        return reply["result"]

    def call(self, tool: str, arguments: dict[str, Any]) -> tuple[bool, dict[str, Any], list[dict[str, Any]]]:
        res = self.call_raw(tool, arguments)
        is_error = bool(res.get("isError", False))
        structured = res.get("structuredContent") or {}
        content = res.get("content") or []
        return is_error, structured, content

    def close(self) -> None:
        try:
            if self._proc.poll() is None:
                try:
                    self.call("stop", {})
                except Exception:
                    pass
                if self._proc.stdin:
                    self._proc.stdin.close()
                try:
                    self._proc.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    self._proc.terminate()
                    self._proc.wait(timeout=5)
        finally:
            self._stderr_file.close()


def extract_png_sha256(content: list[dict[str, Any]]) -> str:
    for item in content:
        if item.get("type") == "image" and item.get("mimeType") == "image/png":
            data = item.get("data")
            if isinstance(data, str) and data:
                raw = base64.b64decode(data)
                if raw:
                    return hashlib.sha256(raw).hexdigest()
    raise RuntimeError("MCP picture reply contained no non-empty PNG image attachment")


def parse_status_fields(status_structured: dict[str, Any]) -> dict[str, Any]:
    inner = status_structured.get("result") if isinstance(status_structured.get("result"), dict) else status_structured
    adapter = inner.get("adapter") or {}
    assets = inner.get("assets") or {}
    tick = status_structured.get("tick")
    if tick is None:
        tick = inner.get("tick", 0)
    return {
        "tick": int(tick),
        "digest": str(inner.get("digest") or ""),
        "adapter_backend": str(adapter.get("backend") or ""),
        "fallback": bool(adapter.get("fallback", True)),
        "assets_generation": assets.get("generation"),
        "assets_manifest": assets.get("manifest"),
    }


def extract_frame_verification(
    pic_structured: dict[str, Any],
    pic_content: list[dict[str, Any]],
    status_fields: dict[str, Any],
    expected_backend: str,
    *,
    pre_edit: dict[str, Any] | None = None,
    compiled_units: int | None = None,
    host_restarted: bool = False,
) -> dict[str, Any]:
    inner = pic_structured.get("result") or {}
    session = inner.get("session")
    submission = inner.get("submission")
    extent = inner.get("extent") or [0, 0]
    tick = pic_structured.get("tick")
    if tick is None:
        tick = inner.get("newer_tick", status_fields["tick"])
    png_sha256 = extract_png_sha256(pic_content)
    backend = status_fields["adapter_backend"]
    fallback = status_fields["fallback"]
    if backend != expected_backend:
        raise RuntimeError(
            f"expected adapter backend {expected_backend!r}, got {backend!r} (fallback={fallback})"
        )
    if fallback:
        raise RuntimeError(f"adapter reported fallback=true ({backend})")
    if session is None or submission is None or int(submission) < 1:
        raise RuntimeError(f"picture missing session/submission: {pic_structured}")
    if len(extent) != 2 or int(extent[0]) <= 0 or int(extent[1]) <= 0:
        raise RuntimeError(f"picture reported invalid extent: {extent}")

    frame: dict[str, Any] = {
        "adapter_backend": backend,
        "fallback": fallback,
        "session": int(session),
        "submission": int(submission),
        "tick": int(tick),
        "digest": status_fields["digest"],
        "extent": [int(extent[0]), int(extent[1])],
        "png_sha256": png_sha256,
        "assets_generation": status_fields.get("assets_generation"),
        "assets_manifest": status_fields.get("assets_manifest"),
        "compiled_units": compiled_units,
    }
    if pre_edit is not None:
        frame["pre_edit_session"] = pre_edit["session"]
        frame["host_restarted"] = host_restarted
        frame["pre_edit_submission"] = pre_edit["submission"]
        frame["pre_edit_png_sha256"] = pre_edit["png_sha256"]
        frame["pre_edit_digest"] = pre_edit["digest"]
        frame["pre_edit_assets_generation"] = pre_edit.get("assets_generation")
        frame["pre_edit_assets_manifest"] = pre_edit.get("assets_manifest")
    return frame


def build_tools(tools_target_dir: Path) -> tuple[Path, Path]:
    """Build `thrum-cli` (pinned to this local Git checkout) and `thrum-bench` before timing."""
    env = dict(os.environ)
    env["THRUM_SOURCE_URL"] = REPO.as_uri()
    env["CARGO_TARGET_DIR"] = str(tools_target_dir)
    cmd = [
        "cargo",
        "build",
        "--locked",
        "--offline",
        "-p",
        "thrum-cli",
        "--bin",
        "thrum",
        "-p",
        "thrum-bench",
        "--bin",
        "thrum-bench",
    ]
    print(f"[bench] building thrum-cli and thrum-bench with THRUM_SOURCE_URL={env['THRUM_SOURCE_URL']}", flush=True)
    subprocess.run(cmd, cwd=REPO, env=env, check=True)
    thrum_bin = tools_target_dir / "debug" / "thrum"
    bench_bin = tools_target_dir / "debug" / "thrum-bench"
    if not thrum_bin.is_file() or not bench_bin.is_file():
        raise RuntimeError(f"built binaries missing: {thrum_bin}, {bench_bin}")
    return thrum_bin, bench_bin


def cold_stages_json() -> dict[str, Any]:
    nm = {"status": "not_measured", "reason": UNMEASURED_COLD_REASON}
    return {
        "save": nm,
        "seen_by_watcher": nm,
        "compile": nm,
        "cook": nm,
        "publish": nm,
        "first_changed_submission": nm,
    }


def warm_stages_from_reload(reload_reply: dict[str, Any]) -> tuple[dict[str, Any], dict[str, float]]:
    step = reload_reply.get("step_ms") or {}
    cook_ms = float(step.get("cook_ms", 0.0))
    check_ms = float(step.get("check_ms", 0.0))
    compile_ms = float(step.get("compile_ms", 0.0))
    handoff_ms = float(step.get("handoff_ms", 0.0))
    step_total_ms = float(step.get("total_ms", cook_ms + max(check_ms, compile_ms) + handoff_ms))
    budget = max(0.0, step_total_ms - cook_ms - handoff_ms)
    compile_env = min(max(check_ms, compile_ms), budget)
    stamps = {
        "cook_ms": cook_ms,
        "check_ms": check_ms,
        "compile_ms": compile_ms,
        "handoff_ms": handoff_ms,
        "step_total_ms": step_total_ms,
    }
    stages = {
        "save": {"status": "not_measured", "reason": UNMEASURED_SAVE_REASON},
        "seen_by_watcher": {"status": "not_measured", "reason": UNMEASURED_WATCHER_REASON},
        "compile": {"status": "measured", "duration_ms": compile_env},
        "cook": {"status": "measured", "duration_ms": cook_ms},
        "publish": {"status": "measured", "duration_ms": handoff_ms},
        "first_changed_submission": {"status": "not_measured", "reason": UNMEASURED_SUBMISSION_REASON},
    }
    return stages, stamps


def mcp_start_target(target: str) -> tuple[str, str]:
    if target == "mac-metal":
        return "offscreen", "Metal"
    if target == "chrome-webgpu":
        return "chrome-webgpu", "BrowserWebGpu"
    raise ValueError(f"unsupported target: {target}")


def run_cold_starts(
    thrum_bin: Path,
    target: str,
    cold_runs: int,
    log_dir: Path,
) -> list[dict[str, Any]]:
    mcp_target, expected_backend = mcp_start_target(target)
    attempts: list[dict[str, Any]] = []
    for run_idx in range(1, cold_runs + 1):
        obs_id = f"{target}-cold-{run_idx}"
        scratch_parent = Path(tempfile.mkdtemp(prefix=f"thrum-bench-cold-{target}-{run_idx}-"))
        game_dir = scratch_parent / f"starboard_cold_{run_idx}"
        log_path = log_dir / f"{obs_id}.mcp.log"
        sampler = LoadSampler()
        client: McpClient | None = None
        print(f"[bench] {obs_id}: starting cold run in {game_dir}", flush=True)
        try:
            sampler.start()
            t0 = time.perf_counter()
            res = subprocess.run(
                [str(thrum_bin), "new", str(game_dir), "--template", "2d"],
                cwd=scratch_parent,
                env=clean_scratch_env(),
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                text=True,
            )
            if res.returncode != 0:
                raise RuntimeError(f"thrum new failed (code={res.returncode}): {res.stderr.strip()}")
            client = McpClient(thrum_bin, game_dir, log_path)
            start_err, start_res, _ = client.call("start", {"target": mcp_target})
            if start_err:
                raise RuntimeError(f"start failed: {start_res}")
            pic_err, pic_res, pic_content = client.call("picture", {"step": 1})
            if pic_err:
                raise RuntimeError(f"picture failed: {pic_res}")
            t1 = time.perf_counter()
            total_ms = (t1 - t0) * 1000.0
            load = sampler.finish()
            status_err, status_res, _ = client.call("status", {})
            if status_err:
                raise RuntimeError(f"status failed: {status_res}")
            status_fields = parse_status_fields(status_res)
            frame = extract_frame_verification(
                pic_res, pic_content, status_fields, expected_backend
            )
            print(
                f"[bench] {obs_id}: {total_ms:.1f} ms (tick={frame['tick']}, sub={frame['submission']}, backend={frame['adapter_backend']})",
                flush=True,
            )
            attempts.append(
                {
                    "observation_id": obs_id,
                    "warmth": "cold",
                    "edit_kind": "none",
                    "device": target,
                    "scene": SCENE_NAME,
                    "total_ms": total_ms,
                    "load": load,
                    "stages": cold_stages_json(),
                    "frame": frame,
                }
            )
        except Exception as exc:
            load = sampler.finish()
            print(f"[bench] {obs_id}: FAILED: {exc}", flush=True)
            attempts.append(
                {
                    "observation_id": obs_id,
                    "warmth": "cold",
                    "edit_kind": "none",
                    "device": target,
                    "scene": SCENE_NAME,
                    "total_ms": None,
                    "load": load,
                    "stages": cold_stages_json(),
                    "frame": None,
                    "error": str(exc),
                }
            )
        finally:
            if client is not None:
                client.close()
            shutil.rmtree(scratch_parent, ignore_errors=True)
    return attempts


WARM_LIB_RS = """//! Prepared 2D starter for iteration benchmarks with five distinct edit surfaces.

mod art;
mod rules;

use thrum::prelude::*;

#[derive(Content)]
pub(crate) struct HullMaterial {
    pub(crate) r: u8,
    pub(crate) g: u8,
    pub(crate) b: u8,
}

ids! {
    const HULL: Id<HullMaterial> = "hull";
}

pub fn game() -> Game {
    Game::new("Starboard")
        .add(rules_module!(crate::rules))
        .content::<rules::HelmTuning>("tuning")
        .content::<HullMaterial>("materials")
        .scene(play)
}

fn play(scene: &mut Scene) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::exactly(24.0, 18.0));
    scene.shader(ShaderAsset::new("tint"));
    scene.players().spawn(rules::ship).control(rules::steer);
    scene.each_frame(paint_hull);
}

fn paint_hull(
    ships: Query<'_, Entity, With<Transform2d>>,
    materials: Content<'_, HullMaterial>,
    mut shown: Shown<'_, Sprite>,
) {
    let mat = materials.get(HULL);
    let tint = Color::rgb(
        f32::from(mat.r) / 255.0,
        f32::from(mat.g) / 255.0,
        f32::from(mat.b) / 255.0,
    );
    for entity in &ships {
        shown.of(entity).tint(tint);
    }
}
"""


def render_warm_rules_rs(speed_bias: int) -> str:
    return f"""use crate::art;
use thrum::prelude::*;

#[derive(Content)]
pub(crate) struct HelmTuning {{
    pub(crate) speed: Num,
}}

ids! {{
    const HELM: Id<HelmTuning> = "helm";
}}

#[derive(Actions)]
pub(crate) struct Pilot {{
    #[bind(Keys::A_D, Keys::LEFT_RIGHT)]
    steer: Axis,
}}

const SHIP_START_Y: i32 = -6;
const SPEED_BIAS: i32 = {speed_bias};

pub(crate) fn ship() -> impl Spawn {{
    (Transform2d::at(0, SHIP_START_Y), Sprite::new(art::ship::SHIP))
}}

pub(crate) fn steer(
    at: &mut Transform2d,
    pilot: &Pilot,
    tuning: Content<'_, HelmTuning>,
    tick: Tick,
) {{
    let speed = tuning.get(HELM).speed + Num::from(SPEED_BIAS);
    at.position.x = (at.position.x + pilot.steer * speed * tick.dt()).clamp(num(-11.0), num(11.0));
}}
"""


def render_helm_ron(speed: float) -> str:
    return f"HelmTuning(speed: {speed:.1f})\n"


def render_hull_ron(r: int, g: int, b: int) -> str:
    return f"HullMaterial(r: {r}, g: {g}, b: {b})\n"


def render_tint_wgsl(r: float, g: float, b: float) -> str:
    return (
        "fn shade_sprite(sample: SpriteSample) -> vec4<f32> {\n"
        f"    return vec4<f32>(sample.color.rgb * vec3<f32>({r:.2f}, {g:.2f}, {b:.2f}), sample.color.a);\n"
        "}\n"
    )


def render_faulty_tint_wgsl(run_idx: int) -> str:
    return (
        "fn shade_sprite(sample: SpriteSample) -> vec4<f32> {\n"
        f"    return sample.nonexistent_field_{run_idx};\n"
        "}\n"
    )


def prepare_warm_project(thrum_bin: Path, scratch_parent: Path) -> Path:
    game_dir = scratch_parent / "starboard_warm"
    res = subprocess.run(
        [str(thrum_bin), "new", str(game_dir), "--template", "2d"],
        cwd=scratch_parent,
        env=clean_scratch_env(),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    if res.returncode != 0:
        raise RuntimeError(f"thrum new failed (code={res.returncode}): {res.stderr.strip()}")
    atomic_write_text(game_dir / "src" / "lib.rs", WARM_LIB_RS)
    atomic_write_text(game_dir / "src" / "rules.rs", render_warm_rules_rs(0))
    atomic_write_text(
        game_dir / "assets" / "content" / "tuning" / "helm.ron",
        render_helm_ron(9.0),
    )
    atomic_write_text(
        game_dir / "assets" / "content" / "materials" / "hull.ron",
        render_hull_ron(255, 255, 255),
    )
    atomic_write_text(
        game_dir / "assets" / "tint.wgsl",
        render_tint_wgsl(1.0, 1.0, 1.0),
    )
    return game_dir


def capture_baseline_frame(
    client: McpClient, expected_backend: str, step: int = 0
) -> dict[str, Any]:
    pic_err, pic_res, pic_content = client.call("picture", {"step": step})
    if pic_err:
        raise RuntimeError(f"baseline picture failed: {pic_res}")
    status_err, status_res, _ = client.call("status", {})
    if status_err:
        raise RuntimeError(f"baseline status failed: {status_res}")
    return extract_frame_verification(
        pic_res, pic_content, parse_status_fields(status_res), expected_backend
    )


def check_reload_status(reload_res: dict[str, Any]) -> str | None:
    if reload_res.get("world") == "waiting_for_tab" or reload_res.get("waiting_for_tab") is True:
        return "waiting_for_tab"
    if reload_res.get("unconfirmed") is True or reload_res.get("error_code") == "reload-unconfirmed":
        return "unconfirmed"
    return None


def run_warm_and_loop(
    thrum_bin: Path,
    target: str,
    runs: int,
    log_dir: Path,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    mcp_target, expected_backend = mcp_start_target(target)
    scratch_parent = Path(tempfile.mkdtemp(prefix=f"thrum-bench-warm-{target}-"))
    edit_attempts: list[dict[str, Any]] = []
    loop_attempts: list[dict[str, Any]] = []
    client: McpClient | None = None

    try:
        game_dir = prepare_warm_project(thrum_bin, scratch_parent)
        log_path = log_dir / f"{target}-warm.mcp.log"
        client = McpClient(thrum_bin, game_dir, log_path)
        print(f"[bench] {target}-warm: starting prepared warm session in {game_dir}", flush=True)
        start_err, start_res, start_content = client.call("start", {"target": mcp_target})
        if start_err:
            raise RuntimeError(f"warm start failed: {start_res} {start_content}")
        baseline = capture_baseline_frame(client, expected_backend, step=1)
        print(
            f"[bench] {target}-warm: baseline ready (tick={baseline['tick']}, sub={baseline['submission']}, backend={baseline['adapter_backend']})",
            flush=True,
        )

        # 1. Warm edits: parameter, material, rule, shader, asset (5 distinct saves each).
        edit_specs: list[tuple[str, Any]] = [
            (
                "parameter",
                lambda i: atomic_write_text(
                    game_dir / "assets" / "content" / "tuning" / "helm.ron",
                    render_helm_ron(10.0 + i * 2.5),
                ),
            ),
            (
                "material",
                lambda i: atomic_write_text(
                    game_dir / "assets" / "content" / "materials" / "hull.ron",
                    render_hull_ron(
                        75 + 34 * i,
                        250 - 30 * i,
                        60 + 38 * ((i * 2) % 5),
                    ),
                ),
            ),
            (
                "rule",
                lambda i: atomic_write_text(
                    game_dir / "src" / "rules.rs",
                    render_warm_rules_rs(i),
                ),
            ),
            (
                "shader",
                lambda i: atomic_write_text(
                    game_dir / "assets" / "tint.wgsl",
                    render_tint_wgsl(
                        1.00 - 0.13 * i,
                        0.35 + 0.13 * i,
                        0.95 - 0.11 * i,
                    ),
                ),
            ),
            (
                "asset",
                lambda i: atomic_write_bytes(
                    game_dir / "assets" / "ship" / "ship.png",
                    make_solid_png(
                        24,
                        24,
                        (
                            (40 + i * 43) % 255,
                            (220 - i * 37) % 255,
                            (70 + i * 31) % 255,
                            255,
                        ),
                    ),
                ),
            ),
        ]

        for edit_kind, write_edit in edit_specs:
            for run_idx in range(1, runs + 1):
                obs_id = f"{target}-warm-{edit_kind}-{run_idx}"
                pre_frame = baseline
                sampler = LoadSampler()
                try:
                    sampler.start()
                    write_edit(run_idx)
                    t0 = time.perf_counter()
                    rel_err, rel_res, _ = client.call("reload", {})
                    flag = check_reload_status(rel_res)
                    if flag is not None:
                        load = sampler.finish()
                        edit_attempts.append(
                            {
                                "observation_id": obs_id,
                                "warmth": "warm",
                                "edit_kind": edit_kind,
                                "device": target,
                                "scene": SCENE_NAME,
                                "total_ms": (time.perf_counter() - t0) * 1000.0,
                                "load": load,
                                "status_flag": flag,
                                "error": f"reload reported {flag}",
                            }
                        )
                        continue
                    if rel_err or "error" in rel_res:
                        raise RuntimeError(f"reload failed: {rel_res}")

                    compiled_units = int(rel_res.get("compiled_units", 0))
                    if edit_kind in ("parameter", "material", "shader", "asset") and compiled_units != 0:
                        raise RuntimeError(
                            f"{edit_kind} reload unexpectedly compiled {compiled_units} Rust units"
                        )

                    if edit_kind in ("parameter", "rule"):
                        steer_x = 1.0 if (run_idx % 2 == 1) else -1.0
                        inp_err, inp_res, _ = client.call(
                            "input",
                            {
                                "seat": 0,
                                "map": "Pilot",
                                "field": "steer",
                                "edit": {"kind": "steer", "x": steer_x},
                                "ticks": 4,
                            },
                        )
                        if inp_err:
                            raise RuntimeError(f"input failed: {inp_res}")
                        pic_err, pic_res, pic_content = client.call("picture", {"step": 4})
                    else:
                        pic_err, pic_res, pic_content = client.call("picture", {"step": 0})
                    if pic_err:
                        raise RuntimeError(f"picture failed: {pic_res}")
                    t1 = time.perf_counter()
                    total_ms = (t1 - t0) * 1000.0
                    load = sampler.finish()
                    status_err, status_res, _ = client.call("status", {})
                    if status_err:
                        raise RuntimeError(f"status failed: {status_res}")

                    status_fields = parse_status_fields(status_res)
                    host_restarted = (
                        rel_res.get("world") == "restarted_host"
                        or bool((rel_res.get("handoff") or {}).get("restart"))
                        or (target == "chrome-webgpu" and edit_kind == "rule")
                    )
                    frame = extract_frame_verification(
                        pic_res,
                        pic_content,
                        status_fields,
                        expected_backend,
                        pre_edit=pre_frame,
                        compiled_units=compiled_units,
                        host_restarted=host_restarted,
                    )
                    stages, stamps = warm_stages_from_reload(rel_res)
                    baseline = frame
                    print(
                        f"[bench] {obs_id}: {total_ms:.1f} ms (units={compiled_units}, sub={frame['submission']})",
                        flush=True,
                    )
                    edit_attempts.append(
                        {
                            "observation_id": obs_id,
                            "warmth": "warm",
                            "edit_kind": edit_kind,
                            "device": target,
                            "scene": SCENE_NAME,
                            "total_ms": total_ms,
                            "load": load,
                            "stages": stages,
                            "reload_stamps": stamps,
                            "frame": frame,
                        }
                    )
                except Exception as exc:
                    load = sampler.finish()
                    print(f"[bench] {obs_id}: FAILED: {exc}", flush=True)
                    edit_attempts.append(
                        {
                            "observation_id": obs_id,
                            "warmth": "warm",
                            "edit_kind": edit_kind,
                            "device": target,
                            "scene": SCENE_NAME,
                            "total_ms": None,
                            "load": load,
                            "error": str(exc),
                        }
                    )

        # Release any held steering input and step once so `experiment`'s `mark` starts cleanly.
        client.call(
            "input",
            {
                "seat": 0,
                "map": "Pilot",
                "field": "steer",
                "edit": {"kind": "steer", "x": 0.0},
            },
        )
        client.call("time", {"operation": "step", "ticks": 1})

        # 2. Surrounding-loop actions: experiment (5 runs; pin first run as baseline).
        for run_idx in range(1, runs + 1):
            obs_id = f"{target}-loop-experiment-{run_idx}"
            sampler = LoadSampler()
            try:
                sampler.start()
                t0 = time.perf_counter()
                exp_err, exp_res, exp_content = client.call(
                    "experiment",
                    {
                        "frames": [0, 3, 6],
                        "actions": [
                            {
                                "at": 0,
                                "map": "Pilot",
                                "field": "steer",
                                "ticks": 6,
                                "edit": {"kind": "steer", "x": 1.0},
                            }
                        ],
                        "label": f"turn-{run_idx}",
                        "pin": run_idx == 1,
                    },
                )
                t1 = time.perf_counter()
                total_ms = (t1 - t0) * 1000.0
                load = sampler.finish()
                if exp_err or "error" in exp_res:
                    raise RuntimeError(f"experiment failed: {exp_res}")
                if not any(item.get("type") == "image" for item in exp_content):
                    raise RuntimeError("experiment returned no submitted images")
                print(f"[bench] {obs_id}: {total_ms:.1f} ms", flush=True)
                loop_attempts.append(
                    {
                        "observation_id": obs_id,
                        "action": "experiment",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": total_ms,
                        "load": load,
                    }
                )
            except Exception as exc:
                load = sampler.finish()
                print(f"[bench] {obs_id}: FAILED: {exc}", flush=True)
                loop_attempts.append(
                    {
                        "observation_id": obs_id,
                        "action": "experiment",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": None,
                        "load": load,
                        "error": str(exc),
                    }
                )

        # 3. Surrounding-loop actions: comparison (5 paired candidate turns against pinned baseline).
        for run_idx in range(1, runs + 1):
            obs_id = f"{target}-loop-comparison-{run_idx}"
            sampler = LoadSampler()
            try:
                sampler.start()
                t0 = time.perf_counter()
                cmp_err, cmp_res, cmp_content = client.call(
                    "experiment",
                    {
                        "frames": [0, 3, 6],
                        "actions": [
                            {
                                "at": 0,
                                "map": "Pilot",
                                "field": "steer",
                                "ticks": 6,
                                "edit": {"kind": "steer", "x": -0.2 * run_idx},
                            }
                        ],
                        "label": f"candidate-{run_idx}",
                        "pairs": True,
                    },
                )
                t1 = time.perf_counter()
                total_ms = (t1 - t0) * 1000.0
                load = sampler.finish()
                if cmp_err or "error" in cmp_res:
                    raise RuntimeError(f"comparison experiment failed: {cmp_res}")
                if not cmp_res.get("comparison"):
                    raise RuntimeError(f"comparison response missing comparison metadata: {cmp_res}")
                if len([item for item in cmp_content if item.get("type") == "image"]) < 2:
                    raise RuntimeError("comparison returned fewer than 2 paired images")
                print(f"[bench] {obs_id}: {total_ms:.1f} ms", flush=True)
                loop_attempts.append(
                    {
                        "observation_id": obs_id,
                        "action": "comparison",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": total_ms,
                        "load": load,
                    }
                )
            except Exception as exc:
                load = sampler.finish()
                print(f"[bench] {obs_id}: FAILED: {exc}", flush=True)
                loop_attempts.append(
                    {
                        "observation_id": obs_id,
                        "action": "comparison",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": None,
                        "load": load,
                        "error": str(exc),
                    }
                )

        # 4. Surrounding-loop actions: diagnosis + recovery (5 pairs on kept session).
        baseline = capture_baseline_frame(client, expected_backend, step=0)
        for run_idx in range(1, runs + 1):
            diag_id = f"{target}-loop-diagnosis-{run_idx}"
            rec_id = f"{target}-loop-recovery-{run_idx}"
            prior_tick = baseline["tick"]
            prior_digest = baseline["digest"]

            # Diagnosis: save faulty shader edit and time structured diagnostic reply.
            diag_sampler = LoadSampler()
            try:
                diag_sampler.start()
                atomic_write_text(
                    game_dir / "assets" / "tint.wgsl",
                    render_faulty_tint_wgsl(run_idx),
                )
                t0 = time.perf_counter()
                _, diag_res, _ = client.call("reload", {})
                t1 = time.perf_counter()
                total_ms = (t1 - t0) * 1000.0
                load = diag_sampler.finish()
                status_err, status_res, _ = client.call("status", {})
                if status_err:
                    raise RuntimeError(f"status after diagnosis failed: {status_res}")
                post_status = parse_status_fields(status_res)
                cause = str(diag_res.get("error") or diag_res.get("message") or "").strip()
                diag_file = str(diag_res.get("file") or "").strip()
                diag_line = int(diag_res.get("line") or 0)
                diag_col = diag_res.get("column")
                error_code = diag_res.get("code") or diag_res.get("error_code")
                print(
                    f"[bench] {diag_id}: {total_ms:.1f} ms ({error_code} at {diag_file}:{diag_line})",
                    flush=True,
                )
                loop_attempts.append(
                    {
                        "observation_id": diag_id,
                        "action": "diagnosis",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": total_ms,
                        "load": load,
                        "diagnosis": {
                            "cause": cause,
                            "file": diag_file,
                            "line": diag_line,
                            "column": int(diag_col) if diag_col is not None else None,
                            "error_code": str(error_code) if error_code is not None else None,
                            "prior_tick": prior_tick,
                            "post_tick": post_status["tick"],
                            "prior_digest": prior_digest,
                            "post_digest": post_status["digest"],
                        },
                    }
                )
            except Exception as exc:
                load = diag_sampler.finish()
                print(f"[bench] {diag_id}: FAILED: {exc}", flush=True)
                loop_attempts.append(
                    {
                        "observation_id": diag_id,
                        "action": "diagnosis",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": None,
                        "load": load,
                        "error": str(exc),
                    }
                )

            # Recovery: save valid replacement shader and time to verified changed submission.
            rec_sampler = LoadSampler()
            try:
                rec_sampler.start()
                atomic_write_text(
                    game_dir / "assets" / "tint.wgsl",
                    render_tint_wgsl(
                        0.45 + 0.10 * run_idx,
                        0.95 - 0.10 * run_idx,
                        0.30 + 0.12 * run_idx,
                    ),
                )
                t0 = time.perf_counter()
                rel_err, rel_res, _ = client.call("reload", {})
                flag = check_reload_status(rel_res)
                if flag is not None:
                    load = rec_sampler.finish()
                    loop_attempts.append(
                        {
                            "observation_id": rec_id,
                            "action": "recovery",
                            "device": target,
                            "scene": SCENE_NAME,
                            "total_ms": (time.perf_counter() - t0) * 1000.0,
                            "load": load,
                            "status_flag": flag,
                            "error": f"recovery reload reported {flag}",
                        }
                    )
                    continue
                if rel_err or "error" in rel_res:
                    raise RuntimeError(f"recovery reload failed: {rel_res}")
                pic_err, pic_res, pic_content = client.call("picture", {"step": 0})
                if pic_err:
                    raise RuntimeError(f"recovery picture failed: {pic_res}")
                t1 = time.perf_counter()
                total_ms = (t1 - t0) * 1000.0
                load = rec_sampler.finish()
                status_err, status_res, _ = client.call("status", {})
                if status_err:
                    raise RuntimeError(f"recovery status failed: {status_res}")
                status_fields = parse_status_fields(status_res)
                host_restarted = (
                    rel_res.get("world") == "restarted_host"
                    or bool((rel_res.get("handoff") or {}).get("restart"))
                )
                frame = extract_frame_verification(
                    pic_res,
                    pic_content,
                    status_fields,
                    expected_backend,
                    pre_edit=baseline,
                    compiled_units=int(rel_res.get("compiled_units", 0)),
                    host_restarted=host_restarted,
                )
                baseline = frame
                print(
                    f"[bench] {rec_id}: {total_ms:.1f} ms (sub={frame['submission']})",
                    flush=True,
                )
                loop_attempts.append(
                    {
                        "observation_id": rec_id,
                        "action": "recovery",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": total_ms,
                        "load": load,
                        "frame": frame,
                    }
                )
            except Exception as exc:
                load = rec_sampler.finish()
                print(f"[bench] {rec_id}: FAILED: {exc}", flush=True)
                loop_attempts.append(
                    {
                        "observation_id": rec_id,
                        "action": "recovery",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": None,
                        "load": load,
                        "error": str(exc),
                    }
                )

        # Close MCP session cleanly before warm `thrum export` so no reload holds the target lock.
        client.close()
        client = None

        # 5. Surrounding-loop action: presentation (warm `thrum export --mac` / `--web`).
        export_flag = "--mac" if target == "mac-metal" else "--web"
        export_subdir = "mac" if target == "mac-metal" else "web"
        print(f"[bench] {target}-loop-presentation: warming export cache ({export_flag})", flush=True)
        subprocess.run(
            [str(thrum_bin), "export", export_flag],
            cwd=game_dir,
            env=clean_scratch_env(),
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )

        for run_idx in range(1, runs + 1):
            obs_id = f"{target}-loop-presentation-{run_idx}"
            sampler = LoadSampler()
            try:
                # Edit an existing prepared content file so src/art.rs stays current.
                atomic_write_text(
                    game_dir / "assets" / "content" / "tuning" / "helm.ron",
                    render_helm_ron(30.0 + run_idx * 1.5),
                )
                sampler.start()
                t0 = time.perf_counter()
                subprocess.run(
                    [str(thrum_bin), "export", export_flag],
                    cwd=game_dir,
                    env=clean_scratch_env(),
                    check=True,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                t1 = time.perf_counter()
                total_ms = (t1 - t0) * 1000.0
                load = sampler.finish()

                record_path = game_dir / "export" / export_subdir / ".thrum-export.json"
                if not record_path.is_file():
                    raise RuntimeError(f"missing export record {record_path}")
                export_rec = json.loads(record_path.read_text(encoding="utf-8"))
                bundle_bytes = int(export_rec.get("bytes", 0))
                release = bool(export_rec.get("release", False))
                if not release or bundle_bytes <= 0:
                    raise RuntimeError(f"invalid export record: {export_rec}")
                print(
                    f"[bench] {obs_id}: {total_ms:.1f} ms ({bundle_bytes} bytes)",
                    flush=True,
                )
                loop_attempts.append(
                    {
                        "observation_id": obs_id,
                        "action": "presentation",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": total_ms,
                        "load": load,
                        "presentation": {
                            "export_target": export_subdir,
                            "record_path": f"export/{export_subdir}/.thrum-export.json",
                            "bundle_bytes": bundle_bytes,
                            "release": release,
                        },
                    }
                )
            except Exception as exc:
                load = sampler.finish()
                print(f"[bench] {obs_id}: FAILED: {exc}", flush=True)
                loop_attempts.append(
                    {
                        "observation_id": obs_id,
                        "action": "presentation",
                        "device": target,
                        "scene": SCENE_NAME,
                        "total_ms": None,
                        "load": load,
                        "error": str(exc),
                    }
                )
    finally:
        if client is not None:
            client.close()
        shutil.rmtree(scratch_parent, ignore_errors=True)

    return edit_attempts, loop_attempts


def verify_report_completeness(
    report: dict[str, Any], target: str, cold_runs: int, runs: int
) -> list[str]:
    errors: list[str] = []
    groups_by_key: dict[tuple[Any, ...], dict[str, Any]] = {}
    for group in report.get("groups", []):
        key = group["key"]
        if key["kind"] == "edit":
            k = ("edit", key["warmth"], key["edit_kind"], key["device"], key["scene"])
        else:
            k = ("loop", key["action"], key["device"], key["scene"])
        groups_by_key[k] = group

    if cold_runs > 0:
        cold_key = ("edit", "cold", "none", target, SCENE_NAME)
        cold_group = groups_by_key.get(cold_key)
        if not cold_group or cold_group["completed_count"] < cold_runs:
            got = cold_group["completed_count"] if cold_group else 0
            errors.append(f"cold group {cold_key} has {got} completed runs (expected >= {cold_runs})")
        elif cold_group.get("median_ms") is None or cold_group.get("tail_ms") is None:
            errors.append(f"cold group {cold_key} missing median_ms or tail_ms")

    for edit_kind in ("parameter", "material", "rule", "shader", "asset"):
        k = ("edit", "warm", edit_kind, target, SCENE_NAME)
        g = groups_by_key.get(k)
        if not g or g["completed_count"] < runs:
            got = g["completed_count"] if g else 0
            errors.append(f"warm group {k} has {got} completed runs (expected >= {runs})")
        else:
            if g.get("median_ms") is None or g.get("tail_ms") is None:
                errors.append(f"warm group {k} missing median_ms or tail_ms")
            unmeasured = g.get("unmeasured_stages") or {}
            for stage in ("save", "seen_by_watcher", "first_changed_submission"):
                if not str(unmeasured.get(stage, "")).strip():
                    errors.append(f"warm group {k} missing unmeasured reason for {stage}")

    for action in ("experiment", "comparison", "diagnosis", "recovery", "presentation"):
        k = ("loop", action, target, SCENE_NAME)
        g = groups_by_key.get(k)
        if not g or g["completed_count"] < runs:
            got = g["completed_count"] if g else 0
            errors.append(f"loop group {k} has {got} completed runs (expected >= {runs})")
        elif g.get("median_ms") is None or g.get("tail_ms") is None:
            errors.append(f"loop group {k} missing median_ms or tail_ms")

    return errors


def cmd_run(args: argparse.Namespace) -> int:
    target = args.target
    cold_runs = args.cold_runs
    runs = args.runs
    output_dir = Path(args.output_dir) if args.output_dir else (DEFAULT_EVIDENCE_ROOT / target)
    output_dir.mkdir(parents=True, exist_ok=True)
    log_dir = output_dir / "logs"
    log_dir.mkdir(parents=True, exist_ok=True)

    tools_target_dir = REPO / "target" / "bench-tools"
    thrum_bin, bench_bin = build_tools(tools_target_dir)
    commit = git_rev_head()

    cold_attempts = run_cold_starts(thrum_bin, target, cold_runs, log_dir)
    warm_edit_attempts, loop_attempts = run_warm_and_loop(thrum_bin, target, runs, log_dir)

    raw_bundle = {
        "commit": commit,
        "load_limit": {"max_runnable_per_processor": args.load_limit},
        "edit_attempts": cold_attempts + warm_edit_attempts,
        "loop_attempts": loop_attempts,
        "metadata": {
            "target": target,
            "scene": SCENE_NAME,
            "cold_runs_requested": cold_runs,
            "warm_runs_requested": runs,
            "driver": "scripts/iteration_bench.py",
        },
    }
    raw_path = output_dir / "raw-bundle.json"
    record_path = output_dir / "record.json"
    report_json_path = output_dir / "report.json"
    report_md_path = output_dir / "report.md"
    atomic_write_text(raw_path, json.dumps(raw_bundle, indent=2) + "\n")

    proc = subprocess.run(
        [
            str(bench_bin),
            "report",
            str(raw_path),
            "--record-out",
            str(record_path),
            "--report-json",
            str(report_json_path),
            "--report-md",
            str(report_md_path),
        ],
        cwd=REPO,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr)
        return proc.returncode

    report = json.loads(report_json_path.read_text(encoding="utf-8"))
    print(report_md_path.read_text(encoding="utf-8"), flush=True)
    print(f"[bench] saved record to {record_path}", flush=True)
    print(f"[bench] saved report to {report_json_path} and {report_md_path}", flush=True)

    errors = verify_report_completeness(report, target, cold_runs, runs)
    if errors:
        sys.stderr.write("benchmark run incomplete:\n")
        for err in errors:
            sys.stderr.write(f"  - {err}\n")
        return 1
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Thrum iteration-speed benchmark driver")
    sub = parser.add_subparsers(dest="command", required=True)

    run_p = sub.add_parser("run", help="Run WP1 cold, warm and surrounding-loop benchmarks")
    run_p.add_argument("--target", choices=["mac-metal", "chrome-webgpu"], required=True)
    run_p.add_argument("--cold-runs", type=int, default=3)
    run_p.add_argument("--runs", type=int, default=5)
    run_p.add_argument("--load-limit", type=float, default=1.0)
    run_p.add_argument("--output-dir", type=str, default=None)
    return parser


def main() -> int:
    parser = build_parser()
    args = parser.parse_args()
    if args.command == "run":
        return cmd_run(args)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
