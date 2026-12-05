"""FIFO admission for broad Mac checks, before bootstrap and cache work."""

import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid


def atomic(path, value):
    fd, temporary = tempfile.mkstemp(dir=path.parent)
    try:
        with os.fdopen(fd, "w") as stream:
            json.dump(value, stream)
        os.replace(temporary, path)
    finally:
        Path(temporary).unlink(missing_ok=True)


def inherited_fds():
    fds = []
    for key in ("ORCHESTRATE_ATTEMPT_FD", "THRUM_VERIFICATION_FD"):
        try:
            fd = int(os.environ[key])
            os.fstat(fd)
        except (KeyError, ValueError, OSError):
            continue
        fds.append(fd)
    return tuple(set(fds))


def owns():
    try:
        fd = int(os.environ["THRUM_VERIFICATION_FD"])
        path = Path(os.environ["THRUM_VERIFICATION_LEASE"])
        a, b = os.fstat(fd), path.stat()
        if (a.st_dev, a.st_ino) != (b.st_dev, b.st_ino):
            return False
        value = json.loads(os.pread(fd, 65536, 0))
        if value["token"] != os.environ["THRUM_VERIFICATION_TOKEN"]:
            return False
        fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
        return True
    except (KeyError, ValueError, OSError):
        return False


def admission_info():
    if not owns():
        return {}
    return json.loads(os.pread(int(os.environ["THRUM_VERIFICATION_FD"]), 65536, 0))


def checkout_identity(root):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root)
    digest = hashlib.sha256(git("diff", "--binary", "HEAD"))
    for name in sorted(git("ls-files", "--others", "--exclude-standard", "-z").split(b"\0")):
        if name:
            digest.update(name)
            digest.update((root / os.fsdecode(name)).read_bytes())
    return git("rev-parse", "HEAD").decode().strip(), digest.hexdigest()


def create_ticket(folder, path):
    # Publish only a leased ticket; another caller's stale-ticket sweep holds this lock too.
    with (folder / "queue.lock").open("a+") as queue:
        fcntl.flock(queue, fcntl.LOCK_EX)
        ticket = path.open("x+")
        fcntl.flock(ticket, fcntl.LOCK_EX)
        return ticket


def live_tickets(folder):
    live = []
    for path in sorted(folder.glob("*.ticket")):
        try:
            with path.open("a+") as stream:
                try:
                    fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    live.append(path)
                else:
                    path.unlink(missing_ok=True)
        except FileNotFoundError:
            pass
    return live


def protocol(phase, waiting_at, executing_at=None):
    if not os.environ.get("ORCHESTRATE_CHECK_STATUS"):
        return
    value = {"token": os.environ["ORCHESTRATE_CHECK_TOKEN"], "phase": phase, "waiting_at": waiting_at}
    if executing_at is not None:
        value["executing_at"] = executing_at
    atomic(Path(os.environ["ORCHESTRATE_CHECK_STATUS"]), value)


def run(args):
    root = Path.cwd()
    if args not in (["check"], ["check-all"]):
        raise ValueError("admission is only for broad check and check-all")
    if owns():
        os.execv(str(root / "dev"), [str(root / "dev"), *args])
    common = Path(subprocess.check_output(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                                         cwd=root, text=True).strip())
    folder = common / "orchestrate" / "verification-admission"
    folder.mkdir(parents=True, exist_ok=True)
    identity = checkout_identity(root)
    began, began_wall = time.monotonic(), time.time()
    token = uuid.uuid4().hex
    ticket_path = folder / f"{time.time_ns():020d}-{token}.ticket"
    slot_path = folder / "slot.lock"
    label = ("THRUM_MERGE_VERIFY=1 " if os.environ.get("THRUM_MERGE_VERIFY") == "1" else "") + "./dev " + args[0]
    with create_ticket(folder, ticket_path) as ticket, slot_path.open("a+") as slot:
        fcntl.flock(ticket, fcntl.LOCK_EX)
        try:
            protocol("waiting", began)
            limit = float(os.environ.get("ORCHESTRATE_CHECK_WAIT_SECONDS", "3600"))
            while True:
                with (folder / "queue.lock").open("a+") as queue:
                    fcntl.flock(queue, fcntl.LOCK_EX)
                    if live_tickets(folder)[:1] == [ticket_path]:
                        try:
                            fcntl.flock(slot, fcntl.LOCK_EX | fcntl.LOCK_NB)
                            break
                        except BlockingIOError:
                            pass
                if time.monotonic() - began >= limit:
                    print("broad verification admission exhausted; check unjudged", file=sys.stderr)
                    return 75
                time.sleep(0.05)
            admitted = time.monotonic()
            if identity != checkout_identity(root):
                print("checkout changed while waiting for verification; check unjudged", file=sys.stderr)
                return 75
            data = {"token": token, "command": label, "asked_s": began_wall,
                    "admitted_s": time.time(), "waiting_s": admitted - began, "commit": identity[0],
                    "inputs": identity[1]}
            slot.seek(0)
            slot.truncate()
            json.dump(data, slot)
            slot.flush()
            fcntl.flock(slot, fcntl.LOCK_SH)
            os.environ.update(THRUM_VERIFICATION_FD=str(slot.fileno()), THRUM_VERIFICATION_TOKEN=token,
                              THRUM_VERIFICATION_LEASE=str(slot_path))
            os.set_inheritable(slot.fileno(), True)
            ticket_path.unlink(missing_ok=True)
            protocol("executing", began, admitted)
            command = [str(root / "dev"), *args]
            if os.environ.get("THRUM_MERGE_VERIFY") == "1":
                result = subprocess.call(command, pass_fds=inherited_fds())
            else:
                import merge_check_archive
                result = merge_check_archive.run(command, label=label)
            data.update(finished_s=time.time(), execution_s=time.monotonic() - admitted, exit=result)
            with (common / "orchestrate" / "verification-admission.jsonl").open("a") as ledger:
                ledger.write(json.dumps(data) + "\n")
            return result
        finally:
            ticket_path.unlink(missing_ok=True)


if __name__ == "__main__":
    sys.exit((0 if owns() else 1) if sys.argv[1:] == ["--owns"] else run(sys.argv[1:]))
