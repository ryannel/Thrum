"""The checkout audit: name every checkout whose code can create a virtual display other than through
a display host speaking the current protocol.

A checkout from before the kept shared display (PLATFORM-RUNTIME-MAC WP11) creates displays of its
own: one per run before WP10, one per host start in WP10. Every creation leaves WindowServer loading
the ColorSync daemons for the rest of the boot, so such a checkout must take ``main`` before it opens a
window. The audit lists every worktree of this repository and of the games repository, and any path
it is given, and decides by what each checkout's code can do, not by recognising files or revisions:

- **Creators.** Native code (Objective-C, C, C++, Swift) that instantiates the ``CGVirtualDisplay``
  API, and any script that reaches that API through the Objective-C runtime, can create a display.
- **The current host.** A creator passes only when it creates in a display mode that refuses unless
  the boot's creation record, beside the host's lock, counts the creation within the budget, and the
  checkout's ``scripts/display_host.py`` is the only thing that starts it: a host that speaks this
  protocol and passes the creation budget and the ColorSync load gate before every creation.
- **Its numbers.** That host's creation budget and load-gate threshold must be literal numbers no
  looser than those of the checkout the audit runs from: a larger budget or a higher threshold is
  named, as is a value that is computed rather than written as a number.

- **The pointer guard.** Its leases must start the pointer guard (PLATFORM-RUNTIME-MAC WP19): its
  ``scripts/pointer_guard.py`` exists and its lease, ``virtual_display`` in ``scripts/background_launch.py``,
  calls ``start_pointer_guard``. A checkout whose leases start none leaves the owner's pointer free to slide onto
  the shared display.
- **The display sleeper.** Its leases must start the display sleeper and take the wake gate (PLATFORM-RUNTIME-MAC
  WP20): its ``scripts/display_sleeper.py`` exists and its lease calls ``start_display_sleeper`` and ``wake_gate``.
  A checkout whose leases start none leaves the display lit for macOS's whole timer after every run, and one that
  takes no gate can start a lease in the instant of a sleep.

A checkout with no creator passes. The audit reads files and changes none. It exits 1 when it names
any checkout, and 0 otherwise.
"""

import argparse
import ast
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
NATIVE = {".m", ".mm", ".c", ".cc", ".cpp", ".swift"}
SCRIPT = {".py", ".js", ".mjs", ".cjs", ".ts", ".sh", ".rb"}
SKIP_DIRS = {".git", "target", "node_modules", ".build", "DerivedData", "__pycache__"}
MAX_BYTES = 4 << 20
# Instantiating the API: Objective-C allocates the class, Swift constructs it, C reaches it through
# the runtime. A file that only names the API in a comment or a message cannot create a display.
NATIVE_CREATE = re.compile(r"initWithDescriptor|NSClassFromString\(\s*@\"CGVirtualDisplay\"|"
                           r"objc_getClass\(\s*\"CGVirtualDisplay\"|CGVirtualDisplay\s*\(")
# A script reaches the API by loading the class from the Objective-C runtime (ctypes, PyObjC), or by
# carrying Objective-C that allocates it, to compile and run.
SCRIPT_CREATE = re.compile(r"(objc_getClass|lookUpClass|NSClassFromString)\(\s*[b@]?[\"']CGVirtualDisplay[\"']|"
                           r"alloc\]\s*initWithDescriptor")


def current_protocol():
    """The protocol this checkout's display host speaks."""
    return _constant(ast.parse((ROOT / "scripts/display_host.py").read_text()), "PROTOCOL")


def current_gate():
    """The creation budget and threshold of the checkout the audit runs from."""
    tree = ast.parse((ROOT / "scripts/display_host.py").read_text())
    return {"budget": _constant(tree, "CREATION_BUDGET"), "threshold": _constant(tree, "READING_THRESHOLD")}


def _number(value, integer):
    if isinstance(value, bool) or not isinstance(value, int if integer else (int, float)):
        return None
    return value


def gate_findings(tree, gate):
    """Why a host's budget or threshold is looser than the auditor's, or cannot be read as a number."""
    findings = []
    for key, name, word in (("budget", "CREATION_BUDGET", "larger"), ("threshold", "READING_THRESHOLD", "higher")):
        value = _number(_constant(tree, name), key == "budget")
        if value is None:
            findings.append(f"its display host's {name} is not a literal number")
        elif gate.get(key) is not None and value > gate[key]:
            findings.append(f"its display host's {name} is {value}, {word} than this checkout's {gate[key]}")
    return findings


def _constant(tree, name):
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == name for t in node.targets):
            if isinstance(node.value, ast.Constant):
                return node.value.value
    return None


def _function(tree, name, owner=None):
    nodes = tree.body
    if owner is not None:
        cls = next((n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == owner), None)
        if cls is None:
            return None
        nodes = cls.body
    return next((n for n in nodes if isinstance(n, ast.FunctionDef) and n.name == name), None)


def _calls(function):
    """The names a function calls, in source order."""
    names = []
    for node in ast.walk(function):
        if isinstance(node, ast.Call):
            target = node.func
            name = target.attr if isinstance(target, ast.Attribute) else getattr(target, "id", None)
            if name:
                names.append((node.lineno, node.col_offset, name))
    return [name for *_, name in sorted(names)]


def host_findings(checkout, protocol, gate=None):
    """Why the checkout's display host is not one that speaks this protocol and gates every creation."""
    path = checkout / "scripts/display_host.py"
    if not path.exists():
        return ["no display host: the creator is run directly, outside any host"]
    try:
        tree = ast.parse(path.read_text())
    except (OSError, SyntaxError, ValueError) as failure:
        return [f"scripts/display_host.py cannot be read ({failure})"]
    findings = []
    spoken = _constant(tree, "PROTOCOL")
    if spoken != protocol:
        findings.append(f"its display host speaks protocol {spoken}, not {protocol}")
    findings.extend(gate_findings(tree, current_gate() if gate is None else gate))
    start = _function(tree, "start_display", "Host")
    admit = _function(tree, "admit_creation", "Host")
    calls = _calls(start) if start else []
    if "create_display" not in calls or "admit_creation" not in calls or \
            calls.index("admit_creation") > calls.index("create_display"):
        findings.append("its display host can create the display without passing the creation budget and load gate")
    elif admit is None or not {"read_record", "colorsync_reading", "_write_json"} <= set(_calls(admit)):
        findings.append("its display host's gate does not read the record, take the ColorSync reading and count "
                        "the creation")
    if _function(tree, "serve", "Host") is not None and re.search(r"\bIDLE\b", path.read_text()):
        findings.append("its display host removes the display after an idle time")
    findings.extend(guard_findings(checkout))
    findings.extend(sleeper_findings(checkout))
    return findings


def guard_findings(checkout):
    """Why the checkout's leases start no pointer guard."""
    launcher = checkout / "scripts/background_launch.py"
    if not (checkout / "scripts/pointer_guard.py").exists():
        return ["its leases start no pointer guard: it has no scripts/pointer_guard.py"]
    try:
        lease = _function(ast.parse(launcher.read_text()), "virtual_display")
    except (OSError, SyntaxError, ValueError):
        lease = None
    if lease is None or "start_pointer_guard" not in _calls(lease):
        return ["its leases start no pointer guard: scripts/background_launch.py's lease does not call "
                "start_pointer_guard"]
    return []


def sleeper_findings(checkout):
    """Why the checkout's leases start no display sleeper or take no wake gate."""
    launcher = checkout / "scripts/background_launch.py"
    if not (checkout / "scripts/display_sleeper.py").exists():
        return ["its leases start no display sleeper: it has no scripts/display_sleeper.py"]
    try:
        lease = _function(ast.parse(launcher.read_text()), "virtual_display")
    except (OSError, SyntaxError, ValueError):
        lease = None
    calls = _calls(lease) if lease is not None else []
    findings = []
    if "start_display_sleeper" not in calls:
        findings.append("its leases start no display sleeper: scripts/background_launch.py's lease does not call "
                        "start_display_sleeper")
    if "wake_gate" not in calls:
        findings.append("its leases take no wake gate: scripts/background_launch.py's lease does not call wake_gate")
    return findings


def creator_findings(source):
    """Why a native creator's display mode does not refuse a creation the record does not count."""
    text = source.read_text(errors="replace")
    body = re.search(r"static NSString \*counted_creation\(int lock\) \{(.*?)\n\}", text, re.S)
    if body is None:
        return ["it creates a display without checking a creation record"]
    checks = body.group(1)
    missing = [what for what, needle in (("the boot", "kern.bootsessionuuid"), ("the record", "creations.json"),
                                         ("the budget", "kCreationBudget"), ("the host", "getppid()"),
                                         ("the host's lock", "display.lock"))
               if needle not in checks]
    if missing:
        return [f"its display mode does not check {', '.join(missing)}"]
    # Each place that creates a display must refuse first, in the same function, on the record.
    for create in re.finditer(r"alloc\]\s*initWithDescriptor", text):
        function = text.rfind("\nstatic ", 0, create.start())
        check = text.find("counted_creation(", max(function, body.end()), create.start())
        if function < body.end() or check < 0:
            return ["it can create a display without checking the creation record"]
    return []


def candidates(checkout):
    for directory, dirs, files in os.walk(checkout):
        # A nested checkout (a worktree or clone inside this one) is a checkout of its own, audited by itself.
        dirs[:] = [name for name in dirs if name not in SKIP_DIRS and not os.path.islink(os.path.join(directory, name))
                   and not os.path.lexists(os.path.join(directory, name, ".git"))]
        for name in files:
            path = Path(directory, name)
            if path.suffix in NATIVE | SCRIPT and not path.is_symlink():
                yield path


def creators(checkout):
    """Files whose code can create a virtual display."""
    found = []
    for path in candidates(checkout):
        try:
            if path.stat().st_size > MAX_BYTES:
                continue
            text = path.read_text(errors="replace")
        except OSError:
            continue
        if "CGVirtualDisplay" not in text and "initWithDescriptor" not in text:
            continue
        pattern = NATIVE_CREATE if path.suffix in NATIVE else SCRIPT_CREATE
        if pattern.search(text) and "CGVirtualDisplay" in text:
            found.append(path)
    return sorted(found)


def audit(checkout, protocol=None, gate=None):
    """One checkout's verdict: {"path", "verdict": "pass" | "named", "creators", "findings"}."""
    protocol = current_protocol() if protocol is None else protocol
    gate = current_gate() if gate is None else gate
    checkout = Path(checkout)
    if not checkout.is_dir():
        return {"path": str(checkout), "verdict": "missing", "creators": [], "findings": ["no such directory"]}
    found = creators(checkout)
    findings = []
    for path in found:
        relative = path.relative_to(checkout)
        why = []
        if path.suffix not in NATIVE:
            why.append("a script reaches the CGVirtualDisplay API directly")
        elif relative != Path("scripts/virtual_display.m"):
            why.append("it is not the display host's helper")
        else:
            why.extend(creator_findings(path))
            why.extend(host_findings(checkout, protocol, gate))
        findings.extend(f"{relative}: {reason}" for reason in why)
    return {"path": str(checkout), "verdict": "named" if findings else "pass",
            "creators": [str(path.relative_to(checkout)) for path in found], "findings": findings}


def worktrees(repository):
    try:
        listed = subprocess.run(["git", "-C", str(repository), "worktree", "list", "--porcelain"],
                                capture_output=True, text=True, timeout=30, check=True).stdout
    except (OSError, subprocess.SubprocessError):
        return []
    return [Path(line.split(" ", 1)[1]) for line in listed.splitlines() if line.startswith("worktree ")]


def games_repository():
    if "THRUM_GAMES" in os.environ:
        return Path(os.environ["THRUM_GAMES"]).expanduser()
    try:
        common = Path(subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--git-common-dir"], capture_output=True,
                                     text=True, timeout=30, check=True).stdout.strip())
    except (OSError, subprocess.SubprocessError):
        return None
    common = common if common.is_absolute() else ROOT / common
    return common.resolve().parent.parent / "thrum-games"


def main(argv=None):
    parser = argparse.ArgumentParser(prog="display_host.py audit", description=__doc__.splitlines()[0])
    parser.add_argument("paths", nargs="*", type=Path, help="further checkouts to audit, such as scratch clones")
    parser.add_argument("--only", action="store_true", help="audit only the given paths, not every worktree")
    parser.add_argument("--json", action="store_true", help="print one JSON row per checkout")
    args = parser.parse_args(argv)
    targets = list(args.paths)
    if not args.only:
        games = games_repository()
        for repository in (ROOT, games):
            if repository is not None and repository.exists():
                targets.extend(worktrees(repository))
    seen, rows = set(), []
    protocol, gate = current_protocol(), current_gate()
    for target in targets:
        key = os.path.realpath(target)
        if key in seen:
            continue
        seen.add(key)
        rows.append(audit(target, protocol, gate))
    # A worktree whose folder is gone holds no code, so it can create nothing.
    named = [row for row in rows if row["verdict"] == "named"]
    for row in rows:
        if args.json:
            print(json.dumps(row))
        else:
            print(f"{row['verdict'].upper():6} {row['path']}")
            for finding in row["findings"]:
                print(f"       {finding}")
    if not args.json:
        print(f"{len(named)} of {len(rows)} checkouts named. A named checkout takes main (or is removed) before "
              "it opens a window.")
    return 1 if named else 0


if __name__ == "__main__":
    sys.exit(main())
