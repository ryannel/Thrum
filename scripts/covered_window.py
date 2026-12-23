"""WP18: whether a game window behind the owner's windows presents and measures as a leased one does.

The figures a measured game gives and the design's rule over them
(docs/plans/PLATFORM-RUNTIME-MAC/DESIGN.md, "Why there is a shared virtual display"). The arm that takes
the measurement is `check_background_windows.py covered`; this module is shared by it and its test.
"""

import statistics

ARMS = ("control", "covered", "behind", "two")
BUILT_IN_ARMS = ("covered", "behind", "two")
BOUND = 0.9
MIN_INTERVAL_S = 20.0
MAX_SETS = 3
RECORD = "tests/fixtures/platform-runtime-mac/covered-window-measurement.json"

RULE = (
    "A game in an arm is right when all four hold. Cadence: its display-link callbacks and its presented "
    "frames per second are each at least 90% of its display's reported refresh rate. Pacing: its share of "
    "present intervals one refresh period long (half a period to one and a half) is at least 90% of the "
    "control's share. Surface: its point extent, pixel extent and backing scale are those asked for. "
    "Recording: both captures were produced at the window's pixel size, neither is blank, and they differ. "
    "A set whose control is not right by cadence, surface and recording is void. The first set that is "
    "not void decides: `behind` when every game in the covered, behind and two arms is right, otherwise "
    "`keep`, including when every set taken is void."
)

NOT_MEASURED = [
    "a game window on a Space the owner is not on",
    "a game window behind an app in native full screen",
    "a game window while Mission Control is shown",
]

# Each game in each arm carries these figures; `covered_window` fails a record that lacks one.
GAME_FIGURES = (
    "display", "refresh_hz", "occlusion_samples", "coverage_samples", "display_link_callbacks",
    "drawable_acquisitions", "acquisitions_occluded", "acquisitions_timed_out", "presented_frames",
    "interval_s", "callbacks_per_s", "presented_per_s", "present_interval_ms", "one_period_share",
    "surface", "captures", "frame_cost",
)
ARM_FIGURES = ("arm", "games", "interval", "interval_s", "panel_samples", "load_samples", "before", "after")


def percentile(values, fraction):
    ordered = sorted(values)
    if not ordered:
        return None
    index = min(len(ordered) - 1, max(0, round(fraction * (len(ordered) - 1))))
    return ordered[index]


def present_figures(times, refresh_hz):
    """Median, 95th and 99th percentile present interval in ms, and the share one refresh period long."""
    gaps = [b - a for a, b in zip(times, times[1:])]
    period = 1.0 / refresh_hz
    share = (sum(1 for gap in gaps if 0.5 * period <= gap <= 1.5 * period) / len(gaps)) if gaps else 0.0
    ms = lambda value: None if value is None else round(value * 1000, 3)
    return ({"median": ms(statistics.median(gaps) if gaps else None), "p95": ms(percentile(gaps, 0.95)),
             "p99": ms(percentile(gaps, 0.99)), "intervals": len(gaps)}, round(share, 4))


def cadence_right(game):
    floor = BOUND * game["refresh_hz"]
    return game["callbacks_per_s"] >= floor and game["presented_per_s"] >= floor


def pacing_right(game, control_share):
    return game["one_period_share"] >= BOUND * control_share


def surface_right(game):
    surface = game["surface"]
    return (surface["pixel_extent"] == surface["asked_pixel_extent"]
            and surface["point_extent"] == surface["asked_point_extent"]
            and surface["scale"] == surface["asked_scale"])


def recording_right(game):
    first, second = game["captures"]
    size = game["surface"]["window_pixel_size"]
    return all(capture["produced"] and [capture["width"], capture["height"]] == size and not capture["blank"]
               for capture in (first, second)) and first["digest"] != second["digest"]


def judge_game(game, control_share):
    return {"cadence": cadence_right(game), "pacing": pacing_right(game, control_share),
            "surface": surface_right(game), "recording": recording_right(game)}


def judge_set(arms):
    """Each game's verdict per bound, whether the set is void, and its outcome when it is not."""
    by_name = {arm["arm"]: arm for arm in arms}
    (control,) = by_name["control"]["games"]
    share = control["one_period_share"]
    verdicts = {name: [judge_game(game, share) for game in by_name[name]["games"]] for name in ARMS}
    control_verdict = verdicts["control"][0]
    void = not (control_verdict["cadence"] and control_verdict["surface"] and control_verdict["recording"])
    right = all(all(verdict.values()) for name in BUILT_IN_ARMS for verdict in verdicts[name])
    return {"verdicts": verdicts, "void": void, "outcome": None if void else ("behind" if right else "keep")}


def decide(sets):
    """The first set that is not void decides; every set void gives `keep`."""
    for taken in sets:
        judged = judge_set(taken["arms"])
        if not judged["void"]:
            return judged["outcome"]
    return "keep"


def missing(record):
    """Every arm or figure the record lacks, as readable paths."""
    gaps = [key for key in ("measured", "revision", "machine", "game", "rule", "sets", "outcome",
                            "not_measured", "built_in_screen") if key not in record]
    sets = record.get("sets") or []
    if not 1 <= len(sets) <= MAX_SETS:
        gaps.append(f"sets: {len(sets)} taken, one to {MAX_SETS} allowed")
    for number, taken in enumerate(sets, 1):
        names = [arm.get("arm") for arm in taken.get("arms", [])]
        if sorted(names) != sorted(ARMS):
            gaps.append(f"set {number}: arms {names}")
            continue
        for arm in taken["arms"]:
            where = f"set {number} {arm['arm']}"
            gaps += [f"{where}: {key}" for key in ARM_FIGURES if key not in arm]
            if arm.get("interval_s", 0) < MIN_INTERVAL_S:
                gaps.append(f"{where}: interval under {MIN_INTERVAL_S} s")
            if arm.get("before", {}).get("front") != arm.get("after", {}).get("front") or \
                    arm.get("before", {}).get("front_window") != arm.get("after", {}).get("front_window"):
                gaps.append(f"{where}: frontmost application or window changed")
            expected = 2 if arm["arm"] == "two" else 1
            if len(arm.get("games", [])) != expected:
                gaps.append(f"{where}: {len(arm.get('games', []))} games")
            for index, game in enumerate(arm.get("games", [])):
                gaps += [f"{where} game {index}: {key}" for key in GAME_FIGURES if key not in game]
                if len(game.get("captures", [])) != 2:
                    gaps.append(f"{where} game {index}: two captures")
                elif game["captures"][1]["t"] - game["captures"][0]["t"] < 1.0:
                    gaps.append(f"{where} game {index}: captures under a second apart")
    return gaps
