"""The compact maturity ledger's shape, its one layout and the command that writes it.

`docs/design/MATURITY.md` gives the rules this checks. `check` returns the faults that fail
`./dev check-docs` and the repository guards of `./dev check`, and the notes they print without
failing. Every fault depends only on the ledger and the done-when files, never on a record file,
a work package's status or the date, so a work package becoming Done fails no unrelated merge.

    python3 scripts/ledger.py           check the ledger, as repo_check does
    python3 scripts/ledger.py --layout  rewrite the ledger into the one layout
"""
import glob
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
LEDGER = "docs/design/maturity.json"
RULES = "docs/design/MATURITY.md#what-a-landing-writes"
MAX_BYTES = 50_000
MAX_ROW = 800
MAX_TECHNIQUE = 400

TOP_LEVEL = ("schema_version", "reading", "targets", "state_vocabulary",
             "responsibilities", "capabilities", "techniques")
LISTS = ("responsibilities", "capabilities", "techniques")
REQUIRED = ("id", "name", "responsibility", "reach", "modules", "implementation", "correctness",
            "visuals", "device", "rests_on")
OPTIONAL = ("waits_on", "note")
STATUSES = ("implementation", "correctness", "visuals")
VOCABULARY = {
    "implementation": ["not_started", "partial", "feature_complete"],
    "correctness": ["not_run", "failing", "partial", "passed"],
    "visuals": ["not_reviewed", "not_applicable", "inspected", "changes_requested", "accepted"],
    "device": ["not_run", "function_only", "under_load", "qualified", "failing", "out_of_scope"],
}
TECHNIQUE = ("technique", "source", "owner", "capability")
RESPONSIBILITY = {"id", "name", "design", "parent"}
POINTER = re.compile(r"[A-Z][A-Z0-9-]*:[A-Z]+[0-9]+[a-z]?")
COMMIT = re.compile(r"[0-9a-f]{7,40}")
REACH = "write \"sdk <chapter>\", \"crate <name> ...\" or \"none\", as `thrum describe` tells a game's maker"


def layout(ledger):
    """The one layout: each row, responsibility and technique one line, an empty line between."""
    parts = []
    for key, value in ledger.items():
        if key in LISTS and isinstance(value, list):
            items = ",\n\n".join(json.dumps(item, ensure_ascii=False) for item in value)
            parts.append(f"{json.dumps(key)}: [\n{items}\n]" if value else f"{json.dumps(key)}: []")
        else:
            parts.append(f"{json.dumps(key)}: {json.dumps(value, ensure_ascii=False)}")
    return "{\n" + ",\n\n".join(parts) + "\n}\n"


def work_packages(root):
    """Each work package a done-when file names, as MODULE:WPn, with its planned status."""
    found = {}
    for path in glob.glob(str(root / "docs/plans/*/DONE.json")):
        module = Path(path).parent.name
        for package in json.loads(Path(path).read_text(encoding="utf-8")).get("work_packages", []):
            found[f"{module}:{package['id']}"] = package.get("status", "")
    return found


def recorded_done(root):
    """Work packages a module's record says are Done. Read only for notes, never for a fault."""
    done = set()
    for path in glob.glob(str(root / "docs/plans/*/RECORD.json")):
        module = Path(path).parent.name
        packages = json.loads(Path(path).read_text(encoding="utf-8")).get("work_packages", {})
        done |= {f"{module}:{name}" for name, entry in packages.items() if entry.get("done")}
    return done


FIVE_RULES = (f"a landing edits a capability's row in place and writes nothing else, by the five rules in {RULES}")


def check_reach(root, reach):
    """Why a row's reach is wrong, or None. A game's maker is told what it says, so it must be true."""
    level, *names = str(reach).split(" ")
    if level == "none" and not names:
        return None
    if level == "sdk" and len(names) == 1:
        if f"]({names[0]}.md)" in (root / "docs/sdk/llms.txt").read_text(encoding="utf-8"):
            return None
        return f"names no chapter {names[0]!r} of docs/sdk/llms.txt"
    if level == "crate" and names:
        absent = [name for name in names if not (root / "crates" / name / "Cargo.toml").is_file()]
        return f"names no crate {', '.join(absent)} under crates/" if absent else None
    return "is not a reach"


def check_rows(root, ledger, packages):
    errors = []
    targets = ledger.get("targets", [])
    vocabulary = ledger.get("state_vocabulary", {})
    responsibilities = {r.get("id") for r in ledger.get("responsibilities", []) if isinstance(r, dict)}
    seen = set()
    for index, row in enumerate(ledger.get("capabilities", [])):
        if not isinstance(row, dict):
            errors.append(f"capabilities[{index}] is not an object; write a row as one JSON object")
            continue
        name = row.get("id", f"capabilities[{index}]")
        where = f"maturity row {name}"
        if name in seen:
            errors.append(f"{where}: the id is used twice; give one of the rows another id, or merge them")
        seen.add(name)
        for field in sorted(set(row) - set(REQUIRED) - set(OPTIONAL)):
            errors.append(f"{where}: field {field} is not a row field; use only {', '.join(REQUIRED + OPTIONAL)}, "
                          f"since {FIVE_RULES}")
        for field in REQUIRED:
            if field not in row:
                errors.append(f"{where}: field {field} is missing; every row has {', '.join(REQUIRED)}")
        size = len(json.dumps(row, ensure_ascii=False))
        if size > MAX_ROW:
            errors.append(f"{where}: {size} characters, over {MAX_ROW}; shorten the note and name the "
                          "record that holds the rest")
        if "responsibility" in row and row["responsibility"] not in responsibilities:
            errors.append(f"{where}: responsibility {row['responsibility']!r} is not listed; write one id "
                          "from responsibilities")
        if "reach" in row and (wrong := check_reach(root, row["reach"])):
            errors.append(f"{where}: reach {row['reach']!r} {wrong}; {REACH}")
        if row.get("implementation") == "not_started" and row.get("reach", "none") != "none":
            errors.append(f"{where}: nothing is built, so its reach is none; {REACH}")
        for status in STATUSES:
            if status in row and row[status] not in vocabulary.get(status, []):
                errors.append(f"{where}: {status} {row[status]!r} is not a state; write one of "
                              f"{', '.join(vocabulary.get(status, []))}")
        device = row.get("device", {})
        if not isinstance(device, dict):
            errors.append(f"{where}: device is an object of target to state, as {{\"mac-metal\": \"function_only\"}}")
            device = {}
        for target, state in device.items():
            if target not in targets:
                errors.append(f"{where}: device target {target!r} is not in targets; use one of "
                              f"{', '.join(targets)}, or add the target a proof first ran on")
            if state not in vocabulary.get("device", []):
                errors.append(f"{where}: device state {state!r} for {target} is not a state; write one of "
                              f"{', '.join(vocabulary.get('device', []))}")
        for field in ("rests_on", "waits_on"):
            entries = row.get(field, [])
            if not isinstance(entries, list):
                errors.append(f"{where}: {field} is a list")
                continue
            for entry in entries:
                pointer = str(entry).split(" ")[0]
                if field == "waits_on" and not POINTER.fullmatch(pointer):
                    errors.append(f"{where}: waits_on {entry!r} names no work package; write MODULE:WPn "
                                  "and a few words on what it settles")
                elif field == "rests_on" and COMMIT.fullmatch(pointer) and pointer == entry:
                    continue
                elif field == "rests_on" and pointer != entry:
                    errors.append(f"{where}: rests_on {entry!r} is more than a pointer; write MODULE:WPn "
                                  "or a commit hash, and put words in the note")
                elif pointer not in packages:
                    errors.append(f"{where}: {field} {pointer} is a work package no done-when file has; "
                                  "name one from docs/plans/<MODULE>/DONE.json, or a commit hash")
        if not row.get("rests_on") and (
                row.get("implementation", "not_started") != "not_started"
                or row.get("correctness", "not_run") != "not_run"
                or row.get("visuals", "not_reviewed") not in ("not_reviewed", "not_applicable")
                or device):
            errors.append(f"{where}: a status above where a row starts needs rests_on; name the work "
                          "packages or commit that prove it")
    return errors


def check(root, text=None):
    """Return (faults, notes) for the ledger text, read from the tree when not given."""
    text = (root / LEDGER).read_text(encoding="utf-8") if text is None else text
    errors, notes = [], []
    size = len(text.encode("utf-8"))
    if size > MAX_BYTES:
        errors.append(f"{LEDGER}: {size} bytes, over {MAX_BYTES}; merge rows that stand alike and move "
                      "words to the records the rows name")
    try:
        ledger = json.loads(text)
    except ValueError as error:
        return errors + [f"{LEDGER}: not JSON ({error}); run python3 scripts/ledger.py --layout once it parses"], notes
    if not isinstance(ledger, dict):
        return errors + [f"{LEDGER}: the ledger is one JSON object with the keys {', '.join(TOP_LEVEL)}"], notes
    for key in ledger:
        if key not in TOP_LEVEL:
            # The long ledger's entries were top-level keys; every such key gets the five rules.
            errors.append(f"{LEDGER}: top-level key {key} is not a ledger key; the ledger holds only "
                          f"{', '.join(TOP_LEVEL)}, and {FIVE_RULES}")
    for key in TOP_LEVEL:
        if key not in ledger:
            errors.append(f"{LEDGER}: top-level key {key} is missing; the ledger holds {', '.join(TOP_LEVEL)}")
    if ledger.get("schema_version") != 2:
        errors.append(f"{LEDGER}: schema_version is 2 for the compact ledger")
    if ledger.get("state_vocabulary") != VOCABULARY:
        errors.append(f"{LEDGER}: state_vocabulary is not the agreed one; write {json.dumps(VOCABULARY)}")
    responsibilities = ledger.get("responsibilities", [])
    ids = [r.get("id") for r in responsibilities if isinstance(r, dict)]
    if len(ids) != len(set(ids)):
        errors.append(f"{LEDGER}: a responsibility id is used twice; list each once")
    for entry in responsibilities:
        if not isinstance(entry, dict) or not {"id", "name", "design"} <= set(entry) <= RESPONSIBILITY:
            errors.append(f"{LEDGER}: responsibility {entry!r} has fields outside id, name, design and parent")
    packages = work_packages(root)
    errors += check_rows(root, ledger, packages)
    rows = {r.get("id") for r in ledger.get("capabilities", []) if isinstance(r, dict)}
    for index, technique in enumerate(ledger.get("techniques", [])):
        name = technique.get("technique", f"techniques[{index}]") if isinstance(technique, dict) else index
        where = f"technique {str(name)[:60]!r}"
        if not isinstance(technique, dict) or set(technique) != set(TECHNIQUE):
            errors.append(f"{where}: a technique has exactly {', '.join(TECHNIQUE)}; its status is in the "
                          "row its capability names")
            continue
        if technique["capability"] not in rows:
            errors.append(f"{where}: capability {technique['capability']!r} is no row; name the id of the "
                          "row that carries its status")
        size = len(json.dumps(technique, ensure_ascii=False))
        if size > MAX_TECHNIQUE:
            errors.append(f"{where}: {size} characters, over {MAX_TECHNIQUE}; shorten it and let the row's "
                          "pointer carry the rest")
    if text != layout(ledger):
        errors.append(f"{LEDGER}: not in the one layout (each row one line, an empty line between rows); "
                      "run python3 scripts/ledger.py --layout")
    done = recorded_done(root)
    for row in ledger.get("capabilities", []):
        if not isinstance(row, dict):
            continue
        for entry in row.get("waits_on", []) if isinstance(row.get("waits_on"), list) else []:
            pointer = str(entry).split(" ")[0]
            if pointer in done:
                notes.append(f"maturity row {row.get('id')}: waits_on {pointer} is Done; the next landing in "
                             "its module moves the state and takes the entry out")
        for pointer in row.get("rests_on", []) if isinstance(row.get("rests_on"), list) else []:
            if packages.get(pointer) in ("parked", "blocked"):
                notes.append(f"maturity row {row.get('id')}: rests on {pointer}, which is "
                             f"{packages[pointer]}; its states say only what was proved")
    return errors, notes


def main(arguments):
    path = ROOT / LEDGER
    if arguments == ["--layout"]:
        text = path.read_text(encoding="utf-8")
        written = layout(json.loads(text))
        if written != text:
            path.write_text(written, encoding="utf-8")
        print(f"{LEDGER} is in the layout.")
        return 0
    if arguments:
        print("usage: ledger.py [--layout]", file=sys.stderr)
        return 2
    errors, notes = check(ROOT)
    for note in notes:
        print(f"note: {note}", file=sys.stderr)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"{LEDGER} holds its shape.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
