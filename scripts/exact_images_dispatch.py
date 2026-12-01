#!/usr/bin/env python3
"""Bridge orchestrate's timed attempts to a pinned, independently supervised verifier."""
import argparse
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import threading
import time

CHECK = 'exact-images'
RESULT_LOCK = 'exact-images-result'
WORKER_LOCK = 'exact-images-worker'
# Leave a minute for the FIFO acknowledgement before the 45-minute watchdog.
YIELD_AFTER = 44 * 60
ACK_TIMEOUT = 30
POLL = 0.25
KEEP_RECORDS = 48
REGISTRY = '.config/exact-baselines.json'


def orchestrate():
    path = os.environ.get('ORCHESTRATE_SCRIPT')
    if not path:
        raise ValueError('ORCHESTRATE_SCRIPT is required')
    spec = importlib.util.spec_from_file_location('agent_loop', path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def git(root, *args):
    return subprocess.check_output(['git', '-C', str(root), *args], text=True).strip()


def read(path):
    return json.loads(path.read_text())


def put(path, value):
    scratch = path.with_suffix(f'.{os.getpid()}.{threading.get_ident()}.tmp')
    scratch.write_text(json.dumps(value, indent=2) + '\n')
    scratch.replace(path)


def start_worker(directory, identity, number, handoff):
    worker = directory / str(number)
    worker.mkdir()
    put(worker / 'identity.json', {**identity, 'run': number})
    if handoff:
        (worker / 'handoff').touch()
    with (worker / 'worker.log').open('w') as stream:
        process = subprocess.Popen([sys.executable, str(directory / 'dispatcher.py'), '--worker', str(worker)],
                                   start_new_session=True, stdin=subprocess.DEVNULL,
                                   stdout=stream, stderr=subprocess.STDOUT)
    (worker / 'pid').write_text(str(process.pid))
    return worker


def alive(loop, worker):
    pid = int((worker / 'pid').read_text())
    try:
        reaped, _ = os.waitpid(pid, os.WNOHANG)
        if reaped:
            return False
    except ChildProcessError:
        pass
    return loop.pid_alive(pid)


def receipt(loop, worker):
    identity = read(worker / 'identity.json')
    try:
        result = read(worker / 'delivery.json')
        if any(result.get(key) != value for key, value in identity.items()) or result.get('exit') not in (0, 1, 75):
            raise ValueError('delivery identity or exit differs')
        return result
    except FileNotFoundError:
        if alive(loop, worker):
            return None
        # A detached worker can publish between our read and its exit.
        if (worker / 'delivery.json').exists():
            return receipt(loop, worker)
        return {**identity, 'exit': 1, 'detail': 'exact verifier worker disappeared without a terminal record'}
    except (OSError, ValueError, TypeError, AttributeError) as error:
        return {**identity, 'exit': 1, 'detail': f'unreadable exact verifier delivery: {error}'}


def queued(loop, worker):
    common = Path(read(worker / 'identity.json')['common'])
    pid = int((worker / 'pid').read_text())
    # Inspect the live kernel-backed FIFO ticket. A marker alone could survive a worker crash.
    return any(row.get('pid') == pid and row['state'] == 'wait' for row in
               loop.lock_tickets(common / 'orchestrate' / 'locks' / RESULT_LOCK))


def wait_for_ticket(loop, worker):
    deadline = time.monotonic() + ACK_TIMEOUT
    while not queued(loop, worker):
        if receipt(loop, worker) is not None or time.monotonic() >= deadline:
            return False
        time.sleep(POLL)
    return True


def observe(loop, worker):
    deadline = time.monotonic() + YIELD_AFTER
    while (result := receipt(loop, worker)) is None:
        if time.monotonic() >= deadline:
            (worker / 'handoff').touch()
            if wait_for_ticket(loop, worker):
                print(f"pending exact verifier {worker}: live FIFO ticket acknowledged", flush=True)
                return None
            if (result := receipt(loop, worker)) is not None:
                break
            raise TimeoutError(f'exact verifier {worker}: FIFO handoff failed without a live ticket')
        time.sleep(POLL)
    return result


def collect(loop, root, source):
    folder = loop.main_check_dir(root, CHECK)
    flight = loop.main_check_flight(folder)
    revision = git(root, 'rev-parse', 'HEAD')
    if not flight or flight.get('commit') != revision or not flight.get('pid') or not flight.get('started'):
        raise ValueError('no orchestrate flight for this checkout revision')
    identity = {'revision': revision, 'scheduler_pid': flight['pid'], 'started': flight['started'],
                'started_s': flight['started_s'], 'common': loop.git_common_dir(root)}
    key = hashlib.sha256(json.dumps(identity, sort_keys=True).encode()).hexdigest()[:24]
    directory = folder / 'dispatch' / key
    directory.mkdir(parents=True, exist_ok=True)
    if not (directory / 'dispatcher.py').exists():
        (directory / 'dispatcher.py').write_bytes(source)
    state_path = directory / 'attempts.json'
    state = read(state_path) if state_path.exists() else {'attempts': 0, 'delivered': []}
    if state.get('handoff_error'):
        print(state['handoff_error'], file=sys.stderr)
        return 75
    state['attempts'] += 1
    put(state_path, state)
    number = len(state['delivered']) + 1
    worker = directory / str(number)
    if not worker.exists():
        worker = start_worker(directory, identity, number, False)
    try:
        result = observe(loop, worker)
    except TimeoutError as error:
        return abandon_handoff(state_path, state, worker, error)
    if result is None:
        return 75
    state['delivered'].append(result['exit'])
    put(state_path, state)
    if (result['exit'] != 0 and state['delivered'].count(1) < 2
            and state['attempts'] < loop.MAIN_CHECK_TRIES):
        confirmation = start_worker(directory, identity, number + 1, True)
        if not wait_for_ticket(loop, confirmation):
            return abandon_handoff(state_path, state, confirmation,
                                   f'exact confirmation {confirmation}: FIFO handoff failed without a live ticket')
        print(f"exact confirmation {confirmation}: live FIFO ticket acknowledged", flush=True)
    print(json.dumps(result), flush=True)
    if result['exit'] == 0 or state['delivered'].count(1) >= 2 or state['attempts'] >= loop.MAIN_CHECK_TRIES:
        prune_archives(directory.parent.glob('*/*/delivery.json'), 'exit', failure=1, unjudged=75)
    return result['exit']


def abandon_handoff(state_path, state, worker, error):
    state['handoff_error'] = str(error)
    put(state_path, state)
    try:
        os.kill(int((worker / 'pid').read_text()), signal.SIGTERM)
    except ProcessLookupError:
        pass
    print(f'{error}; abandoned this flight', file=sys.stderr, flush=True)
    return 75


def prune_archives(receipts, verdict, *, failure, unjudged):
    """Keep terminal and durable verdicts while aging their compact capture payloads."""
    completed = []
    for path in receipts:
        if path.is_symlink() or path.parent.is_symlink():
            continue
        try:
            row = read(path)
            completed.append((path.stat().st_mtime_ns, path, row[verdict]))
        except (OSError, ValueError, KeyError, TypeError):
            continue
    completed.sort(reverse=True)
    preserved = {path for _, path, _ in completed[:KEEP_RECORDS]}
    for category in (failure, unjudged):
        latest = next((path for _, path, outcome in completed if outcome == category), None)
        preserved.add(latest)
    for _, path, _ in completed[KEEP_RECORDS:]:
        if path in preserved:
            continue
        try:
            for item in path.parent.iterdir():
                if (item.is_file() and item.suffix in ('.gz', '.log', '.json')
                        and item.name not in (path.name, 'identity.json')):
                    item.unlink(missing_ok=True)
        except OSError as error:
            print(f'could not prune capture archive at {path.parent}: {error}', file=sys.stderr)


def device_command(command):
    if sys.platform == 'darwin':
        return ['caffeinate', '-d', '-i', '-u', *command]
    return command


def fixed_matrix_receipts(route):
    checkpoints = {row['name'] for row in route['checkpoints']}
    recipes = ('portable', 'apple-tile')
    sources = ('sdr', 'scene-linear')
    route_arms = {f'{recipe}-{source}' for recipe in recipes for source in sources}
    route_arms.update(f'portable-{source}-repeat' for source in sources)
    still_arms = {f'{recipe}-{light}-{source}' for recipe in recipes
                  for light in ('sun', 'night') for source in ('sdr', 'linear')}
    letterbox = {f'{recipe}-{format}' for recipe in recipes for format in ('bgra8', 'bgra8-srgb')}
    return {'apple_tile_m1': (route_arms | still_arms, len(route_arms) * len(checkpoints) + len(still_arms)),
            'apple_tile_m2': (letterbox, len(letterbox))}


def validate_pass(tree, report, *, fixed, proving, revision=None):
    """Validate the proof summary against the registry of the checked-out revision."""
    def inputs(path):
        return json.loads(git(tree, 'show', f'{revision}:{path}')) if revision else read(tree / path)

    native, *browser = inputs(REGISTRY)['baselines']
    if report.get('baselines') != [entry['id'] for entry in (native, *browser)]:
        raise ValueError('registered baseline receipts differ')
    if report.get('passed') is not True or report.get('error') or report.get('could_not_judge') \
            or report.get('incomplete_capture'):
        raise ValueError('contradictory passing verdict')
    if report.get('selection') != ('fixed' if fixed else None):
        raise ValueError('exact capture selection differs')
    matrices = [Path(script).stem for script in native['comparisons']]
    receipts = report['comparisons']
    if set(receipts) != {*matrices, *(entry['id'] for entry in browser)}:
        missing = {*matrices, *(entry['id'] for entry in browser)} - receipts.keys()
        raise ValueError(f'comparison inventory differs; missing {sorted(missing)}')
    fixed_receipts = fixed_matrix_receipts(inputs('examples/v1-game/routes/moving-v1.json')) if fixed else {}
    if fixed and set(matrices) != fixed_receipts.keys():
        raise ValueError('fixed native matrix inventory differs')
    for name in matrices:
        row = receipts[name]
        if row.get('passed') is not True or type(row.get('comparisons')) is not int or row['comparisons'] <= 0:
            raise ValueError(f'{name}: missing passing native comparisons')
        if fixed:
            arms, count = fixed_receipts[name]
            if (row.get('selection') != 'fixed' or row.get('arms') != sorted(arms)
                    or row['comparisons'] != count):
                raise ValueError(f'{name}: fixed arm or comparison count differs')
    wasm = report.get('wasm_artifact_hashes', {}).get('v1_game_bg.wasm')
    if proving and not (isinstance(wasm, str) and re.fullmatch('[a-f0-9]{64}', wasm)):
        raise ValueError('missing proving Wasm digest')
    for entry in browser:
        name = entry['id']
        row = receipts[name]
        if row.get('passed') is not True or row.get('records') != entry['records']:
            raise ValueError(f'{name}: missing registered Chrome comparisons')
        if proving and row.get('instantiated_wasm_sha256') != wasm:
            raise ValueError(f'{name}: instantiated Wasm differs from proving bundle')


def stop_verifier(loop, child):
    # Older verifiers also start capture wrappers in separate sessions, and some
    # wrappers kill their leaders first. Remember their groups before reparenting.
    result = subprocess.run(['ps', '-axo', 'pid=,ppid=,pgid='], capture_output=True, text=True)
    parents = {}
    for row in result.stdout.splitlines():
        pid, parent, group = map(int, row.split())
        parents.setdefault(parent, []).append((pid, group))
    descendants = [(child.pid, child.pid)]
    for pid, _ in descendants:
        descendants.extend(parents.get(pid, []))
    loop.kill_group(child)
    for group in dict.fromkeys(group for _, group in reversed(descendants)):
        if group != os.getpgrp():
            loop.stop_leftovers(group)


def legacy_capture_pids(checkout):
    """Pre-activation stage supervisors can create sessions of their own."""
    snapshot = subprocess.run(['/usr/sbin/lsof', '-nP', '-a', '-u', str(os.getuid()), '-d', 'cwd', '-Fpn'],
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, errors='replace')
    root = str(checkout.resolve())
    pids = set()
    pid = None
    for row in snapshot.stdout.splitlines():
        if row.startswith('p'):
            pid = int(row[1:])
        if row.startswith('n') and (row[1:] == root or row[1:].startswith(root + '/')):
            pids.add(pid)
    return pids


def capture_processes(session, checkout, legacy):
    """Find live members even if the verifier exited and its stages were reparented."""
    legacy_pids = legacy_capture_pids(checkout) if legacy and sys.platform == 'darwin' else set()
    snapshot = subprocess.check_output(['ps', '-axww', '-o', 'pid=,pgid=,stat=,args='], text=True,
                                       errors='replace')
    groups = set()
    launcher = False
    scratch = str(checkout.resolve() / 'tmp/baseline-guard') + '/'
    for row in snapshot.splitlines():
        fields = row.split(None, 3)
        if len(fields) < 3 or not fields[0].isdigit() or not fields[1].isdigit():
            continue
        pid, group = map(int, fields[:2])
        if fields[2].startswith('Z'):
            continue
        # LaunchServices starts this app outside the capture session. On
        # socket EOF it reaps its own Chrome group and removes its profile.
        if len(fields) == 4 and fields[3].startswith(scratch) and '/ThrumCapture.app/Contents/MacOS/Launcher' in fields[3]:
            launcher = True
        try:
            if pid in legacy_pids or os.getsid(pid) == session:
                groups.add(group)
        except ProcessLookupError:
            pass
    return groups, launcher


def drain_capture(child, checkout, *, legacy=False):
    """Reap session groups and wait for the detached browser supervisor before releasing capacity."""
    kill_at = time.monotonic() + 3
    while True:
        groups, launcher = capture_processes(child.pid, checkout, legacy)
        if not groups and not launcher:
            return
        signum = signal.SIGTERM if time.monotonic() < kill_at else signal.SIGKILL
        for group in groups:
            try:
                os.killpg(group, signum)
            except ProcessLookupError:
                pass
        time.sleep(0.1)


def capture_environment():
    return {**os.environ, 'ORCHESTRATE_CAPTURE_SESSION': '1'}


def capacity_descriptors(common, names=(WORKER_LOCK, 'chrome', 'gpu')):
    """Find held resource and ticket flocks to pass across a supervising process boundary."""
    required = []
    slots = []
    for name in names:
        queue = common / 'orchestrate' / 'locks' / name
        tickets = list(queue.glob(f'*-{os.getpid()}.hold'))
        if len(tickets) != 1:
            raise ValueError(f'capture supervisor could not find its {name} ticket')
        required.extend([common / f'orchestrate-{name}.lock', tickets[0]])
        slots.extend(queue.glob('slot-*.lock'))

    def inodes(paths):
        return {(st.st_dev, st.st_ino) for st in map(Path.stat, paths)}

    required_inodes = inodes(required)
    held_inodes = required_inodes | inodes(slots)
    descriptors = []
    found = set()
    for entry in os.listdir('/dev/fd'):
        fd = int(entry)
        if fd < 3:
            continue
        try:
            st = os.fstat(fd)
        except OSError:
            continue
        identity = (st.st_dev, st.st_ino)
        if identity in held_inodes:
            descriptors.append(fd)
            found.add(identity)
    if not required_inodes <= found:
        raise ValueError('capture supervisor could not inherit its resource locks')
    return descriptors


def run_verifier(tree, worker, loop, identity, stopping):
    revision = identity['revision']
    log = worker / 'verify.log'
    scratch = tree / 'tmp/baseline-guard'
    before = set(scratch.glob('verify-*/record.json'))
    progress = tree / 'scripts/capture_progress.py'
    legacy = not progress.is_file() or 'ORCHESTRATE_CAPTURE_SESSION' not in progress.read_text()
    with log.open('w') as stream:
        command = device_command([sys.executable, 'scripts/exact_baselines.py', 'verify', '--full'])
        with subprocess.Popen(command, cwd=tree, start_new_session=True,
                              env=capture_environment(),
                              pass_fds=capacity_descriptors(Path(identity['common'])),
                              stdout=stream, stderr=subprocess.STDOUT) as child:
            try:
                while child.poll() is None:
                    if stopping():
                        raise ValueError('exact verifier worker stopped')
                    if not loop.pid_alive(identity['scheduler_pid']):
                        raise ValueError('orchestrate flight ended while verifying')
                    time.sleep(POLL)
            finally:
                # The verifier owns additional groups while supervising children. Give it
                # SIGTERM first so those groups can stop before the worker releases capacity.
                if child.poll() is None:
                    stop_verifier(loop, child)
                drain_capture(child, tree, legacy=legacy and child.returncode != 0)
    records = sorted(set(scratch.glob('verify-*/record.json')) - before)
    if len(records) != 1:
        return 1, f'exact verifier exited {child.returncode} without one run record: {log.read_text()[-3000:]}'
    report = read(records[0])
    seconds = report.get('seconds')
    if (report.get('revision') != revision or type(seconds) not in (int, float)
            or not math.isfinite(seconds) or seconds < 0):
        return 1, f'exact verifier record has wrong revision or did not finish (exit {child.returncode})'
    # Keep the terminal report and compact receipts next to the scheduler attempts.
    for path in records[0].parent.iterdir():
        if path.is_file() and (path.suffix in ('.json', '.gz', '.log')):
            if path.name == 'record.json' or path.suffix in ('.gz', '.log') or path.name.endswith('-comparison.json'):
                (worker / path.name).write_bytes(path.read_bytes())
    condition = report.get('incomplete_capture')
    unjudged = child.returncode == 75 and report.get('passed') is False and (
        report.get('could_not_judge') is True and isinstance(condition, str) and bool(condition.strip())
        and report.get('error') == condition)
    if child.returncode == 0:
        try:
            fixed = (tree / 'scripts/exact_images_dispatch.py').is_file()
            verifier = (tree / 'scripts/exact_baselines.py').read_text()
            validate_pass(tree, report, fixed=fixed, proving=fixed or '--wasm-receipt' in verifier)
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
            return 1, f'invalid exact verifier passing record: {error}'
        return 0, 'exact verification passed'
    if unjudged:
        return 75, condition
    return 1, report.get('error') or f'exact verifier returned inconsistent verdict (exit {child.returncode})'


def verify_in_checkout(loop, root, worker, identity, stopping):
    from contextlib import ExitStack

    command = f"{CHECK} {identity['revision']} run {identity['run']}"
    settings = loop.lock_settings(root)
    with loop.held(WORKER_LOCK, root, what=command, settings=settings):
        if stopping() or not loop.pid_alive(identity['scheduler_pid']):
            raise ValueError('orchestrate flight ended before verification')
        tree = loop.main_check_tree(root, 'exact-images-worker', identity['revision'])
        git(tree, 'clean', '-ffdq')
        with ExitStack() as stack:
            # Match orchestrate's historical order for the two device locks.
            locks = [stack.enter_context(loop.held(name, tree, what=command, settings=settings))
                     for name in ('chrome', 'gpu')]
            if stopping() or not loop.pid_alive(identity['scheduler_pid']):
                raise ValueError('orchestrate flight ended while waiting for device capacity')
            try:
                code, detail = run_verifier(tree, worker, loop, identity, stopping)
                for use in locks:
                    use['exit'] = code
                return code, detail
            finally:
                # Do not keep successful bulk captures. The verifier retains the
                # latest failed and unjudged sources in its private checkout.
                git(tree, 'clean', '-ffdq')


def work(loop, path):
    identity = read(path / 'identity.json')
    root = Path(loop.repository_of(identity['common']))
    finished = threading.Event()
    holding = threading.Event()
    queued_thread = threading.Event()
    stopped = False

    def request_stop(_signum, _frame):
        nonlocal stopped
        stopped = True

    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, request_stop)

    def queue_handoff():
        while not finished.is_set() and not (path / 'handoff').exists():
            finished.wait(POLL)
        if finished.is_set():
            return
        with loop.held(RESULT_LOCK, root, what=f"{CHECK} result {identity['revision']} run {identity['run']}"):
            holding.set()
            finished.wait()
        queued_thread.set()

    handoff = threading.Thread(target=queue_handoff, daemon=True)
    handoff.start()
    try:
        # A confirmation waits until its predecessor's collector releases the
        # result lock. The initial worker progresses while its collector waits.
        if identity['run'] > 1:
            while not holding.wait(POLL):
                if stopped or not handoff.is_alive() or not loop.pid_alive(identity['scheduler_pid']):
                    raise ValueError('exact confirmation lost its FIFO handoff')
        code, detail = verify_in_checkout(loop, root, path, identity, lambda: stopped)
    except Exception as error:
        code, detail = 1, f'exact verifier worker: {error}'
    try:
        put(path / 'delivery.json', {**identity, 'exit': code, 'detail': detail})
    finally:
        finished.set()
        if holding.is_set():
            queued_thread.wait(ACK_TIMEOUT)
    return code


def main(source=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--worker', type=Path)
    args = parser.parse_args()
    try:
        loop = orchestrate()
        if args.worker:
            return work(loop, args.worker)
        return collect(loop, Path.cwd(), source if source is not None else Path(__file__).read_bytes())
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        print(f'exact image dispatch: {error}', file=sys.stderr)
        return 75


if __name__ == '__main__':
    raise SystemExit(main())
