#!/usr/bin/env python3
"""Measure the prepared interface stage on Metal and Chrome WebGPU."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time
from contextlib import ExitStack

import background_launch
import game_ui_status
import game_ui_menu


ROOT = Path(__file__).resolve().parents[1]
BEFORE = "cbb05f15bd17a87940bd913b51ffe61713ff822a"
GAME = Path("examples/v1-game")
PASS = "interface stage"
SPRITE_EXTENTS = ((1920, 1080), (3456, 2234))
MODES = ("8-bit", "float")
WORKLOADS = ("absent", "empty", "loaded")
BASE_CARGO = ("cargo", "build", "--release", "--locked", "--offline")
FIXED_ENV = {
    key: value for key, value in os.environ.items()
    if not key.startswith("THRUM_")
}


def run(args, *, cwd=ROOT, env=None):
    subprocess.run(args, cwd=cwd, env=env, check=True)


def output(args, *, cwd=ROOT, env=None):
    return subprocess.check_output(args, cwd=cwd, env=env, text=True).strip()


def load():
    return output(["sysctl", "-n", "vm.loadavg"])


def digest(file):
    with file.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def read(path):
    return json.loads(path.read_text())


def snapshot_main(directory):
    """The harness is the same in both builds; the old sample has no interface field."""
    directory.mkdir()
    with subprocess.Popen(["git", "archive", BEFORE], cwd=ROOT, stdout=subprocess.PIPE) as archive:
        subprocess.run(["tar", "-xf", "-", "-C", directory], stdin=archive.stdout, check=True)
        if archive.wait():
            raise RuntimeError(f"git archive failed for {BEFORE}")
    example = GAME / "examples/interface_cost.rs"
    shutil.copyfile(ROOT / example, directory / example)
    support = directory / GAME / "examples/support"
    support.mkdir(exist_ok=True)
    (support / "interface_cost.rs").write_text(
        "pub(crate) fn stats(_: &thrum_render::runtime::FrameSample) -> serde_json::Value {\n"
        "    serde_json::Value::Null\n}\n"
    )


def build_native(tree, target, destination):
    env = {**FIXED_ENV, "CARGO_TARGET_DIR": str(target)}
    run([*BASE_CARGO, "-p", "v1-game", "--example", "interface_cost"], cwd=tree, env=env)
    binary = target / "release/examples/interface_cost"
    shutil.copy2(binary, destination)
    return {"binary": destination, "sha256": digest(destination), "profile": "release"}


def cook_store(directory, target):
    run([*BASE_CARGO, "-p", "thrum-cook"], env={**FIXED_ENV, "CARGO_TARGET_DIR": str(target)})
    store = directory / "store"
    run([target / "release/thrum-cook", "cook", GAME / "assets/showcase", store], env=FIXED_ENV)
    return store


def finite(value):
    return isinstance(value, (int, float)) and math.isfinite(value)


def native_arm(binary, revision, name, extent, mode, store=None):
    env = {**FIXED_ENV, "THRUM_SCENE": "sprites", "THRUM_SPRITE_ROWS": "10000"}
    args = [binary["binary"], mode, *map(str, extent)]
    if store:
        env.update(THRUM_SCENE="valley", THRUM_ASSET_STORE=str(store))
        args.append(GAME / "routes/moving-v1.json")
    elif name != "absent":
        env.update(THRUM_SCENE="interface", THRUM_INTERFACE_ROWS="0" if name == "empty" else "2000")
    before = load()
    record = json.loads(output(args, env=env))
    after = load()
    record.update(name=name, commit=revision, profile="release", binary_sha256=binary["sha256"],
                  load_before=before, load_after=after)
    if (record["extent"] != list(extent) or record["mode"] != mode
            or len(record["samples"]) != 32 or bool(record["route_origin"]) != bool(store)):
        raise ValueError("incomplete native cost arm")
    if not all(finite(s["cpu_ns"]) and finite(s["gpu_pass_span_ns"])
               and finite(s["present_ns"]) for s in record["samples"]):
        raise ValueError("missing native frame timestamps")
    active = name != "absent"
    if (PASS in record["passes"]) != (active and mode == "8-bit"):
        raise ValueError("wrong native cost graph")
    for s in record["samples"]:
        if (s["interface"] is not None) != active:
            raise ValueError("missing or unexpected Metal interface record")
        if active and (s["interface"]["extent_mismatch"] or s["interface"]["dropped_rows"]):
            raise ValueError("incomplete paint workload")
        if mode == "8-bit" and active and not finite(s["interface_ns"]):
            raise ValueError("missing interface stage timestamp")
    record["shares_present_pass"] = active and mode == "float"
    record["load_bytes"] = record["store_bytes"] = extent[0] * extent[1] * 4 if active and mode == "8-bit" else 0
    return record


def measure_upload(record, accessor):
    upload = [accessor(s) for s in record["samples"]]
    if record["name"] == "loaded" and (not any(upload) or 0 not in upload):
        raise ValueError("missing unchanged or wholly changed paint-list sample")
    if record["name"] == "empty" and any(upload):
        raise ValueError("empty paint list uploaded bytes after warmup")
    record["uploaded_bytes"] = sorted(set(upload))


def median(record, key):
    return statistics.median(row[key] for row in record["samples"])


def costs_native(destination, revision, scratch):
    old_tree = scratch / "before"
    snapshot_main(old_tree)
    before = build_native(old_tree, scratch / "before-target", scratch / "old-interface-cost")
    target = scratch / "after-target"
    after = build_native(ROOT, target, scratch / "new-interface-cost")
    store = cook_store(scratch, target)
    builds = {"before": (before, BEFORE), "after": (after, revision)}
    comparisons = []
    for index, order in enumerate((("before", "after"), ("after", "before")), 1):
        paired = {}
        for scene, extent in (("sprites", SPRITE_EXTENTS[0]), ("valley", (1280, 720))):
            measurements = [
                native_arm(*builds[arm], "absent", extent, "8-bit",
                           store=store if scene == "valley" else None)
                for arm in order
            ]
            keyed = dict(zip(order, measurements, strict=True))
            paired[scene] = {
                "order": order, **keyed,
                "gpu_span_fraction_change": (
                    median(keyed["after"], "gpu_pass_span_ns")
                    / median(keyed["before"], "gpu_pass_span_ns") - 1
                ),
            }
        cases = []
        for extent in SPRITE_EXTENTS:
            for mode in MODES:
                arms = [native_arm(after, revision, name, extent, mode) for name in WORKLOADS]
                for arm in arms[1:]:
                    measure_upload(arm, lambda sample: sample["interface"]["uploaded_bytes"])
                measurement = {"extent": extent, "mode": mode, "arms": arms}
                if mode == "float":
                    # The transform and paint share one render pass. Subtract the
                    # same pass with an empty list to isolate incremental paint work.
                    measurement["paint_gpu_delta_ns"] = median(arms[2], "present_ns") - median(arms[1], "present_ns")
                    measurement["empty_gpu_delta_ns"] = median(arms[1], "present_ns") - median(arms[0], "present_ns")
                cases.append(measurement)
        record = {"run": index, "paired_no_interface": paired, "cases": cases}
        comparisons.append(record)
        write(destination / f"metal-{index}.json", record)
    return {
        "target": "mac-metal", "commit": revision, "before_commit": BEFORE,
        "runs": [f"metal-{index}.json" for index in (1, 2)],
        "float_gpu_method": "Paired difference of median present-pass time on the same extent and scene",
        "paired_gpu_tripwires": [
            {"run": run_record["run"], "scene": scene,
             "fraction": paired["gpu_span_fraction_change"]}
            for run_record in comparisons
            for scene, paired in run_record["paired_no_interface"].items()
            if paired["gpu_span_fraction_change"] >= 0.25
        ],
    }


def costs_chrome(destination, revision, target, scratch):
    web = target / "v1-game-web-proving"
    run(["sh", GAME / "web/build.sh", "--proving"],
        env={**FIXED_ENV, "CARGO_TARGET_DIR": str(target)})
    for index in (1, 2):
        directory = scratch / f"chrome-{index}"
        before = load()
        run(["node", "scripts/check_v1_browser.mjs", "--case", "interface-stage-cost",
             "--web-root", web, "--output", directory])
        after = load()
        record = read(directory / "interface-stage-cost.json")
        cases = record["rows"]
        if record["commit"] != revision or len(cases) != 6:
            raise ValueError("incomplete Chrome cost record")
        for case in cases:
            active = case["name"] != "absent"
            if ((case["srgb_views"] > 0) != active or len(case["samples"]) != 32
                    or (PASS in case["passes"]) != active):
                raise ValueError("incomplete Chrome interface case")
            if active:
                for sample in case["samples"]:
                    interface = sample["interface"]
                    if not all(finite(interface[key]) for key in ("encode_cpu_ns", "upload_cpu_ns", "gpu_ns")):
                        raise ValueError("incomplete Chrome timestamp record")
                measure_upload(case, lambda sample: sample["interface"]["uploaded_bytes"])
        record.update(load_before=before, load_after=after, profile="release")
        retained = destination / directory.name
        retained.mkdir(exist_ok=True)
        write(retained / "interface-stage-cost.json", record)
        shutil.copy2(directory / "browser-gpu.json", retained / "browser-gpu.json")
    return {"target": "chrome-webgpu", "commit": revision,
            "runs": [f"chrome-{index}/interface-stage-cost.json" for index in (1, 2)]}


def font_costs(destination, revision, target, scratch):
    run([*BASE_CARGO, "-p", "v1-game", "--example", "font_cost"],
        env={**FIXED_ENV, "CARGO_TARGET_DIR": str(target)})
    binary = target / "release/examples/font_cost"
    records = []
    for index in (1, 2):
        before = load()
        record = json.loads(output([binary, scratch / f"run-{index}"], env=FIXED_ENV))
        record.update(run=index, commit=revision, profile="release", binary_sha256=digest(binary),
                      load_before=before, load_after=load())
        if [font["font"] for font in record["products"]] != ["type", "pixel"]:
            raise ValueError("incomplete font record")
        for font, sheet_count in zip(record["products"], (3, 1), strict=True):
            sheets = font["sheet_bytes"]
            if (not isinstance(font["cook_ns"], int) or font["table_bytes"] <= 0
                    or len(sheets) != 3
                    or not all(type(size) is int and (size > 0 if scale < sheet_count else size == 0)
                               for scale, size in enumerate(sheets))):
                raise ValueError("missing font cook or byte accounting")
            if ([arm["glyphs"] for arm in font["layout"]] != [10, 100, 1000]
                    or not all(len(arm["raw_cpu_ns"]) == 32
                               and all(finite(ns) for ns in arm["raw_cpu_ns"])
                               for arm in font["layout"])):
                raise ValueError("missing CPU layout timings")
        if ([row["scale"] for row in record["resident"]] != [1, 2, 3]
                or not all(row["bytes"] > 0 and row["drawn"] == 1 for row in record["resident"])):
            raise ValueError("incomplete committed font residency")
        filename = f"font-metal-{index}.json"
        write(destination / filename, record)
        records.append(filename)
    return {"target": "mac-metal", "commit": revision, "runs": records}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["costs", "window", "route", "drops", "second-app"])
    parser.add_argument("--target", required=True, choices=["mac-metal", "chrome-webgpu"])
    parser.add_argument("--output", type=Path)
    parser.add_argument("--fonts", action="store_true")
    parser.add_argument("--layout", action="store_true")
    parser.add_argument("--events", action="store_true")
    args = parser.parse_args()
    revision = output(["git", "rev-parse", "HEAD"])
    if args.mode == "second-app":
        import game_ui_crowd
        destination = args.output or ROOT / ".orchestrate/evidence/GAME-UI/WP6" / args.target / str(time.time_ns())
        # verify_mac builds and cooks first, then enters the lease only around its window.
        game_ui_crowd.run(ROOT, args.target, destination.resolve(), revision,
                          lambda: background_launch.native_entry(existing=args.target != "mac-metal"))
        return
    if args.fonts and args.target != "mac-metal":
        parser.error("--fonts requires --target mac-metal")
    if args.mode == "window" and args.target != "mac-metal":
        parser.error("window requires the Mac target")
    menu = args.events or args.mode in {"route", "drops"}
    if menu and args.target != "mac-metal":
        parser.error("route, drops and --events require --target mac-metal")
    package = "WP4" if menu else "WP3" if args.layout or args.mode == "window" else "WP2" if args.fonts else "WP1"
    scratch = ROOT / f"tmp/game-ui-{package.lower()}"
    scratch.mkdir(parents=True, exist_ok=True)
    label = args.mode if args.mode != "costs" else f"costs-{args.target}"
    destination = args.output or Path(".orchestrate/evidence/GAME-UI") / package / label
    destination = destination.resolve()
    destination.mkdir(parents=True, exist_ok=True)
    target = ROOT / "target"
    windowed = menu or args.mode == "window"
    with ExitStack() as stack:
        work = stack.enter_context(tempfile.TemporaryDirectory(prefix="cost-", dir=scratch))
        # Compile and cook before the lease; the window runs' own build and cook calls then find them made.
        if menu:
            subprocess.run(game_ui_menu.BUILD, cwd=ROOT, check=True)
        elif args.mode == "window":
            subprocess.run(game_ui_status.WINDOW_BUILD, cwd=ROOT, check=True)
        if windowed:
            game_ui_status.prepare_store(ROOT, Path(work))
        stack.enter_context(background_launch.native_entry(existing=not windowed))
        env = {**FIXED_ENV, **{key: os.environ[key] for key in
               (*background_launch.PANEL_KEYS, "THRUM_DISPLAY", background_launch.VIRTUAL_ID) if key in os.environ}}
        if menu:
            record = game_ui_menu.run(ROOT, destination, Path(work), revision, env,
                                      args.mode, load, digest)
        elif args.mode == "window":
            record = game_ui_status.windows(ROOT, destination, Path(work), revision, env)
        elif args.layout:
            record = game_ui_status.costs(ROOT, destination, Path(work), revision, FIXED_ENV,
                                          args.target, load, digest)
        elif args.fonts:
            record = font_costs(destination, revision, target, Path(work))
        elif args.target == "mac-metal":
            record = costs_native(destination, revision, Path(work))
        else:
            record = costs_chrome(destination, revision, target, Path(work))
        record.update(background_launch.display_metadata())
    write(destination / "summary.json", record)
    print(destination / "summary.json")


if __name__ == "__main__":
    main()
