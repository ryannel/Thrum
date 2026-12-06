"""FIFO admission for broad Mac checks, before bootstrap and cache work."""

import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import tomllib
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
    for key in ("ORCHESTRATE_ATTEMPT_FD", "THRUM_VERIFICATION_FD", "THRUM_MERGE_CACHE_FD"):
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


def git(root, *args):
    return subprocess.check_output(["git", "-c", "core.fsmonitor=false", *args], cwd=root)


def git_path(root, option):
    return Path(os.fsdecode(git(root, "rev-parse", "--path-format=absolute", option).rstrip(b"\n")))


def queue_folder(root):
    # Linked worktrees share the common Git directory but each has its own Git dir.
    return git_path(root, "--git-dir") / "orchestrate" / "verification-admission"


def tag(digest, value):
    digest.update(len(value).to_bytes(8, "big"))
    digest.update(value)


def file_stamp(info):
    return (info.st_dev, info.st_ino, info.st_mode, info.st_size,
            info.st_mtime_ns, info.st_ctime_ns)


def fingerprint(digest, path, *, missing=False, ancestors=(), anchor=None, capture=False):
    """Read effective contents, including symlink referents, without opening special files."""
    name = path.relative_to(anchor) if anchor is not None and path.is_relative_to(anchor) else path
    tag(digest, os.fsencode(name))
    try:
        info = path.lstat()
    except (FileNotFoundError, NotADirectoryError):
        if not missing:
            raise
        tag(digest, b"absent")
        return
    identity = (info.st_dev, info.st_ino)
    if identity in ancestors:
        raise OSError(f"cyclic check input {path}")
    tag(digest, str(info.st_mode).encode())
    data = None
    if stat.S_ISLNK(info.st_mode):
        tag(digest, os.fsencode(path.readlink()))
        data = fingerprint(digest, path.resolve(strict=True), ancestors=(*ancestors, identity),
                           anchor=anchor, capture=capture)
    elif stat.S_ISDIR(info.st_mode) and not capture:
        for child in sorted(path.iterdir()):
            fingerprint(digest, child, ancestors=(*ancestors, identity), anchor=anchor)
    elif stat.S_ISREG(info.st_mode):
        # Nonblocking and no-follow avoid opening a replacement FIFO or symlink.
        fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
        with os.fdopen(fd, "rb") as stream:
            if file_stamp(os.fstat(fd)) != file_stamp(info):
                raise OSError(f"check input changed while opening {path}")
            if capture:
                data = stream.read()
                tag(digest, hashlib.sha256(data).digest())
            else:
                tag(digest, hashlib.file_digest(stream, "sha256").digest())
    else:
        raise OSError(f"unsupported check input {path}")
    if file_stamp(path.lstat()) != file_stamp(info):
        raise OSError(f"check input changed while reading {path}")
    return data


def selection_base(root, main):
    result = subprocess.run(["git", "merge-base", "HEAD", main], cwd=root, capture_output=True)
    if result.returncode == 0:
        return result.stdout.strip()
    # A missing ref or unrelated history selects everything, independently of local changes.
    if result.returncode == 1:
        return b"no common ancestor"
    ref = subprocess.run(["git", "show-ref", "--verify", "--quiet", main], cwd=root, capture_output=True)
    if ref.returncode == 1:
        return b"no main ref"
    result.check_returncode()


def tracked_paths(index):
    for entry in filter(None, index.split(b"\0")):
        fields, _, name = entry.partition(b"\t")
        flag, mode, _, _ = fields.split()
        if mode == b"160000":
            raise ValueError(f"unverifiable submodule input {os.fsdecode(name)}")
        yield Path(os.fsdecode(name)), flag != b"H"


def tracked_content_identity(root):
    """Compare raw caller and detached bytes independently of Git filters."""
    digest = hashlib.sha256()
    for path, missing in tracked_paths(git(root, "ls-files", "--cached", "--stage", "-v", "-z")):
        fingerprint(digest, root / path, missing=missing, anchor=root)
    return digest.digest()


BUILD_TOOLS = ("rustc", "rustc-wrapper", "rustc-workspace-wrapper", "rustdoc")
TARGET_TOOLS = ("linker", "runner")


def executable_search(base, path):
    return os.pathsep.join(str(base / entry) for entry in path.split(os.pathsep))


def cargo_tool_input(digest, base, search, value):
    if not value:
        return
    if not isinstance(value, str):
        raise ValueError("unverifiable Cargo tool path")
    if "/" in value:
        path = base / value
    else:
        # Preserve Cargo's distinction between a path and a command on PATH.
        found = shutil.which(value, path=search)
        if found is None:
            tag(digest, b"missing Cargo tool")
            return
        path = Path(found)
    fingerprint(digest, path, missing=True)
    return path


def env_utility(args, root, search):
    offset = 0
    for arg in args:
        if not arg.startswith("-"):
            break
        offset += 1
        if arg == "--":
            break
        if arg == "-i":
            search = executable_search(root, os.confstr("CS_PATH"))
        elif arg != "-v":
            # Options such as -S and -C change argv or the lookup directory.
            # Do not admit a request using a lookup we cannot establish.
            raise ValueError("unverifiable env option in Cargo runner")
    for index in range(offset, len(args)):
        name, separator, value = args[index].partition("=")
        if not separator:
            return args[index:], search
        if name == "PATH":
            search = executable_search(root, value)
    return [], search


def cargo_runner_inputs(digest, base, root, search, runner):
    # Cargo strings split on whitespace, while an array already holds argv.
    if isinstance(runner, str):
        runner = runner.split()
    if runner is None or runner == []:
        return
    if not isinstance(runner, list) or any(not isinstance(arg, str) for arg in runner):
        raise ValueError("unverifiable Cargo runner")
    while runner:
        tool, *args = runner
        path = cargo_tool_input(digest, base, search, tool)
        if path is None or (path.name != "env" and path.resolve().name != "env"):
            break
        # Cargo resolves the configured executable, not its arguments. env
        # selects its utility in the caller's cwd. Stop at an ordinary
        # executable rather than treating its own arguments as inputs.
        runner, search = env_utility(args, root, search)
        base = root


def clippy_inputs(digest, directory):
    from merge_verify import CLIPPY_CONFIG

    tag(digest, os.fsencode(directory))
    try:
        directory = directory.resolve(strict=True)
    except (FileNotFoundError, NotADirectoryError):
        tag(digest, b"absent Clippy configuration directory")
        return
    # Clippy canonicalizes its start directory before searching up, so
    # the parents of a symlink's referent matter, not just its named path.
    tag(digest, os.fsencode(directory))
    for parent in (directory, *directory.parents):
        for name in CLIPPY_CONFIG:
            fingerprint(digest, parent / name, missing=True, capture=True)


def compiler_tool_inputs(digest, base, search, flags):
    # A linker can also be selected by a rustc or rustdoc codegen option.
    # Leave unrelated flags alone; their arguments are not executable names.
    if isinstance(flags, str):
        flags = flags.split()
    if not isinstance(flags, list) or any(not isinstance(flag, str) for flag in flags):
        raise ValueError("unverifiable Cargo compiler flags")
    iterator = iter(flags)
    for flag in iterator:
        if flag == "-C":
            option = next(iterator, "")
        elif flag.startswith("-C"):
            option = flag[2:]
        else:
            continue
        if option.startswith("linker="):
            cargo_tool_input(digest, base, search, option.removeprefix("linker="))


def cargo_config_inputs(digest, root, path, search, *, missing=True, parents=()):
    raw = fingerprint(digest, path, missing=missing, capture=True)
    if raw is None:
        return
    resolved = path.resolve()
    if resolved in parents:
        raise ValueError("cyclic Cargo configuration include")
    try:
        config = tomllib.loads(raw.decode("utf-8"))
    except (tomllib.TOMLDecodeError, UnicodeError):
        # Cargo can judge an unchanged invalid configuration itself.
        return
    includes = config.get("include", [])
    if not isinstance(includes, list):
        raise ValueError("unverifiable Cargo configuration include")
    for entry in includes:
        name, optional = (entry.get("path"), entry.get("optional", False)) if isinstance(entry, dict) else (entry, False)
        if not isinstance(name, str) or not isinstance(optional, bool):
            raise ValueError("unverifiable Cargo configuration include")
        cargo_config_inputs(digest, root, path.parent / name, search, missing=optional,
                            parents=(*parents, resolved))
    base = path.parent.parent
    settings = config.get("env", {})
    if isinstance(settings, dict) and "CLIPPY_CONF_DIR" in settings:
        setting = settings["CLIPPY_CONF_DIR"]
        if isinstance(setting, str):
            clippy_inputs(digest, root / setting)
        elif isinstance(setting, dict) and isinstance(setting.get("value"), str):
            clippy_inputs(digest, (base if setting.get("relative") is True else root) / setting["value"])
    build = config.get("build", {})
    targets = config.get("target", {})
    if (not isinstance(build, dict) or not isinstance(targets, dict)
            or any(not isinstance(table, dict) for table in targets.values())):
        raise ValueError("unverifiable Cargo tool configuration")
    for table, keys in [(build, BUILD_TOOLS), *((t, TARGET_TOOLS) for t in targets.values())]:
        for key in keys:
            value = table.get(key)
            if key == "runner":
                cargo_runner_inputs(digest, base, root, search, value)
            else:
                cargo_tool_input(digest, base, search, value)
        for key in ("rustflags", "rustdocflags"):
            compiler_tool_inputs(digest, root, search, table.get(key, []))


def cargo_inputs(digest, root, names):
    search = executable_search(root, os.pathsep.join(os.get_exec_path()))
    home = root / os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))
    configs = {*(parent / name for parent in (root, *root.parents) for name in names),
               home / "config", home / "config.toml"}
    for path in sorted(configs):
        cargo_config_inputs(digest, root, path, search)
    tools = {key.replace("-", "_").upper() for key in BUILD_TOOLS}
    for key, value in sorted(os.environ.items()):
        if (key in tools | {"CARGO", "RUSTFMT", "THRUM_PYTHON"}
                or key.startswith("CARGO_BUILD_") and key.removeprefix("CARGO_BUILD_") in tools):
            cargo_tool_input(digest, root, search, value)
        elif key.startswith("CARGO_TARGET_") and key.endswith("_RUNNER"):
            cargo_runner_inputs(digest, root, root, search, value)
        elif key.startswith("CARGO_TARGET_") and key.endswith("_LINKER"):
            cargo_tool_input(digest, root, search, value)
        elif key in ("CARGO_ENCODED_RUSTFLAGS", "CARGO_ENCODED_RUSTDOCFLAGS"):
            compiler_tool_inputs(digest, root, search, value.split("\x1f"))
        elif (key in ("RUSTFLAGS", "RUSTDOCFLAGS", "CARGO_BUILD_RUSTFLAGS", "CARGO_BUILD_RUSTDOCFLAGS")
              or key.startswith("CARGO_TARGET_") and key.endswith(("_RUSTFLAGS", "_RUSTDOCFLAGS"))):
            compiler_tool_inputs(digest, root, search, value)


def checkout_identity(root, common, args):
    from merge_verify import (CARGO_CONFIG, CLIPPY_CONFIG, MAIN, RUSTFMT_CONFIG,
                              ignored_output)

    digest = hashlib.sha256()
    head = git(root, "rev-parse", "--verify", "HEAD^{commit}").decode().strip()
    base = selection_base(root, MAIN)
    for value in (os.fsencode(root), *[os.fsencode(arg) for arg in args],
                  git(root, "config", "--null", "--list"), base):
        tag(digest, value)
    if base not in (b"no main ref", b"no common ancestor"):
        tag(digest, git(root, "diff", "--name-only", "--no-renames", "-z", os.fsdecode(base), "--"))

    # The index distinguishes changes staged for commit from the same bytes
    # only in the working tree. It is not proof of working bytes: Git can
    # normalize line endings and apply clean filters even on a clean path.
    index = git(root, "ls-files", "--cached", "--stage", "-v", "-z")
    tag(digest, index)
    paths = dict(tracked_paths(index))
    status = git(root, "status", "--porcelain=v1", "--no-renames", "-z",
                 "--untracked-files=all", "--ignored=matching", "--ignore-submodules=none")
    tag(digest, b"".join(entry + b"\0" for entry in status.split(b"\0")
                        if entry and not entry.startswith(b"!! ")))
    for entry in filter(None, status.split(b"\0")):
        flags, path = entry[:2], Path(os.fsdecode(entry[3:]))
        if flags == b"!!" and ignored_output(root, common, path):
            continue
        paths[path] = b"D" in flags
    for path, missing in sorted(paths.items()):
        fingerprint(digest, root / path, missing=missing)

    # Explicit tools selected by Cargo are inputs even under an otherwise
    # excluded build directory. Do not fingerprint the rest of that directory.
    cargo_inputs(digest, root, CARGO_CONFIG)
    for key in ("CLIPPY_CONF_DIR", "CARGO_MANIFEST_DIR"):
        if key in os.environ:
            clippy_inputs(digest, root / os.environ[key])
            break
    for parent in root.parents:
        for name in (*RUSTFMT_CONFIG, *CLIPPY_CONFIG):
            fingerprint(digest, parent / name, missing=True)
    if (head != git(root, "rev-parse", "--verify", "HEAD^{commit}").decode().strip()
            or base != selection_base(root, MAIN)):
        raise ValueError("revision or merge base moved while reading check inputs")
    return head, digest.hexdigest()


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
            with path.open("r+b") as stream:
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
    began, began_wall = time.monotonic(), time.time()
    root = Path.cwd().resolve()
    if args not in (["check"], ["check-all"]):
        raise ValueError("admission is only for broad check and check-all")
    if owns():
        os.execv(str(root / "dev"), [str(root / "dev"), *args])
    token = uuid.uuid4().hex
    try:
        common = git_path(root, "--git-common-dir")
        folder = queue_folder(root)
        folder.mkdir(parents=True, exist_ok=True)
        ticket_path = folder / f"{time.monotonic_ns():020d}-{token}.ticket"
        slot_path = folder / "slot.lock"
        ticket = create_ticket(folder, ticket_path)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"cannot register for verification ({error}); check unjudged", file=sys.stderr)
        return 75
    label = ("THRUM_MERGE_VERIFY=1 " if os.environ.get("THRUM_MERGE_VERIFY") == "1" else "") + "./dev " + args[0]
    with ticket:
        try:
            # Register before reading the inputs so a quick snapshot cannot
            # overtake an earlier request with more local files to fingerprint.
            identity = checkout_identity(root, common, args)
            protocol("waiting", began)
        except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
            print(f"cannot establish verification inputs ({error}); check unjudged", file=sys.stderr)
            return 75
        else:
            with slot_path.open("a+") as slot:
                return admitted_check(root, common, folder, ticket_path, slot_path, slot,
                                      identity, label, args, token, began, began_wall)
        finally:
            ticket_path.unlink(missing_ok=True)


def admission_timeout():
    print("broad verification admission exhausted; check unjudged", file=sys.stderr)
    return 75


def admitted_check(root, common, folder, ticket_path, slot_path, slot,
                   identity, label, args, token, began, began_wall):
    limit = float(os.environ.get("ORCHESTRATE_CHECK_WAIT_SECONDS", "3600"))
    while time.monotonic() - began < limit:
        with (folder / "queue.lock").open("a+") as queue:
            fcntl.flock(queue, fcntl.LOCK_EX)
            if live_tickets(folder)[:1] == [ticket_path]:
                try:
                    fcntl.flock(slot, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    pass
        time.sleep(0.05)
    else:
        return admission_timeout()
    try:
        unchanged = identity == checkout_identity(root, common, args)
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        print(f"cannot revalidate verification inputs ({error}); check unjudged", file=sys.stderr)
        return 75
    if not unchanged:
        print("checkout changed while waiting for verification; check unjudged", file=sys.stderr)
        return 75
    admitted = time.monotonic()
    if admitted - began >= limit:
        return admission_timeout()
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
    data.update(finished_s=time.time(), execution_s=time.monotonic() - admitted,
                elapsed_s=time.monotonic() - began, exit=result)
    try:
        with (common / "orchestrate" / "verification-admission.jsonl").open("a") as ledger:
            ledger.write(json.dumps(data) + "\n")
    except OSError as error:
        print(f"could not record verification admission ({error})", file=sys.stderr)
    return 128 - result if result < 0 else result


if __name__ == "__main__":
    sys.exit((0 if owns() else 1) if sys.argv[1:] == ["--owns"] else run(sys.argv[1:]))
