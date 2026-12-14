#!/usr/bin/env python3
"""Exercise the reference guard in Git repositories, retention and exact Chrome modes."""
import contextlib
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
import time
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import exact_baselines as guard
from exact_baselines_native import run_matrix
from apple_tile_m1_compare_browser import IDENTITY, compare, compare_digest


class RepositoryCase(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.git('init', '-b', 'main')
        for path, data in {'.gitignore': '/tmp/\n', 'refs/image': 'pixels',
                           'scripts/compare_v1_pixels.py': 'equal',
                           'scripts/exact_baselines.py': 'verifier',
                           'docs/plans/ARCHITECTURE.md': '# Exact baselines\n## Refresh allowed\n'}.items():
            target = self.root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(data)
        (self.root / '.config').mkdir()
        self.entry = {'id': 'fixture', 'owner': 'OWNER', 'reference': 'refs/',
                      'candidate': 'fresh', 'comparison_files': ['scripts/compare_v1_pixels.py',
                                                                'scripts/exact_baselines.py'],
                      'refresh': {'anchor': 'exact-baselines', 'module': 'OWNER', 'milestone': 'M1'}}
        self.data = {'baselines': [self.entry], 'retired': [], 'covered_paths': ['scripts/']}
        self.write_registry()
        self.commit('seed')
        self.repin()
        self.commit('initial pin')
        remote = self.root / 'tmp/remote.git'
        remote.parent.mkdir()
        self.git('init', '--bare', str(remote))
        self.git('remote', 'add', 'origin', str(remote))
        self.git('push', '-u', 'origin', 'main')
        self.base = self.git('rev-parse', 'HEAD')

    def git(self, *args):
        env = dict(os.environ, GIT_AUTHOR_NAME='Guard Test', GIT_AUTHOR_EMAIL='test@example.invalid',
                   GIT_COMMITTER_NAME='Guard Test', GIT_COMMITTER_EMAIL='test@example.invalid',
                   GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull)
        return subprocess.check_output(['git', *args], cwd=self.root, stderr=subprocess.STDOUT,
                                       env=env).decode().strip()

    def commit(self, message):
        self.git('add', '.')
        self.git('commit', '--allow-empty', '-m', message)

    def write_registry(self):
        guard.save(self.root / guard.REGISTRY, self.data)

    def repin(self):
        for entry in self.data['baselines']:
            entry['pin'] = guard.pin(entry, guard.tree(self.root, 'HEAD'))
        self.write_registry()

    def refresh(self):
        for entry in self.data['baselines']:
            entry['refresh'] = {'anchor': 'refresh-allowed', 'module': 'OWNER', 'milestone': 'M2'}
        self.repin()
        self.commit('record refresh')

    def refuses(self, *details, identity='fixture'):
        with self.assertRaises(ValueError) as caught, contextlib.redirect_stdout(io.StringIO()):
            guard.guard(self.root)
        for detail in (identity, 'OWNER', 'rule 1', *details):
            self.assertIn(detail, str(caught.exception))
        self.assertEqual(self.git('rev-parse', 'refs/remotes/origin/main'), self.base)

    def passes(self):
        with contextlib.redirect_stdout(io.StringIO()):
            guard.guard(self.root)


class GuardTests(RepositoryCase):
    def test_initial_and_unrelated_change_pass(self):
        self.passes()
        (self.root / 'unrelated').write_text('allowed')
        self.commit('unrelated')
        self.passes()

    def test_changed_added_removed_and_comparison_files_refused(self):
        for path, operation in [('refs/image', 'change'), ('refs/new', 'add'),
                                ('refs/image', 'remove'), ('scripts/compare_v1_pixels.py', 'change'),
                                ('scripts/exact_baselines.py', 'change')]:
            with self.subTest(path=path, operation=operation):
                self.git('reset', '--hard', self.base)
                target = self.root / path
                if operation == 'remove':
                    target.unlink()
                    # Keep a second reference so a missing whole reference is not the only failure.
                    (self.root / 'refs/other').write_text('other')
                else:
                    target.write_text('changed')
                self.commit('mutant')
                self.refuses(path)

    def test_uncommitted_and_staged_protected_changes_refused(self):
        for path in ['refs/image', 'scripts/exact_baselines.py', guard.REGISTRY]:
            (self.root / path).write_text('dirty')
            self.refuses(path, 'uncommitted')
            self.git('add', path)
            self.refuses(path, 'uncommitted')
            self.git('reset', '--hard', self.base)

    def test_changed_pin_requires_changed_refresh(self):
        (self.root / 'refs/image').write_text('new pixels')
        self.commit('changed reference')
        self.repin()
        self.commit('pin only')
        self.refuses('refresh')
        self.refresh()
        self.passes()

    def test_missing_anchor_refused(self):
        self.entry['refresh']['anchor'] = 'not-a-ruling'
        self.write_registry()
        self.commit('invalid ruling')
        self.refuses('anchor')

    def test_missing_main_fails_closed(self):
        self.git('update-ref', '-d', 'refs/remotes/origin/main')
        with self.assertRaises(subprocess.CalledProcessError):
            guard.guard(self.root)


class RegisteredSetTests(RepositoryCase):
    def test_removal_without_retirement_refused(self):
        other = dict(self.entry, id='other')
        self.data['baselines'].append(other)
        self.commit('before addition')
        self.repin()
        self.write_registry()
        self.commit('two registered')
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        self.base = self.git('rev-parse', 'HEAD')
        self.data['baselines'].remove(self.entry)
        self.write_registry()
        self.commit('remove only fixture')
        self.refuses('fixture', 'neither registered nor retired')

    def test_definition_change_requires_pin_and_refresh(self):
        self.entry['candidate'] = 'different'
        self.write_registry()
        self.commit('redefined')
        self.refuses('definition.candidate')
        self.refresh()
        self.passes()

    def test_new_baseline_requires_refresh(self):
        self.entry['id'] = 'new-baseline'
        self.data['retired'] = [dict(id='fixture', owner='OWNER', refresh=self.entry['refresh'])]
        del self.entry['refresh']
        self.commit('before addition')
        self.repin()
        self.commit('new without refresh')
        self.refuses('refresh', identity='new-baseline')
        self.refresh()
        self.passes()

    def test_retirement_requires_existing_anchor(self):
        self.data['baselines'] = []
        retired = {'id': 'fixture', 'owner': 'OWNER',
                   'refresh': {'anchor': 'missing', 'module': 'OWNER', 'milestone': 'M2'}}
        self.data['retired'] = [retired]
        self.write_registry()
        self.commit('invalid retirement')
        self.refuses('anchor')
        retired['refresh']['anchor'] = 'refresh-allowed'
        self.write_registry()
        self.commit('valid retirement')
        self.passes()

    def test_working_registry_cannot_hide_committed_removal(self):
        self.data['baselines'] = []
        self.write_registry()
        self.commit('remove')
        self.data['baselines'] = [self.entry]
        self.write_registry()
        self.refuses('neither registered nor retired')


class ScratchTests(unittest.TestCase):
    def test_bounds_and_preserves_latest_failure_and_in_progress(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            scratch = root / guard.SCRATCH
            for i in range(60):
                run = scratch / f'verify-{i:03}'
                run.mkdir(parents=True)
                guard.save(run / 'record.json', {'passed': i % 2 == 0, 'seconds': 1, 'error': 'failed'})
                (run / 'capture').mkdir()
                (run / 'capture/pixels').write_text('pixels')
            active = scratch / 'verify-999'
            active.mkdir()
            guard.save(active / 'record.json', {'passed': False})
            outside = root / 'outside'
            outside.mkdir()
            (outside / 'keep').write_text('keep')
            (scratch / 'verify-998').symlink_to(outside, target_is_directory=True)
            guard.prune_scratch(root)
            self.assertTrue((active / 'record.json').exists())
            self.assertTrue((scratch / 'verify-059/capture/pixels').exists())
            self.assertFalse((scratch / 'verify-057/capture').exists())
            self.assertFalse((scratch / 'verify-000').exists())
            self.assertEqual(len([p for p in scratch.glob('verify-*') if not p.is_symlink()]), 49)
            self.assertTrue((outside / 'keep').exists())
            guard.prune_scratch(root)  # idempotent

    def test_old_latest_failure_survives_record_limit_and_symlink_root_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            scratch = root / guard.SCRATCH
            for i in range(52):
                run = scratch / f'verify-{i:03}'
                run.mkdir(parents=True)
                guard.save(run / 'record.json', {'passed': i != 0, 'seconds': 1, 'error': 'failed'})
            guard.prune_scratch(root)
            self.assertTrue((scratch / 'verify-000/record.json').exists())
            self.assertEqual(len(list(scratch.iterdir())), 49)
            shutil.rmtree(scratch)
            scratch.symlink_to(root, target_is_directory=True)
            with self.assertRaisesRegex(ValueError, 'inside this checkout'):
                guard.prune_scratch(root)


class MainCheckTests(unittest.TestCase):
    """`verify` without --full hands the question to the orchestrate script and returns its status."""

    def ask(self, script_body):
        with tempfile.TemporaryDirectory() as temp:
            script = Path(temp) / 'agent_loop.py'
            script.write_text(script_body)
            with patch.dict(os.environ, {'ORCHESTRATE_SCRIPT': str(script)}):
                return guard.covered_by_main(Path(temp))

    def test_statuses_pass_through(self):
        body = ('import sys\n'
                'assert sys.argv[1:4] == ["main-check", "exact-images", "--worktree"], sys.argv\n'
                'raise SystemExit({})\n')
        for status in [0, 1, 75]:
            self.assertEqual(self.ask(body.format(status)), status)

    def test_without_the_script_it_draws_nothing_and_fails(self):
        with patch.dict(os.environ), contextlib.redirect_stderr(io.StringIO()) as output:
            os.environ.pop('ORCHESTRATE_SCRIPT', None)
            with patch.object(guard, 'verify', side_effect=AssertionError('full run started')):
                self.assertEqual(guard.covered_by_main(), 2)
        self.assertIn('verify --full', output.getvalue())


class RetentionTests(unittest.TestCase):
    def test_only_published_successful_captures_are_released(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            matrix, output = root / 'matrix', root / 'records'
            matrix.mkdir(); output.mkdir()
            for name in ['compared', 'motion', 'in-progress']:
                (matrix / name).mkdir()
                guard.save(matrix / name / 'manifest.json', {'source_hashes': ['original']})
                (matrix / name / 'pixels').write_bytes(b'reconstructible')
            report = {'failures': [], 'runs': {'compared': {}, 'motion': {'complete': True}, 'in-progress': {}},
                      'comparisons': {'compared-checkpoint': {'equal': True}}}
            guard.save(matrix / 'manifest.json', report)
            guard.archive_completed_runs(matrix, output)
            self.assertFalse((matrix / 'compared').exists())
            self.assertFalse((matrix / 'motion').exists())
            self.assertTrue((matrix / 'in-progress/pixels').exists())
            archived = json.loads(gzip.decompress((output / 'matrix-motion-records.json.gz').read_bytes()))
            self.assertEqual(archived['manifest.json']['source_hashes'], ['original'])
            report['runs']['in-progress']['complete'] = True
            report['failures'] = ['comparison failed']
            guard.save(matrix / 'manifest.json', report)
            guard.archive_completed_runs(matrix, output)
            self.assertTrue((matrix / 'in-progress/pixels').exists())


class NativePublicationTests(unittest.TestCase):
    def test_next_capture_observes_completed_capture_release(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            matrix, records = root / 'matrix', root / 'records'
            records.mkdir()
            published = []
            owner = SimpleNamespace()

            def save(path, value):
                guard.save(path, value)
                published.append(json.loads(path.read_text()))

            def run(args):
                self.assertEqual(args.binary, root / 'binary')
                self.assertEqual(args.store, root / 'store')
                args.output.mkdir()
                capture = args.output / 'route-motion'
                capture.mkdir()
                guard.save(capture / 'manifest.json', {'complete': True})
                (capture / 'spool').write_bytes(b'completed capture')
                report = {'failures': [], 'runs': {'route-motion': {'complete': True}}, 'comparisons': {}}
                owner.save(args.output / 'manifest.json', report)
                # The next owner's preflight runs immediately, without a polling interval.
                self.assertFalse(capture.exists())
                self.assertEqual(published, [report])
                self.assertTrue((records / 'matrix-route-motion-records.json.gz').is_file())
                return 0

            owner.save, owner.run = save, run
            with patch('exact_baselines_native.importlib.import_module', return_value=owner):
                self.assertEqual(run_matrix('apple_tile_m2', root / 'binary', root / 'store', matrix, records), 0)
            self.assertIs(owner.save, save)

    def test_failed_capture_and_owner_exit_are_preserved(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            matrix, records = root / 'matrix', root / 'records'
            records.mkdir()
            owner = SimpleNamespace(save=guard.save)

            def run(args):
                args.output.mkdir()
                capture = args.output / 'failed'
                capture.mkdir()
                (capture / 'pixels').write_bytes(b'diagnostic source')
                report = {'failures': ['exact image changed'], 'runs': {'failed': {'complete': True}},
                          'comparisons': {'failed': {'equal': False}}}
                owner.save(args.output / 'manifest.json', report)
                self.assertTrue((capture / 'pixels').exists())
                return 1

            owner.run = run
            with patch('exact_baselines_native.importlib.import_module', return_value=owner):
                self.assertEqual(run_matrix('apple_tile_m1', root / 'binary', root / 'store', matrix, records), 1)
            self.assertIs(owner.save, guard.save)


def fixture_route(root):
    route = root / 'examples/v1-game/routes/moving-v1.json'
    route.parent.mkdir(parents=True, exist_ok=True)
    guard.save(route, {'checkpoints': [{'name': 'mirror-light'}]})


def matrix_fixture(verifier, matrix, selection):
    runs = {arm: {'complete': True} for arm in verifier.matrix_arms(matrix, selection)}
    comparisons = {}
    if selection == 'fixed':
        comparisons = {arm if '-sun-' in arm or '-night-' in arm else f'{arm}-mirror-light': {'equal': True}
                       for arm in runs}
    return {'passed': True, 'runs': runs, 'comparisons': comparisons, 'revision': 'revision',
            'binary_sha256': hashlib.sha256(b'native game').hexdigest(),
            'diff_sha256': hashlib.sha256(b'').hexdigest()}


class WasmIdentityTests(unittest.TestCase):
    def test_every_capture_reports_the_proving_bundle(self):
        self.verify_receipts('equal')

    def test_different_receipt_fails(self):
        self.verify_receipts('different')

    def test_missing_receipt_fails(self):
        self.verify_receipts('missing')

    def verify_receipts(self, outcome):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / 'reference').write_text('pixels')
            fixture_route(root)
            (root / 'target/release').mkdir(parents=True)
            (root / 'target/release/v1-game').write_text('native game')
            baselines = [dict(entry, reference='reference') for entry in guard.registry()['baselines']]
            chrome_ids = [entry['id'] for entry in baselines if 'scene' in entry]
            last = baselines[-1]
            bundle = {'v1_game_bg.wasm': b'proving artifact', 'capture.html': b'proving page'}
            hashes = {name: hashlib.sha256(data).hexdigest() for name, data in bundle.items()}
            expected = hashes['v1_game_bg.wasm']
            reported = {'equal': expected, 'different': hashlib.sha256(b'other module').hexdigest(),
                        'missing': None}[outcome]
            builds, captures, comparisons = [], [], []

            def child(command, **_):
                def option(name):
                    return command[command.index(name) + 1]

                if 'examples/v1-game/web/build.sh' in command:
                    self.assertEqual(command[0], 'env')
                    self.assertTrue(command[1].startswith('THRUM_V1_WEB_OUTPUT='))
                    self.assertEqual(command[-1], '--proving')
                    web = Path(command[1].split('=', 1)[1])
                    builds.append(web)
                    web.mkdir()
                    for name, data in bundle.items():
                        (web / name).write_bytes(data)
                elif 'scripts/exact_baselines_native.py' in command:
                    directory = Path(option('--output'))
                    directory.mkdir()
                    guard.save(directory / 'manifest.json', matrix_fixture(guard, directory.name, 'fixed'))
                elif 'scripts/capture_v1_browser.mjs' in command:
                    self.assertEqual([Path(option('--web-root'))], builds)
                    self.assertEqual(option('--wasm-receipt'), 'on')
                    directory = Path(option('--output'))
                    directory.mkdir()
                    captures.append(directory.name)
                    digest = reported if directory.name == last['id'] else expected
                    manifest = {} if digest is None else {'instantiated_wasm_sha256': digest}
                    (directory / 'manifest.json').write_text(json.dumps(manifest))
                elif 'scripts/apple_tile_m1_compare_browser.py' in command:
                    comparisons.append(Path(option('--candidate')).name)
                return subprocess.CompletedProcess(command, 0, stdout=b'')

            with patch.object(guard, 'registry', return_value={'baselines': baselines}), \
                    patch.object(guard, 'git', side_effect=lambda *a, **k: '' if a[0] == 'status' else 'revision'), \
                    patch.object(guard, 'content_key', return_value='test key'), \
                    patch.object(guard, 'git_version_command', return_value='fixture'), \
                    patch('run_v1_showcase.store_root', return_value='test root'), \
                    patch.object(guard.subprocess, 'check_output', return_value=b''), \
                    patch.object(guard.shutil, 'disk_usage', return_value=SimpleNamespace(free=64 * 1024**3)), \
                    patch.object(guard, 'run_stage', side_effect=lambda *a, **k: child(*a, **k).returncode), \
                    contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as stderr:
                code = guard.verify(root)
            record = json.loads(next(root.glob('tmp/baseline-guard/verify-*/record.json')).read_text())
            self.assertEqual(len(builds), 1)
            self.assertEqual(captures, chrome_ids)
            self.assertEqual(record['wasm_artifact_hashes'], hashes)
            passed = outcome == 'equal'
            self.assertIs(record['passed'], passed)
            self.assertEqual(code, 0 if passed else 1)
            self.assertEqual(comparisons, chrome_ids if passed else chrome_ids[:-1])
            for name in chrome_ids:
                comparison = record['comparisons'][name]
                self.assertEqual(comparison['instantiated_wasm_sha256'], reported if name == last['id'] else expected)
                self.assertIs(comparison['passed'], passed or name != last['id'])
            if not passed:
                error = record['error']
                self.assertIn(f"baseline {last['id']} owner {last['owner']}", error)
                self.assertIn('missing instantiated Wasm' if reported is None else 'differs from proving bundle', error)
                self.assertIn(error, stderr.getvalue())
                self.assertFalse(record.get('could_not_judge'))


class CaptureTiers(RepositoryCase):
    def load_scheduler(self):
        from exact_images_dispatch import orchestrate

        path = os.environ.get('ORCHESTRATE_SCRIPT')
        if not path:
            # busy_work calls the 3.5.0 agents_working(root); older caches beside it are incompatible.
            def version(script):
                try:
                    return tuple(int(part) for part in script.parents[4].name.split('.'))
                except ValueError:
                    return ()
            candidates = [
                script
                for host in ('claude', 'codex')
                for script in (Path.home() / f'.{host}/plugins/cache/ryannel-skills/orchestrate').glob(
                    '*/skills/orchestration/lead/scripts/agent_loop.py')
                if version(script) >= (3, 5, 0)
            ]
            path = str(max(candidates, key=version)) if candidates else None
        if not path:
            self.skipTest('the orchestrate integration needs ORCHESTRATE_SCRIPT')
        env = patch.dict(os.environ, {'ORCHESTRATE_SCRIPT': path})
        env.start()
        self.addCleanup(env.stop)
        return orchestrate()

    def set_fixture_file(self, name, data):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)

    def test_exact_dispatch_and_verdict(self):
        WasmIdentityTests().test_every_capture_reports_the_proving_bundle()
        WasmIdentityTests().test_different_receipt_fails()
        WasmIdentityTests().test_missing_receipt_fails()
        from test_capture_unjudged import VerifierExit
        VerifierExit().test_full_verifier_exit_and_record()
        route = self.root / 'examples/v1-game/routes/moving-v1.json'
        fixture_route(self.root)
        self.assertTrue(route.is_file())
        for matrix in guard.NATIVE_MATRICES:
            fixed = matrix_fixture(guard, matrix, 'fixed')
            report = dict(revision='revision', native_binary_sha256=fixed['binary_sha256'],
                          diff_sha256=fixed['diff_sha256'])
            self.assertTrue(guard.validate_matrix(self.root, matrix, 'fixed', fixed, report)['passed'])
            missing = dict(fixed, runs=dict(fixed['runs']))
            missing['runs'].pop(next(iter(missing['runs'])))
            with self.assertRaisesRegex(ValueError, rf'{matrix} fixed arms: missing'):
                guard.validate_matrix(self.root, matrix, 'fixed', missing, report)
            with self.assertRaisesRegex(ValueError, rf'{matrix}: matrix revision identity differs'):
                guard.validate_matrix(self.root, matrix, 'fixed', fixed, dict(report, revision='other'))
            corrupted = dict(fixed, comparisons=dict(fixed['comparisons']))
            corrupted['comparisons'][next(iter(corrupted['comparisons']))] = {'equal': False}
            with self.assertRaisesRegex(ValueError, rf'{matrix}: matrix contains a failed byte comparison'):
                guard.validate_matrix(self.root, matrix, 'fixed', corrupted, report)
        self.worker_cleanup_and_handoff_failure()
        self.archive_retention()

    def worker_cleanup_and_handoff_failure(self):
        import exact_images_dispatch as dispatch

        loop = self.load_scheduler()
        project = guard.ROOT
        self.set_fixture_file('ORCHESTRATE.md', (project / 'ORCHESTRATE.md').read_text())
        self.set_fixture_file('scripts/capture_progress.py', (project / 'scripts/capture_progress.py').read_text())
        self.set_fixture_file('scripts/exact_baselines.py', r"""import os, subprocess, sys
from pathlib import Path
common = Path(subprocess.check_output(
    ['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'], text=True).strip())
control = common / 'orchestrate'
wait = 'from pathlib import Path; import sys, time\nwhile not Path(sys.argv[1]).exists(): time.sleep(0.03)'
if (control / 'supervise-stage').exists():
    from capture_progress import run_fixed_child
    stage = '''
import os, sys
from pathlib import Path
marker = Path(sys.argv[2])
marker.write_text(f'{sys.argv[3]} {os.getpid()}')
marker.replace(marker.with_name('children'))
'''
    raise SystemExit(run_fixed_child([sys.executable, '-c', stage + wait,
                                    str(control / 'release-child'), str(control / 'children-pending'),
                                    str(os.getpid())], name='native-build', seconds=180,
                                    steps={control / 'children': 'build output'}))
child = subprocess.Popen([sys.executable, '-c', wait, str(control / 'release-child')], start_new_session=True)
marker = control / 'children-pending'
marker.write_text(f'{os.getpid()} {child.pid}')
marker.replace(control / 'children')
raise SystemExit(child.wait())
""")
        self.commit('verifier with a nested group')
        revision = self.git('rev-parse', 'HEAD')
        common = loop.git_common_dir(self.root)
        store = loop.loop_dir(self.root)
        source = (project / 'scripts/exact_images_dispatch.py').read_bytes()
        directory = store / 'cleanup-fixture'
        directory.mkdir()
        (directory / 'dispatcher.py').write_bytes(source)
        worker = dispatch.start_worker(directory, {'revision': revision, 'scheduler_pid': os.getpid(),
                                                   'common': common}, 1, False)
        names = ('gpu', 'chrome', dispatch.WORKER_LOCK)

        def wait_for_children(worker):
            deadline = time.monotonic() + 30
            while not (store / 'children').exists() and time.monotonic() < deadline:
                if (worker / 'delivery.json').exists():
                    break
                time.sleep(0.025)
            self.assertTrue((store / 'children').exists(), {
                path.name: path.read_text()[-3000:] for path in worker.glob('*')
                if path.name in ('worker.log', 'verify.log', 'delivery.json')})
            return [int(value) for value in (store / 'children').read_text().split()]

        pid = int((worker / 'pid').read_text())
        try:
            children = wait_for_children(worker)
            self.assertTrue(all(loop.pid_alive(child) for child in children))
            self.assertTrue(all(loop.lock_tickets(store / 'locks' / name) for name in names))
        finally:
            with contextlib.suppress(ProcessLookupError):
                os.kill(pid, signal.SIGTERM)
            with contextlib.suppress(ChildProcessError):
                os.waitpid(pid, 0)
        self.assertFalse(any(loop.pid_alive(child) for child in children))
        self.assertFalse(any(loop.lock_tickets(store / 'locks' / name) for name in names))
        self.assertIn('worker stopped', dispatch.receipt(loop, worker)['detail'])
        print('stopped worker reaped its verifier and nested capture before releasing GPU, Chrome and checkout')

        (store / 'children').unlink()
        killed = store / 'killed-worker-fixture'
        killed.mkdir()
        (killed / 'dispatcher.py').write_bytes(source)
        worker = dispatch.start_worker(killed, {'revision': revision, 'scheduler_pid': os.getpid(),
                                                'common': common}, 1, False)
        pid = int((worker / 'pid').read_text())
        try:
            children = wait_for_children(worker)
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
            self.assertTrue(all(loop.pid_alive(child) for child in children))
            self.assertTrue(all(loop.lock_tickets(store / 'locks' / name) for name in names))
            self.assertIn('disappeared', dispatch.receipt(loop, worker)['detail'])
        finally:
            (store / 'release-child').touch()
        deadline = time.monotonic() + 15
        while any(loop.lock_tickets(store / 'locks' / name) for name in names) and time.monotonic() < deadline:
            time.sleep(0.025)
        self.assertFalse(any(loop.lock_tickets(store / 'locks' / name) for name in names))
        print('killed worker left checkout, GPU and Chrome protected until its verifier and capture exited')

        (store / 'children').unlink()
        (store / 'release-child').unlink()
        (store / 'supervise-stage').touch()
        crashed = store / 'crashed-verifier-fixture'
        crashed.mkdir()
        (crashed / 'dispatcher.py').write_bytes(source)
        worker = dispatch.start_worker(crashed, {'revision': revision, 'scheduler_pid': os.getpid(),
                                                 'common': common}, 1, False)
        try:
            verifier, stage = wait_for_children(worker)
            self.assertNotEqual(os.getpgid(stage), os.getpgid(verifier))
            self.assertEqual(os.getsid(stage), os.getsid(verifier))
            self.assertTrue(all(loop.lock_tickets(store / 'locks' / name) for name in names))
            os.kill(verifier, signal.SIGKILL)
            deadline = time.monotonic() + 15
            while not (worker / 'delivery.json').exists() and time.monotonic() < deadline:
                time.sleep(0.025)
            result = dispatch.receipt(loop, worker)
            self.assertEqual(result['exit'], 1, result)
            self.assertIn('exited -9 without one run record', result['detail'])
            self.assertFalse(loop.pid_alive(stage))
            self.assertFalse(any(loop.lock_tickets(store / 'locks' / name) for name in names))
            print('killed verifier reaped its reparented build group before failure delivery and capacity release')
        finally:
            (store / 'release-child').touch()
            os.waitpid(int((worker / 'pid').read_text()), 0)

        folder = loop.main_check_dir(self.root, dispatch.CHECK)
        loop.write_atomic(folder / 'current.json', {'state': 'running', 'commit': revision, 'pid': os.getpid(),
                                                   'started': loop.now(), 'started_s': time.time()})
        delayed = source.replace(b'def queue_handoff():\n', b'def queue_handoff():\n        time.sleep(1)\n')
        try:
            with loop.file_lock(folder / 'run.lock'), \
                    patch.multiple(dispatch, YIELD_AFTER=0.04, ACK_TIMEOUT=0.12, POLL=0.01), \
                    contextlib.redirect_stderr(io.StringIO()) as stderr:
                (folder / 'run.lock').write_text(str(os.getpid()))
                for _ in range(2):
                    with loop.held(dispatch.RESULT_LOCK, self.root):
                        self.assertEqual(dispatch.collect(loop, self.root, delayed), 75)
            state_path, = folder.glob('dispatch/*/attempts.json')
            state = json.loads(state_path.read_text())
            self.assertEqual((state['attempts'], state['delivered']), (1, []))
            self.assertIn('FIFO handoff failed without a live ticket', state['handoff_error'])
            self.assertIn('abandoned this flight', stderr.getvalue())
            print('unacknowledged handoff abandoned without starting a second worker or delivering a verdict')
        finally:
            for path in folder.glob('dispatch/*/*/pid'):
                with contextlib.suppress(ChildProcessError):
                    os.waitpid(int(path.read_text()), 0)

    def test_legacy_capture_cleanup(self):
        import exact_images_dispatch as dispatch

        loop = self.load_scheduler()
        project = guard.ROOT
        self.set_fixture_file('ORCHESTRATE.md', (project / 'ORCHESTRATE.md').read_text())
        self.set_fixture_file(guard.REGISTRY, json.dumps(guard.registry()))
        watch = """
import os, signal, sys, time
from pathlib import Path
marker = Path(sys.argv[1])
def terminated(*_):
    marker.with_suffix('.signal').touch()
    if marker.name == 'stage' and not (marker.parent / 'crash').exists():
        raise SystemExit(0)
signal.signal(signal.SIGTERM, terminated)
ready = marker.with_suffix('.tmp')
ready.write_text(str(os.getpid()))
ready.replace(marker)
while not (marker.parent / 'release-watchers').exists(): time.sleep(0.02)
"""
        self.set_fixture_file('scripts/exact_baselines.py', 'WATCH = ' + repr(watch) + '''
import json, os, subprocess, sys, time
from pathlib import Path
assert sys.argv[1:] == ['verify', '--full']
assert not Path('scripts/capture_progress.py').exists()
control = Path(subprocess.check_output(
    ['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'], text=True).strip()) / 'orchestrate'
environment = {key: value for key, value in os.environ.items() if not key.startswith('THRUM_')}
stage = subprocess.Popen([sys.executable, '-c', WATCH, str(control / 'stage')],
                         start_new_session=True, env=environment)
while not (control / 'release-verifier').exists(): time.sleep(0.02)
revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip()
native, *browser = json.loads(Path('.config/exact-baselines.json').read_text())['baselines']
comparisons = {Path(path).stem: {'passed': True, 'comparisons': 1} for path in native['comparisons']}
comparisons.update({row['id']: {'passed': True, 'records': row['records']} for row in browser})
record = Path('tmp/baseline-guard/verify-legacy/record.json')
record.parent.mkdir(parents=True, exist_ok=True)
record.write_text(json.dumps({'passed': True, 'seconds': 1, 'revision': revision,
                              'baselines': [row['id'] for row in (native, *browser)],
                              'comparisons': comparisons}))
''')
        self.commit('legacy verifier starts a separate capture session')
        revision = self.git('rev-parse', 'HEAD')
        store = loop.loop_dir(self.root)
        common = loop.git_common_dir(self.root)
        tree = store / 'main-checks/exact-images-worker/checkout'
        stage_file, observer_file = (store / name for name in ('stage', 'observer'))
        release_verifier, release_watchers = (store / name for name in ('release-verifier', 'release-watchers'))
        names = ('gpu', 'chrome', dispatch.WORKER_LOCK)

        def wait(predicate, message):
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                if predicate():
                    return
                time.sleep(0.025)
            self.fail(message)

        for outcome in ('normal', 'crash'):
            with self.subTest(outcome=outcome):
                for marker in (stage_file, observer_file, stage_file.with_suffix('.signal'),
                               observer_file.with_suffix('.signal'), release_verifier, release_watchers):
                    marker.unlink(missing_ok=True)
                directory = store / outcome
                directory.mkdir()
                (directory / 'dispatcher.py').write_bytes((project / 'scripts/exact_images_dispatch.py').read_bytes())
                if outcome == 'crash':
                    (store / 'crash').touch()
                worker = dispatch.start_worker(directory, {'revision': revision, 'scheduler_pid': os.getpid(),
                                                            'common': common}, 1, False)
                try:
                    wait(stage_file.is_file, 'legacy verifier did not launch its stage')
                    stage = int(stage_file.read_text())
                    self.assertTrue(loop.pid_alive(stage))
                    verifier = int(subprocess.check_output(['ps', '-p', str(stage), '-o', 'ppid='], text=True))
                    self.assertGreater(verifier, 1)
                    self.assertNotEqual(os.getsid(stage), os.getsid(verifier))
                    with subprocess.Popen([sys.executable, '-c', watch, str(observer_file)], cwd=tree,
                                          start_new_session=True) as observer:
                        try:
                            wait(observer_file.is_file, 'independent observer did not start')
                            self.assertTrue(all(loop.lock_tickets(store / 'locks' / name) for name in names))
                            if outcome == 'crash':
                                os.kill(verifier, signal.SIGKILL)
                            else:
                                release_verifier.touch()
                            wait(stage_file.with_suffix('.signal').is_file, 'legacy stage received no cleanup signal')
                            if outcome == 'crash':
                                self.assertTrue(all(loop.lock_tickets(store / 'locks' / name) for name in names))
                            wait((worker / 'delivery.json').is_file, 'legacy verifier did not publish')
                            result = dispatch.receipt(loop, worker)
                            self.assertEqual(result['exit'], 0 if outcome == 'normal' else 1, result)
                            if outcome == 'crash':
                                self.assertIn('exited -9 without one run record', result['detail'])
                            self.assertFalse(loop.pid_alive(stage))
                            self.assertIsNone(observer.poll())
                            self.assertFalse(observer_file.with_suffix('.signal').exists())
                            self.assertFalse(any(loop.lock_tickets(store / 'locks' / name) for name in names))
                            print(f'legacy {outcome}: drained owned group {stage}; '
                                  f'independent group {observer.pid} survived without SIGTERM or SIGKILL')
                        finally:
                            release_watchers.touch()
                finally:
                    release_verifier.touch()
                    release_watchers.touch()
                    os.waitpid(int((worker / 'pid').read_text()), 0)

    def archive_retention(self):
        import exact_images_dispatch as dispatch

        for tier, name, verdict, outcomes in (
                ('exact', 'delivery.json', 'exit', (1, 75, 0)),
                ('motion', 'dispatch.json', 'result', ('fail', 'unjudged', 'pass'))):
            root = self.root / 'tmp' / tier
            for index in range(55):
                folder = root / str(index)
                folder.mkdir(parents=True)
                (folder / 'arm-records.json.gz').write_text('archive')
                if index == 54:
                    continue
                outcome = outcomes[index % 2] if index < 3 else outcomes[2]
                dispatch.put(folder / name, {verdict: outcome})
                os.utime(folder / name, (index, index))
            durable = root / 'passes' / 'revision.json'
            durable.parent.mkdir()
            dispatch.put(durable, {verdict: outcomes[2]})
            dispatch.prune_archives(root.glob(f'*/{name}'), verdict, failure=outcomes[0], unjudged=outcomes[1])
            self.assertEqual(len(list(root.glob('*/arm-records.json.gz'))), dispatch.KEEP_RECORDS + 3)
            for index in (1, 2, 54):
                self.assertTrue((root / str(index) / 'arm-records.json.gz').exists())
            for index in (0, 3, 5):
                self.assertFalse((root / str(index) / 'arm-records.json.gz').exists())
                self.assertTrue((root / str(index) / name).exists())
            self.assertTrue(durable.exists())
            print(f'{tier} archive retention kept recent captures, the latest failure and unjudged archives, '
                  'an active run and durable verdicts')

    def test_scheduled_exact_verdict(self):
        loop = self.load_scheduler()
        project = guard.ROOT
        spec = loop.main_check_lines((project / 'ORCHESTRATE.md').read_text(), [])['exact-images']
        self.assertEqual((spec['every_s'], spec['timeout_s'], spec['locks']),
                         (4 * 3600, 45 * 60, ['exact-images-result']))
        fixture = (project / 'tests/fixtures/baseline-guard/scheduled-verifier.py').read_text()
        self.set_fixture_file('ORCHESTRATE.md', (project / 'ORCHESTRATE.md').read_text())
        self.set_fixture_file(guard.REGISTRY, json.dumps(guard.registry()))
        fixture_route(self.root)
        self.set_fixture_file('scripts/exact_baselines.py', fixture)
        self.set_fixture_file('fresh-image', 'pixels')
        self.set_fixture_file('legacy-only', 'combined matrix entry')
        self.commit('earlier passing revision')
        good = self.git('rev-parse', 'HEAD')
        self.set_fixture_file('legacy-only', 'combined matrix midpoint')
        self.commit('good legacy midpoint')
        midpoint = self.git('rev-parse', 'HEAD')

        def activate():
            for name in ('exact_images_dispatch.py', 'capture_progress.py'):
                self.set_fixture_file(f'scripts/{name}', (project / 'scripts' / name).read_text())

        activate()
        oid = self.git('hash-object', '-w', 'scripts/exact_images_dispatch.py')
        self.assertIn(f'git cat-file blob {oid}', spec['command'])
        # Install observers only in the collector's namespace. The detached worker
        # still runs the original blob, with real supervision and lock clocks.
        observers = """
from types import SimpleNamespace
start, watch, acknowledge = start_worker, observe, wait_for_ticket
real_time = time

def start_worker(directory, identity, number, handoff):
    os.environ["FIXTURE_WORKER"] = str(directory / str(number))
    return start(directory, identity, number, handoff)

def observe(loop, worker):
    global time
    initial = True

    def clock():
        nonlocal initial
        if initial:
            initial = False
            return 0
        return 44 * 60 if (worker / "44").exists() else 0

    time = SimpleNamespace(monotonic=clock, sleep=real_time.sleep)
    try:
        return watch(loop, worker)
    finally:
        time = real_time

def wait_for_ticket(loop, worker):
    global time
    previous = time
    time = real_time
    try:
        ok = acknowledge(loop, worker)
        if ok:
            identity = read(worker / "identity.json")
            queue = Path(identity["common"]) / "orchestrate" / "locks" / RESULT_LOCK
            put(worker / "ack.json", loop.lock_tickets(queue))
        return ok
    finally:
        time = previous

ACK_TIMEOUT = 300
POLL = 0.025
"""
        launch = 'sys.exit(scope.get("main")(source))'
        spec['command'] = spec['command'].replace(launch, f'exec({json.dumps(observers)},scope); {launch}')
        self.commit('activate exact schedule')
        pass_tip = self.git('rev-parse', 'HEAD')
        # Make the failure case activate from the same legacy midpoint.
        self.git('reset', '--hard', midpoint)
        activate()
        self.set_fixture_file('fresh-image', 'pixelS')
        self.commit('activate and change the last image')
        fail_tip = self.git('rev-parse', 'HEAD')
        self.commit('advance main while the pinned verifier runs')
        later = self.git('rev-parse', 'HEAD')
        self.git('checkout', '--detach', later)
        profile = loop.profile(self.root)
        profile.update(merge='local', branch='main', setup_command='')
        folder = loop.main_check_dir(self.root, 'exact-images')
        control = loop.loop_dir(self.root) / 'fixture'
        control.mkdir()
        events = control / 'runs.jsonl'

        queue = loop.loop_dir(self.root) / 'locks/exact-images-result'
        commands = []
        forward = loop.processes.run_proc

        def tickets():
            return [(row.get('pid'), row['state']) for row in loop.lock_tickets(queue)]

        def timed(command, cwd, timeout_s, *args, **kwargs):
            if command != spec['command']:
                return forward(command, cwd, timeout_s, *args, **kwargs)
            current = loop.main_check_flight(folder)
            entry = {'flight': current, 'budget': timeout_s, 'tickets': tickets(),
                     'published': [str(path.parent) for path in folder.glob('dispatch/*/*/delivery.json')]}
            commands.append(entry)
            result = forward(command, cwd, timeout_s, *args, **kwargs)
            entry['exit'] = result[0]
            return result

        self.enterContext(patch.object(loop.processes, 'run_proc', timed))

        def diagnostics():
            logs = {str(path.relative_to(folder)): path.read_text(errors='replace')[-2000:]
                    for pattern in ('**/*.log', 'logs/*.stderr') for path in folder.glob(pattern)}
            return (loop.main_check_flight(folder), tickets(), commands, logs)

        def wait_for_workers():
            (control / 'abort').touch()
            deadline = time.monotonic() + 60
            for path in folder.glob('dispatch/*/*/pid'):
                pid = int(path.read_text())
                while loop.pid_alive(pid):
                    if time.monotonic() >= deadline:
                        os.kill(pid, signal.SIGTERM)
                        self.fail(diagnostics())
                    time.sleep(0.03)

        self.addCleanup(wait_for_workers)

        def wait_until(flight, predicate):
            deadline = time.monotonic() + 120
            while time.monotonic() < deadline and not flight.done():
                if result := predicate():
                    return result
                time.sleep(0.02)
            (control / 'abort').touch()
            self.fail(f'missing scheduler event: {diagnostics()}')

        def check_ack(worker):
            rows = json.loads((worker / 'ack.json').read_text())
            pid = int((worker / 'pid').read_text())
            self.assertEqual([(row['pid'], row['state']) for row in rows],
                             [(os.getpid(), 'hold'), (pid, 'wait')])
            print('ack', worker, rows)

        def event_rows():
            if not events.exists():
                return []
            return [json.loads(line) for line in events.read_text().splitlines() if line.endswith('}')]

        def check_images(captures, mismatch):
            # Check the bytes each worker actually compared, including confirmations.
            for capture in captures:
                reference = bytes.fromhex(capture['reference'])
                fresh = bytes.fromhex(capture['fresh'])
                self.assertGreater(len(reference), 1)
                self.assertEqual(len(fresh), len(reference))
                self.assertEqual(fresh[:-1], reference[:-1])
                self.assertEqual(fresh[-1] != reference[-1], mismatch)

        def run(req, advances, fail):
            self.git('update-ref', 'refs/heads/main', req)
            commands.clear()
            events.unlink(missing_ok=True)
            before = loop.main_check_runs(folder, unjudged=True)
            with ThreadPoolExecutor(1) as pool, patch.multiple(loop, RUN_POLL_S=0.03, LOCK_POLL_S=(0.03, 0.08)):
                flight = pool.submit(loop.main_check_runner, self.root, profile, 'exact-images', spec, True)
                try:
                    checkpoint = wait_until(flight, lambda: next(
                        (row for row in event_rows() if row.get('minute') == 44 and row['revision'] == req), None))
                    worker = Path(checkpoint['directory'])
                    identity = json.loads((worker / 'identity.json').read_text())
                    pending = [(checkpoint['worker'], 'hold'), (os.getpid(), 'wait')]
                    wait_until(flight, lambda: tickets() == pending)
                    retry = loop.main_check_flight(folder)
                    self.assertEqual((retry['state'], retry['commit'], retry['started_s'], retry['pid']),
                                     ('retrying', req, identity['started_s'], identity['scheduler_pid']))
                    check_ack(worker)
                    self.git('update-ref', 'refs/heads/main', advances)
                    (worker / 'advance').touch()
                    wait_until(flight, lambda: (worker / '46').exists())
                    self.assertEqual(loop.main_check_flight(folder), retry)
                    self.assertEqual(tickets(), pending)
                    self.assertEqual([cmd.get('exit') for cmd in commands], [75])
                    self.assertFalse((worker / 'delivery.json').exists())
                    self.assertEqual(loop.main_check_runs(folder, unjudged=True), before)
                    self.assertEqual(loop.main_check_cover(self.root, loop.main_check_runs(folder), req), (None, None))
                    print('minute 46', retry, pending, commands)
                    self.assertEqual(event_rows()[-1], checkpoint)
                    (worker / 'release').touch()
                    result = flight.result(timeout=300)
                except BaseException:
                    (control / 'abort').touch()
                    print(diagnostics())
                    raise
            for index in range(2 if fail else 1):
                directory = worker.parent / str(index + 1)
                if index:
                    check_ack(directory)
                launch = commands[index + 1]
                self.assertIn(str(directory), launch['published'])
                self.assertEqual(launch['tickets'], [(os.getpid(), 'hold')])
                self.assertEqual(launch['flight'], retry)
                self.assertEqual(launch['budget'], 45 * 60)
            self.assertEqual([row.get('minute') for row in event_rows()
                              if row['run'] == checkpoint['run'] and row['phase'] == 'checkpoint'],
                             list(range(1, 52)))
            print('timed commands', commands)
            rows = loop.main_check_runs(folder, unjudged=True)
            tip = next(row for row in rows if row['commit'] == req and row['kind'] == 'tip')
            details = [{key: Path(attempt[key]).read_text() for key in ('stdout', 'stderr')}
                       for attempt in tip['attempts']]
            self.assertEqual([attempt['exit'] for attempt in tip['attempts']], [75, 1, 1] if fail else [75, 0],
                             details)
            self.assertEqual((result['commit'], result['result']), (req, 'fail' if fail else 'pass'), details)
            self.assertIn('live FIFO ticket acknowledged', Path(tip['attempts'][0]['stdout']).read_text())
            terminals = [row for row in event_rows() if row['phase'] == 'terminal' and row['revision'] == req]
            self.assertEqual([row['directory'] for row in terminals],
                             [str(worker), str(worker.parent / '2')] if fail else [str(worker)])
            check_images(terminals, fail)
            self.assertEqual(terminals[0]['run'], checkpoint['run'])
            self.assertEqual([row['exit'] for row in terminals], [1, 1] if fail else [0])
            for row in terminals:
                self.assertEqual(row['worker'], int((Path(row['directory']) / 'pid').read_text()))
            self.assertEqual(len({row['run'] for row in terminals}), len(terminals))
            self.assertEqual(len({row['worker'] for row in terminals}), len(terminals))
            self.assertEqual(self.git('rev-parse', 'main'), advances)
            if fail:
                self.assertIn('live FIFO ticket acknowledged', Path(tip['attempts'][1]['stdout']).read_text())
                self.assertEqual((tip['bisect'], tip['culprit']['commit']), ('done', req))
                self.assertIn('fresh-image', tip['culprit']['files'])
                # The last known good revision can also have a bisect record.
                self.assertIn('pass', [row['result'] for row in rows
                                       if row['kind'] == 'bisect' and row['commit'] == midpoint], rows)
                self.assertTrue(any(row['revision'] == midpoint and row['route'] == 'legacy'
                                    for row in event_rows()))
            print(json.dumps({'requested': req, 'advanced_main': advances, 'attempts': [
                attempt['exit'] for attempt in tip['attempts']], 'captures': terminals,
                'bisect': tip.get('bisect'), 'culprit': tip.get('culprit'),
                'legacy_midpoint': midpoint if fail else None}))

        run(pass_tip, later, False)
        loop.write_atomic(folder / 'runs' / 'seed.json',
                          {'check': 'exact-images', 'kind': 'tip', 'commit': good,
                           'finished_s': 1, 'result': 'pass', 'command': spec['command']})
        run(fail_tip, later, True)

        for mode, requested, expected in [('first-incomplete', fail_tip, [75, 1, 1]),
                                          ('missing-comparison', pass_tip, [1, 1])]:
            with self.subTest(mode=mode):
                self.git('update-ref', 'refs/heads/main', requested)
                events.unlink()
                (control / 'mode').write_text(mode)
                with patch.multiple(loop, RUN_POLL_S=0.03, LOCK_POLL_S=(0.03, 0.08)):
                    verdict = loop.main_check_runner(self.root, profile, 'exact-images', spec, True)
                tip = next(row for row in reversed(loop.main_check_runs(folder, unjudged=True))
                           if row['commit'] == requested and row['kind'] == 'tip')
                self.assertEqual([attempt['exit'] for attempt in tip['attempts']], expected, tip)
                self.assertEqual(verdict['result'], 'fail')
                deliveries = [json.loads(line) for attempt in tip['attempts']
                              for line in Path(attempt['stdout']).read_text().splitlines() if line.startswith('{')]
                self.assertEqual([row['run'] for row in deliveries], list(range(1, len(expected) + 1)))
                self.assertTrue(all(row['revision'] == requested for row in deliveries))
                self.assertEqual([row['exit'] for row in deliveries], expected)
                captures = [row for row in event_rows() if row['revision'] == requested and row['phase'] == 'terminal']
                self.assertEqual(len({row['worker'] for row in captures}), len(expected))
                check_images(captures, requested == fail_tip)
                for capture in captures[1:]:
                    check_ack(Path(capture['directory']))
                if mode == 'missing-comparison':
                    self.assertTrue(all('comparison inventory differs' in row['detail'] for row in deliveries))
                print(json.dumps({'scenario': mode, 'deliveries': deliveries, 'captures': captures}))


    def quiet_motion_fixture(self, *, hourly_runner=False):
        loop = self.load_scheduler()
        project = guard.ROOT
        settings = (project / 'ORCHESTRATE.md').read_text()
        self.assertIn('python3 scripts/native_motion_schedule.py due', settings)
        self.assertNotIn('native-motion', loop.main_check_lines(settings, []))
        if hourly_runner:
            overrides = {'- **Merge:**': '- **Merge:** local',
                         '- **Main-branch check workspace-tests:**':
                             '- **Main-branch check workspace-tests:** `true`; gap 1h'}
            for prefix, line in overrides.items():
                original, = (row for row in settings.splitlines() if row.startswith(prefix))
                settings = settings.replace(original, line, 1)
        self.set_fixture_file('ORCHESTRATE.md', settings)
        self.set_fixture_file(guard.REGISTRY, json.dumps(guard.registry()))
        fixture_route(self.root)
        self.set_fixture_file('docs/plans/CHECKED/DONE.json', '{}')
        self.set_fixture_file('.gitignore', '/tmp/\n/target/\n')
        child = project / 'tests/fixtures/baseline-guard/quiet-motion.py'
        self.set_fixture_file('scripts/exact_baselines.py', child.read_text())
        self.commit('fixture motion runner')
        profile = loop.profile(self.root)
        profile.update(merge='local', branch='main')
        env = patch.dict(os.environ, {'PYTHONPATH': str(project / 'scripts'), 'ORCHESTRATE_NO_SUPERVISOR': '1'})
        env.start()
        self.addCleanup(env.stop)
        return loop, profile, loop.loop_dir(self.root)

    def test_quiet_dispatch_and_verdict(self):
        import fcntl
        import native_motion_schedule as motion

        loop, profile, store = self.quiet_motion_fixture(hourly_runner=True)
        first = self.git('rev-parse', 'HEAD')
        quiet = store / loop.QUIET_FILE
        state = store / 'native-motion'
        mode = store / 'fixture-mode'
        with patch.object(loop, 'agents_working', return_value=['builder on the Mac']):
            busy = motion.batch(loop, self.root, profile)
        self.assertEqual((busy['result'], busy['revision']), ('unjudged', first))
        self.assertIn('builder on the Mac', busy['reason'])
        pending = json.loads((state / 'pending.json').read_text())
        self.assertEqual({key: pending[key] for key in busy}, busy)
        self.assertFalse((state / 'runs').exists())
        self.assertFalse(quiet.exists())

        checks_only = {'pid': os.getpid() + 1, 'started_at': 'checks-only start', 'role': 'build', 'checks_only': True,
                       'module': 'CHECKED'}
        with patch.object(loop, 'live_loops', return_value=([checks_only], [])):
            busy = motion.batch(loop, self.root, profile)
        self.assertIn('checks-only build CHECKED', busy['reason'])
        self.assertFalse((state / 'runs').exists())
        self.assertFalse(quiet.exists())

        with (store / motion.CHECK_GATE).open('a') as gate:
            fcntl.flock(gate, fcntl.LOCK_SH)
            busy = motion.batch(loop, self.root, profile)
        self.assertIn('checks-only build is active', busy['reason'])
        self.assertFalse((state / 'runs').exists())
        module_lock = store / 'run-CHECKED.lock'
        with loop.file_lock(module_lock):
            busy = motion.batch(loop, self.root, profile)
        self.assertIn('CHECKED has a builder or checks-only run', busy['reason'])

        hourly_command = [sys.executable, os.environ['ORCHESTRATE_SCRIPT'], 'main-check', 'workspace-tests',
                          '--worktree', str(self.root)]

        def hourly(*flags, timeout=15):
            run = subprocess.run([*hourly_command, *flags], cwd=self.root, timeout=timeout,
                                 capture_output=True, text=True)
            self.assertEqual(run.returncode, 0, (run.stdout, run.stderr))
            return json.loads(run.stdout.strip().splitlines()[-1])

        def hourly_status(*, timeout=15):
            result = hourly(timeout=timeout)
            self.assertEqual(result['result'], 'MAIN_CHECKS', result)
            row, = result['checks']
            return row

        def wait_for_hourly(description, ready):
            deadline = time.monotonic() + 30
            row = None
            while (remaining := deadline - time.monotonic()) > 0:
                row = hourly_status(timeout=remaining)
                if ready(row):
                    return row
                time.sleep(0.1)
            self.fail(f'workspace-tests did not {description}: {row}')

        first_start = hourly('--start')
        self.assertEqual(first_start['result'], 'STARTED', first_start)
        completed = wait_for_hourly('finish its first run', lambda row: row['latest'] and not row['in_flight'])
        first_run = completed['latest']
        self.assertEqual((first_run['result'], first_run['commit']), ('pass', first), completed)

        second_start = hourly('--start')
        self.assertEqual(second_start['result'], 'STARTED', second_start)
        # The configured one-hour gap exceeds all the deadlines through release,
        # even counting the time to start and finish the first check.
        reserved = wait_for_hourly('publish its runner PID', lambda row: (row['in_flight'] or {}).get('pid'))
        flight = reserved['in_flight']
        try:
            self.assertEqual(flight['state'], 'scheduled', flight)
            # Bound the motion attempt too, even if a regression makes it wait on a lock.
            defer = subprocess.check_output([sys.executable, '-c', '''
import json
from pathlib import Path
import native_motion_schedule as motion
root = Path.cwd()
loop = motion.orchestrate()
print(json.dumps(motion.batch(loop, root, loop.profile(root))))
'''], cwd=self.root, text=True, timeout=30)
            busy = json.loads(defer)
            self.assertEqual((busy['result'], busy['revision']), ('unjudged', first), busy)
            self.assertIn('main-branch check workspace-tests has a runner', busy['reason'])
            self.assertFalse((state / 'runs').exists())
        finally:
            with contextlib.suppress(ProcessLookupError):
                os.kill(flight['pid'], signal.SIGTERM)
            released = wait_for_hourly('release its reservation', lambda row: not row['in_flight'])
        self.assertEqual(released['latest'], first_run, released)

        runner = store / 'record-check-start.py'
        runner.write_text("""import sys
from pathlib import Path
assert sys.argv[1:3] == ['run', '--checks-only']
Path(sys.argv[-1]).touch()
""")
        about_to_wait = store / 'checks-requested'
        started = store / 'checks-started'
        launch = """import os, sys
from pathlib import Path
from native_motion_schedule import orchestrate, run_checks
loop = orchestrate()
root, requested, started, runner = map(Path, sys.argv[1:])
os.environ['ORCHESTRATE_SCRIPT'] = str(runner)
requested.touch()
raise SystemExit(run_checks(loop, root, ['--module', 'ABSENT', '--worktree', str(root), str(started)]))
"""
        child_call = motion.motion_child
        checks = None

        @contextlib.contextmanager
        def while_reserved(*args):
            nonlocal checks
            checks = subprocess.Popen([sys.executable, '-c', launch, str(self.root), str(about_to_wait),
                                       str(started), str(runner)], stdout=subprocess.DEVNULL,
                                      stderr=subprocess.DEVNULL)
            deadline = time.monotonic() + 10
            while not about_to_wait.exists() and checks.poll() is None and time.monotonic() < deadline:
                time.sleep(0.025)
            self.assertTrue(about_to_wait.exists())
            self.assertIsNone(loop.take_file_lock(module_lock))
            self.assertTrue(loop.lock_tickets(store / 'locks/merge'))
            new_hourly = hourly('--start')
            self.assertEqual(new_hourly['result'], 'ALREADY_RUNNING', new_hourly)
            with child_call(*args) as result:
                self.assertIsNone(checks.poll())
                self.assertFalse(started.exists())
                yield result
                self.assertIsNone(checks.poll())
                self.assertFalse(started.exists())

        # Drain the fixture and let the production child dispatch both selections.
        mode.write_text('complete')
        try:
            with patch.object(motion, 'motion_child', side_effect=while_reserved):
                admitted = motion.batch(loop, self.root, profile)
            after_batch = hourly_status()
            self.assertIsNone(after_batch['in_flight'], after_batch)
            self.assertEqual(after_batch['latest'], first_run, after_batch)
        finally:
            if checks:
                try:
                    checks.wait(timeout=30)
                except subprocess.TimeoutExpired:
                    checks.kill()
                    checks.wait()
                    raise
        self.assertEqual(checks.returncode, 0)
        self.assertTrue(started.exists())
        print('registered checks-only work deferred motion; a new checks-only launch waited for publication')
        print('scheduled workspace-tests runner deferred motion without a run; '
              'the admitted batch refused --start with ALREADY_RUNNING and no new check run')
        self.assertEqual((admitted['result'], admitted['revision']), ('pass', first),
                         (admitted, (state / 'runs' / admitted['run'] / 'motion.log').read_text()))
        self.assertFalse(quiet.exists())
        self.assertFalse((state / 'pending.json').exists())
        again = motion.batch(loop, self.root, profile)
        self.assertEqual(again['reason'], 'revision already passed')
        self.assertEqual(len(list((state / 'runs').iterdir())), 1)
        record = json.loads((state / 'runs' / admitted['run'] / 'record.json').read_text())
        expected = ['native-build', 'cooker-build', 'cook', *guard.NATIVE_MATRICES]
        self.assertEqual([command['name'] for command in record['commands']], expected)
        for command in record['commands'][-2:]:
            argv = command['command']
            self.assertEqual(argv[argv.index('--selection') + 1], 'realtime')
        print('admitted quiet fixture ' + json.dumps({'dispatch': admitted, 'capture': record}))

        cases = [('interrupted', 'unjudged', 'quiet reservation lost'),
                 ('incomplete', 'unjudged', 'writer deadline'),
                 ('corrupt', 'fail', 'producer frame digest differs'),
                 ('interrupted-corrupt', 'fail', 'producer frame digest differs'),
                 ('wrong-revision', 'fail', 'matrix revision identity differs'),
                 ('incomplete-wrong-revision', 'fail', 'unjudged matrix identity differs'),
                 ('contradictory-unjudged', 'fail', 'inconsistent incomplete realtime manifest'),
                 ('contradictory-pass', 'fail', 'incomplete realtime arms')]
        for case, verdict, reason in cases:
            with self.subTest(case=case):
                self.commit(case)
                revision = self.git('rev-parse', 'HEAD')
                mode.write_text(case)
                row = motion.batch(loop, self.root, profile, release=revision)
                self.assertEqual((row['result'], row['revision']), (verdict, revision), row)
                self.assertIn(reason, row['reason'])
                self.assertFalse((state / 'passes' / (revision + '.json')).exists())
                self.assertFalse(quiet.exists())
                self.assertFalse(loop.lock_tickets(store / 'locks/gpu'))

        folder = loop.main_check_dir(self.root, 'exact-images')
        other = self.git('rev-parse', 'HEAD')
        loop.write_atomic(folder / 'runs/wrong-revision.json', {'result': 'pass', 'commit': other})
        self.assertEqual(motion.release_check(loop, self.root, first)['result'], 'unjudged')
        self.assertEqual(motion.release_check(loop, self.root, other)['result'], 'unjudged')
        direct = store / 'direct-exact.json'
        entries = guard.registry()['baselines']
        wasm = 'a' * 64
        receipts = {name: guard.validate_matrix(
            self.root, name, 'fixed', matrix_fixture(guard, name, 'fixed'),
            {'revision': 'revision', 'native_binary_sha256': hashlib.sha256(b'native game').hexdigest(),
             'diff_sha256': hashlib.sha256(b'').hexdigest()})
                    for name in guard.NATIVE_MATRICES}
        receipts.update({entry['id']: {'passed': True, 'records': entry['records'], 'instantiated_wasm_sha256': wasm}
                         for entry in entries[1:]})
        artifact = {'passed': True, 'selection': 'fixed', 'revision': other, 'comparisons': receipts,
                    'baselines': [entry['id'] for entry in entries],
                    'wasm_artifact_hashes': {'v1_game_bg.wasm': wasm}}
        guard.save(direct, artifact)
        self.assertEqual(motion.release_check(loop, self.root, first, direct)['result'], 'unjudged')
        guard.save(direct, dict(artifact, revision=first))
        self.assertEqual(motion.release_check(loop, self.root, first, direct)['result'], 'pass')
        loop.write_atomic(folder / 'runs/matching-revision.json', {'result': 'pass', 'commit': first})
        self.assertEqual(motion.release_check(loop, self.root, first)['result'], 'pass')

    def test_quiet_scheduler_verdict_order(self):
        import native_motion_schedule as motion

        loop, profile, state = self.quiet_motion_fixture()
        release = state / 'release-motion'
        live = state / 'live-motion'
        tree = state / 'main-checks/native-motion/checkout'
        motion_state = state / 'native-motion'
        script = """import sys
from pathlib import Path
from native_motion_schedule import batch, orchestrate
root = Path.cwd()
loop = orchestrate()
profile = dict(loop.profile(root), merge='local', branch='main')
batch(loop, root, profile, release=sys.argv[1])
"""

        def wait(predicate, description):
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                if predicate():
                    return
                time.sleep(0.025)
            self.fail(f'did not observe {description}')

        def process_state(pid):
            return subprocess.run(['ps', '-p', str(pid), '-o', 'stat='],
                                  capture_output=True, text=True, check=False).stdout.strip()

        for order in ('loss during M1', 'confirmed pass', 'legacy pass'):
            with self.subTest(order=order):
                self.commit(order)
                revision = self.git('rev-parse', 'HEAD')
                live.unlink(missing_ok=True)
                release.unlink(missing_ok=True)
                (state / 'fixture-mode').write_text('interrupt-live')
                before = set(tree.glob(motion.MOTION_RECORD))
                with subprocess.Popen([sys.executable, '-c', script, revision], cwd=self.root) as scheduler:
                    supervisor = None
                    try:
                        wait(live.is_file, 'M1 stage')
                        claim = loop.quiet_claim(self.root)
                        self.assertEqual(claim['scheduler_pid'], scheduler.pid)
                        run = motion_state / 'runs' / claim['motion_token']
                        rows = subprocess.check_output(
                            ['ps', '-axww', '-o', 'pid=,ppid=,command='], encoding='utf-8', errors='replace')
                        supervisor, = [int(cols[0]) for row in rows.splitlines()
                                       if len(cols := row.split(None, 2)) == 3 and cols[1] == str(scheduler.pid)
                                       and '--supervise-motion ' in cols[2]]
                        os.kill(supervisor, signal.SIGSTOP)
                        wait(lambda: process_state(supervisor).startswith('T'), 'stopped supervisor')
                        record, = set(tree.glob(motion.MOTION_RECORD)) - before
                        if order == 'loss during M1':
                            scheduler.kill()
                            self.assertEqual(scheduler.wait(timeout=10), -signal.SIGKILL)
                            self.assertNotIn('seconds', json.loads(record.read_text()))
                            self.assertTrue(loop.pid_alive(int(live.read_text())))
                            blocked = motion.batch(loop, self.root, profile, release=revision)
                            self.assertIn('another quiet reservation', blocked['reason'])
                        release.touch()
                        verifier = int((state / 'verifier-pid').read_text())
                        wait(lambda: process_state(verifier)[:1] in ('', 'Z'), 'verifier exit')
                        raw = json.loads(record.read_text())
                        self.assertIn('seconds', raw)
                        if order != 'loss during M1':
                            self.assertIs(raw['passed'], True)
                            if order == 'legacy pass':
                                # The pre-WP5 verifier wrote these same receipts without the confirmation.
                                raw.pop('confirmed_motion_run')
                                guard.save(record, raw)
                            scheduler.kill()
                            self.assertEqual(scheduler.wait(timeout=10), -signal.SIGKILL)
                    finally:
                        release.touch()
                        if supervisor is not None:
                            os.kill(supervisor, signal.SIGCONT)
                        if scheduler.poll() is None:
                            scheduler.kill()
                            scheduler.wait()
                wait((run / 'dispatch.json').is_file, 'recovered verdict')
                wait(lambda: not loop.lock_tickets(state / 'locks/merge'), 'release of admission')
                verdict = json.loads((run / 'dispatch.json').read_text())
                self.assertEqual((verdict['revision'], verdict['run']), (revision, run.name))
                passed = order == 'confirmed pass'
                self.assertEqual(verdict['result'], 'pass' if passed else 'unjudged')
                self.assertEqual((motion_state / 'passes' / f'{revision}.json').exists(), passed)
                pending = motion_state / f'release-{revision}-pending.json'
                self.assertEqual(pending.exists(), not passed)
                if not passed:
                    self.assertIn('stopped before publishing', verdict['reason'])
                    row = json.loads(pending.read_text())
                    self.assertEqual((row['run'], row['revision'], row['result'], row['reason']),
                                     (run.name, revision, 'unjudged', verdict['reason']))

    def test_quiet_process_loss(self):
        import native_motion_schedule as motion

        loop, profile, state = self.quiet_motion_fixture()
        mode = state / 'fixture-mode'
        scheduler = """
import sys
from pathlib import Path
from native_motion_schedule import batch, orchestrate, report_code
loop = orchestrate()
root = Path.cwd()
profile = loop.profile(root)
profile.update(merge='local', branch='main')
raise SystemExit(report_code(batch(loop, root, profile, release=sys.argv[1] or None)))
"""
        revision = self.git('rev-parse', 'HEAD')
        live = state / 'live-motion'
        release = state / 'release-motion'
        cleaning = state / 'cleaning-motion'
        motion_state = state / 'native-motion'
        quiet = state / loop.QUIET_FILE
        pending = motion_state / f'release-{revision}-pending.json'
        resources = [state / 'locks' / name for name in ('gpu', 'merge')]

        def wait(predicate, description, timeout=15):
            deadline = time.monotonic() + timeout
            while time.monotonic() < deadline:
                if result := predicate():
                    return result
                time.sleep(0.025)
            self.fail(f'did not observe {description}')

        for victim, signum, capture_case in (
                ('publisher', signal.SIGTERM, 'orphan-corrupt'),
                ('supervisor', signal.SIGTERM, 'interrupt-detached'),
                ('verifier', signal.SIGKILL, 'interrupt-live'),
                ('scheduler', signal.SIGKILL, 'interrupt-live')):
            with self.subTest(victim=victim, signal=signum.name):
                for marker in (live, release, cleaning):
                    marker.unlink(missing_ok=True)
                mode.write_text(capture_case)
                runner_revision = '' if victim == 'publisher' else revision
                tree = state / 'main-checks/native-motion/checkout'
                before = set(tree.glob(motion.MOTION_RECORD))
                with subprocess.Popen([sys.executable, '-c', scheduler, runner_revision],
                                      cwd=self.root) as process:
                    try:
                        wait(live.is_file, 'live matrix group')
                        stage = int(live.read_text())
                        claim = json.loads(quiet.read_text())
                        run = motion_state / 'runs' / claim['motion_token']
                        if victim == 'publisher':
                            wait(cleaning.is_file, 'terminal M2 failure with cleanup in flight')
                            record_path, = set(tree.glob(motion.MOTION_RECORD)) - before
                            raw = json.loads(record_path.read_text())
                            self.assertIs(raw['passed'], False)
                            self.assertIn('producer frame digest differs', raw['error'])
                        if victim == 'supervisor':
                            processes = subprocess.check_output(
                                ['ps', '-axww', '-o', 'pid=,ppid=,command='], encoding='utf-8', errors='replace')
                            supervisor, = [int(cols[0]) for row in processes.splitlines()
                                           if len(cols := row.split(None, 2)) == 3 and cols[1] == str(process.pid)
                                           and '--supervise-motion ' in cols[2]]
                            stage_session = os.getsid(stage)
                            supervisor_session = os.getsid(supervisor)
                            self.assertEqual(stage_session, stage)
                            self.assertNotEqual(stage_session, supervisor_session)
                            print(f'before SIGTERM: capture session {stage_session}, '
                                  f'supervisor session {supervisor_session}', flush=True)
                            os.kill(supervisor, signum)
                            wait(cleaning.is_file, 'scheduler draining the separate capture session')
                            self.assertIsNone(process.poll())
                        elif victim == 'verifier':
                            verifier = int((state / 'verifier-pid').read_text())
                            self.assertTrue(loop.pid_alive(verifier))
                            os.kill(verifier, signum)
                            wait(cleaning.is_file, 'supervisor draining after verifier exit')
                            self.assertIsNone(process.poll())
                        else:
                            process.send_signal(signum)
                            self.assertEqual(process.wait(timeout=10), -signum)
                        self.assertTrue(loop.pid_alive(stage))
                        self.assertTrue(all(loop.lock_tickets(path) for path in resources))
                        self.assertIsNone(loop.take_file_lock(state / 'run-CHECKED.lock'))
                        self.assertFalse((run / 'dispatch.json').exists())
                        self.assertEqual(loop.quiet_claim(self.root), claim)
                        blocked = motion.batch(loop, self.root, profile, release=revision)
                        self.assertEqual(blocked['result'], 'unjudged')
                        self.assertIn('another quiet reservation', blocked['reason'])
                        self.assertFalse((motion_state / 'passes' / f'{revision}.json').exists())
                        if victim == 'supervisor':
                            print(f'after SIGTERM: capture {stage} alive with quiet claim and GPU and merge tickets',
                                  flush=True)
                        release.touch()
                        if victim in ('supervisor', 'verifier'):
                            self.assertEqual(process.wait(timeout=10), 1)
                    finally:
                        release.touch()
                        if process.poll() is None:
                            process.kill()
                            process.wait()
                        wait(lambda: not any(loop.lock_tickets(path) for path in resources), 'capacity release')
                self.assertFalse(loop.pid_alive(stage))
                self.assertIsNone(loop.quiet_claim(self.root))
                self.assertFalse(quiet.exists())
                if victim == 'supervisor':
                    print(f'after capture {stage} exited: quiet claim and GPU and merge tickets released')
                result = json.loads((run / 'dispatch.json').read_text())
                self.assertEqual((result['revision'], result['run']), (revision, run.name))
                if victim == 'scheduler':
                    self.assertEqual(result['result'], 'unjudged')
                    self.assertIn('stopped before publishing', result['reason'])
                    self.assertEqual(json.loads(pending.read_text())['reason'], result['reason'])
                elif victim in ('supervisor', 'verifier'):
                    self.assertEqual(result['result'], 'fail')
                    self.assertIn(f'motion exited {-signum}', result['reason'])
                else:
                    self.assertEqual(result['result'], 'fail')
                    self.assertIn('producer frame digest differs', result['reason'])
                    self.assertEqual(motion.batch(loop, self.root, profile), result)
                    self.assertFalse((motion_state / 'pending.json').exists())
                print(f'{victim} {signum.name}: held admission through capture cleanup; '
                      f'{json.dumps(result)}')
        mode.write_text('complete')
        self.assertEqual(motion.batch(loop, self.root, profile, release=revision)['result'], 'pass')
        print('a new release run passed after the interrupted runs released the quiet claim and capacity')


class ChromeTests(unittest.TestCase):
    def test_digest_and_byte_modes_and_failures(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            reference, candidate = root / 'reference', root / 'candidate'
            reference.mkdir(); candidate.mkdir()
            raw = b'RGBA'
            rows = []
            for ordinal in range(481):
                row = {key: 1 for key in IDENTITY}
                row.update(ordinal=ordinal, file=f'{ordinal}.gz', rgba_sha256=hashlib.sha256(raw).hexdigest(),
                           pixel_source='scene-linear', exposure_gpu_words=[0] * 8)
                rows.append(row)
                for directory in [reference, candidate]:
                    (directory / row['file']).write_bytes(gzip.compress(raw))
            manifest = {'complete': True, 'mode': 'fixed', 'records': rows}
            for directory in [reference, candidate]:
                guard.save(directory / 'manifest.json', manifest)
            retained = root / 'reference.json.gz'
            retained.write_bytes(gzip.compress(json.dumps(manifest).encode()))
            with contextlib.redirect_stdout(io.StringIO()):
                for linear in [False, True]:
                    compare(reference, candidate, root / 'bytes.json', linear)
                    compare_digest(retained, candidate, root / 'digests.json', linear)
                self.assertEqual(json.loads((root / 'digests.json').read_text())['frames'], 481)
                # The last record must be inspected, and hashing must read frame bytes.
                (candidate / '480.gz').write_bytes(gzip.compress(b'FAIL'))
                with self.assertRaisesRegex(ValueError, 'source hash verification failed'):
                    compare_digest(retained, candidate, root / 'out.json', False)
                manifest['records'][-1]['rgba_sha256'] = hashlib.sha256(b'FAIL').hexdigest()
                guard.save(candidate / 'manifest.json', manifest)
                with self.assertRaisesRegex(ValueError, 'decoded image changed'):
                    compare_digest(retained, candidate, root / 'out.json', False)
                with self.assertRaisesRegex(ValueError, 'raw output changed|source hash verification failed'):
                    compare(reference, candidate, root / 'out.json', False)
                (candidate / '480.gz').write_bytes(gzip.compress(raw))
                manifest['records'][-1]['tick'] = 9
                guard.save(candidate / 'manifest.json', manifest)
                with self.assertRaisesRegex(ValueError, 'identity changed'):
                    compare_digest(retained, candidate, root / 'out.json', True)
                retained.write_bytes(b'not a gzip stream')
                with self.assertRaisesRegex(ValueError, 'unreadable retained reference'):
                    compare_digest(retained, candidate, root / 'out.json', False)
                retained.unlink()
                with self.assertRaisesRegex(ValueError, 'unreadable retained reference'):
                    compare_digest(retained, candidate, root / 'out.json', False)


if __name__ == '__main__':
    unittest.main(verbosity=2)
