#!/usr/bin/env python3
"""Audit the first 20 ordinary Rust landings after the recorded activation push."""

import argparse
import json
from pathlib import Path
import re
import statistics
import subprocess
import sys

from merge_check_archive import (
    COMMAND, LEDGER_PRECISION, PLANS, PLAN_PUSH_EXCLUSION, digest, git, git_range,
    lock_overlaps, log_key, log_time,
    merge_completion_bounds, read_json, read_stream, settings_range_proves_command, verify_binding,
)


LIMIT = 20
BOUND = 300


def summarize(stdout, stderr):
    selection = re.search(r"^selected: (.+)$", stdout, re.M)
    phases = re.search(r"^\./dev check step times \(wall\):\n((?: +[\d.]+ s  .+\n)+)", stdout, re.M)
    nextest = stderr.split("Nextest run ID", 1)
    builds = re.findall(r"Finished `test` profile \[[^\]]*\] target\(s\) in (?:(\d+)m )?([\d.]+)s",
                        nextest[0]) if len(nextest) == 2 else []
    admission, selection_start, runner = stdout.partition("==> selection\n")
    closing = runner.rpartition("\n./dev check step times (wall):")[2] if phases and selection_start else ""
    intervals = {
        phase: [float(begin), float(end)]
        for phase, begin, end in re.findall(
            r"^merge build overlap: ([\w-]+) ([\d.]+) ([\d.]+)$", stdout, re.M)
    }
    starts = {
        phase: float(start)
        for phase, start in re.findall(
            r"^merge build overlap: ([\w-]+)-first-case ([\d.]+)$", stdout, re.M)
    }
    build_seconds = int(builds[-1][0] or 0) * 60 + float(builds[-1][1]) if builds else None
    last_target = re.search(r"^merge build overlap: workspace-last-test-target ([\d.]+)$", stdout, re.M)
    if build_interval := intervals.get("workspace-build"):
        build_seconds = round(build_interval[1] - build_interval[0], 6)
    return {
        "selection": selection[1] if selection else None,
        "selection_context": runner.partition("\n==> ")[0].splitlines(),
        "cache": [line for line in (admission + closing).splitlines()
                  if line.startswith("merge verification cache:")],
        "step_seconds": {name: float(seconds) for seconds, name in
                         re.findall(r"^ +([\d.]+) s  (.+)$", phases[1], re.M)} if phases else {},
        "test_build_seconds": build_seconds,
        **({"overlap_intervals_s": intervals, "overlap_first_cases_s": starts,
            "overlap_last_test_target_s": float(last_target[1]) if last_target else None} if intervals else {}),
        "nextest_summaries": re.findall(r"Summary \[\s*([\d.]+)s\] (\d+) tests? run", stderr),
        "retries": [line for line in stdout.splitlines()
                    if line.lstrip().startswith(("test stopped", "tests stopped", "serial passes over"))],
    }


def invocation_record(archive, invocation, row=None):
    if not re.fullmatch(r"[0-9a-f]{32}", invocation):
        raise ValueError("invalid invocation identity")
    directory = archive / invocation
    record = read_json(directory / "record.json")
    binding = read_json(directory / "ledger.json")
    if (not record or record["state"] != "complete" or not binding
            or record["id"] != invocation or binding["id"] != invocation):
        raise ValueError(f"missing archive or timed binding for {invocation}")
    if row is None:
        row = binding["row"]
    if binding["row"] != row or not verify_binding(record, row):
        raise ValueError(f"invalid timed binding for {invocation}")
    streams = {field: read_stream(directory, field) for field in ("stdout", "stderr")}
    if record["streams"] != {field: digest(value) for field, value in streams.items()}:
        raise ValueError(f"output checksum mismatch for {invocation}")
    return {**record, "ledger": row, **summarize(**streams)}


def push_bounds(push):
    exact = push.get("reflog_write_s")
    if exact is not None:
        return exact, exact
    return push["pushed_s"], push["pushed_s"] + 1


def verification_lock(low, high, locks):
    # The merge lock is held from before verification until after publication.
    # A coarse timestamp denotes a whole second. Even accounting for rounding,
    # the lock must enclose the entire possible push interval.
    overlapping = [lock for lock in locks if lock_overlaps(lock, low, high)]
    lock = None
    if len(overlapping) == 1:
        candidate = overlapping[0]
        if candidate["got_s"] + LEDGER_PRECISION <= low and candidate["released_s"] - LEDGER_PRECISION >= high:
            lock = candidate
    return lock


def archive_index(archive, timed):
    """Find retained bindings and successes that lack a usable timed row."""
    rows = {row.get("stdout"): row for row in timed if row.get("stdout")}
    bindings, unbound = {}, {}
    for path in archive.glob("[0-9a-f]*/record.json"):
        invocation = path.parent.name
        if not re.fullmatch(r"[0-9a-f]{32}", invocation):
            continue
        record = read_json(path)
        if record["id"] != invocation or record["state"] != "complete":
            continue
        saved = read_json(path.with_name("ledger.json"))
        row = saved["row"] if saved and saved["id"] == invocation else None
        stdout = row.get("stdout") if row else None
        if stdout and rows.get(stdout) == row and verify_binding(record, row):
            if stdout in bindings:
                raise ValueError(f"duplicate timed binding for {stdout}")
            bindings[stdout] = invocation
        elif record["exit"] == 0 and record["checkout_key"]:
            unbound.setdefault(record["checkout_key"], []).append(record)
    return bindings, unbound


def resolve(push, timed, bindings, memos, locks, archive, command, unbound=None):
    low, high = push_bounds(push)
    lock = verification_lock(low, high, locks)
    candidates = [row for row in timed if row["command"] == command
                  and log_key(row) == push["checkout_key"][:24] and log_time(row) is not None
                  and log_time(row) < high]
    passes = [row for row in candidates if row["exit"] == 0]
    info = {"merge_lock": lock, "failed_attempts": [row for row in candidates if row["exit"] != 0],
            "pre_push_successes": passes}
    if lock:
        info["merge_queue_seconds"] = round(lock["got_s"] - lock["asked_s"], 1)
    applicable = []
    if lock is not None:
        for observed in memos:
            memo = observed["memo"]
            if (memo["command"] == command and memo["exit"] == 0
                    and log_key(memo) == push["checkout_key"][:24]
                    and observed["written_s"] < lock["got_s"] - LEDGER_PRECISION
                    and observed["observed_through_s"] >= high):
                applicable.append(observed)
    matching = [row for observed in applicable for row in passes
                if all(row[field] == observed["memo"].get(field) for field in ("stdout", "stderr"))
                and log_time(row) <= observed["written_s"]]
    # A check whose logs could not be saved can still leave a reusable memo.
    # Its key is unknown even if the command ran before this merge requested its lock.
    unkeyed = [row for row in timed if row["command"] == command and row["exit"] == 0
               and log_time(row) is None and log_key(row) in (None, push["checkout_key"][:24])
               and row["started_s"] + row["seconds"] - 2 * LEDGER_PRECISION < high]
    if unkeyed:
        info["unkeyed_successes"] = unkeyed
    if unbound is None:
        _, unbound = archive_index(archive, timed)
    untimed = [record["id"] for record in unbound.get(push["checkout_key"], [])
               if record["command"] == command and record["ended_s"] < high]
    if untimed:
        info["untimed_successes"] = untimed
    if len(applicable) == 1 and len(matching) == 1:
        run, proof = matching[0], "retained memo spanning verification"
    elif len(passes) == 1 and not applicable and not unkeyed and not untimed and log_time(passes[0]) < low:
        run, proof = passes[0], "sole successful pre-push invocation"
    else:
        return {**info, "disposition": "gap: pre-push verification cannot be uniquely bound"}
    invocation = bindings.get(run["stdout"])
    if not invocation:
        return {**info, "disposition": "gap: timed invocation has no retained output binding"}
    try:
        record = invocation_record(archive, invocation, run)
    except (OSError, ValueError) as error:
        return {**info, "disposition": f"gap: {error}"}
    if record["checkout_key"] != push["checkout_key"]:
        return {**info, "disposition": "gap: archive and pushed tree keys differ"}
    return {**info, "binding": proof, "record": record, "seconds": run["seconds"]}


def activation_order(record, activation_push):
    low, high = push_bounds(activation_push)
    ledger_start = record["ledger"]["started_s"]
    # The archive launcher runs after the command starts. It provides an upper
    # bound, while the rounded ledger time bounds the start on both sides.
    earliest = min(ledger_start - LEDGER_PRECISION, record["started_s"])
    latest = min(ledger_start + LEDGER_PRECISION, record["started_s"])
    if latest <= low:
        return "invocation started before or at activation"
    if earliest <= high:
        return "gap: invocation start falls in the activation timestamp uncertainty"
    return None


def proved_exclusion(proof, old, new, reason):
    return (proof and proof.get("from") == old and proof.get("through") == new
            and proof.get("exclusion") == reason and proof.get("commits")
            and isinstance(proof.get("diff"), str))


def equal_tree_proof(push, common):
    proof = push.get("equal_tree_range")
    if proof is not None or common is None:
        return proof
    try:
        return git_range(common, push["previous"], push["commit"], fetch=False, equal_tree=True)
    except subprocess.CalledProcessError:
        return None


def settings_exclusion(push, command, common):
    old, new = push["previous"], push["commit"]
    equal_tree = push["checkout_key"] == push["previous_key"]
    proof = push.get("equal_tree_range" if equal_tree else "settings_range")
    if settings_range_proves_command(proof, old, new, command):
        return proof
    if common is not None:
        # Older archives may have kept only the endpoints. Rebuild the proof
        # from Git, or leave a gap if the range can no longer be checked.
        try:
            proof = git_range(common, old, new, fetch=False, equal_tree=equal_tree)
        except subprocess.CalledProcessError:
            return None
        if settings_range_proves_command(proof, old, new, command):
            return proof


def window(window_dir, archive, *, reserve_gap_slots=True, common=None):
    start = read_json(window_dir / "activation.json")
    if not start or start.get("command") != COMMAND:
        raise ValueError("activation.json must pin the activation commit, pushed_s and configured command")
    pushes = read_json(archive / "pushes.json", [])
    indices = [i for i, push in enumerate(pushes) if push["commit"] == start["commit"]
               and push["pushed_s"] == start["pushed_s"] and push["command"] == start["command"]]
    if len(indices) != 1:
        raise ValueError("activation push is missing or ambiguous in retained push order")
    activation_index = indices[0]
    timed = read_json(archive / "timed.json", [])
    bindings, unbound = archive_index(archive, timed)
    memos = [read_json(path) for path in (archive / "memos").glob("*.json")]
    locks = read_json(archive / "locks.json", [])
    merges = read_json(archive / "merges.json", [])
    seen, walls, audited, gaps = set(), [], [], []
    activation_push = prior = pushes[activation_index]
    uncertain_slots = 0
    for push in pushes[activation_index + 1:]:
        row = dict(push)
        if row.get("settings_range") is None:
            row.pop("settings_range", None)
        audited.append(row)
        discontinuous = push["previous"] != prior["commit"]
        explained = (prior["checkout_key"] == push["previous_key"]
                     and proved_exclusion(push.get("preceding_range"), prior["commit"],
                                          push["previous"], "plan-only fetch advancement"))
        if (discontinuous and not explained) or push["pushed_s"] < prior["pushed_s"]:
            gaps.append({"commit": push["commit"], "reason": "retained push order is discontinuous"})
            uncertain_slots += int(reserve_gap_slots)
            if len(walls) + uncertain_slots >= LIMIT:
                break
        elif discontinuous:
            row["preceding_disposition"] = "plan-only fetch advancement"
        prior = push
        if push["command"] == start["command"] and push["checkout_key"] == push["previous_key"]:
            if proof := equal_tree_proof(push, common):
                row["equal_tree_range"] = proof
                if (proved_exclusion(proof, push["previous"], push["commit"], PLAN_PUSH_EXCLUSION)
                        and isinstance(proof.get("paths"), list)
                        and all(path.startswith(PLANS) for path in proof["paths"])):
                    row["disposition"] = PLAN_PUSH_EXCLUSION
                    continue
        merge_low, merge_high = merge_completion_bounds(push["pushed_s"], push["pushed_s"])
        row["merges"] = [merge for merge in merges if merge["ok"] and merge_low <= merge["done_s"] <= merge_high]
        if push["command"] != start["command"]:
            row["disposition"] = "gap: configured check command differs from activation"
        else:
            row.update(resolve(push, timed, bindings, memos, locks, archive, start["command"], unbound))
            if not row.get("record") and (proof := settings_exclusion(row, start["command"], common)):
                row["settings_range"] = proof
                row["disposition"] = "untimed settings-only push"
        if record := row.get("record"):
            selected = record["selection"] or ""
            if selected.startswith("no Rust test binary"):
                row["disposition"] = "no Rust test binary"
            elif order := activation_order(record, activation_push):
                row["disposition"] = order
            elif record["id"] in seen:
                row["disposition"] = "same timed invocation already counted"
            elif selected.startswith(("the whole workspace", "the test binaries of ")):
                row["disposition"] = "counted"
                seen.add(record["id"])
                walls.append(row["seconds"])
            else:
                row["disposition"] = "gap: missing or unrecognized Rust selection"
        if row["disposition"].startswith("gap:"):
            gaps.append({"commit": push["commit"], "reason": row["disposition"]})
            row.pop("seconds", None)
            uncertain_slots += int(reserve_gap_slots)
        if len(walls) + uncertain_slots >= LIMIT:
            break
    remaining = LIMIT - len(walls)
    median = statistics.median(walls) if walls else None
    over = sum(seconds > BOUND for seconds in walls)
    verdict = "incomplete" if remaining or gaps else "pass" if median <= BOUND and over <= 5 else "miss"
    return {"activation": start, "verdict": verdict, "count": len(walls), "remaining": remaining,
            "median_seconds": median, "over_300": over, "gaps": gaps, "pushes": audited,
            "failed_invocations": [row for row in timed if row["exit"] != 0
                                   and start["pushed_s"] <= row["started_s"] <= push_bounds(prior)[1]]}


def retention_boundary(window_dir, archive):
    """Return the latest possible end once 20 distinct qualifying landings are proved."""
    try:
        # For expiry, ignore potential observations in gaps. Even if every gap
        # is later excluded, the window ends by the twentieth proved landing.
        audit = window(window_dir, archive, reserve_gap_slots=False)
    except (OSError, ValueError, KeyError, EOFError):
        return float("inf")
    if audit["count"] == LIMIT:
        return max(push_bounds(push)[1] for push in audit["pushes"])
    return float("inf")


def main(default_archive=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("window", type=Path, help="window evidence directory")
    parser.add_argument("--archive", type=Path, help="retained archive, if outside the window directory")
    parser.add_argument("--invocation", help="reconcile one timed invocation without ordinary check logs")
    args = parser.parse_args()
    bundled = args.window / "archive"
    archive = args.archive or (bundled if bundled.is_dir() else default_archive or args.window)
    try:
        common = Path(git(Path.cwd(), "rev-parse", "--path-format=absolute", "--git-common-dir"))
    except subprocess.CalledProcessError:
        common = None
    try:
        matched = (invocation_record(archive, args.invocation) if args.invocation
                   else window(args.window, archive, common=common))
    except (OSError, ValueError, KeyError, EOFError) as error:
        sys.exit(f"window evidence error: {error}")
    print(json.dumps(matched, indent=2))
    return 0 if args.invocation or matched["verdict"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
