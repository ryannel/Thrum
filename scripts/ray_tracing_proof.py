#!/usr/bin/env python3
"""Metal proofs for cooked ray geometry and fixed traced/raster valley pairs."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from rust_compiler import CHANNEL


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "tests/fixtures/ray-tracing"
VIEWS = (
    ("valley", 0, 0),
    ("contact", 0, -13),
    ("west", -12, -8),
    ("east", 13, -8),
)


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def run_test(case, *, release=False, extra_env=None):
    args = ["rustup", "run", CHANNEL, "cargo", "test", "--locked", "--offline"]
    if release:
        args.append("--release")
    args.extend(["-p", "v1-game", "--features", "draw-probe", "--test", "it",
                 "--", f"ray_tracing::{case}", "--exact", "--nocapture"])
    if release:
        args.append("--ignored")
    result = subprocess.run(
        args, cwd=ROOT, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        env=dict(os.environ, THRUM_REQUIRE_GPU="1", **(extra_env or {})),
    )
    if result.returncode:
        print(result.stdout, end="")
        result.check_returncode()
    rows = [json.loads(line.split("ray proof ", 1)[1]) for line in result.stdout.splitlines()
            if "ray proof " in line]
    if not rows or "1 passed" not in result.stdout:
        raise ValueError(f"{case} did not run and record evidence on Metal: {result.stdout}")
    return rows


def proof(case):
    reference = None
    if case == "demand":
        scratch = ROOT / "tmp/ray-tracing-m2"
        scratch.mkdir(parents=True, exist_ok=True)
        with TemporaryDirectory(prefix="demand-", dir=scratch) as directory:
            pixels = Path(directory) / "ordinary.rgba"
            rows = run_test(case, extra_env={"THRUM_RAY_DEMAND_BYTES": str(pixels)})
            sha256 = hashlib.sha256(pixels.read_bytes()).hexdigest()
        reference = json.loads((EVIDENCE / "demand-main.json").read_text())
        if sha256 != reference["rgba_sha256"]:
            raise ValueError(f"no-demand bytes differ from {reference['revision']}: {sha256}")
        rows[0]["rgba_sha256"] = sha256
    else:
        rows = run_test(case)
    result = {"revision": command("git", "rev-parse", "HEAD"), "target": "mac-metal",
              "proof": case, "observations": rows}
    if reference:
        result["main_reference"] = reference
    return result


def capture(output, binary, store):
    output.mkdir(parents=True, exist_ok=True)
    report = []
    for view, yaw, pitch in VIEWS:
        params = output / f"{view}.params.json"
        params.write_text(json.dumps({
            "world.paused": True, "sky.solar_time": 12, "camera.yaw": yaw,
            "camera.pitch": pitch,
        }) + "\n")
        pair = {"view": view, "yaw_degrees": yaw, "pitch_degrees": pitch, "frames": {}}
        for mode in ("drawn", "traced"):
            name = f"{view}-{mode}"
            directory = output / name
            env = dict(os.environ, THRUM_HARDWARE="ray-query", THRUM_RECIPE="apple-tile",
                       THRUM_TRACED_VIEW="on" if mode == "traced" else "off",
                       THRUM_ROUTE_OVERLAY="proof", THRUM_VALLEY_MESHES="on")
            subprocess.run(
                ["python3", "scripts/capture_v1_runtime.py", "--binary", str(binary),
                 "--store", str(store), "--output", str(directory), "--params", str(params),
                 "--case", "checkpoint", "--mode", "fixed", "--extent", "1280", "720"],
                cwd=ROOT, env=env, check=True, stdout=subprocess.DEVNULL,
            )
            manifest = json.loads((directory / "manifest.json").read_text())
            runtime = json.loads((directory / "runtime.json").read_text())
            if not (manifest["complete"] and runtime["mode"] == "fixed" and
                    "EXPERIMENTAL_RAY_QUERY" in runtime["enabled_features"] and
                    runtime["backend"] == "Metal" and runtime["recipe"] == "Ok(AppleTile)"):
                raise ValueError(f"incomplete or wrong capture device: {directory}")
            record, = manifest["records"]
            source = directory / "png" / f"{record['submission_id']:06}.png"
            shutil.copyfile(source, output / f"{name}.png")
            pair["frames"][mode] = {
                "file": f"{name}.png", **record, "adapter": runtime["adapter"],
                "backend": runtime["backend"], "recipe": runtime["recipe"],
                "feature": "ray-query required", "binary_sha256": manifest["binary_sha256"],
                "cooked_products_sha256": manifest["cooked_hashes"],
            }
        if pair["frames"]["drawn"]["rgba_sha256"] == pair["frames"]["traced"]["rgba_sha256"]:
            raise ValueError(f"the traced display selection did not take effect for {view}")
        report.append(pair)
    return {"revision": command("git", "rev-parse", "HEAD"), "mode": "fixed",
            "extent": [1280, 720], "views": report}


def shadow_capture(output, binary, exit_store, lamp_store, motion):
    """Use the authored exit route for Sun shadows and the valley for local lights."""
    route_path = ROOT / "examples/v1-game/routes/exit-flythrough.json"
    route = json.loads(route_path.read_text())
    output.mkdir(parents=True, exist_ok=True)
    rows = []

    def render(name, store, case, solar, trace_sun, lamps, eye=None, yaw=0, pitch=0):
        mode = "realtime" if motion else "fixed"
        directory = output / name
        params = output / f"{name}.params.json"
        params.write_text(json.dumps({
            "world.paused": True, "sky.solar_time": solar, "camera.yaw": yaw, "camera.pitch": pitch,
        }) + "\n")
        env = dict(os.environ, THRUM_HARDWARE="ray-query", THRUM_RECIPE="apple-tile",
                   THRUM_SUN_SHADOW_METHOD="traced" if trace_sun else "maps",
                   THRUM_LAMP_SHADOWS="on" if lamps else "off")
        if store == lamp_store:
            env["THRUM_ROUTE_OVERLAY"] = "lamp-stop"
        if eye is not None:
            env["THRUM_CAPTURE_FIXED_EYE"] = json.dumps(eye)
        capture_args = [
            "python3", "scripts/capture_v1_runtime.py", "--binary", str(binary),
            "--store", str(store), "--output", str(directory), "--params", str(params),
            "--case", case, "--mode", mode, "--extent", "1280", "720",
        ]
        if not motion:
            capture_args.extend(["--scene", "exit" if store == exit_store else "valley"])
        if motion:
            capture_args.extend(["--route", str(route_path), "--defer"])
        if not (directory / "manifest.json").exists():
            subprocess.run(capture_args, cwd=ROOT, env=env, check=True)
        if motion:
            return
        manifest = json.loads((directory / "manifest.json").read_text())
        runtime = json.loads((directory / "runtime.json").read_text())
        resolved = "Traced" if trace_sun else "Maps"
        selections = [row["shadow_selection"] for row in runtime["images"] if "shadow_selection" in row]
        if not selections:
            selections = [row["shadow_selection"] for row in runtime["gpu"]]
        if not (manifest["complete"] and runtime["mode"] == "fixed"
                and runtime["backend"] == "Metal" and runtime["recipe"] == "Ok(AppleTile)"
                and "EXPERIMENTAL_RAY_QUERY" in runtime["enabled_features"]
                and selections and all(row["sun"] == resolved and row["lamps"] == lamps
                                       and row["fallback"] is None for row in selections)):
            raise ValueError(f"wrong device or shadow selection: {name}")
        record = manifest["records"][-1]
        image = f"{name}.png"
        shutil.copyfile(directory / "png" / f"{record['submission_id']:06}.png", output / image)
        rows.append({"view": name, "solar_hour": solar, "eye": eye, "yaw": yaw, "pitch": pitch,
                     "adapter": runtime["adapter"], "registry_digest": runtime["registry_digest"],
                     "recipe": runtime["recipe"], "selection": selections[-1],
                     "binary_sha256": manifest["binary_sha256"], "record": record, "image": image,
                     "source_revision": manifest["source_revision"], "source_digest": manifest["build_source_digest"]})

    if motion:
        render("route", exit_store, "exit-route", route["start"]["solar_hours"], True, False)
        return None
    stops = [("contact", route["keys"][0])]
    for stop in route["checkpoints"]:
        tick = stop["tick"]
        before, after = next((a, b) for a, b in zip(route["keys"], route["keys"][1:])
                             if a["tick"] <= tick <= b["tick"])
        alpha = (tick - before["tick"]) / (after["tick"] - before["tick"])
        def lerp(a, b):
            return a + (b - a) * alpha
        stops.append((stop["name"], {
            "eye": [lerp(a, b) for a, b in zip(before["eye"], after["eye"])],
            "yaw_degrees": lerp(before["yaw_degrees"], after["yaw_degrees"]),
            "pitch_degrees": lerp(before["pitch_degrees"], after["pitch_degrees"]),
        }))
    for solar, time in ((12, "noon"), (17.4, "low"), (17.9, "dusk")):
        for stop, key in stops:
            for traced in (False, True):
                method = "traced" if traced else "maps"
                render(f"{time}-{stop}-{method}", exit_store, "checkpoint", solar, traced, False,
                       key["eye"], key["yaw_degrees"], key["pitch_degrees"])
    for lamps in (False, True):
        render("lamps-on" if lamps else "lamps-off", lamp_store, "checkpoint", 0, False, lamps,
               eye=[0.0, 242.4, 2.5], yaw=0, pitch=-18)
    return {"revision": command("git", "rev-parse", "HEAD"), "mode": "fixed",
            "extent": [1280, 720], "views": rows}


def stops():
    route = json.loads((ROOT / "examples/v1-game/routes/exit-flythrough.json").read_text())
    poses = {"contact": route["keys"][0]}
    for stop in route["checkpoints"]:
        tick = stop["tick"]
        before, after = next(
            (a, b) for a, b in zip(route["keys"], route["keys"][1:])
            if a["tick"] <= tick <= b["tick"]
        )
        fraction = (tick - before["tick"]) / (after["tick"] - before["tick"])

        def between(a, b):
            return a + fraction * (b - a)

        poses[stop["name"]] = {
            "eye": [between(a, b) for a, b in zip(before["eye"], after["eye"])],
            **{key: between(before[key], after[key])
               for key in ("yaw_degrees", "pitch_degrees")},
        }
    return poses


def capture_soft(args):
    args.output.mkdir(parents=True, exist_ok=True)
    directory = args.output / args.name
    params = args.output / f"{args.name}.params.json"
    pose = stops()[args.stop] if args.eye is None else {
        "eye": args.eye, "pitch_degrees": args.pitch, "yaw_degrees": args.yaw,
    }
    params.write_text(json.dumps({
        "world.paused": True, "sky.solar_time": args.solar,
        "camera.yaw": pose["yaw_degrees"], "camera.pitch": pose["pitch_degrees"],
    }) + "\n")
    env = dict(os.environ, THRUM_HARDWARE="ray-query", THRUM_RECIPE="apple-tile",
               THRUM_SUN_SHADOW_METHOD="traced", THRUM_SUN_PENUMBRA=args.penumbra,
               THRUM_CAPTURE_RENDERER_SIGNATURE="1", THRUM_CAPTURE_FIXED_EYE=json.dumps(pose["eye"]),
               THRUM_SUN_PROOF_GEOMETRY=args.geometry)
    cmd = [
        "python3", "scripts/capture_v1_runtime.py", "--binary", str(args.binary),
        "--store", str(args.store), "--output", str(directory), "--params", str(params),
        "--scene", "exit", "--case", args.scenario, "--mode", args.mode,
        "--extent", "1280", "720", "--source", args.source,
    ]
    if args.route:
        from run_v1_showcase import store_root

        env.pop("THRUM_CAPTURE_FIXED_EYE", None)
        route = json.loads((ROOT / "examples/v1-game/routes/exit-flythrough.json").read_text())
        route["cooked_root"] = store_root(args.store)
        route_file = args.output / f"{args.name}.route.json"
        route_file.write_text(json.dumps(route, indent=2) + "\n")
        cmd.extend(["--route", str(route_file)])
    if args.verify_only:
        cmd.append("--verify-only")
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    runtime = json.loads((directory / "runtime.json").read_text())
    records = runtime["images"]
    assert runtime["mode"] == args.mode and runtime["complete"], directory
    assert "renderer_signature" in runtime, directory
    assert runtime["backend"] == "Metal" and runtime["recipe"] == "Ok(AppleTile)", directory
    assert "EXPERIMENTAL_RAY_QUERY" in runtime["enabled_features"], directory
    assert records and all(row["shadow_selection"]["sun"] == "Traced" for row in records), directory
    expected = args.penumbra == "on"
    assert runtime.get("sun_penumbra", {}).get("enabled", False) == expected, directory


def soft_capture(argv):
    parser = argparse.ArgumentParser(description="Metal T2 Sun penumbra samples")
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/v1-game")
    parser.add_argument("--store", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--name", required=True)
    parser.add_argument("--stop", choices=stops(), default="contact")
    parser.add_argument("--solar", type=float, default=17.4)
    parser.add_argument("--penumbra", choices=("on", "off"), default="on")
    parser.add_argument("--mode", choices=("fixed", "realtime"), default="fixed")
    parser.add_argument("--scenario", default="checkpoint")
    parser.add_argument("--route", action="store_true")
    parser.add_argument("--verify-only", action="store_true")
    parser.add_argument("--source", choices=("sdr", "scene-linear"), default="sdr")
    parser.add_argument("--eye", type=float, nargs=3)
    parser.add_argument("--yaw", type=float, default=0)
    parser.add_argument("--pitch", type=float, default=0)
    parser.add_argument("--geometry", choices=("off", "fast", "ambient", "grounded-balloon", "joined", "separate"), default="off")
    capture_soft(parser.parse_args(argv))



def ensure_release_binary(binary):
    if binary.exists():
        return
    subprocess.run(
        ["cargo", "build", "--locked", "--offline", "--release", "-p", "v1-game"],
        cwd=ROOT,
        check=True,
    )


def ensure_exit_store(store):
    # Even a failed cook can publish HEAD. Check the incremental cook on every launch.
    store.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=store.parent) as scratch:
        source = Path(scratch) / "exit-source"
        shutil.copytree(ROOT / "examples/v1-game/assets/showcase", source)
        exit_dir = ROOT / "examples/v1-game/assets/exit"
        for item in exit_dir.iterdir():
            if item.is_file() and (item.name.startswith("terrain.") or item.name.startswith("exit-")):
                shutil.copyfile(item, source / item.name)
        subprocess.run(
            ["cargo", "run", "--locked", "--offline", "--release", "-p", "thrum-cook", "--",
             "cook", str(source), str(store), "--final"],
            cwd=ROOT,
            check=True,
        )


def parse_window_report(stdout):
    line = next(
        (row.strip() for row in reversed(stdout.splitlines()) if "shadow_selection=" in row and "recipe=" in row),
        None,
    )
    if line is None:
        raise ValueError(f"missing Mac window frames report in stdout:\n{stdout}")
    fields = {}
    for part in line.split("; "):
        if "=" in part:
            key, value = part.split("=", 1)
            fields[key.strip()] = value.strip()
    return line, fields


def _launch_cases(binary, base_env, cases, results):
    from background_launch import virtual_display

    with virtual_display(base_env) as (display_env, _receipt):
        for name, extra in cases:
            env = dict(display_env, **extra)
            proc = subprocess.run(
                [str(binary.resolve())],
                cwd=ROOT, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                timeout=120,
            )
            if proc.returncode != 0:
                raise ValueError(f"launch case {name!r} failed (exit {proc.returncode}):\n{proc.stdout}")
            raw_line, fields = parse_window_report(proc.stdout)
            presented = int(fields.get("presented", "0"))
            if presented < 1:
                raise ValueError(f"launch case {name!r} presented 0 frames: {raw_line}")
            results[name] = {"env": extra, "fields": fields, "report": raw_line}


def launch_proof(binary, store):
    ensure_release_binary(binary)
    ensure_exit_store(store)
    strip_keys = (
        "THRUM_RECIPE", "THRUM_HARDWARE", "THRUM_RAY_TRACED_SHADOWS",
        "THRUM_SUN_SHADOW_METHOD", "THRUM_SUN_PENUMBRA", "THRUM_LAMP_SHADOWS",
        "THRUM_AMBIENT_OCCLUSION", "THRUM_WINDOW_DEVICE_FAULT", "THRUM_TRACED_VIEW",
    )
    base_env = {k: v for k, v in os.environ.items() if k not in strip_keys}
    base_env.update(
        THRUM_SCENE="exit",
        THRUM_ASSET_STORE=str(store.resolve()),
        THRUM_V1_FRAMES="3",
    )
    cases = [
        ("opt-in", {"THRUM_RAY_TRACED_SHADOWS": "on"}),
        ("opt-in-portable", {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_RECIPE": "portable"}),
        ("opt-in-no-apple-tile", {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_WINDOW_DEVICE_FAULT": "hide-apple-tile"}),
        ("opt-in-no-ray-offer", {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_WINDOW_DEVICE_FAULT": "hide-ray-query"}),
        ("opt-in-device-retry", {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_WINDOW_DEVICE_FAULT": "fail-first-device"}),
        ("no-selection", {}),
    ]
    # A sleeping panel stops the shared virtual display's display link too, and
    # a window then never draws (presented=0, display_link_callbacks=0). Hold a
    # user-activity assertion for these short launches only, and release it as
    # soon as the last case ends.
    awake = None
    if sys.platform == "darwin" and shutil.which("caffeinate"):
        awake = subprocess.Popen(["caffeinate", "-u", "-t", str(120 * len(cases))])

    results = {}
    try:
        _launch_cases(binary, base_env, cases, results)
    finally:
        if awake is not None:
            awake.terminate()
            awake.wait()

    base = results["no-selection"]["fields"]
    assert base["recipe"] == "Ok(Portable)", base
    assert base["preferred_recipe_declined"] == "None", base
    assert base["hardware"] == "[]", base
    assert base["ray_query_enabled"] == "false", base
    assert base["sun_penumbra"] == "false", base
    assert "sun: Maps" in base["shadow_selection"] and "fallback: None" in base["shadow_selection"], base

    opt_in = results["opt-in"]["fields"]
    assert opt_in["recipe"] == "Ok(AppleTile)", opt_in
    assert opt_in["preferred_recipe_declined"] == "None", opt_in
    assert opt_in["ray_query_enabled"] == "true", opt_in
    assert opt_in["sun_penumbra"] == "true", opt_in
    assert "sun: Traced" in opt_in["shadow_selection"] and "fallback: None" in opt_in["shadow_selection"], opt_in
    assert "lamps: false" in opt_in["shadow_selection"], opt_in
    assert "method: Some(ScreenSpace)" in opt_in["ambient_occlusion"], opt_in

    portable = results["opt-in-portable"]["fields"]
    assert portable["recipe"] == "Ok(Portable)", portable
    assert portable["preferred_recipe_declined"] == "None", portable
    assert portable["sun_penumbra"] == "false", portable
    assert "sun: Maps" in portable["shadow_selection"] and "fallback: Some(UnsupportedRecipe)" in portable["shadow_selection"], portable

    no_apple = results["opt-in-no-apple-tile"]["fields"]
    assert no_apple["recipe"] == "Ok(Portable)", no_apple
    assert no_apple["preferred_recipe_declined"] == "Some(UnsupportedAppleTile)", no_apple
    assert no_apple["sun_penumbra"] == "false", no_apple
    assert "sun: Maps" in no_apple["shadow_selection"] and "fallback: Some(UnsupportedRecipe)" in no_apple["shadow_selection"], no_apple

    no_offer = results["opt-in-no-ray-offer"]["fields"]
    assert no_offer["recipe"] == base["recipe"], no_offer
    assert no_offer["preferred_recipe_declined"] == "None", no_offer
    assert no_offer["ray_query_enabled"] == "false", no_offer
    assert no_offer["enabled_features"] == base["enabled_features"], (no_offer["enabled_features"], base["enabled_features"])
    assert "does not offer" in no_offer["hardware"], no_offer["hardware"]
    assert "sun: Maps" in no_offer["shadow_selection"] and "fallback: Some(MissingRayQuery)" in no_offer["shadow_selection"], no_offer

    retry = results["opt-in-device-retry"]["fields"]
    assert retry["recipe"] == base["recipe"], retry
    assert retry["preferred_recipe_declined"] == "None", retry
    assert retry["ray_query_enabled"] == "false", retry
    assert retry["enabled_features"] == base["enabled_features"], (retry["enabled_features"], base["enabled_features"])
    assert "device request with preferred hardware failed" in retry["hardware"], retry["hardware"]
    assert "sun: Maps" in retry["shadow_selection"] and "fallback: Some(MissingRayQuery)" in retry["shadow_selection"], retry

    return {
        "revision": command("git", "rev-parse", "HEAD"),
        "target": "mac-metal",
        "proof": "launch",
        "binary": str(binary),
        "cases": results,
    }


RAY_KEYS = (
    "THRUM_RECIPE", "THRUM_HARDWARE", "THRUM_RAY_TRACED_SHADOWS", "THRUM_SUN_SHADOW_METHOD",
    "THRUM_SUN_PENUMBRA", "THRUM_LAMP_SHADOWS", "THRUM_AMBIENT_OCCLUSION", "THRUM_WINDOW_DEVICE_FAULT",
    "THRUM_TRACED_VIEW",
)
# WP6.3 is the opt-in as its launch line gives it; WP6.4 adds lamp shadows and traced occlusion.
OPT_IN_CONFIGS = {
    "wp63-opt-in": {"THRUM_RAY_TRACED_SHADOWS": "on"},
    "wp64-every-effect": {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_LAMP_SHADOWS": "on",
                          "THRUM_AMBIENT_OCCLUSION": "traced:1"},
}


def opt_in_captures(output, binary, exit_store, lamp_store, only=None):
    """WP6.3 and WP6.4: one capture session of the opt-in and of every effect together."""
    from run_v1_showcase import store_root

    route = json.loads((ROOT / "examples/v1-game/routes/exit-flythrough.json").read_text())
    route["cooked_root"] = store_root(exit_store)
    output.mkdir(parents=True, exist_ok=True)
    route_path = output / "exit-flythrough.route.json"
    route_path.write_text(json.dumps(route, indent=2) + "\n")
    contact = stops()["contact"]
    lamp_eye = {"eye": [0.0, 242.4, 2.5], "yaw_degrees": 0, "pitch_degrees": -18}
    base = {k: v for k, v in os.environ.items() if k not in RAY_KEYS}
    summary = {"revision": command("git", "rev-parse", "HEAD"), "configs": {}}
    for config, selection in OPT_IN_CONFIGS.items():
        folder = output / config
        folder.mkdir(parents=True, exist_ok=True)
        takes = [("noon-contact", "fixed", 12, contact, exit_store),
                 ("low-contact", "fixed", 17.4, contact, exit_store),
                 ("rest-low", "realtime", 17.4, contact, exit_store),
                 ("route", "realtime", None, None, exit_store),
                 ("route-passes", "realtime", None, None, exit_store)]
        if config == "wp64-every-effect":
            takes[2:2] = [("dusk-contact", "fixed", 17.9, contact, exit_store),
                          ("night-contact", "fixed", 0, contact, exit_store),
                          ("night-lamps", "fixed", 0, lamp_eye, lamp_store)]
        reports = {}
        for name, mode, solar, pose, store in takes:
            if only and name not in only:
                continue
            directory = folder / f"raw-{name}"
            env = dict(base, **selection)
            args = ["python3", "scripts/capture_v1_runtime.py", "--binary", str(binary),
                    "--store", str(store), "--output", str(directory), "--mode", mode,
                    "--extent", "1280", "720"]
            if name.startswith("route"):
                args += ["--case", "exit-route", "--scene", "exit", "--route", str(route_path)]
                if name == "route-passes":
                    # The frame's pass names come from a capture-off run of the same route.
                    env["THRUM_CAPTURE_PASS_TIMINGS"] = "on"
                    args.append("--observer-only")
            else:
                # A checkpoint is fixed-time only; `sun-settle` is the realtime take of a paused
                # world from a fixed eye, which shows the settled penumbra at rest.
                case = "sun-settle" if mode == "realtime" else "checkpoint"
                params = folder / f"{name}.params.json"
                params.write_text(json.dumps({
                    "world.paused": True, "sky.solar_time": solar,
                    "camera.yaw": pose["yaw_degrees"], "camera.pitch": pose["pitch_degrees"],
                }) + "\n")
                env["THRUM_CAPTURE_FIXED_EYE"] = json.dumps(pose["eye"])
                # Warm a still until its history holds steady frames, so late residency under
                # machine load cannot restart it just before the take.
                env["THRUM_CAPTURE_SETTLE_HISTORY"] = "48"
                scene = "valley" if store == lamp_store else "exit"
                if scene == "valley":
                    env["THRUM_ROUTE_OVERLAY"] = "lamp-stop"
                args += ["--case", case, "--scene", scene, "--params", str(params)]
            for attempt in range(3):
                if directory.exists():
                    shutil.rmtree(directory)
                subprocess.run(args, cwd=ROOT, env=env, check=True)
                manifest = json.loads((directory / "manifest.json").read_text())
                runtime = json.loads((directory / "runtime.json").read_text())
                # A fixed checkpoint has been seen to report ready at its second submission,
                # before the terrain was installed. A still is judged only once its history
                # covers the penumbra's settle length.
                settle = (runtime.get("sun_penumbra") or {}).get("settle_frames") or 16
                if mode != "fixed" or runtime["images"][-1]["history"][0] >= settle:
                    break
                print(f"{config}/{name}: still taken at history {runtime['images'][-1]['history']}, "
                      f"before settle length {settle}; taking it again", file=sys.stderr)
            else:
                raise ValueError(f"{config}/{name}: no settled still in three takes")
            selections = [row["shadow_selection"] for row in runtime["images"] if "shadow_selection" in row]
            passes = sorted({name for row in runtime["gpu"] for name in (row.get("gpu_pass_ns") or {})})
            report = {
                "name": name, "mode": mode, "solar_hour": solar, "pose": pose,
                "launch_settings": selection, "backend": runtime["backend"], "adapter": runtime["adapter"],
                "recipe": runtime["recipe"], "registry_digest": runtime["registry_digest"],
                "hardware": runtime["hardware"], "enabled_features": runtime["enabled_features"],
                "sun_penumbra": runtime.get("sun_penumbra"), "shadow_selection": selections[-1] if selections else None,
                "shadow_selections_agree": all(row == selections[0] for row in selections),
                "ambient_occlusion": runtime.get("resolved_ambient_occlusion"),
                "ray_quality_knobs": runtime.get("ray_quality_knobs"), "pass_names": passes,
                "binary_sha256": manifest["binary_sha256"], "source_revision": manifest["source_revision"],
                "complete": manifest["complete"], "frame_count": len(manifest["records"]),
                "history": runtime["images"][-1].get("history") if runtime["images"] else None,
            }
            if mode == "fixed":
                record = manifest["records"][-1]
                shutil.copyfile(directory / "png" / f"{record['submission_id']:06}.png", folder / f"{name}.png")
            (folder / f"{name}-report.json").write_text(json.dumps(report, indent=2) + "\n")
            reports[name] = report
        summary["configs"][config] = reports
    return summary


def main():
    if sys.argv[1:2] == ["soft-capture"]:
        soft_capture(sys.argv[2:])
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=["edit", "casters", "lifecycle", "demand", "stills",
                                         "contributions", "sun-out", "shadow-stills", "shadow-motion", "launch",
                                         "opt-in-captures"])
    parser.add_argument("--output", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--store", type=Path)
    parser.add_argument("--lamp-store", type=Path)
    parser.add_argument("--only", nargs="*")
    args = parser.parse_args()
    if args.case == "launch":
        binary = args.binary or (ROOT / "target/release/v1-game")
        store = args.store or (ROOT / "tmp/ray-tracing-wp6/exit-store")
        result = launch_proof(binary, store)
        destination = args.output
    elif args.case == "opt-in-captures":
        if args.output is None or args.store is None or args.lamp_store is None:
            parser.error("opt-in captures need an output folder, the exit store and the valley lamp store")
        binary = args.binary or (ROOT / "target/release/v1-game")
        result = opt_in_captures(args.output, binary, args.store, args.lamp_store, args.only)
        destination = args.output / "session-summary.json"
    elif args.case == "stills":
        binary = args.binary or Path("target/debug/v1-game")
        if args.output is None or args.store is None:
            parser.error("stills requires a T2 output directory and the cooked valley store")
        result = capture(args.output, binary, args.store)
        destination = args.output / "capture.json"
    elif args.case in ("shadow-stills", "shadow-motion"):
        binary = args.binary or Path("target/debug/v1-game")
        motion = args.case == "shadow-motion"
        if args.output is None or args.store is None or (not motion and args.lamp_store is None):
            parser.error("shadow capture needs an output folder, an exit store and, for stills, a valley lamp store")
        result = shadow_capture(args.output, binary, args.store, args.lamp_store, motion)
        if result is None:
            return
        destination = args.output / "capture.json"
    else:
        result = proof(args.case.replace("-", "_"))
        destination = args.output
    text = json.dumps(result, indent=2) + "\n"
    if destination:
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(text)
    print(text, end="")


if __name__ == "__main__":
    main()
