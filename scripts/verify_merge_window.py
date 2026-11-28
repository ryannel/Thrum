#!/usr/bin/env python3
"""Audit the first 20 ordinary Rust landings after the recorded activation push."""

import argparse
import json
from pathlib import Path
import re
import statistics
import sys

from merge_check_archive import COMMAND, digest, log_key, log_time, read_json, read_stream, verify_binding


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
    return {
        "selection": selection[1] if selection else None,
        "selection_context": runner.partition("\n==> ")[0].splitlines(),
        "cache": [line for line in (admission + closing).splitlines()
                  if line.startswith("merge verification cache:")],
        "step_seconds": {name: float(seconds) for seconds, name in
                         re.findall(r"^ +([\d.]+) s  (.+)$", phases[1], re.M)} if phases else {},
        "test_build_seconds": int(builds[-1][0] or 0) * 60 + float(builds[-1][1]) if builds else None,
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


def verification_interval(push, locks):
    low = push["pushed_s"]
    high = push.get("reflog_write_s") or low + 1
    # The merge lock is held from before verification until after publication.
    # Its times are rounded to tenths. Accept a unique enclosing lock only.
    enclosing = [lock for lock in locks if lock["got_s"] - 0.1 <= high <= lock["released_s"] + 0.1]
    lock = enclosing[0] if len(enclosing) == 1 else None
    return high, lock


def resolve(push, timed, bindings, memos, locks, archive, command):
    high, lock = verification_interval(push, locks)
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
                    and observed["written_s"] < lock["got_s"] - 0.1
                    and observed["observed_through_s"] >= high):
                applicable.append(observed)
    matching = [row for observed in applicable for row in passes
                if all(row[field] == observed["memo"].get(field) for field in ("stdout", "stderr"))
                and log_time(row) <= observed["written_s"]]
    # A timed row without paths has unknown tree identity. If it could have
    # run in this verification interval, sole-pass inference is unavailable.
    unkeyed = [row for row in timed if row["command"] == command and row["exit"] == 0
               and not log_time(row) and row["started_s"] < high
               and (not lock or row["started_s"] + row["seconds"] >= lock["got_s"] - 0.1)]
    if len(applicable) == 1 and len(matching) == 1:
        run, proof = matching[0], "retained memo spanning verification"
    elif (len(passes) == 1 and not applicable and not unkeyed
          and (push.get("reflog_write_s") or log_time(passes[0]) < push["pushed_s"])):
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


def window(window_dir, archive):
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
    bindings = {}
    for path in archive.glob("[0-9a-f]*/ledger.json"):
        saved = read_json(path)
        stdout = saved["row"]["stdout"]
        if stdout in bindings:
            raise ValueError(f"duplicate timed binding for {stdout}")
        bindings[stdout] = saved["id"]
    memos = [read_json(path) for path in (archive / "memos").glob("*.json")]
    locks = read_json(archive / "locks.json", [])
    merges = read_json(archive / "merges.json", [])
    seen, walls, audited, gaps = set(), [], [], []
    prior = pushes[activation_index]
    activation_lower = start["pushed_s"]
    activation_upper = prior.get("reflog_write_s") or activation_lower + 1
    uncertain_slots = 0
    for push in pushes[activation_index + 1:]:
        row = dict(push)
        audited.append(row)
        if push["previous"] != prior["commit"] or push["pushed_s"] < prior["pushed_s"]:
            gaps.append({"commit": push["commit"], "reason": "retained push order is discontinuous"})
            uncertain_slots += 1
            if len(walls) + uncertain_slots >= LIMIT:
                break
        prior = push
        if push["checkout_key"] == push["previous_key"]:
            row["disposition"] = "plan-only push"
            continue
        row["merges"] = [merge for merge in merges if merge["ok"]
                         and push["pushed_s"] - 0.1 <= merge["done_s"] <= push["pushed_s"] + 2]
        if push["command"] != start["command"]:
            row["disposition"] = "gap: configured check command differs from activation"
        else:
            row.update(resolve(push, timed, bindings, memos, locks, archive, start["command"]))
        if record := row.get("record"):
            selected = record["selection"] or ""
            if selected.startswith("no Rust test binary"):
                row["disposition"] = "no Rust test binary"
            elif record["ledger"]["started_s"] <= activation_lower:
                row["disposition"] = "invocation started before or at activation"
            elif record["ledger"]["started_s"] <= activation_upper:
                row["disposition"] = ("invocation started before or at activation"
                                      if activation_upper < activation_lower + 1
                                      else "gap: invocation start falls in the activation timestamp uncertainty")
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
            uncertain_slots += 1
        if len(walls) + uncertain_slots >= LIMIT:
            break
    remaining = LIMIT - len(walls)
    median = statistics.median(walls) if walls else None
    over = sum(seconds > BOUND for seconds in walls)
    verdict = "incomplete" if remaining or gaps else "pass" if median <= BOUND and over <= 5 else "miss"
    return {"activation": start, "verdict": verdict, "count": len(walls), "remaining": remaining,
            "median_seconds": median, "over_300": over, "gaps": gaps, "pushes": audited,
            "failed_invocations": [row for row in timed if row["exit"] != 0]}


def main(default_archive=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("window", type=Path, help="window evidence directory")
    parser.add_argument("--archive", type=Path, help="retained archive, if outside the window directory")
    parser.add_argument("--invocation", help="reconcile one timed invocation without ordinary check logs")
    args = parser.parse_args()
    bundled = args.window / "archive"
    archive = args.archive or (bundled if bundled.is_dir() else default_archive or args.window)
    try:
        matched = invocation_record(archive, args.invocation) if args.invocation else window(args.window, archive)
    except (OSError, ValueError, KeyError, EOFError) as error:
        sys.exit(f"window evidence error: {error}")
    print(json.dumps(matched, indent=2))
    return 0 if args.invocation or matched["verdict"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
