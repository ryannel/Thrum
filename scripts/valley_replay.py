"""Versioned timing receipts shared by the water, weather and sky comparisons."""
from collections import Counter
import math
import re
from statistics import median


FRAMES = 191
WARMUP = 32
STEP_NS = 16_666_667
EXTENT = [1280, 720]
POLICY = dict(capacity=2, readback="delayed-timestamps", images=False, timing=True,
              work_counts=True, instrumented_fragments=False, step_ns=STEP_NS)
ARMS = ("full", "water", "empty", "weather", "current", "zero", "wide", "rectangle", "wide_rectangle",
        "raster", "no_mirror", "cadence", "play", "upper", "ground", "stride", "upper_stride", "sun", "repeat")
CORNERS = ("full", "water", "empty", "weather")
REACHES = ("bend", "gorge")
PHASES = {"hold": range(24), "walk": range(24, 119), "tilt_up": range(119, 142),
          "sky": range(142, 167), "return": range(167, FRAMES)}
SIGNALS = ("trace", "resolve", "compose", "sky overlay")
TARGETS = {"flow": "river flow bands", "surface": "water surface",
           **{key: "cloud " + key for key in SIGNALS}}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def controls(reach, pose, sun=False):
    """Independent check of the game panel inputs, including the stationary hold."""
    azimuth, elevation = (332, 29) if reach == "bend" else (81, 9)
    t = min(max(pose - 118, 0), 190 - pose) / 36
    rotation = t * t * (3 - 2 * t)
    return {"walk.auto": False, "walk.contact": False, "walk.progress": min(1, max(pose - 23, 0) / 95),
            "walk.pan": -11 + 16 * rotation, "walk.tilt": -14 + 83 * rotation,
            "sun.azimuth": azimuth + (pose / 60 if sun else 0), "sun.elevation": elevation}


def finite(value):
    return not isinstance(value, bool) and isinstance(value, (int, float)) and math.isfinite(value)


def readings(values):
    return all(finite(v) and v >= 0 for v in values)


def timing_key(row):
    return row["run"], row["generation"], row["submission"]


def effect_name(name):
    """Only the render graph's routing indices can vary as effects are detached."""
    return re.sub(r"^(?:effect(?: after)? [0-9]+: )+", "", name)


def check_timer(result, row, key):
    # The GPU result comes from a second clock. The queue position alone is not its identity.
    measured = row["timing"]
    require((row["run"], measured["generation"], measured["submission"]) == key and
            measured["host_submission"] == key[2], f"unmatched GPU batch {key}")
    require(measured["requested"] is True and measured["fault"] is False, f"missing timestamp {key}")
    require(measured["render_extent"] == EXTENT and measured["queued_ticks"] == 0 and
            measured["lead_ns"] == 0, f"display mismatch {key}")
    for field in ("observation_ns", "tick", "alpha"):
        require(row[field] == measured[field], f"clock {field} {key}")
    require(readings([measured["span_ns"], measured["present_ns"]]) and measured["span_ns"] > 0,
            f"missing span or present {key}")
    require(set(measured["cpu"]) == {"prepare_ns", "encode_submit_ns", "ticks_ns", "extract_ns",
                                     "render_ns", "wall_ns"} and readings(measured["cpu"].values()),
            f"missing CPU interval {key}")
    values, absent = measured["passes_ns"], measured["absent"]
    require(values and len(set(absent)) == len(absent) and set(absent).isdisjoint(values),
            f"ambiguous pass state {key}")
    require(readings(v for v in values.values() if v is not None), f"invalid duration {key}")
    # Missing from the graph, submitted without an interval, skipped by the pass,
    # and timed at zero are four different observations.
    result.update(effect_name(n) for n, ns in values.items() if ns is not None)


def check_run(take, arm, *, counting=False):
    policy = dict(POLICY, readback="fragment-copy", instrumented_fragments=True) if counting else POLICY
    name = take["run"]
    require(take["version"] == 1 and take["arm"] == arm and take["reach"] in REACHES and
            arm.removesuffix("_work") in ARMS and arm.endswith("_work") == counting
            and isinstance(name, str) and name and take["generation"] > 0,
            "unrecognised valley take")
    require(take["backend"] == "Metal" and take["recipe"] == "Portable"
            and take["reconstruction"] == "Taau" and take["adapter"], f"device or recipe {name}")
    require(take["extent"] == EXTENT and take["warmup"] == WARMUP and take["policy"] == policy
            and take["quality"] == "high", f"capture, clock or quality mismatch {name}")
    rows = take["rows"]
    require(len(rows) == FRAMES, f"missing pose {name}")
    peak = max(r["in_flight"] for r in rows)
    require(take["peak"] == peak and (counting or peak == 2), f"queue not exercised {name}")
    counts = Counter()
    seen = set()
    previous = -1
    for i, row in enumerate(rows):
        frame = WARMUP + i
        key = name, take["generation"], frame
        require(row["index"] == i and timing_key(row) == key and key not in seen,
                f"order or submission {key}")
        seen.add(key)
        require(0 < row["in_flight"] <= 2 and previous < row["host_ns"] <= take["elapsed_ns"],
                f"host order {key}")
        previous = row["host_ns"]
        require(("fragments" in row) is counting, f"mixed counters and timing {key}")
        check_timer(counts, row, key)
        # Dividing the two durations as f64 seconds can leave one ULP
        # of the integral tick in the fraction. Paired values stay exact.
        require(row["tick"] == frame and row["observation_ns"] == frame * STEP_NS and
                finite(row["alpha"]) and 0 <= row["alpha"] <= math.ulp(frame),
                f"unexpected fixed step {key}")
        control = controls(take["reach"], i, arm == "sun")
        actual = row["controls"]
        require(set(actual) == set(control) and all(
            actual[k] is v if isinstance(v, bool) else
            finite(actual[k]) and math.isclose(actual[k], v, abs_tol=1.e-10, rel_tol=0.)
            for k, v in control.items()), f"changed panel {key}")
        require(len(row["eye"]) == 3 and all(map(finite, row["eye"])) and
                len(row["projection"]) == 4 and all(len(c) == 4 and all(map(finite, c))
                for c in row["projection"]), f"camera {key}")
        water, weather = row["water"], row["weather"]
        require((water is not None) == (arm not in {"weather", "empty"}) and
                (weather is not None) == (arm not in {"water", "empty"}), f"workload {key}")
        if water is not None:
            require(readings([water["time"]]) and 0 <= water["indices"] <= water["topology"]
                    and water["indices"] % 3 == 0 and water["topology"] > 0, f"surface count {key}")
        if weather is not None:
            require(weather["clock"][0] == frame and readings(weather["clock"]) and
                    weather["ground"] is (arm not in {"upper", "upper_stride"}) and
                    weather["mist"] == (0 if arm in {"upper", "upper_stride"} else 1) and
                    weather["coverage"] == (0 if arm == "ground" else 0.726),
                    f"weather clock, coverage or Ground {key}")
    return counts


def validate(arms, required=CORNERS):
    require(set(required) == set(arms) and "full" in arms, "missing or unexpected arm")
    require(len({t["run"] for t in arms.values()}) == len(arms), "reused run")
    base = arms["full"]
    counts = {}
    for arm, take in arms.items():
        counts[arm] = check_run(take, arm)
        for key in ("reach", "adapter", "quality", "reconstruction", "policy", "warmup"):
            require(base[key] == take[key], f"{arm} changed {key}")
        for ref, row in zip(base["rows"], take["rows"], strict=True):
            for key in ("eye", "projection", "tick", "observation_ns", "alpha"):
                require(ref[key] == row[key], f"{arm} shifted {key} at {ref['index']}")
            for key in ("render_extent", "jitter"):
                require(ref["timing"][key] == row["timing"][key], f"{arm} changed {key}")
            if row["water"] is not None:
                require(row["water"]["time"] == ref["water"]["time"], f"{arm} changed water time")
            if row["weather"] is not None:
                require(row["weather"]["clock"] == ref["weather"]["clock"], f"{arm} changed weather time")
    return counts


def quantiles(values):
    ordered = sorted(values)
    return {"median": median(ordered), "p95": ordered[math.ceil(0.95 * len(ordered)) - 1],
            "max": ordered[-1]}


def comparisons(arms, indices):
    """Pair the same submitted pose. Do not subtract medians of different frames."""
    full = arms["full"]["rows"]
    repeat = arms.get("repeat", arms["full"])["rows"]
    samples = {arm: [take["rows"][i]["timing"]["span_ns"] / 1e6 for i in indices]
               for arm, take in arms.items()}
    distance = [abs((full[i]["timing"]["span_ns"] - repeat[i]["timing"]["span_ns"]) / 1e6)
                for i in indices]
    paired = {}
    # Use direct differences as well as differences from the repeated
    # full control. The latter alone cannot separate changes between
    # two alternatives, such as a registered field and nonzero gains.
    direct = {}
    for a, b in (("current", "zero"), ("zero", "full"), ("rectangle", "full"),
                 ("wide_rectangle", "wide"), ("wide_rectangle", "rectangle"),
                 ("wide", "full"), ("upper", "upper_stride"), ("full", "play"), ("full", "cadence"),
                 ("full", "upper"), ("full", "ground"), ("ground", "water"),
                 ("upper", "water"), ("water", "empty"), ("full", "weather"),
                 ("weather", "empty"), ("full", "water")):
        if a in samples and b in samples:
            changes = [x - y for x, y in zip(samples[a], samples[b], strict=True)]
            direct[f"{a}_minus_{b}"] = describe(changes, distance)

    for arm, costs in samples.items():
        if arm in {"full", "repeat"}:
            continue
        change = [0.5 * (a + b) - c for a, b, c in zip(
            samples["full"], samples.get("repeat", samples["full"]), costs, strict=True)]
        paired[arm] = describe(change, distance)
    interaction = [a - w - s + e for a, w, s, e in zip(
        samples["full"], samples["water"], samples["weather"], samples["empty"], strict=True)]
    return {"span_ms": {arm: quantiles(times) for arm, times in samples.items()},
            "control_absolute_ms": quantiles(distance) if "repeat" in arms else None,
            "direct_ms": direct, "full_minus_arm_ms": paired, "water_weather_interaction_ms": quantiles(interaction)}


def describe(change, distance):
    above = sum(d > noise for d, noise in zip(change, distance, strict=True))
    below = sum(d < -noise for d, noise in zip(change, distance, strict=True))
    return dict(quantiles(change), above_control=above, below_control=below, paired=len(distance))


def workload(take):
    """Report only observed work. A skipped pass has no measured zero duration."""
    rows = take["rows"]
    timed, skipped, untimed, work = {}, Counter(), Counter(), Counter()
    band_updates, surface_indices, age, mirror_pixels, cloud_rays = [], [], [], [], []
    strides, uploads, extents, mip_passes = Counter(), [], set(), Counter()
    for row in rows:
        t = row["timing"]
        skipped.update(t["absent"])
        for name, value in t["passes_ns"].items():
            if value is None:
                untimed.update([name])
            else:
                timed.setdefault(name, []).append(value / 1e6)
                if effect_name(name).startswith("river flow bands mip "):
                    mip_passes.update([effect_name(name)])
        if (water := row["water"]) is not None:
            surface_indices.append(water["indices"])
            if water["age"] is not None:
                age.append(1000 * water["age"])
                band_updates.append(int(water["flow_update"]))
            mirror_pixels.append(sum(w*h for level, (w, h) in filter(None, water["mirrors"])))
        if (weather := row["weather"]) is not None:
            work.update(weather["work"])
            w, h = weather["active"]
            cloud_rays.append(w*h)
            strides.update([weather["actual_stride"]])
            uploads.append(weather["upload"])
            if weather["columns"]:
                extents.add(tuple(weather["columns"]))
    fields = {"surface_indices": surface_indices, "flow_age_ms": age,
              "mirror_pixels": mirror_pixels, "active_trace_pixels": cloud_rays}
    stats = {k: quantiles(v) for k, v in fields.items() if v}
    stats.update({"updates": sum(band_updates) if band_updates else None,
                  "work": dict(work), "skipped": dict(skipped), "untimed": dict(untimed),
                  "cpu_ms": {name: quantiles([r["timing"]["cpu"][name] / 1e6 for r in rows])
                             for name in rows[0]["timing"]["cpu"]},
                  "overlapping_ms": {k: dict(quantiles(v), samples=len(v)) for k, v in timed.items()}})
    stats.update({"submitted_indices": sum(surface_indices),
                  "flow_mips": dict(mip_passes), "trace_stride_counts": dict(strides),
                  "weather_columns": sorted(extents),
                  "weather_upload_bytes": quantiles(uploads) if uploads else None})
    return stats


def chart_comparison(arms):
    """The culling switch must leave the entire rest of the workload alone."""
    report = {}
    for tight, plain in (("full", "rectangle"), ("wide", "wide_rectangle")):
        a, b = arms[tight], arms[plain]
        require(a["settings"] == b["settings"], f"changed quality on {plain}")
        counts = {}
        for take in (a, b):
            frames = [r["water"] for r in take["rows"]]
            sizes = {w["topology"] for w in frames}
            require(len(sizes) == 1, f"rebuilt topology in {take['arm']}")
            counts[take["arm"]] = dict(prepared=sizes.pop(), submitted=sum(w["indices"] for w in frames))
        for x, y in zip(a["rows"], b["rows"], strict=True):
            def ordinary(row):
                return {k: v for k, v in row["water"].items() if k not in {"indices", "topology"}}
            require(ordinary(x) == ordinary(y), f"non-geometry water change in {plain}")
            require(x["weather"] == y["weather"], f"weather change in {plain}")
        for key in ("prepared", "submitted"):
            require(counts[tight][key] < counts[plain][key], f"no reduction in {key} indices on {tight}")
        report.update(counts)
    require(report["wide_rectangle"]["prepared"] > report["rectangle"]["prepared"], "no wide chart")
    return report


def validate_work(arms):
    """Reject controls that did not actually affect the intended workload."""
    counts = validate(arms, ARMS)
    base = arms["full"]
    for arm, take in arms.items():
        rows = take["rows"]
        if arm not in {"weather", "empty"}:
            require(counts[arm]["water surface"] > 0 and any(r["water"]["indices"] for r in rows),
                    f"no measured water {arm}")
            require(any(any(r["water"]["mirrors"]) for r in rows) == (arm != "no_mirror"),
                    f"mirror selection {arm}")
            if arm not in {"current", "zero"}:
                require(any(r["water"]["flow_update"] for r in rows), f"no flow work {arm}")
                require(all((r["water"]["depth"] is None) == (arm == "raster") for r in rows),
                        f"depth solve {arm}")
        else:
            require(not counts[arm]["water surface"], f"water in dry arm {arm}")
        if arm not in {"water", "empty"}:
            for signal in SIGNALS:
                require(counts[arm][TARGETS[signal]], f"missing {signal} in {arm}")
            require(all(r["weather"]["stride"] == (4 if arm in {"stride", "upper_stride"} else 2) for r in rows),
                    f"trace stride {arm}")
            for r in rows:
                w = r["weather"]
                require(w["submitted"] == r["submission"] + 1 and
                        w["actual_stride"] in {1, w["stride"]}, f"stale trace {arm}")
            for name in ("cloud Sun path near", "cloud weather map"):
                require(sum(r["weather"]["work"][name] for r in rows) > 0, f"{arm} no {name}")
        else:
            require(not counts[arm]["cloud trace"], f"Shade in clear arm {arm}")
        if arm in {"raster", "repeat", "no_mirror", "cadence", "sun", "play"}:
            keys = {"no_mirror": "water.mirror_view_count", "cadence": "river.flow_band_cadence",
                    "play": "river.depth_refinement"}
            suffix = keys.get(arm, "#")
            clean = lambda item: {k: v for k, v in item["settings"].items() if not k.endswith(suffix)}
            require(clean(take) == clean(base), f"changed settings {arm}")
            for row, ref in zip(rows, base["rows"], strict=True):
                require(row["water"]["indices"] == ref["water"]["indices"], f"coverage changed {arm}")
    for suffix, defaults in (("river.depth_refinement", {"full": 1, "play": 0, "cadence": 1}),
                             ("river.flow_band_cadence", {"full": 1, "play": 1, "cadence": 2})):
        for arm, expected in defaults.items():
            require([v for k, v in arms[arm]["settings"].items() if k.endswith(suffix)] == [expected],
                    f"setting {arm} {suffix}")
    for arm in ("full", "play", "cadence", "repeat"):
        wanted = "Play" if arm == "play" else "Full"
        for r, ref in zip(arms[arm]["rows"], base["rows"], strict=True):
            require(r["water"]["depth"] == wanted and r["water"]["mirrors"] == ref["water"]["mirrors"],
                    f"depth or selected mirrors {arm}")
            if arm == "play":
                require(dict(r["water"], depth="Full") == ref["water"] and r["weather"] == ref["weather"],
                        "depth changed the submitted workload")
    # Ground currently requests per-pixel trace. Show the real
    # fallback and test the same stride change with upper weather
    # alone, where the temporal path is available on stable poses.
    for arm, stride in (("upper", 2), ("upper_stride", 4)):
        require(any(row["weather"]["actual_stride"] == stride for row in arms[arm]["rows"]),
                f"no submitted stride {stride} on {arm}")
    updates = {arm: sum(r["water"]["flow_update"] for r in arms[arm]["rows"])
               for arm in ("full", "cadence")}
    require(0 < updates["cadence"] < updates["full"], "unchanged field cadence")
    require(any(r["water"]["age"] > 0 for r in arms["cadence"]["rows"]), "no held flow")
    require(len({tuple(r["eye"]) for r in base["rows"]}) >= 90, "collapsed walk")
    require(len({str(r["projection"]) for r in base["rows"][119:]}) >= 32, "collapsed turn")
    return {"geometry": chart_comparison(arms),
            "by_view": {name: comparisons(arms, poses) for name, poses in PHASES.items()},
            "all": comparisons(arms, range(FRAMES)),
            "workloads": {k: workload(v) for k, v in arms.items()}}
