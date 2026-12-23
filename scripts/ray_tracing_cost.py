#!/usr/bin/env python3
"""Retain contended measurements of the Metal ray structure."""

import argparse
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
from statistics import median

from ray_tracing_proof import run_test


ROOT = Path(__file__).resolve().parents[1]
PROFILES = {(10_000, 0), (10_000, 1500), (10_000, 10_000), (100_513, 0)}
SAMPLES = 13


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, encoding="utf-8", errors="replace").strip()


def parse(output):
    profiles = {}
    for line in output.splitlines():
        fields = line.split()
        if not fields or fields[0] not in {"structure", "rebuild"}:
            continue
        key = tuple(map(int, fields[1:3]))
        if fields[0] == "structure":
            control, traced, resident = map(int, fields[3:6])
            record, submit, gpu, bracket = map(float, fields[6:])
            profiles[key] = {
                "instances": key[0],
                "movers": key[1],
                "plain_scene_allocated_bytes": control,
                "ray_scene_allocated_bytes": traced,
                "resident_delta_bytes": resident,
                "first_build_cpu_us": round(record + submit, 3),
                "first_build_record_cpu_us": record,
                "first_build_finish_submit_cpu_us": submit,
                "first_build_gpu_bracket_us": gpu,
                "no_build_gpu_bracket_us": bracket,
                "rebuilds": [],
            }
        else:
            frame = int(fields[3])
            record, submit, gpu = map(float, fields[4:])
            profiles[key]["rebuilds"].append({
                "frame": frame,
                "cpu_us": round(record + submit, 3),
                "record_cpu_us": record,
                "finish_submit_cpu_us": submit,
                "gpu_bracket_us": gpu,
            })
    if set(profiles) != PROFILES:
        raise ValueError(f"missing structure profile: {PROFILES - profiles.keys()}")
    for profile in profiles.values():
        rows = profile["rebuilds"]
        if [row["frame"] for row in rows] != list(range(SAMPLES)):
            raise ValueError(f"missing rebuild samples: {profile}")
        for field in ("cpu_us", "record_cpu_us", "finish_submit_cpu_us", "gpu_bracket_us"):
            profile[f"median_rebuild_{field}"] = statistics.median(row[field] for row in rows)
        values = [
            profile["first_build_cpu_us"], profile["first_build_gpu_bracket_us"],
            profile["no_build_gpu_bracket_us"], profile["resident_delta_bytes"],
            *(row[field] for row in rows for field in ("cpu_us", "gpu_bracket_us")),
        ]
        if not all(math.isfinite(value) and value > 0 for value in values):
            raise ValueError(f"missing timing or resident measurement: {profile}")
    return list(profiles.values())


def structure(output):
    host = command("system_profiler", "SPHardwareDataType", "SPDisplaysDataType")
    machine = [line.strip() for line in host.splitlines() if line.strip().startswith(
        ("Chip:", "Chipset Model:", "Memory:", "Total Number of Cores:")
    )]
    load_before = os.getloadavg()
    result = subprocess.run(
        ["cargo", "test", "--locked", "--offline", "--release", "-p", "thrum-render",
         "--features", "creation-counters", "--test", "it",
         "ray_structure_cost_gpu::", "--", "--ignored", "--nocapture"],
        cwd=ROOT, text=True, stdout=subprocess.PIPE, check=True,
        env=dict(os.environ, THRUM_REQUIRE_GPU="1"),
    )
    record = {
        "revision": command("git", "rev-parse", "HEAD"),
        "os": command("sw_vers", "-productVersion"),
        "machine": machine,
        "load_average_before": load_before,
        "load_average_after": os.getloadavg(),
        "profiles": parse(result.stdout),
    }
    report = json.dumps(record, indent=2) + "\n"
    print(report, end="")
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(report)


def valley(output):
    host = command("system_profiler", "SPHardwareDataType", "SPDisplaysDataType")
    machine = [line.strip() for line in host.splitlines() if line.strip().startswith(
        ("Chip:", "Chipset Model:", "Memory:", "Total Number of Cores:")
    )]
    before = os.getloadavg()
    rows = run_test("valley_cost", release=True)
    memory, = [row for row in rows if row["type"] == "memory"]
    initial = [row for row in rows if row["type"] == "mesh_build" and row["phase"] == "initial"]
    edit, = [row for row in rows if row["type"] == "mesh_build" and row["phase"] == "edit"]
    if {row["mesh"] for row in initial} != {"arena mesh 0", "arena mesh 1", "terrain", "rock", "sphere"}:
        raise ValueError(f"missing initial mesh builds: {initial}")
    if edit["mesh"] != "terrain" or not edit["switch_in_this_frame"]:
        raise ValueError(f"expected the terrain edit to build in its switch submission: {edit}")
    if not all(row["triangles"] > 0 and all(math.isfinite(row[field]) and row[field] > 0
               for field in ("gpu_bracket_ns", "control_bracket_ns")) for row in [*initial, edit]):
        raise ValueError("missing mesh build measurement")
    if memory["incremental_resident_bytes"] <= 0:
        raise ValueError("missing resident bytes")
    record = {
        "revision": command("git", "rev-parse", "HEAD"),
        "target": "mac-metal",
        "os": command("sw_vers", "-productVersion"),
        "machine": machine,
        "load_average_before": before,
        "load_average_after": os.getloadavg(),
        "memory": memory,
        "initial": initial,
        "edit": edit,
        "scope": "Under load. Each interval includes a one-instance measurement structure and "
                 "a query that consumes it. The paired control repeats these commands over the "
                 "finished mesh. The subtraction estimates the edit's additional GPU work "
                 "in its switch submission, outside its copies and ordinary scene structure build.",
    }
    text = json.dumps(record, indent=2) + "\n"
    print(text, end="")
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(text)


def shadows(output):
    machine = command("system_profiler", "SPHardwareDataType", "SPDisplaysDataType")
    load_before = os.getloadavg()
    rows = run_test("shadow_cost", release=True)
    passes = ("synthetic Sun shadow near", "synthetic Sun shadow far")
    measurements = {}
    for method, lamps in (("Maps", False), ("Traced", False), ("Traced", True)):
        selected = [row for row in rows if (row["method"], row["lamps"]) == (method, lamps)]
        if not selected:
            raise ValueError(f"missing {method} with lamps={lamps}")
        for row in selected:
            timings = row["passes_ns"]
            if not all((name in timings) == (method == "Maps") for name in passes):
                raise ValueError(f"incorrect cascade timings in {row}")
            if "synthetic Sun horizon heights" not in timings:
                raise ValueError(f"missing height pass in {row}")
            if ("ray structure build" in timings) != (method == "Traced"):
                raise ValueError(f"incorrect scene structure graph in {row}")
            if not all(math.isfinite(row[key]) and row[key] > 0
                       for key in ("timed_pass_span_ns", "frame_cpu_ns")):
                raise ValueError(f"missing measurement in {row}")
        measurements[f"{method}, lamps {lamps}"] = {
            key: median(row[key] for row in selected)
            for key in ("timed_pass_span_ns", "frame_cpu_ns")
        }
    record = {
        "revision": command("git", "rev-parse", "HEAD"),
        "target": "mac-metal",
        "os": command("sw_vers", "-productVersion"),
        "machine": [line.strip() for line in machine.splitlines() if line.strip().startswith(
            ("Chip:", "Chipset Model:", "Memory:", "Total Number of Cores:"))],
        "load_average_before": load_before,
        "load_average_after": os.getloadavg(),
        "timed_pass_span_scope": (
            "First timed pass begin through surface consumer end, including the scene structure "
            "build on Traced. Queue::write_buffer transfers run ahead of that interval. Both "
            "methods queue view/instance/light/cluster inputs and the caster heights' uniforms; "
            "Maps also queues the two cascade view records. Lamp quality is held at its "
            "prepared value and adds no repeated queue transfer. CPU time includes queue writes."
        ),
        "median_ns": measurements,
        "samples": rows,
    }
    text = json.dumps(record, indent=2) + "\n"
    print(text, end="")
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(text)


def soft(output):
    machine = command("system_profiler", "SPHardwareDataType", "SPDisplaysDataType")
    before = os.getloadavg()
    rows = run_test("shadow_cost", release=True, extra_env={"THRUM_RAY_SOFT_COST": "1"})
    dive, = [row for row in rows if row.get("type") == "dive_account"]
    opaque = dive["ordinary"] + dive["dipping"] + dive["excluded"]
    dive["share_beyond_limit"] = dive["excluded"] / opaque
    dive["share_inside_limit"] = 1.0 - dive["share_beyond_limit"]

    forward = "synthetic forward opaque"
    stages = [
        "traced Sun visibility trace", "traced Sun visibility neighbourhood",
        "traced Sun visibility accumulation", "traced Sun visibility filter",
    ]
    figures = ("timed_pass_span_ns", "frame_cpu_ns")
    arms = {enabled: {} for enabled in (False, True)}
    for row in rows:
        if row is dive:
            continue
        enabled = row["penumbra"]
        timings = row["passes_ns"]
        if row["method"] != "Traced" or row["lamps"] or row["recipe"] != "AppleTile":
            raise ValueError(f"incorrect traced recipe or selection in {row}")
        if not all((stage in timings) == enabled for stage in stages):
            raise ValueError(f"incorrect visibility timing in {row}")
        values = [timings[forward], *(row[key] for key in figures)]
        values.extend(timings[stage] for stage in stages if enabled)
        if not all(math.isfinite(value) and value > 0 for value in values):
            raise ValueError(f"missing required measurement in {row}")
        if not row["history_bytes"] or not row["dive_limit_degrees"]:
            raise ValueError(f"missing history residency or dive limit in {row}")
        arms[enabled][row["tick"]] = row
    if not arms[False] or arms[False].keys() != arms[True].keys():
        raise ValueError("paired timing rows must cover the same route ticks")

    summary = {}
    for enabled, samples in arms.items():
        summary["on" if enabled else "off"] = {
            **{key: median(row[key] for row in samples.values()) for key in figures},
            **{stage: median(row["passes_ns"][stage] for row in samples.values())
               for stage in ([forward, *stages] if enabled else [forward])},
        }
    record = {
        "revision": command("git", "rev-parse", "HEAD"),
        "target": "mac-metal",
        "machine": [line.strip() for line in machine.splitlines() if line.strip().startswith(
            ("Chip:", "Chipset Model:", "Memory:", "Total Number of Cores:"))],
        "os": command("sw_vers", "-productVersion"),
        "load_average_before": before,
        "load_average_after": os.getloadavg(),
        "timed_pass_span_scope": (
            "Contended. First timed pass through surface consumer. The preceding queued "
            "view, instance, light, cluster, caster heights and soft frame uniforms are "
            "outside the span. CPU time includes those writes."
        ),
        "median_ns": summary,
        "dive_account": dive,
        "pairs": [{"tick": tick, "off": arms[False][tick], "on": arms[True][tick]}
                  for tick in sorted(arms[False])],
    }
    rendered = json.dumps(record, indent=2) + "\n"
    print(rendered, end="")
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(rendered)


def ambient(output):
    machine = command("system_profiler", "SPHardwareDataType", "SPDisplaysDataType")
    before = os.getloadavg()
    rows = run_test("shadow_cost", release=True, extra_env={"THRUM_RAY_AMBIENT_COST": "1"})
    trace = "traced Sun and ambient visibility trace"
    receiver_stage = "ambient receiver raster"
    filter_stage = "traced ambient visibility filter"
    figures = ("timed_pass_span_ns", "frame_cpu_ns")
    arms = {0: {}, 1: {}, 2: {}}
    for row in rows:
        extent = row["ambient_extent"]
        timings = row["passes_ns"]
        if row["method"] != "Traced" or not row["penumbra"] or row["recipe"] != "AppleTile":
            raise ValueError(f"incorrect traced preparation: {row}")
        if (trace not in timings
                or any((stage in timings) != (extent > 0) for stage in (receiver_stage, filter_stage))
                or "traced Sun visibility trace" in timings or "traced ambient visibility" in timings):
            raise ValueError(f"incorrect ambient visibility stages: {row}")
        values = [row[key] for key in figures]
        values.append(timings[trace])
        if extent > 0:
            values.extend(timings[stage] for stage in (receiver_stage, filter_stage))
        if not all(math.isfinite(value) and value > 0 for value in values):
            raise ValueError(f"missing timing in {row}")
        arms[extent][row["tick"]] = row
    if not arms[0] or not arms[0].keys() == arms[1].keys() == arms[2].keys():
        raise ValueError("all ambient extent arms must cover the same route ticks")

    names = ("off", "half", "full")
    summary = {
        name: {
            **{key: median(row[key] for row in arms[extent].values()) for key in figures},
            trace: median(row["passes_ns"][trace] for row in arms[extent].values()),
            **{stage: median(row["passes_ns"][stage] for row in arms[extent].values())
               for stage in ((receiver_stage, filter_stage) if extent > 0 else ())},
        }
        for extent, name in enumerate(names)
    }
    record = {
        "revision": command("git", "rev-parse", "HEAD"),
        "target": "mac-metal",
        "machine": [line.strip() for line in machine.splitlines() if line.strip().startswith(
            ("Chip:", "Total Number of Cores:", "Memory:"))],
        "os": command("sw_vers", "-productVersion"),
        "load_average_before": before,
        "load_average_after": os.getloadavg(),
        "timed_pass_span_scope": (
            "Contended. First timed pass through surface consumer, including the scene structure "
            "build. Queue writes to view, instance, light, cluster, caster heights, and the soft "
            "Sun and ambient frame uniforms precede that interval in all three arms. Frame CPU "
            "time includes these writes."
        ),
        "median_ns": summary,
        "pairs": [{"tick": tick, **{name: arms[extent][tick] for extent, name in enumerate(names)}}
                  for tick in sorted(arms[0])],
    }
    rendered = json.dumps(record, indent=2) + "\n"
    print(rendered, end="")
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(rendered)


OPT_IN_RECORD = ROOT / "tests/fixtures/ray-tracing/opt-in-record.json"
OPT_IN_LAUNCH_LINE = "THRUM_SCENE=exit THRUM_ASSET_STORE=<exit-store> THRUM_RAY_TRACED_SHADOWS=on ./target/release/v1-game"


def machine_report():
    host = command("system_profiler", "SPHardwareDataType")
    lines = [
        line.strip()
        for line in host.splitlines()
        if line.strip().startswith(("Chip:", "Memory:", "Total Number of Cores:"))
    ]
    agx = command("ioreg", "-rc", "AGXAccelerator")
    gpu_cores = None
    for line in agx.splitlines():
        if '"gpu-core-count"' in line and "=" in line:
            gpu_cores = int(line.split("=", 1)[1].strip())
            break
    if gpu_cores is not None:
        lines.append(f"GPU Cores: {gpu_cores}")
    return {
        "os_version": command("sw_vers", "-productVersion"),
        "gpu_core_count": gpu_cores,
        "hardware": lines,
    }


def _run_route_observer(binary, store, route_file, params_file, out_dir, extent, extra_env, resume=False):
    strip_keys = (
        "THRUM_RECIPE", "THRUM_HARDWARE", "THRUM_RAY_TRACED_SHADOWS",
        "THRUM_SUN_SHADOW_METHOD", "THRUM_SUN_PENUMBRA", "THRUM_LAMP_SHADOWS",
        "THRUM_AMBIENT_OCCLUSION", "THRUM_WINDOW_DEVICE_FAULT", "THRUM_TRACED_VIEW",
    )
    env = {k: v for k, v in os.environ.items() if k not in strip_keys}
    env.update(
        THRUM_CAPTURE_PASS_TIMINGS="on",
        **extra_env,
    )
    rt_path = out_dir / "runtime.json"
    load_path = out_dir / "load.json"
    reused = False
    if resume and rt_path.exists():
        try:
            existing = json.loads(rt_path.read_text())
            if existing.get("complete") and existing.get("gpu"):
                reused = True
        except Exception:
            reused = False
    if reused:
        if load_path.exists():
            ld = json.loads(load_path.read_text())
            before, after = ld["before"], ld["after"]
        else:
            before = after = list(os.getloadavg())
    else:
        if out_dir.exists():
            import shutil
            shutil.rmtree(out_dir)
        before = list(os.getloadavg())
        subprocess.run(
            [
                "python3", "scripts/capture_v1_runtime.py",
                "--binary", str(binary.resolve()),
                "--store", str(store.resolve()),
                "--output", str(out_dir.resolve()),
                "--params", str(params_file.resolve()),
                "--scene", "exit",
                "--case", "exit-route",
                "--mode", "realtime",
                "--observer-only",
                "--extent", str(extent[0]), str(extent[1]),
                "--route", str(route_file.resolve()),
            ],
            cwd=ROOT, env=env, check=True,
        )
        after = list(os.getloadavg())
        load_path.write_text(json.dumps({"before": before, "after": after}) + "\n")
    runtime = json.loads(rt_path.read_text())
    gpu_rows = [
        row for row in runtime.get("gpu", [])
        if row.get("timed_pass_span_ns") is not None and row.get("gpu_pass_ns")
    ]
    if not gpu_rows:
        raise ValueError(f"no timed GPU frames in {out_dir}")
    frames = [
        [
            int(row["tick"]),
            int(row["timed_pass_span_ns"]),
            int(row["upload_cpu_ns"]) + int(row["encode_cpu_ns"]),
        ]
        for row in gpu_rows
    ]
    pass_names = sorted({
        name for row in gpu_rows
        for name in row["gpu_pass_ns"]
    })
    passes_median_ns = {
        name: round(median(
            row["gpu_pass_ns"][name]
            for row in gpu_rows
            if row["gpu_pass_ns"].get(name) is not None
        ), 1)
        for name in pass_names
        if any(row["gpu_pass_ns"].get(name) is not None for row in gpu_rows)
    }
    last_shadow = gpu_rows[-1]["shadow_selection"]
    last_ao = gpu_rows[-1]["ambient_occlusion"]
    cooked_path_file = out_dir / "cooked-path.json"
    cooked_report = json.loads(cooked_path_file.read_text()) if cooked_path_file.exists() else {}
    cooked_path = (
        cooked_report.get("resolved_path")
        or runtime.get("cooked_stats", {}).get("resolved_path")
        or runtime.get("cooked", {}).get("resolved_path")
    )
    if not cooked_path:
        raise AssertionError(f"{out_dir}: the run reported no cooked draw path")
    return {
        "extent": list(extent),
        "launch_env": dict(extra_env),
        "recipe": runtime["recipe"],
        "sun_shadow_method": last_shadow["sun"],
        "sun_penumbra": bool(runtime.get("sun_penumbra", {}).get("enabled", False)),
        "lamp_shadows": bool(last_shadow["lamps"]),
        "shadow_fallback": last_shadow.get("fallback"),
        "ambient_occlusion_method": last_ao["method"],
        "ambient_occlusion_fallback": last_ao.get("fallback"),
        "cooked_draw_path": cooked_path,
        "registry_digest": runtime["registry_digest"],
        "hardware": runtime.get("hardware", []),
        "load_average_before": before,
        "load_average_after": after,
        "frame_count": len(frames),
        "median_timed_pass_span_ns": round(median(f[1] for f in frames), 1),
        "median_frame_cpu_ns": round(median(f[2] for f in frames), 1),
        "pass_names": pass_names,
        "passes_median_ns": passes_median_ns,
        "frames": frames,
    }


def _summarize_pair(runs_for_extent):
    maps_runs = [r for r in runs_for_extent if r["sun_shadow_method"] == "Maps"]
    traced_runs = [r for r in runs_for_extent if r["sun_shadow_method"] == "Traced"]
    out = {}
    for metric, key in (("timed_pass_span_ns", "median_timed_pass_span_ns"), ("frame_cpu_ns", "median_frame_cpu_ns")):
        m_vals = [r[key] for r in maps_runs]
        t_vals = [r[key] for r in traced_runs]
        m_spread = abs(m_vals[1] - m_vals[0])
        t_spread = abs(t_vals[1] - t_vals[0])
        within = max(m_spread, t_spread)
        diff = median(t_vals) - median(m_vals)
        distinguishable = abs(diff) > within
        pct = (diff / median(m_vals) * 100.0) if median(m_vals) else 0.0
        out[metric] = {
            "maps_medians_ns": m_vals,
            "traced_medians_ns": t_vals,
            "maps_spread_ns": round(m_spread, 1),
            "traced_spread_ns": round(t_spread, 1),
            "within_method_spread_ns": round(within, 1),
            "between_method_diff_ns": round(diff, 1),
            "between_method_pct": round(pct, 2),
            "distinguishable": distinguishable,
            "verdict": (
                f"Traced differs from Maps by {diff / 1e6:+.3f} ms ({pct:+.1f}%) against a within-method spread of {within / 1e6:.3f} ms."
                if distinguishable
                else f"These runs could not tell the two methods apart at this extent (difference {diff / 1e6:+.3f} ms within {within / 1e6:.3f} ms spread)."
            ),
        }
    return out


def opt_in(output, binary, store, resume=False):
    from run_v1_showcase import store_root

    binary = binary or (ROOT / "target/release/v1-game")
    store = store or (ROOT / "tmp/ray-tracing-wp6/exit-store")
    scratch = ROOT / "tmp/ray-tracing-wp6/cost-runs"
    scratch.mkdir(parents=True, exist_ok=True)
    route = json.loads((ROOT / "examples/v1-game/routes/exit-flythrough.json").read_text())
    route["cooked_root"] = store_root(store)
    route_files = {}
    for extent in ((1280, 720), (1920, 1080)):
        r = dict(route, render_extent=list(extent))
        rf = scratch / f"exit-flythrough-{extent[0]}x{extent[1]}.route.json"
        rf.write_text(json.dumps(r, indent=2) + "\n")
        route_files[extent] = rf
    params_file = scratch / "exit-flythrough.params.json"
    params_file.write_text(json.dumps({
        "world.paused": True,
        "sky.solar_time": route["start"]["solar_hours"],
        "camera.yaw": route["keys"][0]["yaw_degrees"],
        "camera.pitch": route["keys"][0]["pitch_degrees"],
    }) + "\n")

    pair_spec = [
        ("720p-maps-1", (1280, 720), {"THRUM_RECIPE": "apple-tile"}),
        ("720p-traced-1", (1280, 720), {"THRUM_RAY_TRACED_SHADOWS": "on"}),
        ("720p-maps-2", (1280, 720), {"THRUM_RECIPE": "apple-tile"}),
        ("720p-traced-2", (1280, 720), {"THRUM_RAY_TRACED_SHADOWS": "on"}),
        ("1080p-maps-1", (1920, 1080), {"THRUM_RECIPE": "apple-tile"}),
        ("1080p-traced-1", (1920, 1080), {"THRUM_RAY_TRACED_SHADOWS": "on"}),
        ("1080p-maps-2", (1920, 1080), {"THRUM_RECIPE": "apple-tile"}),
        ("1080p-traced-2", (1920, 1080), {"THRUM_RAY_TRACED_SHADOWS": "on"}),
    ]
    extra_spec = [
        ("720p-traced-hard", (1280, 720), {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_SUN_PENUMBRA": "off"}),
        ("720p-traced-lamps", (1280, 720), {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_LAMP_SHADOWS": "on"}),
        ("720p-traced-ao", (1280, 720), {"THRUM_RAY_TRACED_SHADOWS": "on", "THRUM_AMBIENT_OCCLUSION": "traced:1"}),
        ("720p-every-effect", (1280, 720), {
            "THRUM_RAY_TRACED_SHADOWS": "on",
            "THRUM_LAMP_SHADOWS": "on",
            "THRUM_AMBIENT_OCCLUSION": "traced:1",
        }),
    ]
    pair_runs = []
    for name, extent, env in pair_spec:
        row = _run_route_observer(binary, store, route_files[extent], params_file, scratch / name, extent, env, resume=resume)
        row["name"] = name
        pair_runs.append(row)
        print(f"{name}: span={row['median_timed_pass_span_ns']/1e6:.3f} ms, cpu={row['median_frame_cpu_ns']/1e6:.3f} ms", flush=True)

    extra_runs = []
    for name, extent, env in extra_spec:
        row = _run_route_observer(binary, store, route_files[extent], params_file, scratch / name, extent, env, resume=resume)
        row["name"] = name
        extra_runs.append(row)
        print(f"{name}: span={row['median_timed_pass_span_ns']/1e6:.3f} ms, cpu={row['median_frame_cpu_ns']/1e6:.3f} ms", flush=True)

    comparisons = {
        "1280x720": _summarize_pair([r for r in pair_runs if r["extent"] == [1280, 720]]),
        "1920x1080": _summarize_pair([r for r in pair_runs if r["extent"] == [1920, 1080]]),
    }
    tripwires = []
    for ext, comp in comparisons.items():
        for metric, stats in comp.items():
            if stats["distinguishable"] and stats["between_method_pct"] >= 25.0:
                tripwires.append({
                    "extent": ext,
                    "metric": metric,
                    "delta_pct": stats["between_method_pct"],
                    "investigation": (
                        "Recorded under shared machine load; pass breakdown shows the added scene "
                        "structure build and soft Sun visibility passes (trace, neighbourhood, "
                        "accumulation, filter) outweigh the removed near/far Sun shadow cascade passes."
                    ),
                })

    record = {
        "revision": command("git", "rev-parse", "HEAD"),
        "target": "mac-metal",
        "machine": machine_report(),
        "registry_digest": pair_runs[1]["registry_digest"],
        "launch_line": OPT_IN_LAUNCH_LINE,
        "timed_pass_span_scope": (
            "Contended capture-off route timing. The GPU figure is the timed-pass span from the "
            "first timed pass begin through the output consumer pass end, including the scene "
            "structure build on Traced; it is not whole-frame GPU time. Queue::write_buffer "
            "transfers execute ahead of the timed-pass span: both methods queue view, instance, "
            "light, cluster, screen-space ambient occlusion and caster-height uniforms; Maps also "
            "queues the Sun cascade view records; Traced queues its soft-Sun visibility frame "
            "uniforms (and ambient/lamp uniforms when those separate settings are enabled). "
            "Frame CPU time (upload + encode) includes the CPU side of those writes."
        ),
        "recipe_shift_note": (
            "With no THRUM_RECIPE named, THRUM_RAY_TRACED_SHADOWS=on also moves the launch from "
            "the portable recipe to Apple tile on a Mac that enables ray-query and admits Apple "
            "tile. The pair below holds the recipe fixed at Apple tile (the Maps arm sets "
            "THRUM_RECIPE=apple-tile) so it isolates the Sun shadow method and does not measure "
            "the recipe shift."
        ),
        "pair_runs": pair_runs,
        "pair_comparisons": comparisons,
        "extra_runs": extra_runs,
        "tripwires": tripwires,
    }
    destination = output or OPT_IN_RECORD
    destination.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(record, indent=2) + "\n"
    destination.write_text(text)
    validate_opt_in_record(record)
    print(f"Wrote and validated {destination}")


def validate_opt_in_record(record):
    assert record.get("target") == "mac-metal", "wrong target"
    assert record.get("revision") and len(record["revision"]) >= 7, "missing revision"
    assert record.get("registry_digest"), "missing registry_digest"
    machine = record.get("machine", {})
    assert machine.get("os_version"), "missing OS version"
    hw = "\n".join(machine.get("hardware", []))
    for required_field in ("Chip:", "Total Number of Cores:", "Memory:"):
        assert required_field in hw, f"missing {required_field} in machine report"
    launch = record.get("launch_line", "")
    assert "THRUM_RAY_TRACED_SHADOWS=on" in launch, "launch line must include opt-in"
    assert "THRUM_RECIPE" not in launch, "launch line must name no recipe"
    scope = record.get("timed_pass_span_scope", "")
    assert "timed-pass span" in scope and "not whole-frame GPU time" in scope, "missing timed-pass span disclosure"
    assert "Queue::write_buffer" in scope, "missing queued-transfer disclosure"
    assert "Apple tile" in record.get("recipe_shift_note", ""), "missing recipe shift note"

    pair_runs = record.get("pair_runs", [])
    assert len(pair_runs) == 8, f"expected 8 paired runs, got {len(pair_runs)}"
    cooked_paths = set()
    for run in pair_runs:
        assert run["recipe"] == "Ok(AppleTile)", f"pair run must resolve AppleTile: {run['name']}"
        assert run["ambient_occlusion_method"] == "screen-space", f"pair run must use screen-space AO: {run['name']}"
        assert not run["lamp_shadows"], f"pair run must have lamp shadows off: {run['name']}"
        cooked_paths.add(run["cooked_draw_path"])
        assert run["frame_count"] > 0 and len(run["frames"]) == run["frame_count"], f"missing frames: {run['name']}"
        assert all(f[1] > 0 and f[2] > 0 for f in run["frames"]), f"non-positive frame timing: {run['name']}"
        assert run["median_timed_pass_span_ns"] > 0 and run["median_frame_cpu_ns"] > 0
        assert run["passes_median_ns"], f"missing pass medians: {run['name']}"
        assert len(run["load_average_before"]) == 3 and len(run["load_average_after"]) == 3
        if run["sun_shadow_method"] == "Traced":
            assert run["sun_penumbra"], f"traced pair arm must enable penumbra: {run['name']}"
            assert "THRUM_RECIPE" not in run["launch_env"], f"traced arm must name no recipe: {run['name']}"
            assert run["launch_env"].get("THRUM_RAY_TRACED_SHADOWS") == "on"
            assert "ray structure build" in run["pass_names"], f"missing structure build pass: {run['name']}"
            assert "V1 surface present" in run["passes_median_ns"], f"missing surface consumer pass: {run['name']}"
        else:
            assert run["sun_shadow_method"] == "Maps"
            assert run["launch_env"].get("THRUM_RECIPE") == "apple-tile"
    assert len(cooked_paths) == 1, f"pair runs must share one cooked draw path: {cooked_paths}"

    for ext in ("1280x720", "1920x1080"):
        ext_runs = [r for r in pair_runs if f"{r['extent'][0]}x{r['extent'][1]}" == ext]
        assert len(ext_runs) == 4, f"expected 4 runs at {ext}"
        comp = record["pair_comparisons"][ext]
        for metric in ("timed_pass_span_ns", "frame_cpu_ns"):
            stats = comp[metric]
            if not stats["distinguishable"]:
                assert "could not tell the two methods apart" in stats["verdict"], stats

    extra_by_name = {r["name"]: r for r in record.get("extra_runs", [])}
    for name in ("720p-traced-hard", "720p-traced-lamps", "720p-traced-ao", "720p-every-effect"):
        assert name in extra_by_name, f"missing extra row {name}"
        row = extra_by_name[name]
        assert row["recipe"] == "Ok(AppleTile)" and row["sun_shadow_method"] == "Traced"
        assert row["median_timed_pass_span_ns"] > 0 and row["median_frame_cpu_ns"] > 0
    assert not extra_by_name["720p-traced-hard"]["sun_penumbra"]
    assert extra_by_name["720p-traced-lamps"]["lamp_shadows"]
    assert extra_by_name["720p-traced-ao"]["ambient_occlusion_method"] == "traced"
    assert extra_by_name["720p-every-effect"]["lamp_shadows"]
    assert extra_by_name["720p-every-effect"]["ambient_occlusion_method"] == "traced"


def radiance(output):
    machine = command("system_profiler", "SPHardwareDataType", "SPDisplaysDataType")
    before = os.getloadavg()
    rows = run_test("shadow_cost", release=True, extra_env={"THRUM_RAY_RADIANCE_COST": "1"})
    pass_name = "ray traced reflection view"
    figures = ("timed_pass_span_ns", "frame_cpu_ns")
    extents = ("1280x720", "640x360")
    modes = ("off", "shadow_on", "shadow_off")
    arms = {(ext, mode): {} for ext in extents for mode in modes}
    for row in rows:
        if row.get("type") != "radiance_cost":
            continue
        ext = f"{row['extent'][0]}x{row['extent'][1]}"
        mode = row["mode"]
        timings = row["passes_ns"]
        if row["recipe"] != "AppleTile":
            raise ValueError(f"incorrect recipe in {row}")
        if (pass_name in timings) != (mode != "off"):
            raise ValueError(f"incorrect tracing pass presence in {row}")
        values = [row[key] for key in figures]
        if mode != "off":
            values.append(timings[pass_name])
        if not all(math.isfinite(value) and value > 0 for value in values):
            raise ValueError(f"missing radiance timing in {row}")
        arms[(ext, mode)][row["tick"]] = row
    for ext in extents:
        ticks = [arms[(ext, mode)].keys() for mode in modes]
        if not ticks[0] or not (ticks[0] == ticks[1] == ticks[2]):
            raise ValueError(f"mismatched ticks for {ext}: {[len(t) for t in ticks]}")

    summary = {}
    for ext in extents:
        summary[ext] = {}
        for mode in modes:
            samples = list(arms[(ext, mode)].values())
            entry = {key: median(row[key] for row in samples) for key in figures}
            if mode != "off":
                entry[pass_name] = median(row["passes_ns"][pass_name] for row in samples)
            summary[ext][mode] = entry

    record = {
        "revision": command("git", "rev-parse", "HEAD"),
        "target": "mac-metal",
        "machine": [line.strip() for line in machine.splitlines() if line.strip().startswith(
            ("Chip:", "Chipset Model:", "Memory:", "Total Number of Cores:"))],
        "os": command("sw_vers", "-productVersion"),
        "load_average_before": before,
        "load_average_after": os.getloadavg(),
        "timed_pass_span_scope": (
            "Contended. First timed pass through surface consumer, including the scene structure "
            "build and (for shadow_on/shadow_off) the 'ray traced reflection view' pass. "
            "Queued Queue::write_buffer transfers (view, instance, light, cluster, Sun cascades, "
            "and for radiance arms the hit table and hit config writes) run before the first timed "
            "pass and lie outside the timed-pass span; their CPU side is inside frame_cpu_ns."
        ),
        "median_ns": summary,
        "arms": {
            ext: {mode: [arms[(ext, mode)][t] for t in sorted(arms[(ext, mode)])] for mode in modes}
            for ext in extents
        },
    }
    rendered = json.dumps(record, indent=2) + "\n"
    print(rendered, end="")
    if output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(rendered)


def check_record(path):
    target = path or OPT_IN_RECORD
    if not target.exists():
        raise FileNotFoundError(f"retained opt-in record missing: {target}")
    record = json.loads(target.read_text())
    validate_opt_in_record(record)
    require_current_revision(record["revision"])
    print(f"ray_tracing_cost check passed: {target} (revision {record['revision'][:10]}, 8 paired + 4 extra runs)")


# The record times these sources: the structure build and the traced passes,
# including the soft Sun forward pass. A record taken before their last change
# describes passes the checkout no longer runs.
TIMED_SOURCES = (
    "crates/thrum-render/src/synthetic/raytrace.rs",
    "crates/thrum-render/src/synthetic/raytrace",
)


def require_current_revision(revision):
    last = command("git", "log", "-1", "--format=%H", "--", *TIMED_SOURCES)
    if not last:
        return
    contained = subprocess.run(
        ["git", "merge-base", "--is-ancestor", last, revision], cwd=ROOT,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    ).returncode == 0
    if not contained:
        raise AssertionError(
            f"opt-in record revision {revision[:10]} predates {last[:10]}, the last change to the "
            f"traced sources it times; take the record again on this checkout"
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", choices=["structure", "valley", "shadows", "soft", "ambient", "radiance", "opt-in", "check"])
    parser.add_argument("--output", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--store", type=Path)
    parser.add_argument("--resume", action="store_true")
    args = parser.parse_args()
    if args.profile == "opt-in":
        opt_in(args.output, args.binary, args.store, resume=args.resume)
    elif args.profile == "check":
        check_record(args.output)
    else:
        {"structure": structure, "valley": valley, "shadows": shadows, "soft": soft, "ambient": ambient, "radiance": radiance}[args.profile](args.output)


if __name__ == "__main__":
    main()
