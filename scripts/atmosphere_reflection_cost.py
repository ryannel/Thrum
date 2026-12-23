"""Compare the two sky reflection filters on matched full refreshes of the valley route on Metal.

    python3 scripts/atmosphere_reflection_cost.py build OUTPUT    # outside the locks
    python3 scripts/atmosphere_reflection_cost.py measure OUTPUT [clear|overlay]  # under `lock quiet`

Each sky runs the same submissions four times, original filter first and then chain first.
Level 0's pass also builds the chain, so every pass the chain adds is in the summed levels.
"""
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys

from atmosphere_chart_cost import STAGES, jsonl
from run_v1_showcase import MOVING_ROUTE, SOURCE
from t2_load import LoadRecord

ROOT = Path(__file__).resolve().parent.parent
LEVELS = STAGES[2:]
READERS = ("synthetic forward opaque",)
ARMS = {"full": 1, "chain": 0}
SKIES = {"clear": {}, "overlay": {"THRUM_CLOUDS": "sky", "THRUM_CLOUD_PRESET": "broken"}}
ORDERS = {"full first": ("full", "chain"), "chain first": ("chain", "full")}


def build(output):
    output.mkdir(parents=True)
    subprocess.run(["cargo", "build", "--release", "--locked", "--offline", "-p", "v1-game", "-p", "thrum-cook"],
                   cwd=ROOT, check=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "release"
    subprocess.run([target / "thrum-cook", "cook", SOURCE, output / "store"], cwd=ROOT, check=True)
    shutil.copy2(target / "v1-game", output / "v1-game")
    route = json.loads(MOVING_ROUTE.read_text())
    route["render_extent"] = [1920, 1080]
    route["start"]["solar_hours"] = 16.0
    route["overlay"] = "off"
    (output / "route.json").write_text(json.dumps(route) + "\n")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    changed = subprocess.check_output(["git", "status", "--porcelain", "--", "crates", "examples"], cwd=ROOT, text=True)
    (output / "build.json").write_text(json.dumps({"revision": revision, "uncommitted": changed.splitlines()}) + "\n")


def take(output, name, arm, sky):
    folder = output / name
    folder.mkdir()
    env = {key: value for key, value in os.environ.items() if not key.startswith("THRUM_")}
    env.update(THRUM_ASSET_STORE=str(output / "store"), THRUM_SCENE="valley", THRUM_RECIPE="portable",
               THRUM_RECONSTRUCTION="taau", THRUM_GOVERNOR="off", THRUM_CAPTURE_ROUTE=str(output / "route.json"),
               THRUM_CAPTURE_SCENE=str(folder / "capture"), THRUM_CAPTURE_CHART_CADENCE="1",
               THRUM_CAPTURE_REFLECTION_FILTER=str(ARMS[arm]), THRUM_ROUTE_OVERLAY="off", **SKIES[sky])
    load = LoadRecord(folder)
    try:
        with (folder / "game.log").open("w") as log:
            subprocess.run([output / "v1-game"], cwd=ROOT, env=env, stdout=log, stderr=log, timeout=240, check=True)
    finally:
        (folder / "host-load.json").write_text(json.dumps(load.finish()) + "\n")
    rows = {}
    for sample in jsonl(folder / "capture" / "chart-timing.jsonl"):
        times = sample["gpu_pass_ns"]
        if times and all(stage in times for stage in STAGES):
            rows[sample["submission"]] = {stage: times[stage] / 1e6 for stage in (*LEVELS, *READERS)}
    return rows


def medians(rows):
    result = {stage: round(statistics.median(row[stage] for row in rows), 5) for stage in (*LEVELS, *READERS)}
    result["seven levels"] = round(statistics.median(sum(row[level] for level in LEVELS) for row in rows), 5)
    return result


def measure(output, *skies):
    report = {**json.loads((output / "build.json").read_text()), "unit": "ms, median over matched refreshes", "skies": {}}
    for sky in skies or SKIES:
        report["skies"][sky] = {}
        for order, arms in ORDERS.items():
            rows = {arm: take(output, f"{sky}-{order.replace(' ', '-')}-{arm}", arm, sky) for arm in arms}
            matched = sorted(set(rows["full"]) & set(rows["chain"]))[1:]  # the first submission initialises
            if len(matched) < 100:
                raise SystemExit(f"{sky}, {order}: only {len(matched)} matched full refreshes")
            entry = {"matched_refreshes": len(matched),
                     **{arm: medians([rows[arm][index] for index in matched]) for arm in ARMS}}
            entry["chain_over_full"] = round(entry["chain"]["seven levels"] / entry["full"]["seven levels"], 3)
            entry["refreshes_where_chain_cost_less"] = sum(
                sum(rows["chain"][i][x] for x in LEVELS) < sum(rows["full"][i][x] for x in LEVELS) for i in matched)
            report["skies"][sky][order] = entry
    (output / "reflection-cost.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    {"build": build, "measure": measure}[sys.argv[1]](Path(sys.argv[2]).resolve(), *sys.argv[3:])
