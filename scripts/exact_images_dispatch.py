#!/usr/bin/env python3
"""Bridge orchestrate's timed attempts to a pinned, independently supervised verifier."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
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
            # This did not hand off. Keep the watchdog outcome unjudged instead of
            # supplying an apparent image failure from the scheduling layer.
            print(f"exact verifier {worker}: could not acknowledge its FIFO ticket", file=sys.stderr)
            return None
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
    (directory / 'dispatcher.py').write_bytes(source)
    first = directory / '1'
    if not first.exists():
        first = start_worker(directory, identity, 1, False)
    second = directory / '2'
    worker = second if second.exists() else first
    result = observe(loop, worker)
    if result is None:
        return 75
    print(json.dumps(result), flush=True)
    if worker == first and result['exit'] != 0:
        second = start_worker(directory, identity, 2, True)
        if not wait_for_ticket(loop, second):
            print(f"exact confirmation {second}: FIFO ticket could not be acknowledged", file=sys.stderr)
            return 75
        print(f"exact confirmation {second}: live FIFO ticket acknowledged", flush=True)
    return result['exit']


def device_command(command):
    if sys.platform == 'darwin':
        return ['caffeinate', '-d', '-i', '-u', *command]
    return command


def run_verifier(tree, worker, loop, identity):
    revision = identity['revision']
    log = worker / 'verify.log'
    scratch = tree / 'tmp/baseline-guard'
    before = set(scratch.glob('verify-*/record.json'))
    with log.open('w') as stream:
        command = device_command([sys.executable, 'scripts/exact_baselines.py', 'verify', '--full'])
        with subprocess.Popen(command, cwd=tree, start_new_session=True,
                              stdout=stream, stderr=subprocess.STDOUT) as child:
            try:
                while child.poll() is None:
                    if not loop.pid_alive(identity['scheduler_pid']):
                        raise ValueError('orchestrate flight ended while verifying')
                    time.sleep(POLL)
            finally:
                # The verifier owns additional groups while supervising children. Give it
                # SIGTERM first so those groups can stop before the worker releases capacity.
                if child.poll() is None:
                    loop.kill_group(child)
    records = sorted(set(scratch.glob('verify-*/record.json')) - before)
    if len(records) != 1:
        return 1, f'exact verifier exited {child.returncode} without one run record: {log.read_text()[-3000:]}'
    report = read(records[0])
    if report.get('revision') != revision or 'seconds' not in report:
        return 1, f'exact verifier record has wrong revision or did not finish (exit {child.returncode})'
    # Keep the terminal report and compact receipts next to the scheduler attempts.
    for path in records[0].parent.iterdir():
        if path.is_file() and (path.suffix in ('.json', '.gz', '.log')):
            if path.name == 'record.json' or path.suffix in ('.gz', '.log') or path.name.endswith('-comparison.json'):
                (worker / path.name).write_bytes(path.read_bytes())
    passed = child.returncode == 0 and report.get('passed') is True
    unjudged = child.returncode == 75 and report.get('passed') is False and (
        report.get('could_not_judge') is True and bool(report.get('incomplete_capture')))
    if passed:
        return 0, 'exact verification passed'
    if unjudged:
        return 75, report['incomplete_capture']
    return 1, report.get('error') or f'exact verifier returned inconsistent verdict (exit {child.returncode})'


def verify_in_checkout(loop, root, worker, identity):
    from contextlib import ExitStack

    command = f"{CHECK} {identity['revision']} run {identity['run']}"
    settings = loop.lock_settings(root)
    with loop.held(WORKER_LOCK, root, what=command, settings=settings):
        if not loop.pid_alive(identity['scheduler_pid']):
            raise ValueError('orchestrate flight ended before verification')
        tree = loop.main_check_tree(root, 'exact-images-worker', identity['revision'])
        git(tree, 'clean', '-ffdq')
        with ExitStack() as stack:
            # Match orchestrate's historical order for the two device locks.
            locks = [stack.enter_context(loop.held(name, tree, what=command, settings=settings))
                     for name in ('chrome', 'gpu')]
            if not loop.pid_alive(identity['scheduler_pid']):
                raise ValueError('orchestrate flight ended while waiting for device capacity')
            try:
                code, detail = run_verifier(tree, worker, loop, identity)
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
                if not handoff.is_alive() or not loop.pid_alive(identity['scheduler_pid']):
                    raise ValueError('exact confirmation lost its FIFO handoff')
        code, detail = verify_in_checkout(loop, root, path, identity)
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
