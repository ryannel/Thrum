"""Retain Mac merge verification independently of the worktree and check-log sweep."""

import contextlib
from datetime import datetime, timezone
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import selectors
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import uuid



COMMAND = "THRUM_MERGE_VERIFY=1 ./dev check"
PLANS = "docs/plans/"
MAIN = "refs/remotes/origin/main"
MARKER = "merge verification archive: invocation="
MARKER_PATTERN = re.compile(r"^" + re.escape(MARKER) + r"([0-9a-f]{32})$", re.M)
ROUTINE_AGE = 28 * 86400
ROUTINE_BYTES = 512 * 1024 ** 2
COLLECTOR_IDLE = 8 * 3600
WINDOWS = ("post-WP21", "post-WP22", "post-WP25", "post-WP26", "post-WP32")
OVERLAP_WINDOW = "post-WP26"
OVERLAP_LAUNCHER = "scripts/merge_verify.py"
OVERLAP_ENABLED = "MERGE_BUILD_OVERLAP = True"
GPU_FREE_WINDOW = "post-WP32"
GPU_FREE_DEV = "dev"
GPU_FREE_DEV_ENABLED = "  export THRUM_FORBID_GPU=1"
GPU_FREE_XTASK = "tools/xtask/src/main.rs"
GPU_FREE_XTASK_ENABLED = "const CPU_ONLY_CHECK_DEFAULT: bool = true;"
SETTINGS_EXCLUSION = "settings-only push"
PLAN_PUSH_EXCLUSION = "plan-only push"
# Orchestrate writes command starts and lock times rounded to tenths.
LEDGER_PRECISION = 0.05


def archive_inherited_fds():
    """The collector is copied as one file, so keep its lease handoff self-contained."""
    fds = []
    for key in ("ORCHESTRATE_ATTEMPT_FD", "THRUM_VERIFICATION_FD"):
        try:
            fd = int(os.environ[key])
            os.fstat(fd)
        except (KeyError, ValueError, OSError):
            continue
        fds.append(fd)
    return tuple(set(fds))


def archive_admission_info():
    try:
        value = json.loads(os.pread(int(os.environ["THRUM_VERIFICATION_FD"]), 65536, 0))
        return value if value.get("token") == os.environ.get("THRUM_VERIFICATION_TOKEN") else {}
    except (KeyError, ValueError, OSError):
        return {}


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def git(root, *args):
    return subprocess.check_output(["git", *args], cwd=root, text=True, errors="surrogateescape",
                                   stderr=subprocess.PIPE).rstrip("\n")


def checkout_key(root, commit):
    return digest("\n".join(line for line in git(root, "ls-tree", "-r", commit).splitlines()
                            if not line.partition("\t")[2].startswith(PLANS)))


def archive_path(common):
    return common / "orchestrate/evidence/GATE-TIME/merge-verification"


def read_json(path, default=None):
    try:
        return json.loads(path.read_text())
    except FileNotFoundError:
        return default


def write_json(path, data):
    """Replace a whole record while readers and other invocations are live."""
    fd, name = tempfile.mkstemp(dir=path.parent)
    try:
        with os.fdopen(fd, "w") as handle:
            json.dump(data, handle, indent=2)
            handle.write("\n")
        os.replace(name, path)
    finally:
        Path(name).unlink(missing_ok=True)


def report(error):
    print(f"merge verification archive: recording error: {error}", file=sys.stderr, flush=True)


def spawn_collector(common, archive):
    heartbeat = archive / "active"
    heartbeat.touch()
    # The timed row is written by the parent after this launcher exits.
    # Keep observing outside the check's process group and its elapsed time.
    with (archive / "collector.log").open("ab") as log:
        subprocess.Popen([sys.executable, str(Path(__file__).resolve()), "collect", str(common)],
                         cwd=common, stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                         start_new_session=True)


def start_record(root):
    invocation = uuid.uuid4().hex
    candidate = git(root, "rev-parse", "HEAD")
    dirty = git(root, "status", "--porcelain", "-z")
    base = subprocess.run(["git", "merge-base", candidate, MAIN], cwd=root, text=True, capture_output=True)
    return {
        "id": invocation,
        "state": "incomplete",
        "worktree": str(root),
        "candidate": candidate,
        "base": base.stdout.strip() or None,
        "checkout_key": (None if any(not entry[3:].startswith(PLANS) for entry in dirty.split("\0") if entry)
                         else checkout_key(root, candidate)),
        "command": COMMAND,
        "started_s": time.time(),
        "host": os.uname().machine,
    }


def sample_load(samples):
    try:
        samples.append({"at_s": time.time(), "load_average": os.getloadavg()})
    except OSError as error:
        report(error)


def remove_stream(streams, fd, error):
    report(error)
    with contextlib.suppress(OSError):
        streams.pop(fd).close()


def capture(command, streams, samples):
    """Tee both byte streams, preserving the command status even if recording fails."""
    interrupted = False
    child = None

    def stop(signum, _frame):
        nonlocal interrupted
        interrupted = True
        if child is not None and child.poll() is None:
            child.send_signal(signum)

    signals = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)
    previous = {sig: signal.signal(sig, stop) for sig in signals}
    try:
        child = subprocess.Popen(command, pass_fds=archive_inherited_fds(), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if interrupted:
            child.terminate()
        next_sample = time.monotonic() + 15
        exited = None
        lost_output = False
        flushed = set()
        with child.stdout, child.stderr, selectors.DefaultSelector() as selector:
            selector.register(child.stdout, selectors.EVENT_READ, 1)
            selector.register(child.stderr, selectors.EVENT_READ, 2)
            while selector.get_map() or child.poll() is None:
                for key, _ in selector.select(timeout=0.25):
                    block = os.read(key.fd, 64 * 1024)
                    if not block:
                        selector.unregister(key.fileobj)
                        continue
                    try:
                        remaining = memoryview(block)
                        while remaining:
                            remaining = remaining[os.write(key.data, remaining):]
                    except BrokenPipeError:
                        pass
                    except OSError as error:
                        report(error)
                        lost_output = True
                    stream = streams.get(key.data)
                    if stream is not None:
                        try:
                            stream.write(block)
                            if key.data not in flushed:
                                stream.flush()
                                flushed.add(key.data)
                        except OSError as error:
                            lost_output = True
                            remove_stream(streams, key.data, error)
                now = time.monotonic()
                if now >= next_sample:
                    sample_load(samples)
                    for fd, stream in list(streams.items()):
                        try:
                            stream.flush()
                        except OSError as error:
                            lost_output = True
                            remove_stream(streams, fd, error)
                    next_sample = now + 15
                if child.poll() is not None and selector.get_map():
                    # A descendant left running must not hold the check open.
                    exited = exited or now
                    if now - exited > 2:
                        report("output descriptors still open after the check exited")
                        lost_output = True
                        break
        status = child.wait()
        return (128 - status if status < 0 else status), interrupted or status < 0 or lost_output
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


def run(command, label=COMMAND):
    """Wrap cache admission, the ordinary check and maintenance in one archive."""
    root = Path.cwd()
    began = time.time()
    streams = {}
    directory = None
    try:
        common = Path(git(root, "rev-parse", "--path-format=absolute", "--git-common-dir"))
        archive = archive_path(common)
        archive.mkdir(parents=True, exist_ok=True)
        with contextlib.suppress(FileExistsError):
            (archive / "opened").touch(exist_ok=False)
        record = start_record(root)
        record["command"] = label
        record["admission"] = archive_admission_info()
        record["started_s"] = record["admission"].get("asked_s", began)
        directory = archive / f".{record['id']}.partial"
        directory.mkdir()
        write_json(directory / "record.json", record)
        for fd, field in ((1, "stdout"), (2, "stderr")):
            streams[fd] = gzip.open(directory / f"{field}.gz", "wb", compresslevel=3)
    except (OSError, subprocess.CalledProcessError) as error:
        report(error)
        for stream in streams.values():
            with contextlib.suppress(OSError):
                stream.close()
        return subprocess.call(command, pass_fds=archive_inherited_fds())
    try:
        spawn_collector(common, archive)
    except OSError as error:
        report(error)
    marker = (MARKER + record["id"] + "\n").encode()
    try:
        os.write(1, marker)
    except BrokenPipeError:
        pass
    except OSError as error:
        report(error)
    samples = []
    sample_load(samples)
    incomplete = True
    try:
        status, incomplete = capture(command, streams, samples)
    except OSError as error:
        report(error)
        status = 127
    finally:
        for stream in streams.values():
            try:
                stream.close()
            except OSError as error:
                report(error)
                incomplete = True
    sample_load(samples)
    record.update(state="incomplete" if incomplete else "complete", ended_s=time.time(),
                  exit=status, load_samples=samples)
    try:
        if not incomplete:
            record["streams"] = {
                field: digest(read_stream(directory, field)) for field in ("stdout", "stderr")
            }
        write_json(directory / "record.json", record)
        if not incomplete:
            directory.rename(archive / record["id"])
    except (OSError, ValueError, EOFError) as error:
        report(error)
    return status


def read_stream(directory, field):
    # Match orchestrate's decoding for its own text log.
    with gzip.open(directory / f"{field}.gz", "rt", errors="replace") as stream:
        return stream.read()


class LedgerTail:
    """Follow appends and retain the last complete line across a concurrent write."""

    def __init__(self, path):
        self.path = path
        self.identity = None
        self.offset = 0

    def read(self):
        try:
            with self.path.open("rb") as stream:
                stat = os.fstat(stream.fileno())
                identity = (stat.st_dev, stat.st_ino)
                if self.identity != identity or stat.st_size < self.offset:
                    self.identity, self.offset = identity, 0
                stream.seek(self.offset)
                data = stream.read()
                end = data.rfind(b"\n") + 1
                parsed = []
                for line in data[:end].splitlines():
                    try:
                        parsed.append(json.loads(line))
                    except ValueError as error:
                        report(f"{self.path}: {error}")
                self.offset += end
                return parsed
        except FileNotFoundError:
            return []


def log_path(row, field):
    value = row.get(field)
    return Path(value) if value else None


def log_time(row):
    path = log_path(row, "stdout")
    if not path:
        return None
    try:
        return int(path.stem.rsplit("-", 1)[1]) / 1e9
    except (IndexError, ValueError):
        return None


def log_key(row):
    path = log_path(row, "stdout")
    return path.name.split("-", 1)[0] if path else None


def verify_binding(record, row):
    key = record["checkout_key"]
    stamp = log_time(row)
    streams = (log_path(row, "stdout"), log_path(row, "stderr"))
    return (stamp is not None and all(streams) and streams[0].stem == streams[1].stem
            and row["command"] == record["command"]
            and log_key(row) == (key[:24] if key else "changed")
            and streams[0].name.startswith(f"{log_key(row)}-{digest(row['command'])[:16]}-")
            and row["started_s"] - 0.1 <= record["started_s"] <= record.get("ended_s", stamp) <= stamp
            and abs(stamp - row["started_s"] - row["seconds"]) < 2
            and (record["state"] == "complete" and row["exit"] == record["exit"]
                 or record["state"] == "incomplete" and row["exit"] != 0))


def bind(archive, row):
    path = log_path(row, "stdout")
    other = log_path(row, "stderr")
    if not path or not other:
        return
    try:
        # A pre-WP18 run has no marker. Read only its first line.
        with path.open(errors="replace") as stream:
            found = MARKER_PATTERN.fullmatch(stream.readline().rstrip("\n"))
            if not found:
                return
            invocation = found[1]
            directory = archive / invocation
            if not directory.exists():
                directory = archive / f".{invocation}.partial"
            if (directory / "ledger.json").exists():
                return invocation
            record = read_json(directory / "record.json")
            if not record or not verify_binding(record, row):
                return
            if record["state"] == "incomplete":
                write_json(directory / "ledger.json", {"id": invocation, "row": row})
                return invocation
            stdout = stream.read()
        if {"stdout": digest(stdout), "stderr": digest(other.read_text(errors="replace"))} != record["streams"]:
            raise ValueError(f"ledger output differs from archive for {invocation}")
        write_json(directory / "ledger.json", {"id": invocation, "row": row})
        return invocation
    except FileNotFoundError:
        return


def read_pushes(common):
    path = common / "logs" / MAIN
    try:
        with path.open() as handle:
            stamp = os.fstat(handle.fileno()).st_mtime
            lines = handle.read().splitlines()
            stable = stamp == os.fstat(handle.fileno()).st_mtime
    except FileNotFoundError:
        return []
    output = []
    for index, line in enumerate(lines):
        fields, _, action = line.partition("\t")
        if action != "update by push":
            continue
        old, new, *_ = fields.split()
        pushed_s = int(fields.rsplit(" ", 2)[-2])
        exact = stamp if stable and index == len(lines) - 1 and pushed_s <= stamp < pushed_s + 1 else None
        output.append({"previous": old, "commit": new, "pushed_s": pushed_s, "reflog_write_s": exact})
    return output


def configured_command(common, commit):
    try:
        settings = git(common, "show", f"{commit}:ORCHESTRATE.md")
    except subprocess.CalledProcessError:
        return None
    # Match the orchestrate profile reader's first settings bullet and Markdown cleanup.
    match = re.search(r"^[ \t]*[-*]\s*\*\*Test command:\*\*[ \t]*(.*)$", settings, re.M | re.I)
    if not match:
        return None
    value = re.sub(r"\*\(.*?\)\*", "", match[1])
    value = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", value)
    return value.replace("`", "").strip()


def configured_command_lock(common, commit):
    try:
        settings = git(common, "show", f"{commit}:ORCHESTRATE.md")
    except subprocess.CalledProcessError:
        return None
    match = re.search(r"^[ \t]*[-*]\s*\*\*Test command lock:\*\*[ \t]*(.*)$", settings, re.M | re.I)
    if not match:
        return None
    value = re.sub(r"\*\(.*?\)\*", "", match[1])
    value = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", value)
    value = value.replace("`", "").strip()
    return None if not value or value.lower() == "none" else value


def settings_range_proves_command(proof, old, new, command):
    """Endpoint-only settings proofs cannot establish an unchanged command."""
    if (not proof or proof.get("exclusion") != SETTINGS_EXCLUSION
            or (proof.get("from"), proof.get("through")) != (old, new)
            or not isinstance(proof.get("diff"), str)):
        return False
    paths, commits, commands = (proof.get(field) for field in ("paths", "commits", "command_by_commit"))
    return (isinstance(paths, list) and [path for path in paths if not path.startswith(PLANS)] == ["ORCHESTRATE.md"]
            and isinstance(commits, list) and new in commits
            and isinstance(commands, dict) and commands.keys() == {old, *commits}
            and all(value == command for value in commands.values()))


def git_range(common, old, new, *, fetch, equal_tree=False):
    """Keep the Git proof for a fetch, settings push or equal-key push."""
    ancestor = subprocess.run(["git", "merge-base", "--is-ancestor", old, new], cwd=common,
                              capture_output=True, check=False).returncode == 0
    revision = f"{old}..{new}"
    commits = git(common, "rev-list", "--reverse", revision).splitlines()
    paths = sorted(set(git(common, "log", "--format=", "--name-only", "-z", "--no-renames", "--full-history",
                           "--diff-merges=separate", revision).split("\0")) - {""})
    non_plan = [path for path in paths if not path.startswith(PLANS)]
    reason = None
    if fetch and ancestor and not non_plan and checkout_key(common, old) == checkout_key(common, new):
        reason = "plan-only fetch advancement"
    if not fetch and equal_tree and ancestor and not non_plan:
        reason = PLAN_PUSH_EXCLUSION
    settings = {}
    if not fetch and ancestor and non_plan == ["ORCHESTRATE.md"]:
        commands = {commit: configured_command(common, commit) for commit in (old, *commits)}
        if all(command == COMMAND for command in commands.values()):
            reason = SETTINGS_EXCLUSION
            settings = {"command_by_commit": commands}
    if not fetch and not equal_tree and not reason:
        return None
    if (equal_tree and reason != PLAN_PUSH_EXCLUSION) or (reason == SETTINGS_EXCLUSION and len(commits) > 1):
        # An endpoint diff erases restored build inputs. Keep each change.
        diff_mode = ("--no-color", "--patch") if reason else ("--raw", "--no-abbrev")
        diff = git(common, "log", "--no-ext-diff", "--no-renames", "--reverse", "--full-history",
                   "--diff-merges=separate", "--format=%H", *diff_mode, revision)
    else:
        diff_mode = ("--no-color",) if reason else ("--raw", "--no-abbrev")
        diff = git(common, "diff", "--no-ext-diff", *diff_mode, old, new)
    return {"from": old, "through": new, "commits": commits, "paths": paths, **settings,
            "diff": diff, "exclusion": reason}


def push_identity(row):
    return row["previous"], row["commit"], row["pushed_s"]


def collect_pushes(common, archive, retained_ranges, *, opened_s=float("-inf"), refresh_settings=False):
    path = archive / "pushes.json"
    captured = {push_identity(row): row for row in read_json(path, [])
                if pinned(row["pushed_s"], retained_ranges)}
    before = {}
    pending = []
    seen = set(captured)
    added_keys = set()
    for row in read_pushes(common):
        identity = push_identity(row)
        if identity in captured:
            if pending:
                # The reflog supplies publication order, even within a second.
                before.setdefault(identity, []).extend(pending)
                pending = []
            continue
        if (identity in seen or row["pushed_s"] < opened_s
                or not pinned(row["pushed_s"], retained_ranges)):
            continue
        old, new = row["previous"], row["commit"]
        if not old.strip("0"):
            continue
        row.update(checkout_key=checkout_key(common, new), previous_key=checkout_key(common, old),
                   command=configured_command(common, new),
                   subjects=git(common, "log", "--reverse", "--format=%H %s", f"{old}..{new}").splitlines())
        pending.append(row)
        seen.add(identity)
        added_keys.add(row["checkout_key"][:24])
    ordered = [entry for identity, row in captured.items()
               for entry in (*before.get(identity, ()), row)] + pending
    prior = None
    for row in ordered:
        old, new = row["previous"], row["commit"]
        if prior:
            preceding = row.get("preceding_range", {})
            if prior == old:
                row.pop("preceding_range", None)
            elif (preceding.get("from"), preceding.get("through")) != (prior, old):
                try:
                    row["preceding_range"] = git_range(common, prior, old, fetch=True)
                except subprocess.CalledProcessError:
                    row["preceding_range"] = {"from": prior, "through": old, "error": "Git range unavailable"}
        if row["checkout_key"] == row["previous_key"]:
            proof = row.get("equal_tree_range")
            if proof is None or (
                refresh_settings and proof.get("exclusion") == SETTINGS_EXCLUSION
                and not settings_range_proves_command(proof, old, new, COMMAND)
            ):
                try:
                    row["equal_tree_range"] = git_range(common, old, new, fetch=False, equal_tree=True)
                except subprocess.CalledProcessError:
                    # The reader must not infer the paths from equal keys.
                    pass
        elif (
            "settings_range" not in row or refresh_settings
            and not settings_range_proves_command(row.get("settings_range"), old, new, COMMAND)
        ):
            try:
                row["settings_range"] = git_range(common, old, new, fetch=False)
            except subprocess.CalledProcessError:
                row.setdefault("settings_range", None)
        prior = new
    write_json(path, ordered)
    return added_keys


def observe_memos(checks, archive, keys, observed_s, *, flush=False):
    """Keep each observed on-disk memo version separately, including replacements."""
    versions = archive / "memos"
    versions.mkdir(exist_ok=True)
    for key in keys - {None, "changed"}:
        for path in checks.glob(f"{key}-{digest(COMMAND)[:16]}*.json"):
            try:
                with path.open() as handle:
                    modified = os.fstat(handle.fileno()).st_mtime
                    memo = json.load(handle)
                    if modified != os.fstat(handle.fileno()).st_mtime:
                        continue
            except (FileNotFoundError, json.JSONDecodeError):
                continue
            if memo.get("exit") != 0 or memo.get("command") != COMMAND or not memo.get("stdout"):
                continue
            context = memo.get("verification_context")
            suffix = "-" + digest(json.dumps(context, sort_keys=True))[:16] if context is not None else ""
            if path.name != f"{key}-{digest(COMMAND)[:16]}{suffix}.json":
                continue
            # Unique output paths identify a memo version across polls. Orchestrate
            # writes a memo for a timed invocation once and never rewrites a hit.
            saved = versions / f"{digest(memo['stdout'])}.json"
            old = read_json(saved)
            if old and (old["memo"] != memo or old["written_s"] != modified):
                raise ValueError(f"memo version changed for {memo['stdout']}")
            if old and not flush and observed_s - old["observed_through_s"] < 30:
                continue
            write_json(saved, {"memo": memo, "written_s": modified,
                               "observed_from_s": old["observed_from_s"] if old else observed_s,
                               "observed_through_s": observed_s})


def activation_window(archive, name=WINDOWS[0]):
    return archive.parent / "WP5" / name


def discover_overlap_activation(common, archive):
    """Pin the actual ref update, not the inner commit that enabled the runner."""
    directory = activation_window(archive, OVERLAP_WINDOW)
    marker = directory / "activation.json"
    if marker.is_file():
        return

    def enabled(commit):
        try:
            return OVERLAP_ENABLED in git(common, "show", f"{commit}:{OVERLAP_LAUNCHER}").splitlines()
        except subprocess.CalledProcessError:
            return False

    # Skip older history immediately if this checkout has never enabled overlap.
    if not enabled(MAIN):
        return
    for push in read_pushes(common):
        old, new = push["previous"], push["commit"]
        if not enabled(old) and enabled(new) and configured_command(common, new) == COMMAND:
            stamp = push["pushed_s"]
            directory.mkdir(parents=True, exist_ok=True)
            write_json(marker, {"commit": new, "pushed_s": stamp, "command": COMMAND,
                                "pushed_utc": datetime.fromtimestamp(stamp, timezone.utc).isoformat()})
            return


def discover_gpu_free_activation(common, archive):
    """Pin the first main push enabling GPU-free verification for both ordinary entry points."""
    directory = activation_window(archive, GPU_FREE_WINDOW)
    marker = directory / "activation.json"
    if marker.is_file():
        return

    def enabled(commit):
        try:
            dev_lines = git(common, "show", f"{commit}:{GPU_FREE_DEV}").splitlines()
            xtask_lines = git(common, "show", f"{commit}:{GPU_FREE_XTASK}").splitlines()
            return (
                GPU_FREE_DEV_ENABLED in dev_lines
                and GPU_FREE_XTASK_ENABLED in xtask_lines
                and configured_command_lock(common, commit) is None
            )
        except subprocess.CalledProcessError:
            return False

    if not enabled(MAIN):
        return
    for push in read_pushes(common):
        old, new = push["previous"], push["commit"]
        if not enabled(old) and enabled(new) and configured_command(common, new) == COMMAND:
            stamp = push["pushed_s"]
            directory.mkdir(parents=True, exist_ok=True)
            write_json(marker, {"commit": new, "pushed_s": stamp, "command": COMMAND,
                                "pushed_utc": datetime.fromtimestamp(stamp, timezone.utc).isoformat()})
            return


def activations(archive):
    for name in WINDOWS:
        directory = activation_window(archive, name)
        if marker := read_json(directory / "activation.json"):
            yield directory, marker


def pinned(moment, ranges):
    return any(start <= moment <= end for start, end in ranges)


def push_retention_ranges(now, activations_and_ends):
    # Push histories start at their markers. Earlier check evidence has its
    # own lookback, independent of the push records the reader will score.
    return [(now - ROUTINE_AGE, float("inf")),
            *((marker["pushed_s"], end) for _, marker, end in activations_and_ends)]


def lock_overlaps(lock, low, high):
    return (lock["got_s"] - LEDGER_PRECISION <= high
            and lock["released_s"] + LEDGER_PRECISION >= low)


def merge_completion_bounds(low, high):
    return low - 0.1, high + 2


def ledger_pinned(name, row, clock, ranges):
    # Publication can precede both the lock release and the merge ledger row.
    # Preserve the records the reader can use for pushes inside these ranges.
    if name == "locks":
        return any(lock_overlaps(row, start, end) for start, end in ranges)
    if name == "merges":
        ranges = [merge_completion_bounds(start, end) for start, end in ranges]
    return pinned(row[clock], ranges)


def prune(archive, now, pin_ranges):
    records = []
    for directory in archive.iterdir():
        if not directory.is_dir() or not re.fullmatch(r"(?:\.)?[0-9a-f]{32}(?:\.partial)?", directory.name):
            continue
        record = read_json(directory / "record.json", {})
        start = record.get("started_s", directory.stat().st_mtime)
        if pinned(start, pin_ranges) or start > now - COLLECTOR_IDLE:
            continue
        if (directory / "pin").exists():
            continue
        size = sum(path.stat().st_size for path in directory.iterdir() if path.is_file())
        records.append((start, directory, size))
    used = sum(size for _, _, size in records)
    for start, directory, size in sorted(records):
        if start < now - ROUTINE_AGE or used > ROUTINE_BYTES:
            shutil.rmtree(directory)
            used -= size
    for path in (archive / "memos").glob("*.json"):
        memo = read_json(path)
        if not pinned(memo["written_s"], pin_ranges) and memo["observed_through_s"] < now - ROUTINE_AGE:
            path.unlink()


class Collector:
    """Observe orchestrate's unmodified on-disk run, memo, merge and push records."""

    def __init__(self, common, archive):
        # Load the reader before polling. The launching worktree may be gone
        # by the time the first activation marker appears.
        from verify_merge_window import retention_boundary

        self.retention_boundary = retention_boundary
        self.common = common
        self.archive = archive
        self.state = common / "orchestrate"
        self.changed = {}
        self.tails = {name: LedgerTail(self.state / f"{name}.jsonl")
                      for name in ("check-runs", "merges", "locks")}
        self.memo_watch = {}
        self.timed = read_json(archive / "timed.json", [])
        self.pending = {row["stdout"]: row for row in self.timed if log_time(row) is not None}
        self.markers = []
        self.next_prune = 0

    def changed_since_poll(self, path):
        try:
            current = path.stat().st_mtime_ns
        except FileNotFoundError:
            current = 0
        changed = self.changed.get(path) != current
        self.changed[path] = current
        return changed

    def collect_ledger(self, name, clock, earliest_s, **fields):
        fresh = [row for row in self.tails[name].read()
                 if row[clock] >= earliest_s and all(row.get(key) == value for key, value in fields.items())]
        if not fresh:
            return
        destination = self.archive / f"{name}.json"
        retained = {json.dumps(row, sort_keys=True): row for row in read_json(destination, [])
                    if row[clock] >= earliest_s}
        for row in fresh:
            retained[json.dumps(row, sort_keys=True)] = row
        write_json(destination, sorted(retained.values(), key=lambda row: row[clock]))

    def poll(self, now):
        reflog = self.common / "logs" / MAIN
        first_push_poll = reflog not in self.changed
        new_push = self.changed_since_poll(reflog)
        if new_push:
            discover_overlap_activation(self.common, self.archive)
            discover_gpu_free_activation(self.common, self.archive)
        markers = list(activations(self.archive))
        protected_s = min((marker["pushed_s"] for _, marker in markers), default=None)
        earliest_s = min(now - ROUTINE_AGE, protected_s) if markers else now - ROUTINE_AGE
        # Freeze the admission lookback at activation, and preserve every row
        # already retained while the pin is present.
        timed_cutoff = (protected_s if markers else now) - ROUTINE_AGE - 3600
        opened = self.archive / "opened"
        opened_s = float("-inf")
        if opened.exists():
            opened_s = int(opened.stat().st_mtime)
            earliest_s = max(earliest_s, opened_s)
            timed_cutoff = max(timed_cutoff, opened_s - 3600)
        fresh = [row for row in self.tails["check-runs"].read() if row["command"] == COMMAND
                 and row["started_s"] >= timed_cutoff]
        if fresh:
            known = {row.get("stdout") or (row["started_s"], row["seconds"]) for row in self.timed}
            for row in fresh:
                identity = row.get("stdout") or (row["started_s"], row["seconds"])
                if identity not in known:
                    self.timed.append(row)
                    known.add(identity)
                stamp = log_time(row)
                if stamp is None:
                    continue
                self.pending[row["stdout"]] = row
                if stamp >= now - 120:
                    self.memo_watch[log_key(row)] = now + 120
            if protected_s is None:
                self.timed = [row for row in self.timed if row["started_s"] >= timed_cutoff]
            write_json(self.archive / "timed.json", self.timed)
        for name, row in list(self.pending.items()):
            try:
                if bind(self.archive, row):
                    self.memo_watch.setdefault(log_key(row), now + 120)
                    del self.pending[name]
                elif log_time(row) < now - 120:
                    # Old rows get one attempt at discovery or restart. Only
                    # recent rows are retried for late files or publication.
                    del self.pending[name]
            except (OSError, ValueError) as error:
                report(error)
                del self.pending[name]
        # Observe memo-only pushes even when no command has run for their key.
        # A later memo can never extend a previous version's observation.
        if new_push:
            ranges = push_retention_ranges(now, self.window_ends(markers))
            for key in collect_pushes(self.common, self.archive, ranges, opened_s=opened_s,
                                      refresh_settings=first_push_poll):
                self.memo_watch[key] = now + 120
        self.memo_watch = {key: until for key, until in self.memo_watch.items() if until >= now}
        observe_memos(self.state / "checks", self.archive, self.memo_watch.keys(), now, flush=new_push)
        self.collect_ledger("merges", "done_s", earliest_s)
        self.collect_ledger("locks", "released_s", earliest_s, lock="merge")
        if now >= self.next_prune or markers != self.markers:
            ends = self.window_ends(markers)
            pin_ranges = [
                (float("-inf") if directory.name == WINDOWS[0] else marker["pushed_s"] - ROUTINE_AGE - 3600,
                 end)
                for directory, marker, end in ends
            ]
            push_ranges = push_retention_ranges(now, ends)
            prune(self.archive, now, pin_ranges)
            path = self.archive / "pushes.json"
            rows = read_json(path, [])
            kept = [row for row in rows if pinned(row["pushed_s"], push_ranges)]
            if rows != kept:
                write_json(path, kept)
            for name, clock, age in (("timed", "started_s", ROUTINE_AGE + 3600),
                                     ("merges", "done_s", ROUTINE_AGE),
                                     ("locks", "released_s", ROUTINE_AGE)):
                path = self.archive / f"{name}.json"
                rows = read_json(path, [])
                kept = [row for row in rows if row[clock] >= now - age
                        or ledger_pinned(name, row, clock, pin_ranges)]
                if rows != kept:
                    write_json(path, kept)
                if name == "timed":
                    self.timed = kept
            write_json(self.archive / "windows.json", {
                "collector_pid": os.getpid(),
                "windows": {directory.name: {"activation": marker,
                                             "retained_through_s": end if end != float("inf") else None}
                            for (directory, marker), (_, end) in zip(markers, pin_ranges, strict=True)},
            })
            self.markers = markers
            self.next_prune = now + 3600

    def window_ends(self, markers):
        return [(directory, marker, self.retention_boundary(directory, self.archive))
                for directory, marker in markers]


def collect(common):
    import fcntl

    archive = archive_path(common)
    with (archive / "collector.lock").open("a") as lease:
        try:
            fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return
        watcher = Collector(common, archive)
        while time.time() - (archive / "active").stat().st_mtime < COLLECTOR_IDLE:
            try:
                watcher.poll(time.time())
            except (OSError, ValueError, subprocess.CalledProcessError) as error:
                report(error)
                watcher.changed.clear()
            time.sleep(1)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "collect":
        collect(Path(sys.argv[2]))
    else:
        sys.exit("usage: merge_check_archive.py collect <git-common-dir>")
