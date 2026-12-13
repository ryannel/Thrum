"""Submitted-window and release-cost checks for the V1 status display."""

import background_launch

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time

from capture_v1_runtime import console_observation
from t2_writer_probe import package

SOURCE = "tests/fixtures/game-ui/font-source"
EXAMPLE = "interface_status"


_PREPARED = set()


def prepare_store(root, scratch):
    """Build the cooker and cook the font store once per scratch folder: a leased run's store is
    prepared before its lease, and the leased call then finds it made."""
    store = scratch / "store"
    if store.resolve() in _PREPARED:
        return store
    target = root / "target/debug"
    subprocess.run(["cargo", "build", "--locked", "--offline", "-p", "thrum-cook",
                    "--bin", "thrum-cook"], cwd=root, check=True)
    subprocess.run([target / "thrum-cook", "cook", root / SOURCE, store], cwd=root, check=True)
    _PREPARED.add(store.resolve())
    return store


def compare_window(sample, window, directory, stem, oracle, store):
    width, height = sample["capture_extent"]
    scale = sample["paint_scale"]
    if scale != 2 or sample["capture_extent"] != sample["drawable"]:
        raise ValueError(f"unexpected submitted extent or scale: {sample}")
    insets = [inset * window["scale"] / scale for inset in window["insets"]]
    data = subprocess.check_output(
        [oracle, store],
        input=(json.dumps([[width, height], scale, insets, sample["tick"]]) + "\n").encode())
    header, _newline, packed = data.partition(b"\n")
    region, size, mask_size = json.loads(header)
    expected, mask = packed[:size], packed[size:]
    [[left, top], [right, bottom]] = region
    actual = (directory / f"{stem}.rgba").read_bytes()
    if len(actual) != width * height * 4 or len(mask) != mask_size:
        raise ValueError(f"{stem}: incomplete pixel record")
    for y in range(top, bottom):
        for x in range(left, right):
            ref = (y - top) * (right - left) + x - left
            at = (y * width + x) * 4
            for ch in range(4):
                a, b = actual[at + ch], expected[ref * 4 + ch]
                if abs(a - b) > (mask[ref] if ch < 3 else 0):
                    raise ValueError(f"{stem} pixel {x},{y} channel {ch}: {a} != {b}")
    image = directory / f"{stem}.png"
    return {**sample, "status_pixels": mask_size, "region": region,
            "rgba_sha256": package(actual, image, width, height), "png": str(image.name)}


def window_console():
    summary, raw = console_observation()
    display_idle = re.search(r'"CGSSessionScreenIsLocked"\s*=\s*Yes', raw) is not None
    return {**summary, "display_idle": display_idle}


def wake_window_display():
    before = window_console()
    subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
    if window_console()["display_idle"]:
        subprocess.run(["/usr/bin/pmset", "displaysleepnow"], check=True)
        time.sleep(3)
        subprocess.run(["/usr/bin/caffeinate", "-u", "-t", "3"], check=True)
    return before, window_console()


WINDOW_BUILD = ["cargo", "build", "--locked", "--offline", "-p", "v1-game", "--bin", "v1-game", "--example", EXAMPLE]


def windows(root, destination, scratch, revision, environment):
    subprocess.run(WINDOW_BUILD, cwd=root, check=True)
    store = prepare_store(root, scratch)
    target = root / "target/debug"
    game = target / "v1-game"
    oracle = target / "examples" / EXAMPLE
    console_before, console_at_launch = wake_window_display()
    (destination / "console.json").write_text(json.dumps({
        "before": console_before, "at_launch": console_at_launch,
    }, indent=2) + "\n")
    arms = []
    for points, resized in [([640, 360], [896, 504]), ([1280, 720], None), ([1707, 933], None)]:
        label = "x".join(map(str, points))
        directory = destination / label
        directory.mkdir(exist_ok=True)
        for stem in ("submitted", "resized", "window"):
            for ext in ("json", "rgba"):
                (directory / f"{stem}.{ext}").unlink(missing_ok=True)
        env = dict(environment, THRUM_SCENE="interface", THRUM_INTERFACE_TEXT="status",
                   THRUM_FONT_STORE=str(store), THRUM_MAC_EXTENT_PROOF=str(directory),
                   THRUM_MAC_EXTENT_WINDOW=label, THRUM_V1_FRAMES="100")
        if resized:
            env["THRUM_MAC_EXTENT_RESIZE"] = "x".join(map(str, resized))
        env = background_launch.environment(env)
        if background_launch.display_metadata(env):
            env["THRUM_WINDOW_REPORT"] = str(directory / "window.jsonl")
        else:
            env = background_launch.built_in_display(env)
        with (directory / "run.log").open("wb") as log:
            subprocess.run(["/usr/bin/caffeinate", "-d", "-i", "-u", game],
                           cwd=root, env=env, check=True, timeout=40, stdout=log, stderr=log)
        window = json.loads((directory / "window.json").read_text())
        if window["points"] != points or window["scale"] != 2 or len(window["insets"]) != 4:
            raise ValueError(f"unexpected AppKit window record: {window}")
        if window["monitor_backing"] != [3456, 2234]:
            raise ValueError(f"status window does not have the reference screen extent: {window}")
        samples = []
        for stem, expected in [("submitted", points)] + ([("resized", resized)] if resized else []):
            sample = json.loads((directory / f"{stem}.json").read_text())
            if sample["capture_extent"] != [2 * side for side in expected]:
                raise ValueError(f"unexpected {stem} window grid: {sample}")
            samples.append(compare_window(sample, window, directory, stem, oracle, store))
            (directory / f"{stem}.rgba").unlink()
        arms.append({"window": window, "directory": label, "samples": samples})
    return {"target": "mac-metal", "commit": revision, **background_launch.display_metadata(environment),
            "console_before": console_before,
            "console_at_launch": console_at_launch, "console_after": console_observation()[0],
            "mode": "submitted engine still", "arms": arms}


def validate_costs(record, target):
    counts = {"100": 0, "500": 0, "2000": 0}
    for size, layout_ms, paint_ms in record["layout"]:
        counts[str(int(size))] += 1
        if not all(isinstance(value, (int, float)) and value >= 0 for value in [layout_ms, paint_ms]):
            raise ValueError("missing CPU layout or paint duration")
    if list(counts.values()) != [32] * 3:
        raise ValueError("incomplete size arms")
    samples = record["samples"]
    if len(samples) != 32:
        raise ValueError(f"{target}: missing status frame samples")
    previous_tick = -1
    for frame in samples:
        for field in ("layouts", "rows", "lists", "upload_bytes", "cpu_ns", "gpu_ns"):
            value = frame[field]
            if not isinstance(value, (float, int)) or not 0 <= value < float("inf"):
                raise ValueError(f"{target}: missing status frame measurement {field}")
        tick = frame["tick"]
        if type(tick) is not int or tick <= previous_tick:
            raise ValueError(f"{target}: measured status ticks did not advance")
        if target == "chrome-webgpu" and frame["previous_tick"] != tick - 1:
            raise ValueError(f"{target}: measured status frame did not advance exactly one tick")
        if not all(frame[key] > 0 for key in ("lists", "rows", "upload_bytes")):
            raise ValueError(f"{target}: status update at tick {tick} did not reach paint")
        previous_tick = tick


def costs(root, destination, scratch, revision, environment, target, load, digest):
    run_files = []
    if target == "mac-metal":
        subprocess.run(["cargo", "build", "--release", "--locked", "--offline", "-p", "v1-game",
                        "--example", EXAMPLE], cwd=root, check=True)
        store = prepare_store(root, scratch)
        executable = root / "target/release/examples" / EXAMPLE
    for index in (1, 2):
        before = load()
        if target == "mac-metal":
            record = json.loads(subprocess.check_output([executable, store, "costs"], cwd=root, env=environment))
            build = {"binary_sha256": digest(executable)}
        else:
            arm = scratch / f"chrome-{index}"
            try:
                subprocess.run(["node", "scripts/check_v1_browser.mjs", "--case", "interface-status-cost",
                                "--output", arm], cwd=root, check=True, env=environment)
            except subprocess.CalledProcessError:
                for filename in ("chrome.log", "run.json"):
                    if (arm / filename).is_file():
                        shutil.copyfile(arm / filename, destination / f"failed-{index}-{filename}")
                raise
            record = json.loads((arm / "interface-status-cost.json").read_text())
            record["chrome_shutdown"] = json.loads((arm / "run.json").read_text())["chrome_shutdown"]
            build = record["build"]
        record.update(commit=revision, profile="release", build=build,
                      load_before=before, load_after=load(), run=index)
        validate_costs(record, target)
        name = f"run-{index}.json"
        (destination / name).write_text(json.dumps(record, indent=2) + "\n")
        run_files.append(name)
    return {"target": target, "commit": revision, "runs": run_files}
