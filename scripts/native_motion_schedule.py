#!/usr/bin/env python3
"""Run the lead's quiet native-motion batch or check the records for a release."""
import argparse
from contextlib import ExitStack
from datetime import datetime, timezone
import fcntl
import gzip
import json
import math
import os
from pathlib import Path
import select
import subprocess
import sys
import time
from uuid import uuid4

from exact_baselines import NATIVE_MATRICES, validate_matrix
from exact_images_dispatch import (CHECK, WORKER_LOCK, capacity_descriptors, capture_environment, device_command,
                                   drain_capture, git, orchestrate, prune_archives, put, read, validate_pass)

CHECK_GATE = 'native-motion-checks.lock'


class BusyWindow(ValueError):
    """A competing check already holds its admission lock."""


def busy_work(loop, root, profile):
    busy = loop.agents_working(root, profile)
    loops, _ = loop.live_loops(loop.repository_of(loop.git_common_dir(root)), clean=False, processes=False)
    for row in loops:
        if row.get('role') == 'build' and row.get('checks_only') and row.get('pid') != os.getpid():
            busy.append(f"checks-only build {row.get('module') or ''} {row.get('work_package') or ''}".strip())
    common = Path(loop.git_common_dir(root)) / 'orchestrate' / 'locks'
    for name in (WORKER_LOCK, 'gpu', 'chrome'):
        if loop.lock_tickets(common / name):
            busy.append(f'{name} has competing work')
    return busy


def run_checks(loop, root, arguments):
    """Keep the lead's checks-only invocation outside an active quiet batch."""
    with (loop.loop_dir(root) / CHECK_GATE).open('a') as gate:
        fcntl.flock(gate, fcntl.LOCK_SH)
        loop.quiet_wait(root, loop.profile(root), what='checks-only build')
        return subprocess.run([sys.executable, os.environ['ORCHESTRATE_SCRIPT'], 'run', '--checks-only',
                               *arguments], pass_fds=(gate.fileno(),)).returncode


def hold_check_admission(loop, root, profile, revision, stack):
    """Reserve the locks checks take before starting, including scheduled runners."""
    state = loop.loop_dir(root)
    modules = set(loop.modules_at(root, profile, revision)) | set(loop.modules_here(root, profile))
    if main := loop.tip(root, profile, fetch=False):
        if main != revision:
            modules.update(loop.modules_at(root, profile, main))
    paths = [(state / f'run-{module.upper()}.lock', f'{module} has a builder or checks-only run')
             for module in sorted(modules)]
    paths += [(loop.main_check_dir(root, name) / 'run.lock', f'main-branch check {name} has a runner')
              for name in sorted(profile['main_checks'])]
    descriptors = []
    for path, occupied in paths:
        hold = loop.take_file_lock(path)
        if hold is None:
            raise BusyWindow(occupied)
        stack.enter_context(hold)
        descriptors.append(hold.fileno())

    def busy(_message):
        raise BusyWindow('a competing merge check is active or queued')

    stack.enter_context(loop.held('merge', root, what='native motion reservation', waiting=busy))
    return descriptors


def reservation(path):
    try:
        claim = read(path)
        return claim if isinstance(claim, dict) else {}
    except (OSError, ValueError):
        return {}


def report_code(record):
    return {'pass': 0, 'unjudged': 75, 'fail': 1}[record['result']]


def supervise_motion(token, pending):
    """Own capture cleanup even if the scheduler dies with a matrix in flight."""
    command = device_command([sys.executable, 'scripts/exact_baselines.py', 'motion', '--reservation', token])
    with subprocess.Popen(command, start_new_session=True, env=capture_environment(),
                          stdin=subprocess.DEVNULL) as child:
        try:
            while child.poll() is None:
                # The scheduler keeps this pipe open through its wait.
                if select.select([sys.stdin], [], [], 0.1)[0]:
                    break
        finally:
            drain_capture(child, Path.cwd())
        if not select.select([sys.stdin], [], [], 0)[0]:
            return child.returncode
    with orchestrate().file_lock(pending.with_suffix('.lock')):
        row = reservation(pending)
        if row.get('run') == token:
            put(pending, {**row, 'reason': 'motion scheduler stopped before publishing a result'})
    return 75


def motion_child(loop, root, revision, token, folder, pending, descriptors):
    tree = loop.main_check_tree(root, 'native-motion', revision)
    git(tree, 'clean', '-ffdq')
    pattern = 'tmp/baseline-guard/motion-*/record.json'
    before = set(tree.glob(pattern))
    command = [sys.executable, str(Path(__file__).resolve()), '--supervise-motion', token, str(pending)]
    log = folder / 'motion.log'
    with log.open('w') as stream:
        with subprocess.Popen(command, cwd=tree, stdin=subprocess.PIPE, start_new_session=True,
                              pass_fds=descriptors, stdout=stream, stderr=subprocess.STDOUT) as supervisor:
            try:
                code = supervisor.wait()
            finally:
                supervisor.stdin.close()
    records = set(tree.glob(pattern)) - before
    if len(records) != 1:
        return {'result': 'fail', 'reason': f'motion exited {code} without one run record: {log.read_text()[-2000:]}'}
    path = records.pop()
    try:
        record = read(path)
        seconds = record.get('seconds')
        if (record.get('revision') != revision or record.get('selection') != 'realtime'
                or type(seconds) not in (int, float) or not math.isfinite(seconds) or seconds < 0):
            raise ValueError('wrong revision, selection or incomplete record')
        for captured in path.parent.iterdir():
            if captured.is_file() and captured.suffix in ('.gz', '.log', '.json'):
                (folder / captured.name).write_bytes(captured.read_bytes())
        if code == 0 and record.get('passed') is True:
            if record.get('error') or record.get('could_not_judge') or record.get('incomplete_capture'):
                raise ValueError('contradictory passing motion verdict')
            expected = {}
            for name in NATIVE_MATRICES:
                manifest = json.loads(gzip.decompress((path.parent / f'{name}-manifest.json.gz').read_bytes()))
                if manifest.get('passed') is not True or manifest.get('failures'):
                    raise ValueError(f'{name}: realtime manifest did not pass')
                expected[name] = validate_matrix(tree, name, 'realtime', manifest, record)
            if record.get('comparisons') != expected:
                raise ValueError('passing motion record differs from realtime matrix receipts')
            return {'result': 'pass', 'reason': 'both realtime matrices passed'}
        if code == 75 and record.get('passed') is False and record.get('could_not_judge') is True:
            condition = record.get('incomplete_capture')
            if isinstance(condition, str) and condition.strip() and record.get('error') == condition:
                return {'result': 'unjudged', 'reason': condition}
        return {'result': 'fail', 'reason': record.get('error') or f'inconsistent motion verdict (exit {code})'}
    except (OSError, EOFError, ValueError, AttributeError, KeyError, TypeError) as error:
        return {'result': 'fail', 'reason': f'unreadable motion record: {error}'}


def batch(loop, root, profile, release=None):
    with ExitStack() as stack:
        gate = stack.enter_context((loop.loop_dir(root) / CHECK_GATE).open('a'))
        return reserved_batch(loop, root, profile, release, gate, stack)


def reserved_batch(loop, root, profile, release, gate, stack):
    observed = time.time_ns()
    state = loop.loop_dir(root) / 'native-motion'
    state.mkdir(parents=True, exist_ok=True)
    revision = git(root, 'rev-parse', '--verify', f'{release}^{{commit}}') if release else loop.tip(root, profile)
    if not revision:
        raise ValueError('no main revision')
    day = datetime.now(timezone.utc).date().isoformat()
    quiet = state.parent / loop.QUIET_FILE
    pending = state / ('pending.json' if not release else f'release-{revision}-pending.json')
    passes = state / 'passes'
    passes.mkdir(exist_ok=True)
    passed = passes / f'{revision}.json'

    def update_pending(record=None):
        with loop.file_lock(pending.with_suffix('.lock')):
            previous = reservation(pending)
            if record is None:
                if previous.get('revision') == revision:
                    pending.unlink(missing_ok=True)
            elif previous.get('observed_ns', 0) <= observed:
                put(pending, {**record, 'observed_ns': observed})

    def defer(reason, **details):
        record = {'result': 'unjudged', 'revision': revision, 'reason': reason, 'at': loop.now(), **details}
        update_pending(record)
        return record

    def completed():
        previous = reservation(passed)
        if previous.get('revision') == revision and previous.get('result') == 'pass':
            update_pending()
            return {'result': 'pass', 'revision': revision, 'reason': 'revision already passed'}

    if record := completed():
        return record
    token = uuid4().hex
    claim = {'pid': os.getpid(), 'work_package': 'native motion', 'revision': revision,
             'motion_token': token, 'at': loop.now()}

    with loop.file_lock(quiet.with_suffix('.json.lock')):
        if loop.quiet_claim(root):
            return defer('another quiet reservation is active')
        try:
            fcntl.flock(gate, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return defer('busy quiet window: another batch or checks-only build is active')
        if record := completed():
            return record
        daily = state / f'admitted-{day}.json'
        if not release and daily.exists():
            admitted = reservation(daily)
            if admitted.get('revision') == revision and admitted.get('result') == 'fail':
                return admitted
            existing = reservation(pending)
            if existing.get('revision') == revision:
                return existing
            return defer('today’s quiet batch already admitted a run')
        put(quiet, claim)
    try:
        if busy := busy_work(loop, root, profile):
            return defer('busy quiet window: ' + ', '.join(busy))
        try:
            descriptors = hold_check_admission(loop, root, profile, revision, stack)
        except BusyWindow as error:
            return defer(f'busy quiet window: {error}')
        folder = state / 'runs' / token
        folder.mkdir(parents=True)
        with loop.held('gpu.alone', root, what=f'native motion {revision}') as capacity:
            current = reservation(quiet)
            if current != claim:
                return defer('quiet reservation lost before motion')
            # Main checks cannot pass the runner locks, including while publishing.
            reserved_profile = {**profile, 'main_checks': {}}
            busy = [job for job in busy_work(loop, root, reserved_profile) if job != 'gpu has competing work']
            if busy:
                return defer('busy quiet window: ' + ', '.join(busy))
            defer('motion started; a terminal record is pending', run=token)
            if not release:
                put(daily, {'revision': revision, 'result': 'running', 'run': token})
            try:
                common = Path(loop.git_common_dir(root))
                inherited = [gate.fileno(), *descriptors, *capacity_descriptors(common, ('merge', 'gpu'))]
                result = motion_child(loop, root, revision, token, folder, pending, inherited)
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                result = {'result': 'fail', 'reason': f'motion child: {error}'}
            current = reservation(quiet)
            if current != claim and result['result'] != 'fail':
                result = {'result': 'unjudged', 'reason': 'quiet reservation lost; ' + result['reason']}
            busy = [job for job in busy_work(loop, root, reserved_profile) if job != 'gpu has competing work']
            if busy and result['result'] != 'fail':
                result = {'result': 'unjudged', 'reason': 'competing work during motion: ' + ', '.join(busy)
                          + '; ' + result['reason']}
            record = {**result, 'revision': revision, 'at': loop.now(), 'run': token}
            capacity['exit'] = report_code(record)
            put(folder / 'dispatch.json', record)
            if not release:
                put(daily, record)
            if record['result'] == 'pass':
                put(passed, record)
                update_pending()
            elif record['result'] == 'unjudged':
                update_pending(record)
            else:
                update_pending()
            prune_archives((state / 'runs').glob('*/dispatch.json'), 'result', failure='fail', unjudged='unjudged')
            return record
    finally:
        with loop.file_lock(quiet.with_suffix('.json.lock')):
            if reservation(quiet) == claim:
                quiet.unlink()


def exact_record_passes(root, path, revision):
    try:
        record = read(path)
        if record.get('revision') != revision:
            return False
        validate_pass(root, record, fixed=True, proving=True, revision=revision)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError):
        return False
    return True


def release_check(loop, root, revision, exact_record=None):
    revision = git(root, 'rev-parse', '--verify', f'{revision}^{{commit}}')
    exact = any(row['result'] == 'pass' and row['commit'] == revision
                for row in loop.main_check_runs(loop.main_check_dir(root, CHECK)))
    if exact_record is not None:
        exact = exact_record_passes(root, exact_record, revision)
    path = loop.loop_dir(root) / 'native-motion' / 'passes' / f'{revision}.json'
    motion = read(path) if path.is_file() else {}
    passed = exact and motion.get('revision') == revision and motion.get('result') == 'pass'
    return {'result': 'pass' if passed else 'unjudged', 'revision': revision,
            'exact_pass': exact, 'motion_pass': motion.get('revision') == revision and motion.get('result') == 'pass'}


def main():
    if sys.argv[1:2] == ['checks']:
        try:
            return run_checks(orchestrate(), Path(__file__).resolve().parents[1], sys.argv[2:])
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            print(f'native motion checks-only admission: {error}', file=sys.stderr)
            return 1
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=['due', 'release-run', 'release-check'])
    parser.add_argument('--revision')
    parser.add_argument('--exact-record', type=Path, help='direct verify --full record for release-check')
    args = parser.parse_args()
    if (args.command == 'due') == bool(args.revision):
        parser.error('release commands require --revision; due selects main')
    if args.exact_record and args.command != 'release-check':
        parser.error('--exact-record is for release-check')
    try:
        loop = orchestrate()
        root = Path(__file__).resolve().parents[1]
        if args.command == 'release-check':
            record = release_check(loop, root, args.revision, args.exact_record)
        else:
            record = batch(loop, root, loop.profile(root), release=args.revision)
        print(json.dumps(record))
        return report_code(record)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f'native motion schedule: {error}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == '--supervise-motion':
        raise SystemExit(supervise_motion(sys.argv[2], Path(sys.argv[3])))
    raise SystemExit(main())
