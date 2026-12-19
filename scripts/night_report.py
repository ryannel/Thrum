#!/usr/bin/env python3
"""The night report: what lit the built-in display between two times, from the Mac's power log.

It reads ``pmset -g log`` (or a saved copy, or a tracked extract) and gives, for the window:

- the time the display was on, by the log's ``Display is turned on`` and ``off`` notices;
- how much of that something held the display, meaning the system state printed with each assertion event shows
  display sleep prevented (``PrevDisp``) or user activity declared (``DeclUser``), split by what held it: Thrum's
  leases, sittings and display holds by name, other tools such as ``caffeinate``, the owner's input and other apps.
  Each held second goes to one class, in that order, among the holders whose kind the system state shows active;
- how many times the display turned on;
- the time lit with no cause (on, display sleep not prevented, no user activity declared), as a total and as its
  longest stretch with the time it began.

The window **holds** when its longest stretch lit with no cause is at most the display sleeper's sleep margin plus 30
seconds. An assertion row is never a cause by itself: only the system state is.

``--extract PATH`` writes the window's events as JSON lines that keep each event's time, the system state after it
and the class of its owner, and no other app's name; such an extract is read back like a log.
"""

import argparse
import datetime
import json
from pathlib import Path
import re
import subprocess
import sys

SLACK_S = 30.0
DEFAULT_MARGIN_S = 30.0
LINE = re.compile(r"^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d [+-]\d{4}) (\S+)\s+(.*)$")
ASSERTION = re.compile(r"PID (\d+)\((.*?)\) (\w+) (\w+) \"(.*?)\".*?id:(\S+)")
SYSTEM = re.compile(r"\[System:([^\]]*)\]")
DISPLAY_TYPES = {"PreventUserIdleDisplaySleep", "NoDisplaySleepAssertion", "PreventDisplaySleep"}
USER_TYPES = {"UserIsActive"}
ON = {"Created", "TurnedOn", "Summary"}
OFF = {"Released", "TimedOut", "ClientDied", "TurnedOff"}
TOOLS = {"caffeinate", "pmset"}
# Held time goes to the first of these whose holder is active.
ORDER = ("lease", "sitting", "display hold", "thrum", "tool", "owner", "app")
LABELS = {"lease": "Thrum's leases", "sitting": "Thrum's sittings", "display hold": "Thrum's display holds",
          "thrum": "Thrum's other holds", "tool": "other tools", "owner": "the owner's input", "app": "other apps",
          "unattributed": "held by something whose start the window does not show"}


def owner_class(process, kind, name):
    """(class, the name kept): Thrum's holds and tools by name, the owner's input, and other apps unnamed."""
    if name.startswith("Thrum "):
        lowered = name.lower()
        for cls in ("lease", "sitting", "display hold"):
            if cls in lowered:
                return cls, name
        return "thrum", name
    if process in TOOLS:
        return "tool", process
    if process == "WindowServer" and kind in USER_TYPES:
        return "owner", None
    return "app", None


def parse_log(text):
    """Events from ``pmset -g log`` text: dicts of t, kind ("on", "off", "assertion", "state") and system flags."""
    events = []
    for line in text.splitlines():
        match = LINE.match(line)
        if not match:
            continue
        try:
            t = datetime.datetime.strptime(match.group(1), "%Y-%m-%d %H:%M:%S %z").timestamp()
        except ValueError:
            continue
        rest = match.group(3)
        if "Display is turned on" in rest:
            events.append({"t": t, "kind": "on"})
            continue
        if "Display is turned off" in rest:
            events.append({"t": t, "kind": "off"})
            continue
        system = SYSTEM.search(rest)
        if not system:
            continue
        row = {"t": t, "kind": "state", "system": system.group(1).split()}
        found = ASSERTION.search(rest)
        if found:
            _, process, action, kind, name, ident = found.groups()
            if kind in DISPLAY_TYPES | USER_TYPES:
                cls, kept = owner_class(process, kind, name)
                row.update(kind="assertion", action=action, type=kind, id=ident, **{"class": cls},
                           **({"name": kept} if kept else {}))
        events.append(row)
    return events


def read_events(path):
    """A saved power log, or an extract written by ``--extract``."""
    text = Path(path).read_text(encoding="utf-8", errors="replace")
    if text.lstrip().startswith("{"):
        return [json.loads(line) for line in text.splitlines() if line.strip()]
    return parse_log(text)


def live_events():
    text = subprocess.run(["/usr/bin/pmset", "-g", "log"], capture_output=True, encoding="utf-8", errors="replace",
                          timeout=120).stdout
    return parse_log(text)


def extract(events, start, end):
    """The events a report of [start, end] reads: the window's, and the last display notice and system state
    before it."""
    before = [event for event in events if event["t"] < start]
    keep = []
    last_display = next((event for event in reversed(before) if event["kind"] in ("on", "off")), None)
    last_state = next((event for event in reversed(before) if "system" in event), None)
    for event in (last_display, last_state):
        if event is not None and event not in keep:
            keep.append(event)
    keep.sort(key=lambda event: event["t"])
    flags = last_state["system"] if last_state is not None else None
    for event in events:
        if not start <= event["t"] <= end:
            continue
        if event["kind"] == "state" and event["system"] == flags:
            continue  # A state row that changes nothing.
        flags = event.get("system", flags)
        keep.append(event)
    return keep


def report(events, start, end, margin_s=DEFAULT_MARGIN_S):
    """The window's figures and whether it holds."""
    events = sorted(events, key=lambda event: event["t"])
    first_in = next((event["kind"] for event in events if start <= event["t"] <= end and event["kind"] in ("on", "off")),
                    None)
    # With no notice before the window, the first notice inside it says what the display was before it.
    on = None if any(event["t"] < start and event["kind"] in ("on", "off") for event in events) else first_in == "off"
    held = None
    active = {}
    lit = held_total = no_cause = 0.0
    by_class = {}
    turned_on = 0
    stretches = []
    current = None  # [start, seconds]

    def account(t0, t1):
        nonlocal lit, held_total, no_cause, current
        t0, t1 = max(t0, start), min(t1, end)
        if t1 <= t0:
            return
        dt = t1 - t0
        if on:
            lit += dt
            if held:
                held_total += dt
                cls = holder(active, flags)
                by_class[cls] = by_class.get(cls, 0.0) + dt
            elif held is False:
                no_cause += dt
                if current is None:
                    current = [t0, 0.0]
                current[1] += dt

    def close():
        nonlocal current
        if current is not None:
            stretches.append(tuple(current))
            current = None

    flags = []
    previous = start
    for event in events:
        t = event["t"]
        if t > start:
            account(previous, t)
            previous = t
        if event["kind"] == "on":
            if on is False and start <= t <= end:
                turned_on += 1
            on = True
        elif event["kind"] == "off":
            on = False
        if "system" in event:
            flags = event["system"]
            held = "PrevDisp" in flags or "DeclUser" in flags
        if event["kind"] == "assertion":
            if event["action"] in ON:
                active[event["id"]] = event
            elif event["action"] in OFF:
                active.pop(event["id"], None)
        if not (on and held is False):
            close()
    account(previous, end)
    close()
    longest = max(stretches, key=lambda row: row[1], default=(None, 0.0))
    limit = margin_s + SLACK_S
    held_rows = {}
    for cls, seconds in sorted(by_class.items(), key=lambda row: ORDER.index(row[0]) if row[0] in ORDER else 99):
        held_rows[LABELS[cls]] = round(seconds / 3600, 3)
    names = {}
    for event in events:
        if event.get("kind") == "assertion" and event.get("name") and start <= event["t"] <= end and \
                event["action"] in ON:
            names.setdefault(LABELS[event["class"]], set()).add(event["name"])
    return {
        "window": [iso(start), iso(end)],
        "on_h": round(lit / 3600, 3),
        "on_s": round(lit, 1),
        "held_h": round(held_total / 3600, 3),
        "held_s": round(held_total, 1),
        "held_by_h": held_rows,
        "by_name": {label: sorted(values) for label, values in names.items()},
        "turned_on": turned_on,
        "lit_with_no_cause_h": round(no_cause / 3600, 3),
        "lit_with_no_cause_s": round(no_cause, 1),
        "longest_no_cause_s": round(longest[1], 1),
        "longest_no_cause_began": iso(longest[0]) if longest[0] is not None else None,
        "stretches_over_limit": sum(seconds > limit for _, seconds in stretches),
        "margin_s": margin_s,
        "limit_s": limit,
        "holds": longest[1] <= limit,
    }


def holder(active, flags):
    """The class one held second goes to: the first in ORDER among holders of a kind the system shows active."""
    classes = set()
    for event in active.values():
        if event["type"] in DISPLAY_TYPES and "PrevDisp" in flags or event["type"] in USER_TYPES and "DeclUser" in flags:
            classes.add(event["class"])
    return next((cls for cls in ORDER if cls in classes), "unattributed")


def iso(t):
    return datetime.datetime.fromtimestamp(t).astimezone().isoformat(timespec="seconds")


def parse_time(text):
    value = datetime.datetime.fromisoformat(text)
    if value.tzinfo is None:
        value = value.astimezone()
    return value.timestamp()


def sleeper_margin():
    """The sleep margin in force for this user, or the default."""
    try:
        import importlib.util
        spec = importlib.util.spec_from_file_location("display_sleeper", Path(__file__).with_name("display_sleeper.py"))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return float(module.settings(module.state_directory())["margin_s"])
    except Exception:  # noqa: BLE001 - the default is the agreed margin
        return DEFAULT_MARGIN_S


def describe(row):
    lines = [f"Window {row['window'][0]} to {row['window'][1]}",
             f"Display on: {row['on_h']:.2f} h, turned on {row['turned_on']} times",
             f"Held: {row['held_h']:.2f} h"]
    lines += [f"  {label}: {hours:.2f} h" for label, hours in row["held_by_h"].items()]
    for label, values in row["by_name"].items():
        lines.append(f"  {label} by name: {', '.join(values)}")
    lines.append(f"Lit with no cause: {row['lit_with_no_cause_h']:.2f} h; longest {row['longest_no_cause_s']:.0f} s"
                 + (f" from {row['longest_no_cause_began']}" if row["longest_no_cause_began"] else ""))
    verdict = "holds" if row["holds"] else "does not hold"
    lines.append(f"The window {verdict}: the longest stretch lit with no cause is "
                 f"{'at most' if row['holds'] else 'more than'} the sleep margin plus {SLACK_S:g} s "
                 f"({row['limit_s']:g} s).")
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--from", dest="start", required=True, help="the window's start, ISO 8601 local time")
    parser.add_argument("--to", dest="end", required=True, help="the window's end, ISO 8601 local time")
    parser.add_argument("--log", type=Path, help="a saved power log or extract; the live `pmset -g log` by default")
    parser.add_argument("--margin", type=float, help="the sleep margin in seconds; the sleeper's setting by default")
    parser.add_argument("--extract", type=Path, help="write the window's events here as JSON lines")
    parser.add_argument("--json", action="store_true", help="print the figures as JSON")
    args = parser.parse_args(argv)
    start, end = parse_time(args.start), parse_time(args.end)
    events = read_events(args.log) if args.log else live_events()
    if args.extract:
        args.extract.write_text("".join(json.dumps(event, separators=(",", ":")) + "\n" for event in extract(events, start, end)))
    row = report(events, start, end, args.margin if args.margin is not None else sleeper_margin())
    print(json.dumps(row, indent=1) if args.json else describe(row))
    return 0


if __name__ == "__main__":
    sys.exit(main())
