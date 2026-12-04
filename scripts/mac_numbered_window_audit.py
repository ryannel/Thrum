"""Audit numbered request, slot, report and present-call joins without claiming OS presentation."""
import argparse
from bisect import bisect_left
from collections import Counter
import gzip
import json
from math import floor, isfinite
from pathlib import Path


class RefreshIntervals:
    """Join to the account's own boundaries, including synthesized deadlines."""

    def __init__(self, callbacks, legacy_fixed_rate=False, legacy_period_hz=None):
        self.by_end = {}
        self.after = {}
        previous = None
        for row in callbacks:
            end = row["target"]
            if legacy_period_hz is None:
                # Duplicate and invalid callbacks never open an opportunity.
                start, first_end = row["interval_start"], row["first_interval_end"]
                if start is None:
                    continue
            else:
                # Older recordings predate the authoritative interval fields.
                # Replay Account::callback with the run's independently known period.
                if not isfinite(end) or (previous is not None and end <= previous):
                    continue
                period = 1 / legacy_period_hz
                phase_tolerance = 0.5 if legacy_fixed_rate else 0.25
                periods = floor((end - previous) / period + phase_tolerance) if previous is not None else 0
                start = end - period if previous is None or periods >= 2 else previous
                first_end = end - max(0, periods - 1) * period
            assert start < end
            self.by_end[end] = (start, end)
            if previous is not None:
                assert (previous == start and first_end == end) or previous < first_end <= start
                self.after[previous] = (previous, first_end)
            previous = end

    def for_request(self, callback_target, admission_target, arrived):
        if callback_target == admission_target:
            return self.by_end.get(callback_target)
        interval = self.after.get(callback_target)
        # Account::open only confirms a projection when it opens immediately
        # after the source callback and the request arrived before its deadline.
        # An unconfirmed projection is unknown, not an empty or served interval.
        if interval is not None and arrived < interval[1]:
            return interval
        return None


def calls_in_interval(present_calls, call_times, bounds):
    if bounds is None:
        return None
    start, end = bounds
    return present_calls[bisect_left(call_times, start):bisect_left(call_times, end)]


def rows(run, name):
    raw = run / name
    with (raw.open("rt") if raw.exists() else gzip.open(raw.with_suffix(".jsonl.gz"), "rt")) as stream:
        return [json.loads(line) for line in stream]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("--route", type=Path, required=True)
    parser.add_argument("--partial", action="store_true", help="audit a partial trace stopped by the game deadline")
    parser.add_argument("--legacy-period-hz", type=float, help="known account rate for a trace without interval fields")
    parser.add_argument("--legacy-fixed-rate", action="store_true")
    args = parser.parse_args()
    if args.legacy_period_hz is not None and (not isfinite(args.legacy_period_hz) or args.legacy_period_hz <= 0):
        parser.error("--legacy-period-hz must be positive and finite")
    if args.legacy_fixed_rate and args.legacy_period_hz is None:
        parser.error("--legacy-fixed-rate requires --legacy-period-hz")
    run = args.run

    launch = json.loads((run / "launch.json").read_text())
    prepared = json.loads((run / "prepared.json").read_text())
    drawn = json.loads((run / "drawn.json").read_text())
    route = json.loads(args.route.read_text())
    assert (launch["exit"] != 0 if args.partial else launch["exit"] == 0)
    if args.partial:
        assert "presented frames unavailable" in (run / "game.log").read_text()
    assert prepared["numbered_frame_timing"]
    assert prepared["recipe"] == "Ok(AppleTile)" and prepared["reconstruction"] == "MetalFx"
    assert (drawn["cooked_root"], drawn["generation"]) == (route["cooked_root"], route["cooked_generation"])
    assert not drawn["errors"]

    requests = rows(run, "frames.jsonl")
    display_rows = rows(run, "display.jsonl")
    callbacks = {row["sequence"]: row for row in display_rows}
    assert len(callbacks) == len(display_rows)
    intervals = RefreshIntervals(display_rows, args.legacy_fixed_rate, args.legacy_period_hz)
    submissions = {}
    completed = {}
    reports = {}
    present_calls = []
    capacity_rows = []
    held_with_free_target = []
    bounded = Counter()
    for row in requests:
        a = row["admission"]
        seq = row["sequence"]
        g = row["device_generation"]
        assert a["target"] == callbacks[seq]["target"]
        assert callbacks[seq]["dispatched"] <= a["dispatched_at"] <= a["actor_arrived"]
        assert abs(a["dispatch_lead_seconds"] - (a["admission_target"] - a["dispatched_at"])) < 1e-12
        c = a["capacity"]
        if c is not None:
            assert 0 <= c["busy_render_slots"] <= 2
            assert c["busy_render_slots"] <= c["pending_reports"] <= 3
            bounded[str(c["pending_reports"])] += 1
        for p in a["polls"]:
            for i, prev in enumerate(p["before"]):
                if prev is None:
                    continue
                after = p["after"][i]
                if prev[1] or after is None or after[0] != prev[0] or after[1]:
                    key = (g, prev[0])
                    # The earlier snapshots are conservative, not GPU clock readings.
                    completed.setdefault(key, dict(request=seq, slot=i, observed_by=p["end"]))
        if a["submission"] is not None:
            submission = a["submission"]
            assert (g, submission) not in submissions
            assert a["admitted"] is not None and a["drawable_acquire_attempted"]
            assert a["submitted_slot"] in (0, 1)
            if c["pending_reports"] == 2 and c["busy_render_slots"] == 0:
                held_with_free_target.append(seq)
            if a["present_call"] is not None:
                present_time, present_id = a["present_call"]
                assert present_id == submission
                present_calls.append((present_time, g, submission, seq))
            submissions[g, submission] = dict(request=seq, target=a["admission_target"],
                                               slot=a["submitted_slot"], present_call=a["present_call"])
        for report in a["delivered_reports"]:
            key = (g, report["submission"])
            assert key not in reports
            reports[key] = dict(request=seq, **report)
        if row["status"] == "TimingReportsFull":
            assert c is not None, "report-capacity refusal lacks its capacity snapshot"
        if row["status"] in ("TimingReportsFull", "FrameSlotsOccupied") and c:
            assert a["admitted"] is None and not a["drawable_acquire_attempted"]
            assert a["retired_target"]
            if row["status"] == "TimingReportsFull":
                assert c["pending_reports"] == 3 and c["render_slot_available"]
                if "THRUM_MAC_FRAME_RATE" in launch["settings"]:
                    assert a["slot_admission_checked"] < a["admission_target"]
                    assert a["dispatch_lead_seconds"] > 0
            else:
                assert not c["render_slot_available"]
            lead = a["admission_target"] - a["slot_admission_checked"]
            bounds = intervals.for_request(a["target"], a["admission_target"], a["actor_arrived"])
            capacity_rows.append(dict(
                request=seq, status=row["status"], world_tick=row["world_tick"],
                dispatch_lead_seconds=a["dispatch_lead_seconds"],
                actual_target=a["target"], target=a["admission_target"],
                actor_arrived=a["actor_arrived"], callback_interval=bounds,
                admission_lead_seconds=lead, timely_at_admission=lead > 0,
                drawable_acquire_attempted=a["drawable_acquire_attempted"],
                retired_target=a["retired_target"], **c))

    final_path = run / "final-samples.json"
    final = {"samples": []} if args.partial and not final_path.is_file() else json.loads(final_path.read_text())
    assert len({r["device_generation"] for r in requests}) == 1
    generation = requests[-1]["device_generation"]
    for report in final["samples"]:
        key = (generation, report["submission"])
        assert key not in reports
        reports[key] = dict(final_drain=True, platform_target_ns=report["platform_target_ns"],
                            gpu_timing=report["gpu_ns"] is not None, timing_fault=report["timing_fault"])
    present_calls.sort()
    call_times = [time for time, *_ in present_calls]
    for row in capacity_rows:
        row["present_calls_in_interval"] = calls_in_interval(
            present_calls, call_times, row["callback_interval"])
    assert list(reports) == sorted(reports), "report delivery must be ordered"
    assert reports.keys() <= submissions.keys()
    undelivered = sorted(submissions.keys() - reports.keys())
    if not args.partial:
        assert not undelivered, "every numbered submission must deliver a report"
    assert all(report["platform_target_ns"] is not None for report in reports.values())
    assert all(completed[key]["slot"] == submissions[key]["slot"] for key in submissions.keys() & completed.keys())
    assert all(key in completed or reports[key].get("final_drain") for key in reports)
    for key, data in submissions.items():
        if key in reports and data["present_call"] and "observed_media_seconds" in reports[key]:
            assert data["present_call"][0] <= reports[key]["observed_media_seconds"]

    report = dict(commit=launch["commit"], partial=args.partial,
                  interval_source="engine-account" if args.legacy_period_hz is None else "legacy-replay",
                  numbered_requests=len(requests),
                  statuses=Counter(r["status"] for r in requests), pending_reports=bounded,
                  submitted=len(submissions), present_calls=len(present_calls), polls_joined=len(completed),
                  reports=len(reports), reports_with_gpu_timing=sum(r["gpu_timing"] for r in reports.values()),
                  final_drain=len(final["samples"]), undelivered=undelivered,
                  admitted_with_two_reports_and_no_busy_renders=held_with_free_target,
                  refusals=capacity_rows,
                  joined_examples=[
                      dict(generation=key[0], submission=key[1], **submissions[key],
                           completion=completed.get(key), timing_report=reports.get(key))
                      for key in list(submissions)[:3]
                  ],
                  backing_extents=sorted({tuple(r["backing_extent"]) for r in requests if r["backing_extent"]}),
                  drawable_extents=sorted({tuple(r["output_extent"]) for r in requests if r["output_extent"]}),
                  output_scales=sorted({(r["output_scale"], r["output_scale_forced"]) for r in requests
                                        if r["output_scale"] is not None}),
                  tick_range=[requests[0]["world_tick"], requests[-1]["world_tick"]])
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
