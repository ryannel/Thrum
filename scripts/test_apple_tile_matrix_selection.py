"""Exercise both native matrix entry points and fixed supervision with CPU fixtures."""
import argparse
from contextlib import ExitStack, suppress
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import MagicMock, patch

import apple_tile_m0 as common
import apple_tile_m1 as m1
import apple_tile_m2 as m2
import capture_progress
import capture_v1_runtime as capture
from capture_result import CaptureUnjudged
from t2_writer_probe import package

RECIPES = ('portable', 'apple-tile')
CHECKPOINTS = ('start', 'mirror-light')
IDENTITY = {'submission': 3, 'exposure_gpu_words': [0] * 8}
REGISTERED_ORIGIN = json.loads(common.ROUTE.read_text())['origin_tick']
ROUTE = {'origin_tick': REGISTERED_ORIGIN, 'keys': [{'tick': 2}], 'checkpoints': [{'name': name} for name in CHECKPOINTS],
         'render_extent': [2, 2], 'overlay': 'fixture'}


def route_receipt(recipe):
    return {'backend': 'Metal', 'draw_probe_enabled': True,
            'recipe': 'Ok(Portable)' if recipe == 'portable' else 'Ok(AppleTile)'}


class MatrixFixture:
    def __init__(self, root):
        self.root = root
        self.route = root / 'route.json'
        self.baseline = root / 'baseline'
        self.binary = root / 'engine'
        common.save(self.route, ROUTE)
        self.binary.write_bytes(b'fixture')
        for folder in ('sdr-1', 'scene-linear-1', 'letterbox-bgra8-1', 'letterbox-bgra8-srgb-1'):
            path = self.baseline / folder
            path.mkdir(parents=True)
            for name in CHECKPOINTS:
                common.save(path / f'{name}.identity.json', IDENTITY)

    def run(self, owner, selection=None, **overrides):
        output = self.root / 'output'
        args = argparse.Namespace(binary=self.binary, store=self.root, output=output)
        if selection is not None:
            args.selection = selection
        with patch.multiple(owner, ROUTE=self.route, BASELINE=self.baseline,
                            validate_store=lambda *_: None, **overrides), patch.dict(os.environ):
            original_recipe = os.environ.get('THRUM_RECIPE')
            code = owner.run(args)
            if os.environ.get('THRUM_RECIPE') != original_recipe:
                raise AssertionError('matrix failed to restore the caller’s recipe')
        return code, json.loads((output / 'manifest.json').read_text())

    def checkpoints(self, directory, source, *, fault=None, has_surface=False):
        directory.mkdir(parents=True)
        for name in CHECKPOINTS:
            if fault == 'missing' and name == 'mirror-light':
                continue
            identity = dict(IDENTITY, submission=9) if fault == 'identity' else IDENTITY
            common.save(directory / f'{name}.identity.json', identity)
            suffix = 'rgba8' if source == 'sdr' else 'rgba16f'
            (directory / f'{name}.{suffix}').write_bytes(bytes(16 if source == 'sdr' else 32))
            if has_surface:
                pixels = bytearray(1000 * 800 * 4)
                if fault == 'bytes':
                    pixels[-1] = 7
                (directory / f'{name}.surface-bgra8').write_bytes(pixels)
            elif fault == 'bytes':
                path = directory / f'{name}.{suffix}'
                pixels = path.read_bytes()
                path.write_bytes(pixels[:-1] + b'\x07')


def expected_m1():
    events = []
    for recipe, repeat in [('portable', ''), ('apple-tile', ''), ('portable', '-repeat')]:
        for source, encoding, baseline, suffix in [('sdr', 'rgba8', 'sdr-1', 'png'),
                                                   ('scene-linear', 'rgba16f', 'scene-linear-1', 'rgba16f.gz')]:
            name = f'{recipe}-{source}{repeat}'
            events.append(('fixed', 'native', recipe, name, source, None))
            events.extend(('fixed', 'compare', f'{name}-{key}', f'{name}/checkpoints/{key}.{encoding}',
                           f'{baseline}/{key}.{suffix}', encoding, [2, 2]) for key in CHECKPOINTS)
    for recipe in RECIPES:
        for sun, params in [('sun', 'showcase-sunset-clear-sun'), ('night', 'showcase-night-upslope')]:
            for source, encoding, suffix in [('sdr', 'rgba8', 'png'), ('linear', 'rgba16f', 'rgba16f.gz')]:
                name = f'{recipe}-{sun}-{source}'
                options = {'mode': 'still', 'params': common.ROOT / f'examples/v1-game/params/{params}.params.json'}
                if source == 'linear':
                    options['source'] = 'scene-linear'
                events.extend([('fixed', 't2', recipe, name, options),
                               ('fixed', 'finish', name, False),
                               ('fixed', 'compare', name, f'{name}/checkpoint-0.{encoding}',
                                f'{sun}-{source}/checkpoint-0.{suffix}', encoding, [1920, 1080])])
        events.extend(expected_motion(recipe, ('variants', 'route')))
    return events


def expected_m2():
    events = []
    for recipe in RECIPES:
        for format in ('bgra8', 'bgra8-srgb'):
            name = f'{recipe}-{format}'
            events.extend([('fixed', 'native', recipe, name, 'sdr',
                            {'THRUM_CAPTURE_SURFACE_FORMAT': format, 'THRUM_CAPTURE_SURFACE_EXTENT': '1000x800'}),
                           ('fixed', 'compare', f'{name}-mirror-light', f'{name}/checkpoints/mirror-light.surface-bgra8',
                            f'letterbox-{format}-1/mirror-light.surface-bgra8.gz', 'bgra8', [1000, 800])])
        events.extend(expected_motion(recipe, ('render-stall', 'route')))
    return events


def expected_motion(recipe, cases):
    events = []
    for case in cases:
        name = f'{recipe}-{case}-motion'
        options = {'mode': 'realtime', 'case': case, 'admission': 'wait'}
        if case == 'route':
            options['route'] = (f'{recipe}-runtime-route.json', dict(ROUTE, render_extent=[1920, 1080]))
        events.extend([('realtime', 't2', recipe, name, options), ('realtime', 'finish', name, True)])
    return events


class MatrixSelection(unittest.TestCase):
    def setUp(self):
        # A capture asks for 16 GiB free. These write a few kilobytes, whatever the disk has left.
        self.enterContext(patch.object(shutil, 'disk_usage', return_value=SimpleNamespace(free=32 * 1024**3)))

    def record_arms(self, owner, selection, *, incomplete=False, mismatch=False):
        with tempfile.TemporaryDirectory() as temporary:
            fixtures = MatrixFixture(Path(temporary))
            events = []
            t2_arms = {}

            def native(args, directory, name, route, source='sdr', extra=None):
                self.assertEqual(route, ROUTE)
                recipe = os.environ['THRUM_RECIPE']
                events.append(('fixed', 'native', recipe, name, source, extra))
                fixtures.checkpoints(directory / name / 'checkpoints', source)
                return {'header': route_receipt(recipe)}

            def t2(args, directory, name, options):
                selected = dict(options)
                path = selected.get('route')
                if path is not None:
                    selected['route'] = (path.name, json.loads(path.read_text()))
                arm = 'realtime' if options['mode'] == 'realtime' else 'fixed'
                events.append((arm, 't2', os.environ['THRUM_RECIPE'], name, selected))
                t2_arms[name] = arm
                if incomplete and name == 'portable-render-stall-motion':
                    raise CaptureUnjudged(f'{name}: ring_omissions: 1')
                return {}

            def finish(path, viewing=False):
                events.append((t2_arms[path.name], 'finish', path.name, viewing))
                return {'complete': True}

            def compare(directory, candidate, reference, encoding, extent, name):
                events.append(('fixed', 'compare', name, candidate.relative_to(directory).as_posix(),
                               reference.relative_to(fixtures.baseline).as_posix(), encoding, extent))
                if mismatch and name == 'apple-tile-bgra8-mirror-light':
                    raise ValueError(f'exact retained comparison failed: {name}')
                return {'equal': True}

            code, report = fixtures.run(owner, selection, run_native=native, run_t2=t2,
                                        finish_t2=finish, retained_comparison=compare)
            return code, report, events

    def test_arm_inventory(self):
        for owner, baseline in [(m1, expected_m1()), (m2, expected_m2())]:
            for selection in (None, 'all', 'fixed', 'realtime'):
                with self.subTest(matrix=owner.__name__, selection=selection):
                    code, report, events = self.record_arms(owner, selection)
                    self.assertEqual(code, 0, report)
                    self.assertEqual(events, [event for event in baseline
                                             if selection in (None, 'all', event[0])])
        baseline = expected_m2()
        for incomplete, code, stop in [(True, 75, ('t2', 'portable', 'portable-render-stall-motion')),
                                       (False, 1, ('compare', 'apple-tile-bgra8-mirror-light'))]:
            with self.subTest(incomplete=incomplete):
                actual, report, events = self.record_arms(m2, None, incomplete=incomplete, mismatch=True)
                self.assertEqual(actual, code)
                index = next(i for i, event in enumerate(baseline) if event[1:1 + len(stop)] == stop)
                self.assertEqual(events, baseline[:index + 1])
                self.assertEqual(report.get('could_not_judge', False), incomplete)
                self.assertIn(stop[-1], report['failures'][0])
                if incomplete:
                    self.assertIn('ring_omissions: 1', report['incomplete_capture'])

    def test_completion_and_refusals(self):
        for owner in (m1, m2):
            for fault in (None, 'bytes', 'identity', 'missing', 'crash', 'stalled', 't2-stalled', 'realtime-incomplete'):
                if owner is m2 and fault == 't2-stalled':
                    continue  # M2 fixed arms use the native route child only.
                with self.subTest(matrix=owner.__name__, fault=fault), tempfile.TemporaryDirectory() as temporary:
                    self.check_fixed_matrix(owner, MatrixFixture(Path(temporary)), fault)
        for mode in ('still', 'fixed', 'realtime'):
            for fault in (None, 'stalled', 'crash'):
                with self.subTest(engine_mode=mode, fault=fault), tempfile.TemporaryDirectory() as temporary:
                    self.check_engine_child(Path(temporary), mode, fault)

    def test_route_sigterm_after_readiness(self):
        self.check_fixed_cancellation('route', signal.SIGTERM)

    def test_still_sigterm_after_readiness(self):
        self.check_fixed_cancellation('still', signal.SIGTERM)

    def test_still_sigint_after_readiness(self):
        self.check_fixed_cancellation('still', signal.SIGINT)

    def test_driver_exit_before_readiness_reports_diagnostic(self):
        self.check_fixed_cancellation('route', None)

    def check_fixed_matrix(self, owner, fixtures, fault):
        # Keep the real route receipt validator, identity checks and byte comparator.
        if owner is m1:
            for name in CHECKPOINTS:
                package(bytes(16), fixtures.baseline / 'sdr-1' / f'{name}.png', 2, 2)
                (fixtures.baseline / 'scene-linear-1' / f'{name}.rgba16f.gz').write_bytes(gzip.compress(bytes(32)))
        else:
            for format in ('bgra8', 'bgra8-srgb'):
                path = fixtures.baseline / f'letterbox-{format}-1' / 'mirror-light.surface-bgra8.gz'
                path.write_bytes(gzip.compress(bytes(1000 * 800 * 4)))
        clock = 0
        elapsed = []
        jobs = []

        def child(command, *, env, start_new_session, **options):
            nonlocal clock
            self.assertTrue(start_new_session)
            is_route = 'THRUM_CAPTURE_SCENE' in env
            if is_route:
                self.assertNotIn('THRUM_CAPTURE_RUNTIME', env)
                output = Path(env['THRUM_CAPTURE_SCENE'])
                output.mkdir()
                route_log = output / 'route.jsonl'
                route_log.write_text(json.dumps(route_receipt(env['THRUM_RECIPE'])) + '\n')
                log = output / 'route-progress.txt'
                rows = iter(range(1, REGISTERED_ORIGIN + 3))
                fault_here = fault if not jobs and fault != 't2-stalled' else None
                interval = .85
            else:
                self.assertIn('--defer', command)
                self.assertEqual(command[command.index('--mode') + 1], 'still')
                self.assertNotIn('--admission', command)
                output = Path(command[command.index('--output') + 1])
                output.mkdir()
                log = output / 'frames.zst'
                rows = iter(range(3))
                fault_here = fault if fault == 't2-stalled' else None
                interval = 85
            process = MagicMock(pid=9001)
            jobs.append(process)
            process.__enter__.return_value = process
            start = clock

            def wait(timeout):
                nonlocal clock
                clock += interval
                if fault_here == 'crash':
                    return 7
                if fault_here in ('stalled', 't2-stalled') and log.exists():
                    clock += 180
                    raise subprocess.TimeoutExpired(command, timeout)
                index = next(rows, None)
                if index is not None:
                    with log.open('a') as stream:
                        stream.write(f'{index}\n')
                    if is_route and index >= REGISTERED_ORIGIN:
                        with route_log.open('a') as stream:
                            stream.write(json.dumps({'tick': index}) + '\n')
                    raise subprocess.TimeoutExpired(command, timeout)
                elapsed.append((is_route, clock - start))
                if is_route:
                    fixtures.checkpoints(output / 'checkpoints', env['THRUM_CAPTURE_SOURCE'], fault=fault_here,
                                         has_surface=owner is m2)
                else:
                    common.save(output / 'manifest.json', {'capture_complete': True})
                return 0

            process.wait.side_effect = wait
            return process

        def realtime(command, **options):
            self.assertEqual(options['timeout'], 180)
            self.assertEqual(command[command.index('--admission') + 1], 'wait')
            self.assertEqual(command[command.index('--mode') + 1], 'realtime')
            output = Path(command[command.index('--output') + 1])
            output.mkdir()
            common.save(output / 'manifest.json', {'capture_complete': False, 'could_not_judge': True,
                                                    'incomplete_conditions': 'ring_omissions: 1'})
            return subprocess.CompletedProcess(command, 75)

        def compare(directory, candidate, reference, encoding, extent, name):
            if reference.parent.name in ('sun-sdr', 'sun-linear', 'night-sdr', 'night-linear'):
                return {'equal': True}  # Inventory covers the full-size still comparator inputs.
            return retained_compare(directory, candidate, reference, encoding, extent, name)

        retained_compare = m1.retained_comparison
        selection = None if fault == 'realtime-incomplete' else 'fixed'
        original_run = subprocess.run

        def child_or_bookkeeping(command, **options):
            return original_run(command, **options) if command[0] == 'git' else realtime(command, **options)

        original_popen = subprocess.Popen

        def route_or_bookkeeping(command, **options):
            return original_popen(command, **options) if command[0] == 'git' else child(command, **options)

        with patch.object(capture_progress.time, 'monotonic', side_effect=lambda: clock), \
                patch.object(subprocess, 'Popen', side_effect=route_or_bookkeeping), \
                patch.object(subprocess, 'run', side_effect=child_or_bookkeeping) as run, \
                patch.object(capture_progress.os, 'killpg') as killpg, patch.object(m1, 'ROOT', fixtures.root):
            code, report = fixtures.run(owner, selection, finish_t2=lambda *_: {'complete': True},
                                        retained_comparison=compare)

        if fault is None:
            self.assertEqual(code, 0, report)
            self.assertEqual(len(report['comparisons']), 20 if owner is m1 else 4)
            self.assertTrue(all(seconds > (120 if is_route else 180) for is_route, seconds in elapsed))
            self.assertEqual(len(elapsed), 14 if owner is m1 else 4)
            self.assertGreater((REGISTERED_ORIGIN - 1) * .85, 120)
            for capture_run in report['runs'].values():
                if 'samples' in capture_run:
                    self.assertEqual([row['tick'] for row in capture_run['samples']],
                                     list(range(REGISTERED_ORIGIN, REGISTERED_ORIGIN + 3)))
        elif fault == 'realtime-incomplete':
            self.assertEqual(code, 75, report)
            self.assertIn('ring_omissions: 1', report['incomplete_capture'])
        else:
            self.assertEqual(code, 1, report)
            self.assertFalse(report.get('could_not_judge', False))
            expected = {'bytes': 'exact retained comparison failed', 'identity': 'identity',
                        'missing': 'omitted checkpoint mirror-light', 'crash': 'failed with exit 7',
                        'stalled': 'last completed step: completed fixed route ticks (',
                        't2-stalled': 'last completed step: encoded frame spool ('}
            self.assertIn(expected[fault], report['failures'][0])
        if selection == 'fixed':
            self.assertTrue(all(call.args[0][0] == 'git' for call in run.call_args_list))
        if fault in ('stalled', 't2-stalled', 'crash'):
            killpg.assert_called_once_with(9001, signal.SIGKILL)
        else:
            killpg.assert_not_called()
        for job in jobs:
            job.__exit__.assert_called_once()

    def wait_for_capture_event(self, root, driver, name):
        event = root / name
        while not event.is_file():
            code = driver.poll()
            if code is not None:
                # A child can publish the event between the file check and poll.
                if event.is_file():
                    break
                diagnostic = (root / 'driver.log').read_text()
                capture_log = root / 'capture.log'
                if capture_log.is_file():
                    diagnostic += capture_log.read_text()
                self.fail(f'driver exited {code} before worker {name}:\n{diagnostic}')
            time.sleep(.01)
        return json.loads(event.read_text())

    def check_fixed_cancellation(self, arm, cancellation):
        # Model the lock runner: signal the matrix's group, including when a
        # fixed child has descendants in a separate group.
        worker = """
import json, os, signal, sys
from pathlib import Path
root = Path(os.environ['FIXED_CAPTURE_FIXTURE'])
pids = [os.getppid(), os.getpid()]

def publish(name):
    event = root / name
    temporary = event.with_suffix('.partial')
    temporary.write_text(json.dumps(pids))
    temporary.replace(event)

publish('started')
if sys.stdin.buffer.read(1) != b'R':
    sys.exit('fixture worker failed before readiness')
publish('ready')
while True:
    signal.pause()
"""
        child = f"""#!{sys.executable}
import subprocess, sys
raise SystemExit(subprocess.call([sys.executable, '-c', {worker!r}]))
"""
        driver = """
import argparse, os, shutil, signal, sys
from pathlib import Path
import apple_tile_m0 as native
shutil.disk_usage = lambda _: argparse.Namespace(free=32 * 1024**3)
# A shell starts a background command with SIGINT ignored, and `./dev check &` hands that down.
signal.signal(signal.SIGINT, signal.default_int_handler)
root = Path(os.environ['FIXED_CAPTURE_FIXTURE'])
native.ROOT = root
args = argparse.Namespace(binary=root / 'engine', store=root)
if sys.argv[1] == 'route':
    native.run_native(args, root, 'capture', {'overlay': 'proof'})
else:
    native.run_t2(args, root, 'capture', {'mode': 'still'})
"""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            binary = root / 'engine'
            binary.symlink_to(Path(__file__).with_name('child_fixture_exec.sh').resolve())
            (root / 'engine.body').write_text(child)
            wrapper = root / 'scripts' / 'capture_v1_runtime.py'
            wrapper.parent.mkdir()
            wrapper.write_text(child)
            environment = dict(os.environ, PYTHONPATH=str(common.ROOT / 'scripts'), FIXED_CAPTURE_FIXTURE=str(root))
            with (root / 'driver.log').open('w') as log, subprocess.Popen(
                [sys.executable, '-c', driver, arm], env=environment, start_new_session=True,
                stdin=subprocess.PIPE, stdout=log, stderr=log, bufsize=0,
            ) as process:
                self.exercise_capture_cancellation(root, process, cancellation)

    def exercise_capture_cancellation(self, root, driver, cancellation):
        child_group = None
        try:
            child, worker = self.wait_for_capture_event(root, driver, 'started')
            self.assertEqual(os.getpgid(child), child)
            child_group = child
            self.assertEqual(os.getpgid(worker), child_group)
            self.assertFalse((root / 'ready').exists())

            if cancellation is None:
                driver.stdin.close()
                with self.assertRaisesRegex(
                    AssertionError, r'(?s)driver exited 1 before worker ready:.*fixture worker failed before readiness',
                ):
                    self.wait_for_capture_event(root, driver, 'ready')
            else:
                with suppress(BrokenPipeError):
                    # If the driver exited during startup, the event wait
                    # reports its diagnostic.
                    driver.stdin.write(b'R')
                self.assertEqual(self.wait_for_capture_event(root, driver, 'ready'), [child, worker])
                os.killpg(driver.pid, cancellation)
                self.assertIn(driver.wait(), (-cancellation, 128 + cancellation))

            rows = subprocess.check_output(
                ['ps', '-A', '-o', 'pid=,stat='], encoding='utf-8', errors='replace').splitlines()
            states = {int(pid): state for pid, state in (row.split() for row in rows)}
            survivors = {pid: states[pid] for pid in (child, worker)
                         if pid in states and not states[pid].startswith('Z')}
            self.assertEqual(survivors, {})
        except BaseException:
            # On failure, let a live driver clean up even if startup never
            # reported the detached child's group.
            if driver.poll() is None:
                try:
                    os.killpg(driver.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                driver.wait()
            if child_group is not None:
                try:
                    os.killpg(child_group, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            raise

    def check_engine_child(self, root, mode, fault):
        binary = (root / 'engine').resolve()
        binary.write_bytes(b'fixture')
        output = root / 'capture'
        args = argparse.Namespace(output=output, finalize=False, source='sdr', binary=binary, store=None,
                                  case='pan', mode=mode, extent=[2, 2],
                                  params=capture.ROOT / 'examples/v1-game/params/showcase-noon.params.json',
                                  profile=False, defer=True, verify_only=True)
        clock = 0
        spins = 0
        engine = MagicMock(pid=9002, returncode=None)
        samples = [bytes([index]) * 16 for index in range(1, 5)]
        spool = output / 'frames.rgba'

        def wait4(pid, _flags):
            nonlocal spins
            self.assertEqual(pid, engine.pid)
            spins += 1
            if spins == 1:
                (output / 'measurement-ready.txt').write_text('ready\n')
            if fault == 'crash':
                return pid, 7 << 8, usage
            if fault == 'stalled' or spins < 5:
                if fault is None:
                    # Grow a real spool file; the actual source validator still checks its byte count.
                    with spool.open('ab') as stream:
                        stream.write(samples[spins - 1])
                return 0, 0, None
            opportunities = [{'submitted': True, 'submission_id': i, 'scenario_ns': i} for i in range(1, 5)]
            images = [{'submission_id': i, 'submit_ns': i, 'map_observed_ns': i + 1} for i in range(1, 5)]
            common.save(output / 'runtime.json', {'complete': True, 'backend': 'Metal', 'recipe': 'Portable',
                        'enabled_features': '', 'pixel_source': 'Sdr', 'scenario': 'pan', 'extent': [2, 2],
                        'opportunities': opportunities, 'images': images, 'interval_complete': True,
                        'ring_omissions': 0, 'writer_omissions': 0, 'spool_encoding': 'Raw',
                        'writer_result': {'Ok': {'bytes': 64, 'encoded_bytes': 64,
                            'frame_sha256': [hashlib.sha256(sample).hexdigest() for sample in samples]}}})
            return pid, 0, usage

        def start(command, **options):
            self.assertEqual(command, [str(binary)])
            self.assertEqual(options['env']['THRUM_CAPTURE_ADMISSION'], 'omit')
            return engine

        def sleep(_seconds):
            nonlocal clock
            clock += 40

        usage = argparse.Namespace(**dict.fromkeys(('ru_maxrss', 'ru_utime', 'ru_stime', 'ru_inblock',
                                                    'ru_oublock', 'ru_nvcsw', 'ru_nivcsw'), 0))
        engine.poll.side_effect = lambda: engine.returncode
        with ExitStack() as stack:
            stack.enter_context(patch.object(capture, 'console_observation', return_value=({'locked': False}, '')))
            stack.enter_context(patch.object(capture, 'permission_observation', return_value={'denied': True, 'error': None}))
            stack.enter_context(patch.object(capture, 'LoadRecord')).return_value.finish.return_value = {}
            stack.enter_context(patch.dict(os.environ, THRUM_CAPTURE_ENCODING='raw'))
            stack.enter_context(patch.object(capture.fcntl, 'fcntl'))
            stack.enter_context(patch.object(capture.os, 'wait4', side_effect=wait4))
            stack.enter_context(patch.object(capture.time, 'sleep', side_effect=sleep))
            stack.enter_context(patch.object(capture.time, 'monotonic', side_effect=lambda: clock))
            original = subprocess.Popen
            stack.enter_context(patch.object(subprocess, 'Popen', side_effect=lambda command, **options:
                                start(command, **options) if command == [str(binary)] else original(command, **options)))
            if mode != 'realtime' and fault is None:
                capture.run(args)
                self.assertGreater(clock, 90)
                engine.kill.assert_not_called()
                report = common.finish_t2(output)
                self.assertEqual(report['images'], len(samples))
                self.assertEqual((output / 'checkpoint-0.rgba8').read_bytes(), samples[0])
                self.assertEqual((output / 'checkpoint-3.rgba8').read_bytes(), samples[3])
            else:
                with self.assertRaises(SystemExit) as exited:
                    capture.run(args)
                if fault == 'crash':
                    self.assertIn('game failed: exit 7', exited.exception.code)
                    engine.kill.assert_not_called()
                else:
                    message = ('engine capture process deadline' if mode == 'realtime'
                               else 'last completed step: engine preparation')
                    self.assertIn(message, exited.exception.code)
                    engine.kill.assert_called_once()
                    engine.wait.assert_called_once()
