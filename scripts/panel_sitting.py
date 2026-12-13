"""Open, grant, withdraw or inspect a bounded sitting on the built-in panel."""
import argparse
import ctypes
import errno
import fcntl
import pwd
import json
import os
from pathlib import Path
import secrets
import signal
import subprocess
import sys
import time
from contextlib import contextmanager

from background_launch import _process_info, launch_ancestors
from qualify_mac_m2 import physical_display, save
from panel_access import REFERENCE, ROLES, state_directory

REFUSED = 75  # EX_TEMPFAIL: nothing ran, so the measurement can be tried again later.


def online_displays():
    panel = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
    ids = (ctypes.c_uint32 * 16)()
    count = ctypes.c_uint32()
    if panel.CGGetOnlineDisplayList(16, ids, ctypes.byref(count)):
        raise RuntimeError('CGGetOnlineDisplayList failed')
    return [physical_display(display) for display in ids[:count.value]]


def panel_state():
    """Wake the display, then report whether the measurement can use the built-in panel."""
    from cloud_cadence_capture import InvalidMeasurement, require_unlocked_panel
    try:
        require_unlocked_panel(wake=True)
        unlocked = True
    except InvalidMeasurement:
        unlocked = False
    online = online_displays()
    builtin = [display for display in online if display['eligible']]
    if not unlocked:
        reason = 'the local console is locked'
    elif len(builtin) != 1:
        reason = 'the built-in panel is not online, active and awake'
    else:
        reason = None
    return {'unix_ns': time.time_ns(), 'console_unlocked': unlocked, 'online': online,
            'eligible': reason is None, 'reason': reason}


def checked(record, phase):
    state = panel_state()
    if record:
        record.mkdir(parents=True, exist_ok=True)
        save(record / f'panel-{phase}.json', state)
    if not state['eligible']:
        raise Refusal(f'{phase}: {state["reason"]}; nothing measured')
    return state['eligible']


MAX_LIMIT = 7200
DEFAULT_LIMIT = 1800


class Refusal(Exception):
    pass


def process_environment(pid):
    """KERN_PROCARGS2 contains argc, the executable path, argv and then envp."""
    mib = (ctypes.c_int * 3)(1, 49, pid)
    size = ctypes.c_size_t(0)
    libc = ctypes.CDLL(None)
    if libc.sysctl(mib, 3, None, ctypes.byref(size), None, 0) or size.value < 4:
        return {}
    raw = ctypes.create_string_buffer(size.value)
    if libc.sysctl(mib, 3, raw, ctypes.byref(size), None, 0):
        return {}
    argc = int.from_bytes(raw.raw[:4], sys.byteorder, signed=True)
    if argc <= 0:
        return {}
    data = raw.raw[4:size.value].partition(b"\0")[2].lstrip(b"\0")
    return dict(os.fsdecode(entry).split("=", 1) for entry in data.split(b"\0")[argc:] if b"=" in entry)


def role_of(ancestors):
    for env in (os.environ, *(process_environment(pid) for pid, *_ in ancestors)):
        if (role := env.get("ORCHESTRATE_ROLE")) in ROLES:
            return role
    return None


def load(path):
    try:
        return json.loads(path.read_text())
    except FileNotFoundError:
        return None


def log(state, **row):
    row.pop("reference", None)
    with (state / "history.jsonl").open("a") as stream:
        stream.write(json.dumps({"time": time.time(), **row}) + "\n")


def store(state, name, row):
    partial = state / f".{name}-{secrets.token_hex(8)}"
    try:
        partial.write_text(json.dumps(row) + "\n")
        partial.replace(state / name)
    finally:
        partial.unlink(missing_ok=True)


@contextmanager
def locked(path, *, nonblocking=False):
    with path.open("a+") as stream:
        fcntl.flock(stream, fcntl.LOCK_EX | (fcntl.LOCK_NB if nonblocking else 0))
        yield stream


def active_grant(state):
    grant = load(state / "grant.json")
    return grant if grant and time.time() < grant["end"] else None


def authority(state, role, purpose):
    grant = active_grant(state) if role else None
    if role and grant is None:
        raise Refusal(f"no sitting grant for {purpose}. End BLOCKED needs_access: "
                      f"the lead or owner needs to grant a panel sitting for {purpose}")
    return grant


def change_grant(state, action, role, purpose=None, limit=None):
    if role:
        raise Refusal("only the lead or owner may give or withdraw a sitting grant")
    with locked(state / "grant.lock"):
        if action == "grant":
            if active_grant(state):
                raise Refusal("a grant is already open; withdraw it before giving another")
            row = {"grant": secrets.token_hex(16), "opened_by": pwd.getpwuid(os.getuid()).pw_name,
                   "purpose": purpose, "end": time.time() + limit}
            store(state, "grant.json", row)
        else:
            row = load(state / "grant.json") or {}
            (state / "grant.json").unlink(missing_ok=True)
        log(state, event=action, **row)
        print(json.dumps({"event": action, **row}))


def release_group(proc):
    # The monitor leaves the leader unreaped so the group ID cannot be reused
    # until both signals have been sent.
    for sig in (signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(proc.pid, sig)
        except ProcessLookupError:
            break
        except PermissionError:
            # Darwin can answer EPERM for a group containing only its
            # unreaped leader. A live leader still makes this a real error.
            if not child_exit(proc):
                raise
            break
        if sig == signal.SIGTERM:
            time.sleep(.2)
    proc.wait()


def detached_members(reference):
    # LaunchServices can start a bundle outside the command's process group.
    result = subprocess.run(["/bin/ps", "-axo", "pid=,pgid="], capture_output=True, text=True, check=True)
    return [(int(pid), _process_info(int(pid))) for pid, _ in
            (line.split() for line in result.stdout.splitlines())
            if process_environment(int(pid)).get(REFERENCE) == reference]


def release_detached(reference):
    members = [(pid, info) for pid, info in detached_members(reference) if info is not None]
    for sig in (signal.SIGTERM, signal.SIGKILL):
        for pid, info in members:
            if _process_info(pid) == info:
                try:
                    os.kill(pid, sig)
                except ProcessLookupError:
                    pass
        if members and sig == signal.SIGTERM:
            time.sleep(.2)


def still_here(ancestors):
    for pid, sec, usec in ancestors:
        info = _process_info(pid)
        if info is None or info[1:] != (sec, usec):
            return False
    return True


def child_exit(proc):
    return os.waitid(os.P_PID, proc.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)


def run_command(row, command, ancestors):
    child = dict(os.environ, THRUM_BACKGROUND="0", **{REFERENCE: row["reference"]})
    for key in ("THRUM_DISPLAY", "THRUM_VIRTUAL_DISPLAY_ID", "THRUM_LEASE_DEADLINE"):
        child.pop(key, None)
    with subprocess.Popen(command, env=child, start_new_session=True) as proc:
        try:
            while True:
                result = child_exit(proc)
                if result and result.si_pid:
                    code = result.si_status if result.si_code == os.CLD_EXITED else 128 + result.si_status
                    return code, "command_exit"
                if time.time() >= row["end"]:
                    return 124, "limit"
                if not still_here(ancestors):
                    return 124, "run_gone"
                time.sleep(.1)
        finally:
            release_group(proc)


class EndSitting(BaseException):
    pass


def handle_signal(sig, _):
    raise EndSitting(sig)


def sit(state, args, command, role, ancestors):
    grant = authority(state, role, args.purpose)
    start = time.time()
    end = min(start + args.limit, grant["end"]) if grant else start + args.limit
    row = {"reference": secrets.token_hex(32), "opened_by": pwd.getpwuid(os.getuid()).pw_name, "pid": os.getpid(),
           "role": role, "purpose": args.purpose, "command": command, "start": start,
           "limit": end - start, "end": end, "grant": grant["grant"] if grant else None}
    # Install a new inode under the fixed name. A stale record cannot become
    # live again when another sitting takes the singleton lock.
    pending = state / f".active-{row['reference']}"
    previous = {sig: signal.signal(sig, handle_signal) for sig in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT)}
    reason = "failed"
    published = False
    hold = None
    try:
        hold = subprocess.Popen(["/usr/bin/caffeinate", "-d", "-w", str(os.getpid())])
        row["hold_pid"] = hold.pid
        checked(args.record, "admission")
        if not still_here(ancestors):
            raise Refusal("the run that opened the sitting has gone")
        with locked(pending) as active:
            active.write(json.dumps(row) + "\n")
            active.flush()
            pending.replace(state / "active.json")
            published = True
            try:
                code, reason = run_command(row, command, ancestors)
                return code
            except EndSitting as ended:
                reason = "signal"
                return 128 + ended.args[0]
            finally:
                (state / "active.json").unlink(missing_ok=True)
                release_detached(row["reference"])
    finally:
        try:
            if hold is not None:
                if hold.poll() is None:
                    hold.terminate()
                try:
                    hold.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    hold.kill()
                    hold.wait()
        finally:
            pending.unlink(missing_ok=True)
            if published:
                log(state, event="sitting", **row, reason=reason, closed=time.time())
            for sig, old in previous.items():
                signal.signal(sig, old)


def seconds(value):
    count = float(value)
    if not 0 < count <= MAX_LIMIT:
        raise argparse.ArgumentTypeError(f"limit must be above 0 and at most {MAX_LIMIT} seconds")
    return count


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    # Keep the existing options-only invocation used by qualification commands.
    action = argv.pop(0) if argv and argv[0] in {"grant", "withdraw", "status"} else "open"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--purpose", required=action == "grant")
    parser.add_argument("--limit", type=seconds, default=600 if action == "grant" else DEFAULT_LIMIT)
    if action == "open":
        parser.add_argument("--wait", default="10m", help="longest drain for the quiet window")
        parser.add_argument("--record", type=Path, help="directory for the panel checks")
        parser.add_argument("--no-quiet", action="store_true", help="open without pausing other builders")
        parser.add_argument("--inside", action="store_true", help=argparse.SUPPRESS)
        parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args(argv)
    state = state_directory()
    state.mkdir(parents=True, mode=0o700, exist_ok=True)
    if action == "status":
        for name in ("grant.json", "active.json", "history.jsonl"):
            path = state / name
            if name == "active.json":
                if row := load(path):
                    row.pop("reference", None)
                    print(json.dumps(row))
            elif path.exists():
                print(path.read_text(), end="")
        return 0
    ancestors = launch_ancestors()
    role = role_of(ancestors)
    try:
        if action != "open":
            change_grant(state, action, role, args.purpose, args.limit)
            return 0
        command = args.command[1:] if args.command[:1] == ["--"] else args.command
        if not command:
            parser.error("give the measurement after --")
        args.purpose = args.purpose or " ".join(command)
        authority(state, role, args.purpose)
        try:
            with locked(state / "sitting.lock", nonblocking=True):
                if args.inside:
                    return sit(state, args, command, role, ancestors)
                if not args.no_quiet:
                    script = os.environ.get("ORCHESTRATE_SCRIPT")
                    if not script:
                        parser.error("set ORCHESTRATE_SCRIPT to the installed agent_loop.py")
                    checked(args.record, "preflight")
        except OSError as error:
            if error.errno not in (errno.EAGAIN, errno.EWOULDBLOCK):
                raise
            first = load(state / "active.json") or {}
            raise Refusal(f"a panel sitting is already open for {first.get('purpose', 'another command')}") from error
        inside = [sys.executable, "-E", "-s", str(Path(__file__).resolve()), "--inside",
                  "--limit", str(args.limit), "--purpose", args.purpose]
        if args.record:
            inside += ["--record", str(args.record)]
        if not args.no_quiet:
            inside = [sys.executable, script, "lock", "quiet", "--wait", args.wait, "--", *inside]
        return subprocess.call([*inside, "--", *command], start_new_session=True)
    except Refusal as error:
        log(state, event="refusal", action=action, purpose=args.purpose, role=role, reason=str(error))
        print(f"panel_sitting: {error}", file=sys.stderr)
        return REFUSED


if __name__ == "__main__":
    sys.exit(main())
