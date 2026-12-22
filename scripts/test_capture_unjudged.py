"""Exercise capture, native-matrix and full-verifier result paths with child stand-ins."""
import argparse
from contextlib import redirect_stderr, redirect_stdout
import errno
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import apple_tile_m0 as common
import apple_tile_m1 as matrix1
import apple_tile_m2 as matrix2
import capture_v1_runtime as capture
from capture_result import CaptureUnjudged
import exact_baselines as verifier
from exact_baselines_native import run_matrix


FIXTURE_SOURCE = 'examples/v1-game/src/window/capture.rs'
DISK_SPACE = SimpleNamespace(free=32 * 1024**3)
RGBA = bytes(range(16))
HASH_FAILURE = 'decoded spool differs from original writer RGBA hash'
RAW_BYTE_FAILURE = 'raw byte count differs from writer frame payload'


def fixture_commands(command, *, text=False, cwd=None):
    """Provide one tracked source and fixed provenance for the temporary checkout."""
    inventory = FIXTURE_SOURCE + ('\0' if '-z' in command else '\n')
    responses = {('git', 'ls-files'): inventory, ('git', 'rev-parse'): 'fixture-revision\n',
                 ('git', 'diff'): '', ('zstd', '--version'): 'fixture decoder\n'}
    output = responses[tuple(command[:2])]
    return output if text else output.encode()


def write_fixture_source(root):
    source = root / FIXTURE_SOURCE
    source.parent.mkdir(parents=True)
    source.write_text('fixture source\n')


class CaptureExit(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        write_fixture_source(self.root)
        (self.root / 'scripts').mkdir()
        for name in ('t2_load.py', 't2_writer_probe.py', 'capture_spool.py'):
            (self.root / 'scripts' / name).write_text('fixture helper\n')
        self.params = self.root / 'params.json'
        self.params.write_text('{}')
        self.binary = self.root / 'engine'
        self.binary.symlink_to(Path(__file__).with_name('child_fixture_exec.sh').resolve())
        (self.root / 'engine.body').write_text("""#!/usr/bin/env python3
import os, pathlib, sys
runtime = os.environ['CAPTURE_TEST_RUNTIME']
exit_code = int(os.environ['CAPTURE_TEST_EXIT'])
print(os.environ['CAPTURE_TEST_DIAGNOSTIC'], file=sys.stderr)
if runtime:
    sys.stdout.buffer.write(bytes.fromhex(os.environ['CAPTURE_TEST_PIXELS']))
    pathlib.Path(os.environ['THRUM_CAPTURE_RUNTIME'], 'runtime.json').write_text(runtime)
sys.exit(exit_code)
""")

    def run_capture(self, name, runtime, *, pixels=b'', exit_code=0, child_diagnostic='', clock=(0,),
                    admission='omit'):
        output = self.root / name
        args = argparse.Namespace(output=output, finalize=False, source='sdr', binary=self.binary,
            store=None, case=runtime['scenario'] if runtime else 'off', mode='realtime',
            extent=[2, 2], params=self.params, profile=False, defer=True, verify_only=True, admission=admission)
        encoding = 'zstd-delta' if (runtime or {}).get('spool_encoding') == 'ZstdDelta' else 'raw'
        environment = dict(CAPTURE_TEST_RUNTIME=json.dumps(runtime) if runtime else '',
                           CAPTURE_TEST_EXIT=str(exit_code), CAPTURE_TEST_PIXELS=pixels.hex(),
                           CAPTURE_TEST_DIAGNOSTIC=child_diagnostic,
                           THRUM_CAPTURE_ENCODING=encoding,
                           THRUM_CHILD_SHIM_BODY=str(self.root / 'engine.body'))
        wait4 = os.wait4
        driver_time = SimpleNamespace(monotonic=Mock(side_effect=clock), monotonic_ns=capture.time.monotonic_ns,
                                      sleep=Mock())

        def wait_for_fixture(pid, flags):
            self.assertEqual(flags, os.WNOHANG)
            # One pending poll advances the injected clock. Reap the real child
            # on the next poll without a scheduler-dependent polling loop.
            if len(clock) > 1 and wait.call_count == 1:
                return 0, 0, None
            return wait4(pid, 0)

        with patch.dict(os.environ, environment), \
                patch.multiple(capture, ROOT=self.root, console_observation=lambda: ({'locked': None}, ''),
                               permission_observation=lambda: {'denied': None, 'error': 'fixture'},
                               LoadRecord=lambda _: SimpleNamespace(finish=lambda: {}), time=driver_time), \
                patch.object(capture.shutil, 'disk_usage', return_value=DISK_SPACE), \
                patch.object(capture.platform, 'platform', return_value='fixture host'), \
                patch.object(capture.subprocess, 'check_output', side_effect=fixture_commands), \
                patch.object(capture.fcntl, 'fcntl'), patch.object(capture.os, 'fsync'), \
                patch.object(capture.os, 'wait4', side_effect=wait_for_fixture) as wait:
            result = self.run_driver(args)
        self.assertEqual(driver_time.monotonic.call_count, len(clock), result)
        self.assertEqual(driver_time.sleep.call_count, int(len(clock) > 1 and clock[1] < 90), result)
        return result

    def run_driver(self, args):
        with redirect_stdout(io.StringIO()) as stdout:
            try:
                capture.run(args)
            except SystemExit as exited:
                # A string SystemExit prints the diagnostic and exits 1 in the CLI.
                code = exited.code if isinstance(exited.code, int) else 1
                detail = str(exited.code)
            else:
                code, detail = 0, ''
        manifest = json.loads((args.output / 'manifest.json').read_text())
        child_log = args.output / 'stderr.txt'
        return code, manifest, stdout.getvalue() + detail + (child_log.read_text() if child_log.exists() else '')

    def finalize_capture(self, name, *, verify_only=True):
        return self.run_driver(argparse.Namespace(output=self.root / name, finalize=True, verify_only=verify_only))

    def finalize_command(self, name, *, path=None):
        output = self.root / name
        result = subprocess.run([sys.executable, str(capture.ROOT / 'scripts/capture_v1_runtime.py'),
            '--output', str(output), '--finalize', '--verify-only'], capture_output=True, text=True,
            env=dict(os.environ, PATH=str(path)) if path is not None else None)
        manifest = json.loads((output / 'manifest.json').read_text())
        return result.returncode, manifest, result.stdout + result.stderr

    def assert_verdict(self, result, expected, condition=None):
        code, manifest, diagnostics = result
        self.assertEqual(code, expected, (manifest, diagnostics))
        self.assertEqual(bool(manifest.get('could_not_judge')), expected == 75, manifest)
        if condition is not None:
            key = 'incomplete_conditions' if expected == 75 else 'failure'
            self.assertIn(condition, manifest[key], (manifest, diagnostics))
        if expected:
            self.assertFalse(manifest['complete'], manifest)
        return manifest

    @staticmethod
    def runtime(**overrides):
        return dict(dict(complete=True, backend='Metal', recipe='Portable',
            enabled_features='', pixel_source='Sdr', extent=[2, 2], scenario='off',
            opportunities=[], images=[], interval_complete=True,
            writer_result={'Ok': {'bytes': 0, 'encoded_bytes': 0}}), **overrides)

    def frame_runtime(self, *, complete=True, raw_bytes=len(RGBA), digest=None, spool_encoding='Raw', **overrides):
        return self.runtime(scenario='variants', spool_encoding=spool_encoding, complete=complete,
            interval_complete=complete, opportunities=[{'submitted': True, 'submission_id': 1}],
            images=[{'submission_id': 1, 'submit_ns': 1, 'map_observed_ns': 2}],
            writer_result={'Ok': {'bytes': raw_bytes, 'encoded_bytes': len(RGBA),
                                  'frame_sha256': [digest or hashlib.sha256(RGBA).hexdigest()]}}, **overrides)

    def test_delayed_valid_and_corrupt_capture(self):
        # Both children complete at the same simulated time, past the old 30 s
        # caller limit and within the production engine deadline.
        for corrupt in (False, True):
            with self.subTest(corrupt=corrupt):
                name = 'hash' if corrupt else 'valid-frame'
                digest = 'f' * 64 if corrupt else hashlib.sha256(RGBA).hexdigest()
                runtime = self.frame_runtime(complete=not corrupt, digest=digest)
                expected, condition = (1, HASH_FAILURE) if corrupt else (0, None)
                manifest = self.assert_verdict(
                    self.run_capture(name, runtime, pixels=RGBA, clock=(0, 31)), expected, condition)
                source = self.root / name / manifest['spool_file']
                self.assertEqual(source.read_bytes(), RGBA)
                self.assertEqual(manifest['extent'], [2, 2])
                self.assertEqual(bool(manifest.get('capture_complete')), not corrupt)
                if not corrupt:
                    finalized = self.assert_verdict(self.finalize_capture(name), 0)
                    self.assertTrue(finalized['complete'])
                    self.assertEqual(finalized['records'][0]['rgba_sha256'], digest)

        name = 'changed-spool'
        manifest = self.assert_verdict(
            self.run_capture(name, self.frame_runtime(), pixels=RGBA, clock=(0, 31)), 0)
        self.assertTrue(manifest['packaging_pending'])
        self.assertTrue(manifest['capture_complete'])
        self.assertFalse(manifest['complete'])
        (self.root / name / manifest['spool_file']).write_bytes(RGBA[::-1])
        self.assert_verdict(self.finalize_capture(name), 1, HASH_FAILURE)

    def test_real_capture_command(self):
        submitted = {'submitted': True, 'submission_id': 1}
        cases = [
            ('complete', 0, None, self.runtime()),
            ('ring', 75, 'ring_omissions: 1', self.runtime(complete=False, ring_omissions=1)),
            ('writer-deadline', 75, 'writer deadline',
             self.runtime(complete=False, writer_result={'Err': 'writer deadline'})),
            ('interval', 75, 'interval incomplete', self.runtime(complete=False, interval_complete=False)),
            ('overload', 75, 'world overload recoveries: 1',
             self.runtime(complete=False, world_overload_recoveries=[{'refused_ticks': 20}])),
            ('image-count', 75, 'image count 0/1', self.runtime(complete=False, opportunities=[submitted])),
            ('backend', 1, 'wrong backend', self.runtime(complete=False, backend='Vulkan')),
            ('join', 1, 'invalid runtime/record join', self.runtime(complete=False, images=[{'submission_id': 99}])),
            ('identity', 1, 'duplicate submission identity',
             self.runtime(complete=False, opportunities=[submitted, submitted])),
            ('source', 1, 'engine capture source differs', self.runtime(complete=False, pixel_source='NativeHistory')),
            ('encoded-bytes', 1, 'encoded byte count differs from writer',
             self.runtime(complete=False, writer_result={'Ok': {'bytes': 0, 'encoded_bytes': 1}})),
        ]
        for name, expected, condition, runtime in cases:
            with self.subTest(case=name):
                captured = self.assert_verdict(self.run_capture(name, runtime), expected, condition)
                self.assertEqual(bool(captured.get('capture_complete')), expected == 0, captured)
                self.assert_verdict(self.finalize_capture(name), expected, condition)

    def test_child_crash_missing_report_and_expired_wait_are_failures(self):
        for name, exit_code, condition, child_diagnostic in [
            ('crash', 1, 'game failed: exit 1', 'engine crashed'),
            ('missing', 0, 'runtime.json', ''),
            ('expired-wait', 1, 'game failed: exit 1', 'capture admission wait expired'),
            ('unsubstantiated-75', 75, 'game failed: exit 75', ''),
        ]:
            with self.subTest(case=name):
                result = self.run_capture(name, None, exit_code=exit_code, child_diagnostic=child_diagnostic)
                self.assert_verdict(result, 1, condition)
                if child_diagnostic:
                    self.assertIn(child_diagnostic, result[2])

    def test_process_deadline_is_failure(self):
        self.assert_verdict(self.run_capture('deadline', None, clock=(0, 91)), 1,
                            'engine capture process deadline')

    def test_finalize_preserves_a_failed_child_with_a_runtime_report(self):
        for exit_code in (1, 75):
            for complete in (True, False):
                with self.subTest(exit_code=exit_code, complete=complete):
                    name = f'child-{exit_code}-{complete}'
                    condition = f'game failed: exit {exit_code}'
                    captured = self.assert_verdict(
                        self.run_capture(name, self.frame_runtime(complete=complete),
                                         pixels=RGBA, exit_code=exit_code), 1, condition)
                    with self.assertRaisesRegex(ValueError, condition):
                        common.finish_t2(self.root / name)
                    result = self.finalize_command(name)
                    finalized = self.assert_verdict(result, 1, condition)
                    self.assertEqual(finalized['failure'], captured['failure'])
                    self.assertFalse(finalized.get('capture_complete'))
                    self.assertIn(condition, result[2])

    def test_matrix_hash_failure_survives_spool_restore(self):
        route = self.root / 'route.json'
        route.write_text(json.dumps({'checkpoints': [], 'cooked_root': 'fixture'}))
        encoded = subprocess.check_output(['zstd', '-qc'], input=RGBA)
        changed = subprocess.check_output(['zstd', '-qc'], input=RGBA[::-1])
        self.assertEqual(len(encoded), len(changed))
        for owner, capture_name, scenario, admission, encoding, original, corrupt in [
            (matrix1, 'portable-sun-sdr', 'pan', 'omit', 'Raw', RGBA, RGBA[::-1]),
            (matrix2, 'portable-render-stall-motion', 'render-stall', 'wait', 'ZstdDelta', encoded, changed),
        ]:
            with self.subTest(matrix=owner.__name__):
                runtime = self.frame_runtime(spool_encoding=encoding)
                runtime.update(scenario=scenario, admission_policy=admission)
                runtime['writer_result']['Ok']['encoded_bytes'] = len(original)
                name = owner.__name__ + '-capture'
                captured = self.assert_verdict(
                    self.run_capture(name, runtime, pixels=original, admission=admission), 0)
                original_directory = self.root / name
                output = self.root / owner.__name__

                def capture_arm(args, directory, name, options):
                    self.assertEqual(name, capture_name)
                    self.assertEqual(options.get('admission', 'omit'), admission)
                    retained = directory / name
                    shutil.copytree(original_directory, retained)
                    (retained / captured['spool_file']).write_bytes(corrupt)
                    return {'capture_complete': True}

                def native_arm(*args, **kwargs):
                    recipe = 'AppleTile' if os.environ['THRUM_RECIPE'] == 'apple-tile' else 'Portable'
                    return {'header': {'recipe': f'Ok({recipe})'}}

                with patch.multiple(owner, ROOT=self.root, ROUTE=route, validate_store=lambda *a: None,
                                    run_native=native_arm, run_t2=capture_arm), \
                        patch.object(owner.subprocess, 'check_output', side_effect=fixture_commands), \
                        redirect_stdout(io.StringIO()) as stdout:
                    code = run_matrix(owner.__name__, self.binary, self.root, output, self.root)
                report = json.loads((output / 'manifest.json').read_text())
                self.assertEqual(code, 1, (report, stdout.getvalue()))
                self.assertEqual(report['failures'], [HASH_FAILURE])
                retained = output / capture_name
                failed = json.loads((retained / 'manifest.json').read_text())
                self.assertEqual(failed['failure'], HASH_FAILURE)
                self.assertFalse(failed['capture_complete'])
                self.assertFalse(failed['complete'])
                self.assertEqual(failed['session_id'], captured['session_id'])

                (retained / captured['spool_file']).write_bytes(original)
                refused = self.assert_verdict(self.finalize_command(retained), 1, HASH_FAILURE)
                self.assertEqual(refused['session_id'], captured['session_id'])

    def test_checkpoint_spool_mismatch_survives_restore(self):
        name = 'checkpoint-source'
        self.assert_verdict(self.run_capture(name, self.frame_runtime(), pixels=RGBA), 0)
        output = self.root / name
        source = output / 'frames.rgba'

        def change_spool_after_verification(*args, **kwargs):
            runtime = capture.finalize(*args, **kwargs)
            source.write_bytes(RGBA[::-1])
            return runtime

        with patch.object(common, 'finalize', side_effect=change_spool_after_verification):
            with self.assertRaisesRegex(ValueError, HASH_FAILURE):
                common.finish_t2(output)
        source.write_bytes(RGBA)
        report = output / 'runtime.json'
        unavailable = output / 'runtime.saved.json'
        report.rename(unavailable)
        with self.assertRaisesRegex(ValueError, HASH_FAILURE):
            common.finish_t2(output)
        unavailable.rename(report)
        self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)

    def test_matrix_finalization_keeps_source_and_output_errors_retryable(self):
        name = 'checkpoint-retry'
        self.assert_verdict(self.run_capture(name, self.frame_runtime(), pixels=RGBA), 0)
        output = self.root / name
        manifest = output / 'manifest.json'
        runtime = output / 'runtime.json'
        unavailable = output / 'runtime.saved.json'
        runtime.rename(unavailable)
        with self.assertRaises(FileNotFoundError):
            common.finish_t2(output)
        intermediate = json.loads(manifest.read_text())
        self.assertIn('runtime.json', intermediate['verification_failure'])
        self.assertFalse(intermediate['complete'])
        self.assertTrue(intermediate['capture_complete'])
        unavailable.rename(runtime)

        with patch.object(common, 'package', side_effect=OSError('output write failed')):
            with self.assertRaisesRegex(OSError, 'output write failed'):
                common.finish_t2(output)
        intermediate = json.loads(manifest.read_text())
        self.assertNotIn('verification_failure', intermediate)
        self.assertNotIn('failure', intermediate)
        self.assertTrue(intermediate['complete'])
        self.assertTrue(intermediate['capture_complete'])

        self.assertTrue(common.finish_t2(output)['complete'])
        self.assertEqual((output / 'checkpoint-0.rgba8').read_bytes(), RGBA)

    def test_raw_byte_mismatch_wins_over_incomplete_interval(self):
        for complete in (True, False):
            with self.subTest(complete=complete):
                correct = self.frame_runtime(complete=complete)
                incorrect = self.frame_runtime(complete=complete, raw_bytes=len(RGBA) - 1)
                self.assert_verdict(self.run_capture(f'incorrect-{complete}', incorrect, pixels=RGBA),
                                    1, RAW_BYTE_FAILURE)

                name = f'changed-{complete}'
                expected, condition = (0, None) if complete else (75, 'interval incomplete')
                self.assert_verdict(self.run_capture(name, correct, pixels=RGBA), expected, condition)
                self.assert_verdict(self.finalize_command(name), expected, condition)
                # Corrupt the writer's count after capture so finalization must
                # detect the mismatch independently of the capture verdict.
                (self.root / name / 'runtime.json').write_text(json.dumps(incorrect))
                result = self.finalize_command(name)
                self.assert_verdict(result, 1, RAW_BYTE_FAILURE)
                self.assertIn(RAW_BYTE_FAILURE, result[2])

    def test_writer_omission_with_consistent_retained_bytes_is_unjudged(self):
        runtime = self.frame_runtime(complete=False, writer_omissions=1)
        runtime['opportunities'].append({'submitted': True, 'submission_id': 2})
        runtime['images'].append({'submission_id': 2, 'submit_ns': 3, 'map_observed_ns': 4})
        self.assert_verdict(self.run_capture('omission', runtime, pixels=RGBA), 75, 'writer_omissions: 1')
        self.assert_verdict(self.finalize_command('omission'), 75, 'writer_omissions: 1')

    def test_retained_frames_must_join_images_before_interval_verdict(self):
        condition = 'retained frames do not match the runtime/record join'
        for complete in (True, False):
            for frame_count in (0, 2):
                with self.subTest(complete=complete, frame_count=frame_count):
                    correct = self.frame_runtime(complete=complete)
                    incorrect = self.frame_runtime(complete=complete)
                    extra = RGBA[::-1]
                    frames = [RGBA, extra][:frame_count]
                    pixels = b''.join(frames)
                    incorrect['writer_result']['Ok'].update(
                        bytes=len(pixels), encoded_bytes=len(pixels), frames=frame_count,
                        frame_sha256=[hashlib.sha256(frame).hexdigest() for frame in frames])
                    self.assert_verdict(self.run_capture(f'incorrect-{complete}-{frame_count}', incorrect,
                                                        pixels=pixels), 1, condition)
                    name = f'changed-{complete}-{frame_count}'
                    self.assert_verdict(self.run_capture(name, correct, pixels=RGBA), 0 if complete else 75)
                    output = self.root / name
                    (output / 'runtime.json').write_text(json.dumps(incorrect))
                    (output / 'frames.rgba').write_bytes(pixels)
                    self.assert_verdict(self.finalize_capture(name), 1, condition)

    def test_preview_encoder_failure_can_be_retried(self):
        name = 'retry-preview'
        self.assert_verdict(self.run_capture(name, self.frame_runtime(interval_end_ns=8_333_334),
                                            pixels=RGBA), 0)

        def encode(command, *, check):
            self.assertTrue(check)
            self.assertEqual(command[0], 'ffmpeg')
            self.assertIn('-nostdin', command)
            self.assertIn('-y', command)
            Path(command[-1]).write_bytes(b'preview output')

        def fail_contact_sheet(command, *, check):
            if command[-1].endswith('contact.png'):
                raise subprocess.CalledProcessError(7, command)
            encode(command, check=check)

        with patch.object(capture.subprocess, 'run', side_effect=fail_contact_sheet):
            code, manifest, diagnostic = self.finalize_capture(name, verify_only=False)
        self.assertEqual(code, 1, (manifest, diagnostic))
        self.assertIn('returned non-zero exit status 7', manifest['packaging_failure'])
        self.assertIn('returned non-zero exit status 7', diagnostic)
        self.assertNotIn('failure', manifest)
        self.assertTrue(manifest['capture_complete'])
        self.assertTrue(manifest['packaging_pending'])
        self.assertFalse(manifest['complete'])
        self.assertTrue((self.root / name / 'preview-1x.mp4').is_file())

        with patch.object(capture.subprocess, 'run') as encoder:
            manifest = self.assert_verdict(self.finalize_capture(name), 0)
            encoder.assert_not_called()
        self.assertEqual(manifest['records'][0]['rgba_sha256'], hashlib.sha256(RGBA).hexdigest())
        self.assertTrue(manifest['packaging_pending'])
        self.assertIn('returned non-zero exit status 7', manifest['packaging_failure'])
        pts = b'{"frames":[{"best_effort_timestamp_time":"0"},{"best_effort_timestamp_time":"0.008333"}]}'
        with patch.object(capture.subprocess, 'run', side_effect=encode) as encoder, \
                patch.object(capture.subprocess, 'check_output', return_value=pts):
            manifest = self.assert_verdict(self.finalize_capture(name, verify_only=False), 0)
            self.assertEqual(encoder.call_count, 2)
        self.assertTrue(manifest['complete'])
        self.assertFalse(manifest['packaging_pending'])
        self.assertNotIn('packaging_failure', manifest)
        self.assertTrue((self.root / name / 'contact.png').is_file())

        # Older manifests stored preview launch and exit errors under failure.
        for error in (FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT), 'ffmpeg'),
                      subprocess.CalledProcessError(7, ['ffmpeg', '-v', 'error']),
                      "Command '['ffmpeg', '-v', 'error']' returned non-zero exit status 7."):
            with self.subTest(error=error):
                legacy = dict(manifest, complete=False, packaging_pending=True, failure=str(error))
                (self.root / name / 'manifest.json').write_text(json.dumps(legacy))
                with patch.object(capture.subprocess, 'run', side_effect=encode) as encoder, \
                        patch.object(capture.subprocess, 'check_output', return_value=pts):
                    finalized = self.assert_verdict(self.finalize_capture(name, verify_only=False), 0)
                    self.assertEqual(encoder.call_count, 2)
                self.assertFalse(finalized['packaging_pending'])
                self.assertNotIn('failure', finalized)
                self.assertNotIn('packaging_failure', finalized)

    def test_unavailable_zstd_can_be_retried(self):
        encoded = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA)
        changed = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA[::-1])
        self.assertEqual(len(changed), len(encoded))
        without_decoder = self.root / 'empty-path'
        without_decoder.mkdir()
        for outcome in ('complete', 'corrupt', 'incomplete'):
            with self.subTest(outcome=outcome):
                complete = outcome != 'incomplete'
                runtime = self.frame_runtime(complete=complete, spool_encoding='ZstdDelta')
                runtime['writer_result']['Ok']['encoded_bytes'] = len(encoded)
                captured = self.assert_verdict(self.run_capture(outcome, runtime, pixels=encoded),
                                               0 if complete else 75)
                output = self.root / outcome
                source = output / 'frames.zst'
                runtime_path = output / 'runtime.json'
                submitted_report = runtime_path.read_bytes()

                result = self.finalize_command(outcome, path=without_decoder)
                failed = self.assert_verdict(result, 1)
                detail = 'could not start independent zstd decoder'
                self.assertNotIn('failure', failed)
                self.assertIn(detail, failed['verification_failure'])
                self.assertIn(detail, result[2])
                self.assertEqual(failed['capture_complete'], captured['capture_complete'])
                self.assertTrue(failed['packaging_pending'])
                self.assertEqual(source.read_bytes(), encoded)
                self.assertEqual(runtime_path.read_bytes(), submitted_report)

                if outcome == 'corrupt':
                    source.write_bytes(changed)
                    final = self.assert_verdict(self.finalize_command(outcome), 1, HASH_FAILURE)
                    self.assert_verdict(self.finalize_command(outcome), 1, HASH_FAILURE)
                elif complete:
                    final = self.assert_verdict(self.finalize_command(outcome), 0)
                    self.assertTrue(final['complete'])
                    self.assertFalse(final['packaging_pending'])
                    self.assertEqual(final['lossless_source_archive']['decoded_frames_verified'], 1)
                    self.assertEqual(final['records'][0]['rgba_sha256'], hashlib.sha256(RGBA).hexdigest())
                else:
                    final = self.assert_verdict(self.finalize_command(outcome), 75, 'interval incomplete')
                self.assertNotIn('verification_failure', final)

    @unittest.skipIf(os.geteuid() == 0, 'root can read files with mode 000')
    def test_unreadable_retained_source_can_be_retried(self):
        encoded = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA)
        for member in ('runtime.json', 'frames.rgba', 'frames.zst'):
            with self.subTest(member=member):
                compressed = member == 'frames.zst'
                pixels = encoded if compressed else RGBA
                runtime = self.frame_runtime(spool_encoding='ZstdDelta' if compressed else 'Raw')
                writer = runtime['writer_result']['Ok']
                writer['encoded_bytes'] = len(pixels)
                captured = self.assert_verdict(self.run_capture(member, runtime, pixels=pixels), 0)
                output = self.root / member
                source = output / member
                report = output / 'runtime.json'
                spool = output / captured['spool_file']
                report_bytes = report.read_bytes()
                original_mode = source.stat().st_mode
                source.chmod(0)
                try:
                    denied = self.finalize_command(member)
                finally:
                    source.chmod(original_mode)
                failed = self.assert_verdict(denied, 1)
                self.assertIn('Permission denied', denied[2])
                self.assertIn(member, failed['verification_failure'])
                self.assertNotIn('failure', failed)
                self.assertTrue(failed['capture_complete'])
                self.assertTrue(failed['packaging_pending'])

                verified = self.assert_verdict(self.finalize_command(member), 0)
                self.assertTrue(verified['complete'])
                self.assertFalse(verified['packaging_pending'])
                self.assertNotIn('verification_failure', verified)
                self.assertEqual(verified['records'][0]['rgba_sha256'], writer['frame_sha256'][0])
                self.assertEqual(verified['lossless_source_archive']['decoded_frames_verified'], 1)
                self.assertEqual(report.read_bytes(), report_bytes)
                self.assertEqual(spool.read_bytes(), pixels)

    def test_legacy_tool_launch_failure_can_be_retried(self):
        encoded = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA)
        changed = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA[::-1])
        self.assertEqual(len(changed), len(encoded))
        runtime = self.frame_runtime(spool_encoding='ZstdDelta', interval_end_ns=8_333_334)
        report = runtime['writer_result']['Ok']
        report['encoded_bytes'] = len(encoded)
        original_hash = report['frame_sha256'][0]
        for tool, already_verified in (('zstd', False), ('zstd', True), ('ffmpeg', False), ('ffprobe', False)):
            with self.subTest(tool=tool, already_verified=already_verified):
                name = f'{tool}-{already_verified}'
                manifest = self.assert_verdict(self.run_capture(name, runtime, pixels=encoded), 0)
                output = self.root / name
                source = output / 'frames.zst'
                runtime_path = output / 'runtime.json'
                submitted_report = runtime_path.read_bytes()
                # An old retry or an old preview failure may leave verified records with failure.
                if already_verified or tool != 'zstd':
                    manifest = self.assert_verdict(self.finalize_command(name), 0)
                if tool != 'zstd':
                    manifest.update(complete=False, packaging_pending=True)
                manifest['could_not_judge'] = False
                failure = str(FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT), tool))
                manifest['failure'] = failure
                legacy = json.dumps(manifest)
                manifest_path = output / 'manifest.json'
                manifest_path.write_text(legacy)

                verified = self.assert_verdict(self.finalize_command(name), 0)
                self.assertTrue(verified['capture_complete'])
                self.assertEqual(verified['records'][0]['rgba_sha256'], original_hash)
                self.assertEqual(verified['lossless_source_archive']['decoded_frames_verified'], 1)
                self.assertNotIn('failure', verified)
                if tool != 'zstd':
                    self.assertTrue(verified['packaging_pending'])
                    self.assertEqual(verified['packaging_failure'], failure)
                else:
                    self.assertFalse(verified['packaging_pending'])
                self.assertEqual(source.read_bytes(), encoded)
                self.assertEqual(runtime_path.read_bytes(), submitted_report)

                # A stale success and its digest cannot stand in for re-reading the spool.
                manifest_path.write_text(legacy)
                source.write_bytes(changed)
                self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)
                source.write_bytes(encoded)
                self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)

    def test_legacy_retained_source_access_failure_can_be_retried(self):
        name = "owner's capture"
        runtime = self.frame_runtime()
        manifest = self.assert_verdict(self.run_capture(name, runtime, pixels=RGBA), 0)
        output = self.root / name
        manifest_path = output / 'manifest.json'
        source = output / 'frames.rgba'
        original_hash = runtime['writer_result']['Ok']['frame_sha256'][0]
        report = (output / 'runtime.json').read_bytes()

        for member in ('runtime.json', 'frames.rgba'):
            with self.subTest(member=member):
                # The pre-WP5 finalizer stored str(error), including the old path.
                old_path = self.root / "archive's old location" / member
                failure = str(PermissionError(errno.EACCES, os.strerror(errno.EACCES), str(old_path)))
                legacy = dict(manifest, failure=failure, could_not_judge=False)
                manifest_path.write_text(json.dumps(legacy))

                verified = self.assert_verdict(self.finalize_command(name), 0)
                self.assertEqual(verified['records'][0]['rgba_sha256'], original_hash)
                self.assertEqual(verified['lossless_source_archive']['decoded_frames_verified'], 1)
                self.assertFalse(verified['packaging_pending'])
                self.assertNotIn('failure', verified)
                self.assertNotIn('verification_failure', verified)
                self.assertNotIn('packaging_failure', verified)
                self.assertEqual(source.read_bytes(), RGBA)
                self.assertEqual((output / 'runtime.json').read_bytes(), report)

                manifest_path.write_text(json.dumps(legacy))
                source.write_bytes(RGBA[::-1])
                self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)
                source.write_bytes(RGBA)
                self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)

                manifest_path.write_text(json.dumps(dict(legacy, capture_complete=False)))
                self.assert_verdict(self.finalize_command(name), 1, failure)

    def test_legacy_incomplete_source_access_failure_can_be_retried(self):
        encoded = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA)
        changed = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA[::-1])
        self.assertEqual(len(changed), len(encoded))
        for member in ('frames.rgba', 'frames.zst'):
            with self.subTest(member=member):
                compressed = member == 'frames.zst'
                pixels = encoded if compressed else RGBA
                runtime = self.frame_runtime(complete=False,
                                             spool_encoding='ZstdDelta' if compressed else 'Raw')
                runtime['writer_result']['Ok']['encoded_bytes'] = len(pixels)
                captured = self.assert_verdict(self.run_capture(member, runtime, pixels=pixels),
                                               75, 'interval incomplete')
                output = self.root / member
                source = output / member
                manifest_path = output / 'manifest.json'
                report = (output / 'runtime.json').read_bytes()
                # A pre-WP5 deferred read denial replaced the diagnostic and
                # cleared could_not_judge, leaving incomplete_conditions intact.
                failure = ('truncated lossless spool' if compressed else
                           str(PermissionError(errno.EACCES, os.strerror(errno.EACCES), str(source))))
                legacy = json.dumps(dict(captured, could_not_judge=False, failure=failure))
                manifest_path.write_text(legacy)

                retried = self.assert_verdict(self.finalize_command(member), 75, 'interval incomplete')
                self.assertEqual(retried['failure'], captured['failure'])
                self.assertNotIn('verification_failure', retried)
                self.assertEqual(source.read_bytes(), pixels)
                self.assertEqual((output / 'runtime.json').read_bytes(), report)

                manifest_path.write_text(legacy)
                source.write_bytes(changed if compressed else RGBA[::-1])
                refused = self.assert_verdict(self.finalize_command(member), 1, HASH_FAILURE)
                self.assertNotIn('incomplete_conditions', refused)
                source.write_bytes(pixels)
                self.assert_verdict(self.finalize_command(member), 1, HASH_FAILURE)

    def test_legacy_zstd_open_error_reported_as_truncation_is_rechecked(self):
        name = 'retained-zstd-open'
        encoded = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA)
        runtime = self.frame_runtime(spool_encoding='ZstdDelta')
        writer = runtime['writer_result']['Ok']
        writer['encoded_bytes'] = len(encoded)
        captured = self.assert_verdict(self.run_capture(name, runtime, pixels=encoded), 0)
        output = self.root / name
        manifest_path = output / 'manifest.json'
        source = output / 'frames.zst'
        failure = 'truncated lossless spool'
        legacy = json.dumps(dict(captured, failure=failure, could_not_judge=False))
        manifest_path.write_text(legacy)

        verified = self.assert_verdict(self.finalize_command(name), 0)
        self.assertEqual(verified['records'][0]['rgba_sha256'], writer['frame_sha256'][0])
        self.assertNotIn('failure', verified)
        self.assertFalse(verified['packaging_pending'])
        self.assertEqual(source.read_bytes(), encoded)

        # The byte count still matches, but the damaged stream cannot yield a frame.
        manifest_path.write_text(legacy)
        source.write_bytes(bytes(len(encoded)))
        refused = self.assert_verdict(self.finalize_command(name), 1, failure)
        self.assertFalse(refused['capture_complete'])
        source.write_bytes(encoded)
        self.assert_verdict(self.finalize_command(name), 1, failure)

    def test_legacy_png_write_failure_can_be_retried(self):
        name = 'retained-png'
        runtime = self.frame_runtime(spool_encoding='ZstdDelta')
        encoded = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA)
        changed = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA[::-1])
        self.assertEqual(len(changed), len(encoded))
        report = runtime['writer_result']['Ok']
        report['encoded_bytes'] = len(encoded)
        manifest = self.assert_verdict(self.run_capture(name, runtime, pixels=encoded), 0)
        output = self.root / name
        source = output / 'frames.zst'
        runtime_path = output / 'runtime.json'
        submitted_report = runtime_path.read_bytes()
        manifest_path = output / 'manifest.json'
        # The old CLI recorded the absolute path before this archive was moved.
        failed_png = self.root / "owner's capture" / 'png' / '000001.png'
        failure = str(PermissionError(errno.EACCES, os.strerror(errno.EACCES), str(failed_png)))
        legacy = dict(manifest, failure=failure, could_not_judge=False)
        manifest_path.write_text(json.dumps(legacy))

        verified = self.assert_verdict(self.finalize_command(name), 0)
        self.assertEqual(verified['records'][0]['rgba_sha256'], report['frame_sha256'][0])
        self.assertTrue(verified['packaging_pending'])
        self.assertEqual(verified['packaging_failure'], failure)
        self.assertFalse((output / 'png').exists())

        manifest_path.write_text(json.dumps(legacy))
        with patch.object(capture, 'preview') as preview:
            packaged = self.assert_verdict(self.finalize_capture(name, verify_only=False), 0)
            preview.assert_called_once()
        self.assertTrue((output / 'png' / '000001.png').is_file())
        self.assertFalse(packaged['packaging_pending'])
        self.assertNotIn('failure', packaged)
        self.assertNotIn('packaging_failure', packaged)
        self.assertEqual(packaged['records'][0]['rgba_sha256'], report['frame_sha256'][0])
        self.assertEqual(source.read_bytes(), encoded)
        self.assertEqual(runtime_path.read_bytes(), submitted_report)

        manifest_path.write_text(json.dumps(legacy))
        source.write_bytes(changed)
        self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)
        source.write_bytes(encoded)
        self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)

    def test_legacy_filename_free_write_failure_can_be_retried(self):
        name = 'retained-storage-error'
        encoded = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA)
        runtime = self.frame_runtime(spool_encoding='ZstdDelta')
        writer = runtime['writer_result']['Ok']
        writer['encoded_bytes'] = len(encoded)
        manifest = self.assert_verdict(self.run_capture(name, runtime, pixels=encoded), 0)
        output = self.root / name
        manifest_path = output / 'manifest.json'
        source = output / 'frames.zst'
        png = output / 'png' / '000001.png'
        for code in (errno.EFBIG, errno.ENOSPC, errno.EDQUOT, errno.EIO):
            with self.subTest(errno=code):
                failure = str(OSError(code, os.strerror(code)))
                legacy = dict(manifest, failure=failure, could_not_judge=False)
                manifest_path.write_text(json.dumps(legacy))
                verified = self.assert_verdict(self.finalize_command(name), 0)
                self.assertTrue(verified['packaging_pending'])
                self.assertEqual(verified['packaging_failure'], failure)
                self.assertEqual(verified['records'][0]['rgba_sha256'], writer['frame_sha256'][0])

                manifest_path.write_text(json.dumps(legacy))
                with patch.object(capture, 'preview') as preview:
                    packaged = self.assert_verdict(self.finalize_capture(name, verify_only=False), 0)
                    preview.assert_called_once()
                self.assertTrue(png.is_file())
                png.unlink()
                self.assertFalse(packaged['packaging_pending'])
                self.assertNotIn('failure', packaged)
                self.assertNotIn('packaging_failure', packaged)

                # The same error can be recorded while flushing the capture spool.
                failed_capture = dict(legacy, capture_complete=False, packaging_pending=False)
                manifest_path.write_text(json.dumps(failed_capture))
                self.assert_verdict(self.finalize_command(name), 1, failure)

        storage_failure = str(OSError(errno.ENOSPC, os.strerror(errno.ENOSPC)))
        manifest_path.write_text(json.dumps(dict(manifest, failure=storage_failure, could_not_judge=False)))
        changed = subprocess.check_output(['zstd', '-q', '-c'], input=RGBA[::-1])
        self.assertEqual(len(changed), len(encoded))
        source.write_bytes(changed)
        self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)
        source.write_bytes(encoded)
        self.assert_verdict(self.finalize_command(name), 1, HASH_FAILURE)


class MatrixExit(unittest.TestCase):
    def test_both_real_matrix_paths_and_native_adapter(self):
        cases = [
            ('complete', 0, None), ('incomplete', 75, 'ring_omissions: 1'),
            ('bytes', 1, 'bytes differs before motion'), ('identity', 1, 'identity differs before motion'),
            ('crash', 1, 'crash'), ('missing', 1, 'missing'), ('timeout', 1, 'timed out after 180 seconds'),
        ]
        for owner in [matrix1, matrix2]:
            for outcome, expected, condition in cases:
                with self.subTest(matrix=owner.__name__, outcome=outcome), tempfile.TemporaryDirectory() as temporary:
                    root = Path(temporary)
                    write_fixture_source(root)
                    route = root / 'route.json'
                    route.write_text(json.dumps({'checkpoints': [], 'render_extent': [1920, 1080], 'cooked_root': 'fixture'}))
                    binary = root / 'binary'
                    binary.write_bytes(b'fixture')
                    options = []

                    def native(*args, **kwargs):
                        if outcome in ('bytes', 'identity'):
                            raise ValueError(f'{outcome} differs before motion')
                        return {'header': {'recipe': f"Ok({'AppleTile' if os.environ['THRUM_RECIPE'] == 'apple-tile' else 'Portable'})"}}

                    def motion(args, directory, name, selected):
                        options.append(selected)
                        if selected['mode'] == 'realtime':
                            if outcome == 'incomplete':
                                raise CaptureUnjudged(f'{name}: ring_omissions: 1')
                            if outcome == 'timeout':
                                raise subprocess.TimeoutExpired('capture', 180)
                            if outcome in ('crash', 'missing'):
                                raise ValueError(outcome)
                        return {}

                    with patch.multiple(owner, ROOT=root, ROUTE=route, validate_store=lambda *a: None,
                            run_native=native, run_t2=motion, finish_t2=lambda *a, **k: {}), \
                            patch.object(owner.subprocess, 'check_output', side_effect=fixture_commands), \
                            patch.object(matrix1, 'retained_comparison', return_value={}), \
                            redirect_stdout(io.StringIO()) as stdout:
                        code = run_matrix(owner.__name__, binary, root, root / 'output', root)
                    report = json.loads((root / 'output/manifest.json').read_text())
                    self.assertEqual(code, expected, (report, stdout.getvalue()))
                    self.assertEqual(report['passed'], expected == 0, report)
                    self.assertEqual(bool(report.get('could_not_judge')), expected == 75, report)
                    if condition:
                        self.assertIn(condition, report['failures'][0], report)
                    if outcome in ('bytes', 'identity'):
                        self.assertFalse(options, 'a prior comparison failure must stop before incomplete motion')
                    for selected in options:
                        self.assertEqual(selected.get('admission'), 'wait' if selected['mode'] == 'realtime' else None)
                    if expected == 75:
                        self.assertIn(condition, report['incomplete_capture'])

    def test_real_capture_wrapper_child_status(self):
        for status, qualified, condition, error in [
            (0, False, None, None), (1, False, None, ValueError),
            (75, True, 'ring_omissions: 3', CaptureUnjudged),
            (75, False, 'ring_omissions: 3', ValueError),
            (75, True, None, ValueError), (75, True, '', ValueError),
            (75, True, ' \t', ValueError), (75, True, 3, ValueError),
        ]:
            with self.subTest(status=status, qualified=qualified, condition=condition), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                (root / 'capture').mkdir()
                manifest = {'capture_complete': status == 0, 'could_not_judge': qualified}
                if condition is not None:
                    manifest['incomplete_conditions'] = condition
                (root / 'capture/manifest.json').write_text(json.dumps(manifest))
                args = argparse.Namespace(binary=root / 'binary', store=root)
                # The stand-in is an actual child; run_t2 reads its exit as in production.
                real_run = subprocess.run
                def child(command, *, timeout, **kwargs):
                    self.assertEqual(timeout, 180)
                    return real_run([sys.executable, '-c', f'raise SystemExit({status})'], **kwargs)
                with patch.object(common.subprocess, 'run', side_effect=child), \
                        patch.object(common.shutil, 'disk_usage', return_value=DISK_SPACE):
                    if error:
                        detail = condition if error is CaptureUnjudged else f'T2 capture failed: exit {status}'
                        with self.assertRaisesRegex(error, detail) as refused:
                            common.run_t2(args, root, 'capture', {})
                        self.assertIs(type(refused.exception), error)
                    else:
                        self.assertTrue(common.run_t2(args, root, 'capture', {})['capture_complete'])


class VerifierExit(unittest.TestCase):
    def test_latest_unjudged_and_latest_failure_keep_their_captures(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name, fields in [('verify-1', {'error': 'old failure'}),
                                 ('verify-2', {'error': 'latest failure'}),
                                 ('verify-3', {'error': 'ring', 'could_not_judge': True}),
                                 ('verify-4', {'passed': True})]:
                directory = root / verifier.SCRATCH / name
                (directory / 'capture').mkdir(parents=True)
                (directory / 'record.json').write_text(json.dumps(dict(seconds=1, **fields)))
            verifier.prune_scratch(root)
            self.assertTrue((root / verifier.SCRATCH / 'verify-2/capture').exists())
            self.assertTrue((root / verifier.SCRATCH / 'verify-3/capture').exists())
            self.assertFalse((root / verifier.SCRATCH / 'verify-1/capture').exists())
            self.assertFalse((root / verifier.SCRATCH / 'verify-4/capture').exists())

    def test_full_verifier_exit_and_record(self):
        cases = [
            ('complete', 0, 0, None), ('incomplete', 75, 75, 'portable-route-motion: writer deadline'),
            ('bytes', 1, 1, 'matrix bytes'), ('identity', 1, 1, 'matrix identity'),
            ('crash', 1, 1, 'matrix crash'), ('missing', 0, 1, 'manifest.json'),
            ('timeout', None, 1, 'timed out after 3000 seconds'),
            ('unexpected75', 75, 1, 'failed (exit 75)'),
            ('missing-condition', 75, 1, 'failed (exit 75)'),
            ('empty-condition', 75, 1, 'failed (exit 75)'),
            ('blank-condition', 75, 1, 'failed (exit 75)'),
            ('non-text-condition', 75, 1, 'failed (exit 75)'),
        ]
        for outcome, child_exit, expected, condition in cases:
            with self.subTest(outcome=outcome), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                (root / 'reference').write_text('pixels')
                (root / 'target/release').mkdir(parents=True)
                (root / 'target/release/v1-game').write_text('binary')
                from test_exact_baselines import fixture_route, matrix_fixture
                fixture_route(root)
                entry = {'id': 'native', 'owner': 'APPLE-TILE', 'reference': 'reference',
                         'comparisons': ['scripts/apple_tile_m1.py', 'scripts/apple_tile_m2.py']}
                real_run = subprocess.run
                def child(command, **kwargs):
                    if command[0] == 'env' and command[1].startswith('THRUM_V1_WEB_OUTPUT='):
                        web = Path(command[1].split('=', 1)[1])
                        web.mkdir()
                        (web / 'v1_game_bg.wasm').write_bytes(b'wasm')
                    if 'scripts/exact_baselines_native.py' not in command:
                        return 0
                    if outcome == 'timeout':
                        raise subprocess.TimeoutExpired(command, 3000)
                    directory = Path(command[command.index('--output') + 1])
                    directory.mkdir()
                    if outcome != 'missing':
                        manifest = matrix_fixture(verifier, directory.name, 'fixed')
                        manifest.update(passed=outcome == 'complete',
                                        binary_sha256=verifier.sha(root / 'target/release/v1-game'),
                                        could_not_judge=child_exit == 75 and outcome != 'unexpected75')
                        if outcome != 'missing-condition':
                            manifest['incomplete_capture'] = {
                                'empty-condition': '', 'blank-condition': ' \t', 'non-text-condition': 3,
                            }.get(outcome, 'portable-route-motion: writer deadline')
                        (directory / 'manifest.json').write_text(json.dumps(manifest))
                    return real_run([sys.executable, '-c',
                                     f'print("matrix {outcome}"); raise SystemExit({child_exit})'],
                                    stdout=kwargs['stream']).returncode

                with patch.object(verifier, 'registry', return_value={'baselines': [entry]}), \
                        patch.object(verifier, 'git', side_effect=lambda *a, **k: '' if a[0] == 'status' else 'revision'), \
                        patch.object(verifier, 'content_key', return_value='key'), \
                        patch.object(verifier, 'git_version_command', return_value='fixture'), \
                        patch.object(verifier.shutil, 'disk_usage', return_value=DISK_SPACE), \
                        patch.object(verifier.os, 'getloadavg', return_value=(0, 0, 0)), \
                        patch.object(verifier.subprocess, 'check_output', side_effect=fixture_commands), \
                        patch('run_v1_showcase.store_root', return_value='root'), \
                        patch.object(verifier, 'run_stage', side_effect=child), \
                        redirect_stdout(io.StringIO()) as stdout, redirect_stderr(io.StringIO()) as stderr:
                    code = verifier.verify(root)
                record = json.loads(next(root.glob('tmp/baseline-guard/verify-*/record.json')).read_text())
                self.assertEqual(code, expected, (record, stdout.getvalue(), stderr.getvalue()))
                self.assertEqual(record['passed'], expected == 0, record)
                self.assertEqual(bool(record.get('could_not_judge')), expected == 75, record)
                if condition:
                    self.assertIn(condition, record['error'], (record, stderr.getvalue()))
                if expected == 75:
                    self.assertIn('portable-route-motion', record['incomplete_capture'])


if __name__ == '__main__':
    unittest.main()
