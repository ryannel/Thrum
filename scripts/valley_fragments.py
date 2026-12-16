"""Separate instrumented field-work replays from all cost comparisons."""
from collections import Counter
import hashlib

import valley_replay as replay
from valley_replay import require

VARIANTS = ("full", "rectangle", "wide", "wide_rectangle", "play")
ARMS = tuple(a + "_work" for a in VARIANTS)
STEPS = tuple(f"trial_{i}" for i in range(13))
EXITS = ("bypass", "residual", "chop_residual", "bracket", "lost_owner", "height_cap", "trial_cap")
OTHERS = ("resample", "reuse", "transformed", "eligible", "chop", "crossing")
SIZE = replay.EXTENT[0] * replay.EXTENT[1] // 8


def counts(bins):
    owned = sum(bins[k] for k in STEPS)
    trials = sum(i * bins[k] for i, k in enumerate(STEPS))
    return owned, trials


def check_frame(data, mask, play):
    """Check all visits, including visits later rejected by depth."""
    bins = data["bins"]
    require(set(bins) == set(STEPS + EXITS + OTHERS)
            and all(type(v) is int and v >= 0 for v in bins.values()), "invalid river counter")
    size = int.from_bytes(mask, "little").bit_count()
    owned, trials = counts(bins)
    require(type(data["distinct"]) is int and data["distinct"] == size <= owned
            and bool(size) == bool(owned), "coverage count")
    require(sum(bins[k] for k in EXITS) == owned, "missing exit")
    require(trials + bins["lost_owner"] == bins["resample"] + bins["reuse"],
            "unaccounted ownership probes")
    require(bins["reuse"] <= owned and bins["transformed"] + bins["eligible"] <= owned
            and bins["chop_residual"] <= bins["chop"] <= owned and bins["crossing"] <= owned
            and bins["bracket"] <= bins["eligible"] <= (owned if play else 0)
            and bins["bypass"] <= bins["trial_0"] <= bins["bypass"] + bins["lost_owner"],
            "inconsistent depth decisions")
    return bins


def summarize(rows, indices):
    bins = Counter({k: 0 for k in STEPS + EXITS + OTHERS})
    distinct = 0
    for i in indices:
        bins.update(rows[i]["fragments"]["bins"])
        distinct += rows[i]["fragments"]["distinct"]
    owned, trials = counts(bins)
    return dict(owned=owned, distinct=distinct, trials=trials, bins=dict(bins),
                trials_per_owned=trials / owned if owned else None)


def measure(take, timed, mask):
    """Bind the witness to its ordinary, counter-free comparison."""
    arm = timed["arm"]
    replay.check_run(take, arm + "_work", counting=True)
    require(arm in VARIANTS and take["run"] != timed["run"] and len(mask) == SIZE * replay.FRAMES,
            f"wrong count replay {arm}")
    for key in ("reach", "adapter", "quality", "settings", "reconstruction", "warmup"):
        require(take[key] == timed[key], f"{arm} count replay changed {key}")
    for i, (row, ref) in enumerate(zip(take["rows"], timed["rows"], strict=True)):
        for key in ("eye", "projection", "tick", "alpha", "observation_ns", "controls", "water", "weather"):
            require(row[key] == ref[key], f"{arm} count replay shifted {key} at {i}")
        for key in ("render_extent", "jitter"):
            require(row["timing"][key] == ref["timing"][key], f"{arm} counter {key} at {i}")
        check_frame(row["fragments"], mask[i * SIZE:(i + 1) * SIZE], arm == "play")
    result = summarize(take["rows"], range(replay.FRAMES))
    require(result["distinct"] > 0, "empty coverage")
    result["mask_sha256"] = hashlib.sha256(mask).hexdigest()
    result["by_view"] = {name: summarize(take["rows"], group) for name, group in replay.PHASES.items()}
    return result


def compare(work, timing, masks):
    require(set(work) == set(masks) == set(ARMS), "incomplete fragment replay")
    result = {a: measure(work[a + "_work"], timing[a], masks[a + "_work"]) for a in VARIANTS}
    for a, b in (("full", "rectangle"), ("wide", "wide_rectangle"), ("full", "play")):
        require(result[a]["mask_sha256"] == result[b]["mask_sha256"], f"changed coverage {a} {b}")
        for i, (x, y) in enumerate(zip(work[a + "_work"]["rows"], work[b + "_work"]["rows"], strict=True)):
            left, right = x["fragments"], y["fragments"]
            require(left["distinct"] == right["distinct"] and
                    counts(left["bins"])[0] == counts(right["bins"])[0], f"changed visits {a} {b} at {i}")
    require(result["play"]["bins"]["bracket"] > 0 and result["play"]["trials"] < result["full"]["trials"],
            "no reduction from play depth")
    return result
