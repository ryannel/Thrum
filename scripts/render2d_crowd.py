"""Release Crowd replay receipts and T2 submitted-image captures."""

import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import uuid

import device_lock
from capture_spool import decoded_frames
from capture_v1_runtime import preview
from render2d import EXTENTS, PASSES, ROOT, digest, git, load
from t2_writer_probe import package
from rust_compiler import CHANNEL

PACKAGE = "crowd-2d-view"
COUNTS = (2000, 5000, 10000)
RETAINED = ROOT / "examples/crowd-2d/retained/crowd.txt"
PROOF = ROOT / ".orchestrate/evidence/RENDER-2D/WP5"
METRICS = ("tick_ns", "extract_ns", "order_ns", "upload_bytes", "sprite_gpu_ns",
           "frame_cpu_ns", "frame_gpu_ns", "shaded_pixels")


def invoke(command, timeout=1500, **options):
    subprocess.run(list(map(str, command)), cwd=ROOT, check=True, timeout=timeout, **options)


def build(target, scratch):
    compiler = subprocess.check_output(["rustup", "which", "rustc", "--toolchain", CHANNEL], text=True).strip()
    cmd = ["rustup", "run", CHANNEL, "cargo", "build", "--locked", "--offline", "--release", "-p", PACKAGE]
    env = dict(os.environ, RUSTC=compiler, RUSTC_WRAPPER="")
    target_root = Path(env.get("CARGO_TARGET_DIR", ROOT / "target"))
    if not target_root.is_absolute():
        target_root = ROOT / target_root
    if target == "mac-metal":
        invoke(cmd, env=env, stdout=sys.stderr)
        return target_root / "release" / PACKAGE, cmd
    cmd += ["--lib", "--target", "wasm32-unknown-unknown"]
    invoke(cmd, env=env, stdout=sys.stderr)
    bindgen = shutil.which("wasm-bindgen") or Path.home() / ".cargo/bin/wasm-bindgen"
    web = scratch / "web"
    invoke([bindgen, "--target", "web", "--out-dir", web,
            target_root / "wasm32-unknown-unknown/release/crowd_2d_view.wasm"])
    shutil.copy(ROOT / "examples/crowd-2d-view/web/index.html", web)
    return web, cmd


def retained():
    folds, ticks = {}, {}
    for line in RETAINED.read_text().splitlines():
        if line.startswith(("fold ", "checkpoint ")):
            kind, count, tick, value = line.split()
            (folds if kind == "fold" else ticks)[int(count), int(tick)] = value
    return folds, ticks


def fold_rows(rows):
    fold = 0xCBF29CE484222325
    for row in rows:
        for byte in int(row["digest"], 16).to_bytes(8, "little"):
            fold = ((fold ^ byte) * 0x100000001B3) & ((1 << 64) - 1)
    return f"{fold:016x}"


def replay_command(artifact, action, count, extent, output, close=False):
    width, height = extent
    return [artifact, "--record", action, "--count", count, "--size", f"{width}x{height}",
            "--view", "close" if close else "whole", "--output", output]


def replay(artifact, target, action, count, extent, ticks, where, close=False):
    where.mkdir()
    run_id = uuid.uuid4().hex
    if target == "mac-metal":
        output = where if action in ("fixed", "realtime") else where / "replay.json"
        invoke(replay_command(artifact, action, count, extent, output, close),
               env=dict(os.environ, THRUM_CROWD_RUN_ID=run_id))
        report = where / ("runtime.json" if action in ("fixed", "realtime") else "replay.json")
    else:
        request = dict(action=action, count=count, extent=extent, ticks=ticks, close=close, run_id=run_id)
        invoke(["node", "scripts/render2d_crowd_browser.mjs", artifact, where, json.dumps(request)])
        report = where / "replay.json"
    data = json.loads(report.read_text())
    if action in ("crowd", "crowd-costs") and data.get("run_id") != run_id:
        raise ValueError("the replay receipt came from a different launch")
    return data


def verify(record, *, target, count, extent, ticks, costs, expected):
    folds, checkpoints = expected
    if (record["workload"], record["target"], record["count"], record["extent"], record["passes"]) != (
            "retained Crowd", target, count, list(extent), list(PASSES)):
        raise ValueError("wrong workload, target, extent or compiled passes")
    if target == "mac-metal" and "backend: Metal" not in record["adapter"]:
        raise ValueError("expected actual Metal")
    if target == "chrome-webgpu" and ("Chrome/" not in record["user_agent"] or "Portable" not in record["recipe"]):
        raise ValueError("expected Chrome and the portable GPU recipe")
    run_id = record.get("run_id")
    if not isinstance(run_id, str) or len(run_id) != 32:
        raise ValueError("missing replay identity")
    pubs, samples = record["publications"], record["samples"]
    if len(pubs) != ticks or len(samples) != ticks:
        raise ValueError("expected one publication and completed submission per replay tick")
    selected, matched = [], {}
    previous_submission = None
    for tick, (publication, sample) in enumerate(zip(pubs, samples), 1):
        if not (publication.get("run_id") == sample.get("run_id") == run_id and
                publication.get("submission") == sample["submission"] and
                publication["tick"] == sample["tick"] == tick and
                publication["live"] == publication["mapped"] == sample["world_rows"] > 0 and
                sample["draws"] == 1 and sample["extent"] == list(extent) and sample["presented"] and
                sample["dropped"] == 0 and (previous_submission is None or sample["submission"] > previous_submission)):
            raise ValueError(f"wrong publication/submission join at {tick}: {publication}, {sample}")
        previous_submission = sample["submission"]
        if tick % 120 == 0:
            expected_digest = checkpoints[count, tick]
            if publication["digest"] != expected_digest:
                raise ValueError(f"retained digest differs at {count}/{tick}")
            matched[tick] = expected_digest
        if costs and 120 <= tick <= 240 and sample["timing_submission"] == sample["submission"]:
            if not all(type(sample.get(key)) in (int, float) and math.isfinite(sample[key])
                       and sample[key] >= 0 for key in METRICS):
                raise ValueError(f"incomplete measurement: {sample}")
            if not sample["shaded_pixels"] or not sample["upload_bytes"] or not sample["frame_gpu_ns"]:
                raise ValueError(f"empty timed submission: {sample}")
            sample["overdraw"] = sample["shaded_pixels"] / math.prod(extent)
            selected.append(sample)
    if costs:
        if len(selected) < 90:
            raise ValueError(f"only {len(selected)} out of 121 replay-joined cost samples")
        record["timings"] = {
            key: {"p50": statistics.median(row[key] for row in selected),
                  "p95": statistics.quantiles([row[key] for row in selected], n=20)[18]}
            for key in (*METRICS, "overdraw")
        }
        record["sampled_submissions"] = [row["submission"] for row in selected]
    else:
        digest_fold = fold_rows(pubs)
        if digest_fold != folds[count, ticks]:
            raise ValueError(f"retained complete timeline fold differs at {count}/{ticks}")
        record["timeline_fold"] = digest_fold
    reused = sum(row["reused"] for row in pubs)
    skipped = sum(row["skipped_interpolation"] for row in pubs)
    if not reused or skipped != reused:
        raise ValueError("no slot reuse, or a reused slot interpolated across identity")
    record.update(reused=reused, skipped_interpolation=skipped, checkpoints=matched)


def encode_source_frames(frames, images, files, extent):
    # Decode and verify each submitted source before the native PNG encoder
    # writes temporary, exact frames for the elapsed-time preview.
    width, height = extent
    pattern = files / "ordinal-%06d.png"
    command = ["ffmpeg", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba",
               "-s", f"{width}x{height}", "-i", "-", "-c:v", "png",
               "-compression_level", "1", "-threads", "4", "-start_number", "0", str(pattern)]
    with subprocess.Popen(command, stdin=subprocess.PIPE) as encoder:
        try:
            for raw in frames:
                encoder.stdin.write(raw)
        finally:
            encoder.stdin.close()
        if encoder.wait():
            raise RuntimeError("PNG encoder failed")
    for ordinal, image in enumerate(images):
        (files / f"ordinal-{ordinal:06}.png").rename(files / f'{image["submission"]:06}.png')


def review_crops(images, files, out, extent):
    width, height = extent
    size = (448, 256)
    crop = f"crop={size[0]}:{size[1]}:{(width-size[0])//2}:{(height-size[1])//2}"
    for tick in (160, 350, 950):
        first = next(index for index, image in enumerate(images) if image["tick"] >= tick)
        sequence = images[first:first + 12]
        folder = out / f"overlap-{tick}"
        folder.mkdir()
        for index, row in enumerate(sequence):
            invoke(["ffmpeg", "-v", "error", "-i", files / f'{row["submission"]:06}.png',
                    "-vf", crop, "-frames:v", 1, folder / f"{index:02}.png"], timeout=30)
        (folder / "frames.json").write_text(json.dumps(sequence, indent=2))
        invoke(["ffmpeg", "-v", "error", "-start_number", "0", "-i", folder / "%02d.png",
                "-vf", "tile=4x3", "-frames:v", 1, folder / "sheet.png"], timeout=30)

def capture_output(record, source, out, mode):
    if record["mode"] != mode:
        raise ValueError("wrong T2 capture mode")
    images = record["images"]
    if record["expected"] != len(images) or len(record["hashes"]) != len(images):
        raise ValueError("missing submitted images")
    if len({row["submission"] for row in images}) != len(images):
        raise ValueError("duplicate submitted image")
    if not all(row["presented"] and row["draws"] == 1 and row["world_rows"] >= 10000 for row in images):
        raise ValueError("captured images did not come from the 10,000-body sprite view")
    out.mkdir(parents=True)
    [width, height] = images[0]["extent"]
    spool = source / ("frames.spool" if record["encoding"] == "ZstdDelta" else "frames.rgba")
    frames = decoded_frames(spool, record["encoding"], record["hashes"], width * height * 4, 1600)
    if mode == "fixed":
        for frame in frames:
            package(frame, out / "still.png", width, height)
    else:
        start = images[0]["submit_ns"]
        duration = images[-1]["submit_ns"] - start
        if duration < 20_000_000_000:
            raise ValueError(f"submitted realtime images span only {duration * 1e-9:.3f} seconds")
        if any(row.get("overload") for row in record["opportunities"]):
            raise ValueError("the realtime authority stopped on overload")
        if images[-1]["tick"] - images[0]["tick"] < 1200:
            raise ValueError("less than twenty seconds of actual Crowd replay")
        files = out / "png"
        files.mkdir()
        encode_source_frames(frames, images, files, (width, height))
        review_crops(images, files, out, (width, height))
        records = [{"submission_id": row["submission"], "submit_ns": row["submit_ns"] - start}
                   for row in images]
        movie = {"timebase": "realtime"}
        preview(out, movie, {"interval_end_ns": records[-1]["submit_ns"] + 16_666_667}, records)
        record["preview"] = movie
        for label, index in [("start", 0), ("middle", len(records) // 2), ("end", -1)]:
            frame = files / f'{images[index]["submission"]:06}.png'
            shutil.copy(frame, out / f"{label}.png")
        shutil.rmtree(files)
    (out / "record.json").write_text(json.dumps(record, indent=2) + "\n")


def run(args):
    costs = args.action == "crowd-costs"
    target = args.target
    commit = git("rev-parse", "HEAD")
    expected = retained()
    scratch_root = ROOT / "tmp"
    scratch_root.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch_root, prefix="render2d-crowd-") as folder:
        scratch = Path(folder)
        artifact, command = build(target, scratch)
        binary = artifact if target == "mac-metal" else artifact / "crowd_2d_view_bg.wasm"
        identity = dict(commit=commit, build=command, profile="release", artifact_sha256=digest(binary),
                        retained_sha256=digest(RETAINED))
        if args.action == "band":
            output = scratch / "band.json"
            invoke(device_lock.wrap("quiet", replay_command(artifact, "band", 10000, (320, 200), output)))
            receipt = json.loads(output.read_text()) | identity
            record(receipt, evidence_output(args, commit))
            return
        if args.action == "crowd-still":
            source = scratch / "close"
            data = replay(artifact, target, "fixed", 10000, (3456, 2234), 0, source, True)
            capture_output(data | identity, source, args.output, "fixed")
            print(args.output / "still.png", flush=True)
            return
        if args.action == "crowd-capture":
            modes = ("fixed", "realtime") if target == "mac-metal" else ("realtime",)
            for mode in modes:
                for close in [False, True]:
                    extent = (3456, 2234) if mode == "fixed" else (1920, 1080)
                    label = f"{mode}-{'close' if close else 'whole'}"
                    source = scratch / label
                    data = replay(artifact, target, mode, 10000, extent, 0, source, close)
                    try:
                        capture_output(data | identity, source, args.output / label, mode)
                    except (OSError, ValueError):
                        args.output.mkdir(parents=True, exist_ok=True)
                        (args.output / f"{label}-incomplete.json").write_text(json.dumps(data | identity))
                        raise
                    finally:
                        shutil.rmtree(source)
            return
        extents = EXTENTS if costs and target == "mac-metal" else ((1920, 1080),) if costs else ((320, 200),)
        all_runs = []
        for take in range(1, 3 if costs else 2):
            for extent in extents:
                for count in COUNTS:
                    tick_count = 240 if costs else next(tick for size, tick in expected[0] if size == count)
                    where = scratch / f"take-{take}-{extent[0]}-{count}"
                    started = time.time_ns()
                    load_before = load()
                    data = replay(artifact, target, args.action, count, extent, tick_count, where)
                    verify(data, target=target, count=count, extent=extent, ticks=tick_count, costs=costs, expected=expected)
                    data.update(take=take, started_ns=started, load_before=load_before, load_after=load())
                    all_runs.append(data)
                    print(json.dumps({key: value for key, value in data.items()
                                      if key not in ("publications", "samples", "checkpoints", "sampled_submissions")}),
                          flush=True)
        receipt = identity | {"target": target, "workload": "retained Crowd", "runs": all_runs}
        if costs:
            receipt["tripwires"] = tripwires(all_runs)
        record(receipt, evidence_output(args, commit))


def evidence_output(args, commit):
    if args.output:
        return args.output
    if PROOF.is_dir():
        return PROOF / f"{args.action}-{args.target}-{commit[:12]}.json"
    return None


def tripwires(runs):
    flags = []
    previous = {}
    previous_size = {}
    for run in runs:
        row = run["timings"]
        key = run["count"], tuple(run["extent"])
        ns = row["frame_cpu_ns"]["p95"] + row["frame_gpu_ns"]["p95"]
        if run["target"] == "mac-metal" and run["count"] == 10000 and ns > 1e9 / 120:
            flags.append(dict(take=run["take"], extent=run["extent"], count=run["count"], cpu_plus_gpu_p95_ns=ns))
        if key in previous and ns > previous[key] * 1.25:
            flags.append(dict(take=run["take"], extent=run["extent"], count=run["count"], paired_p95_ratio=ns / previous[key]))
        previous[key] = ns
        progression = run["take"], tuple(run["extent"])
        if progression in previous_size:
            prior_count, prior_shading, prior_ns = previous_size[progression]
            expected_growth = (run["count"] / prior_count) * (row["shaded_pixels"]["p50"] / prior_shading)
            if ns > prior_ns * expected_growth:
                flags.append(dict(take=run["take"], extent=run["extent"], count=run["count"],
                                  p95_cost_growth=ns / prior_ns, row_times_shading_growth=expected_growth))
        previous_size[progression] = (run["count"], row["shaded_pixels"]["p50"], ns)
    return flags


def record(receipt, output):
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps(receipt, separators=(",", ":")) + "\n")
    print(json.dumps({key: value for key, value in receipt.items() if key != "runs"}), flush=True)
