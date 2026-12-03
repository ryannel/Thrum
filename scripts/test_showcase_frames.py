"""Known answers for the exit frame reporter's deadline and callback accounting."""

import os
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock, patch

from run_v1_showcase import Failure, bounded_capture, require_drawn_exit_publication
from showcase_cost_capture import iostat_idle_samples, verify_observer_host, verify_paired_host
from showcase_frames import (MacWindowInterrupted, chrome_callback_misses, chrome_present_gaps,
                             mac_opportunities, mac_row_window, wait_for_route_record)


class ExitPublicationTests(unittest.TestCase):
    def test_requires_both_draw_residency_values_even_after_pixel_equality(self):
        route = {'cooked_root': 'ab' * 32, 'cooked_generation': 1}
        drawn = {'cooked_root': route['cooked_root'], 'generation': 1}
        require_drawn_exit_publication(drawn, route, 'control arm')
        for bad in (None, {}, {'cooked_root': drawn['cooked_root']},
                    {'generation': 1}, {**drawn, 'generation': 2},
                    {**drawn, 'cooked_root': 'cd' * 32}):
            with self.subTest(drawn=bad), self.assertRaisesRegex(Failure, 'control arm: drawn publication'):
                require_drawn_exit_publication(bad, route, 'control arm')


class CaptureLockTests(unittest.TestCase):
    def test_explicit_lock_without_manager_never_admits_either_capture(self):
        with patch.dict(os.environ, {'ORCHESTRATE_SCRIPT': ''}), patch('run_v1_showcase.subprocess.run') as child:
            for name in ('gpu', 'chrome'):
                with self.subTest(name=name), self.assertRaisesRegex(Failure, 'set ORCHESTRATE_SCRIPT'):
                    bounded_capture(name, ['not-started'], None, 1)
            child.assert_not_called()

    def test_deadline_starts_after_admission_and_stops_the_active_capture(self):
        with TemporaryDirectory() as directory:
            manager = Path(directory) / 'lock.py'
            manager.write_text(
                'import subprocess, sys, time\n'
                'assert sys.argv[1:4] == ["lock", "chrome", "--"]\n'
                'time.sleep(.4)\n'
                'sys.exit(subprocess.run(sys.argv[4:]).returncode)\n')
            log_path = Path(directory) / 'capture.log'
            with patch.dict(os.environ, {'ORCHESTRATE_SCRIPT': str(manager)}), log_path.open('w') as log:
                complete = [sys.executable, '-c', 'print("finished")']
                self.assertEqual(bounded_capture('chrome', complete, log, .3), 0)
                stuck = [sys.executable, '-c', 'import time; print("started", flush=True); time.sleep(10)']
                with self.assertRaisesRegex(Failure, r'exceeded 0\.3 s under the chrome lock'):
                    bounded_capture('chrome', stuck, log, .3)
            self.assertEqual(log_path.read_text().splitlines(), ['finished', 'started'])


class ShowcaseCostHostTests(unittest.TestCase):
    def test_iostat_headers_do_not_take_sample_positions(self):
        lines = [
            '              disk0              cpu      load average',
            '     KB/t  tps  MB/s   us sy id   1m   5m   15m',
            '    18.20    2  0.04    6  4 90  1.0  1.0  1.0',
            '    18.20    2  0.04    7  4 89  1.0  1.0  1.0',
            '              disk0              cpu      load average',
            '     KB/t  tps  MB/s   us sy id   1m   5m   15m',
            '    18.20    2  0.04   20  5 75  1.0  1.0  1.0',
        ]
        self.assertEqual(list(iostat_idle_samples(lines)), [89, 75])

    def host(self, idle, compiler):
        return {'idle': [idle] * len(compiler), 'jobs': [[cpu, 0] for cpu in compiler],
                'scope': 'whole take', 'power_profiles': [['AC', '0']] * 2}

    def test_rejects_compiler_median_drift_even_with_equal_sustained_peaks(self):
        left = self.host(0, [0] * 4 + [500] * 3)
        right = self.host(0, [500] * 7)
        with self.assertRaisesRegex(ValueError, 'Host compiler drift: median'):
            verify_paired_host(left, right)

    def test_matches_each_observer_pair_and_checks_cross_arm_drift(self):
        control = {'host_samples': self.host(70, [0] * 4), 'meta': {'thermal': ['Nominal']}}
        detailed = {'host_samples': self.host(5, [0] * 4), 'meta': {'thermal': ['Nominal']}}
        verify_paired_host(control['host_samples'], control['host_samples'])
        verify_paired_host(detailed['host_samples'], detailed['host_samples'])
        with self.assertRaisesRegex(ValueError, 'Host idle drift'):
            verify_observer_host(control, detailed)
        with self.assertRaisesRegex(ValueError, 'Host thermal drift'):
            verify_observer_host(control, {**control, 'meta': {'thermal': ['Fair']}})
        verify_observer_host(control, control)


class MacRouteWindowTests(unittest.TestCase):
    def test_only_an_enabled_and_confirmed_offscreen_probe_changes_the_stall_verdict(self):
        process = Mock()
        process.poll.return_value = None
        with TemporaryDirectory() as directory:
            output = Path(directory)
            (output / 'frames.jsonl').write_text(
                '{"world_tick":745,"presented":false,"governor":{"samples":[]}}\n')
            for enabled, offscreen in ((False, True), (True, False), (True, True)):
                with self.subTest(enabled=enabled, offscreen=offscreen):
                    with (patch('showcase_frames.time.monotonic', side_effect=[0, 0, 1, 1, 2, 7, 7, 91]),
                          patch('showcase_frames.time.sleep'),
                          patch('showcase_frames.mac_window_offscreen', return_value=offscreen) as probe):
                        if enabled and offscreen:
                            with self.assertRaisesRegex(MacWindowInterrupted, 'tick 745 of 1381'):
                                wait_for_route_record(process, output, 31, 1381, detect_offscreen=enabled)
                        else:
                            with self.assertRaisesRegex(ValueError, 'did not finish'):
                                wait_for_route_record(process, output, 31, 1381, detect_offscreen=enabled)
                        self.assertEqual(probe.call_count, int(enabled))

    def test_preserves_interrupted_take_and_starts_one_fresh_take(self):
        with TemporaryDirectory() as directory:
            output = Path(directory) / 'flythrough'
            output.mkdir()
            (output / 'frames.jsonl').write_text('interrupted\n')
            with (patch('showcase_frames.mac_window',
                        side_effect=[MacWindowInterrupted('hidden'), {'completed_frames': 100}]) as launch,
                  patch('builtins.print')):
                self.assertEqual(mac_row_window(output, 'game', {}, 'route'), {'completed_frames': 100})
            self.assertEqual(launch.call_count, 2)
            self.assertTrue(all(call.args[0] == output for call in launch.call_args_list))
            self.assertFalse(output.exists())
            self.assertEqual((output.with_name('flythrough-interrupted') / 'frames.jsonl').read_text(),
                             'interrupted\n')

    def test_an_ordinary_route_failure_is_never_retried(self):
        with patch('showcase_frames.mac_window', side_effect=ValueError('missing timings')) as launch:
            with self.assertRaisesRegex(ValueError, 'missing timings'):
                mac_row_window(Path('flythrough'), 'game', {}, 'route')
            launch.assert_called_once()

    def test_a_second_interruption_is_not_retried(self):
        with TemporaryDirectory() as directory:
            output = Path(directory) / 'flythrough'
            output.mkdir()
            with (patch('showcase_frames.mac_window', side_effect=MacWindowInterrupted('hidden')) as launch,
                  patch('builtins.print')):
                with self.assertRaises(MacWindowInterrupted):
                    mac_row_window(output, 'game', {}, 'route')
            self.assertEqual(launch.call_count, 2)


class ShowcaseFrameTests(unittest.TestCase):
    def test_gap_spans_four_periods_and_work_can_start_several_callbacks_earlier(self):
        callbacks = [{'target': index / 60, 'media': index / 60 - 0.005, 'sequence': index}
                     for index in range(1, 10)]
        presents = [
            {'present_media': time, 'submission': submission, 'sequence': sequence, 'world_tick': tick, 'work': []}
            for time, submission, sequence, tick in [
                (0.025, 1, 1, 30), (0.041, 2, 2, 31), (0.108, 3, 3, 35), (0.124, 4, 7, 36),
            ]
        ]
        presents[2]['work'] = [('submit and present', 0.042, 0.110)]
        _, misses = mac_opportunities(presents, callbacks, presents, {}, 31, 35, False)
        self.assertEqual(len(misses), 3)
        for miss in misses:
            self.assertAlmostEqual(miss['duration_ms'], 67)
            self.assertAlmostEqual(miss['opportunity_ms'], 1000 / 60)
            self.assertEqual((miss['previous_submission'], miss['next_submission']), (2, 3))
            self.assertEqual(miss['work_crossing_deadline'][0]['sequence'], 3)
            self.assertEqual(miss['attribution'], 'unresolved under load')

    def test_chrome_pairs_before_clipping_and_distinguishes_work_from_waiting(self):
        callbacks = [
            {'tick': tick, 'raf_ms': raf, 'requested_ms': raf + 1,
             'returned_ms': raf + 2, 'drain_finished_ms': finish}
            for tick, raf, finish in [(29, 0, 3), (31, 50, 53), (40, 100, 179), (44, 183, 186), (48, 233, 236)]
        ]
        entry, inside, exit_ = chrome_callback_misses(callbacks, [], 31, 42, True)
        self.assertEqual([miss['position']['world_tick'] for miss in (entry, inside, exit_)], [31, 40, 42])
        self.assertEqual(exit_['position']['solar_hours'], 24)
        self.assertEqual((entry['duration_ms'], exit_['duration_ms']), (50, 83))
        self.assertEqual(entry['investigation'], 'unresolved under load')
        self.assertEqual(inside['investigation'], 'unresolved under load')
        self.assertEqual(exit_['page_work_past_callback_budget'][0]['stage'], 'page work after frame return')
        self.assertGreater(exit_['page_work_past_callback_budget'][0]['past_callback_budget_ms'], 60)

    def test_chrome_retains_partial_work_without_attributing_the_remaining_gap(self):
        callbacks = [
            {'tick': 31, 'raf_ms': 0, 'requested_ms': 1, 'returned_ms': 20, 'drain_finished_ms': 21},
            {'tick': 38, 'raf_ms': 100, 'requested_ms': 101, 'returned_ms': 102, 'drain_finished_ms': 103},
        ]
        [miss] = chrome_callback_misses(callbacks, [], 31, 42, False)
        self.assertTrue(miss['page_work_past_callback_budget'])
        self.assertEqual(miss['remaining_wait_ms'], 80)
        self.assertEqual(miss['investigation'], 'unresolved under load')

    def test_chrome_brackets_present_gaps_even_when_callbacks_are_timely(self):
        callbacks = [
            {'tick': tick, 'raf_ms': 16 * index, 'requested_ms': 16 * index + 1,
             'returned_ms': 16 * index + 3, 'drain_finished_ms': 16 * index + 4,
             'presented': count}
            for index, (tick, count) in enumerate([
                (29, 100), (30, 101), (31, 101), (32, 101), (33, 102), (34, 103),
                (35, 103), (36, 103), (37, 104), (38, 104), (39, 104), (40, 105),
            ])
        ]
        samples = [{'tick': tick, 'gpu_pass_ns': [tick]} for tick in (29, 30, 33, 34, 37, 40)]
        self.assertEqual(chrome_callback_misses(callbacks, samples, 31, 35, True), [])
        entry, exit_ = chrome_present_gaps(callbacks, samples, 31, 35, True, 100)
        self.assertEqual(entry['position'], {'world_tick': 31, 'route_tick': 0, 'solar_hours': 0})
        self.assertEqual(entry['end_position']['world_tick'], 33)
        self.assertEqual(entry['duration_ms'], 48)
        self.assertEqual(entry['present_call_gap_ms'], {'lower': 46, 'upper': 50})
        self.assertEqual(entry['callbacks_without_present'], callbacks[2:4])
        self.assertEqual(entry['available_frame_samples'], samples[:4])
        self.assertEqual(exit_['end_position'], {'world_tick': 35, 'route_tick': 4, 'solar_hours': 24})
        self.assertEqual(exit_['following_callback']['tick'], 37)
        self.assertEqual(exit_['investigation'], 'unresolved under load')

    def test_chrome_keeps_callback_hitch_alongside_the_game_present_gap(self):
        callbacks = [
            {'tick': tick, 'raf_ms': raf, 'requested_ms': raf + 1, 'returned_ms': raf + 2,
             'drain_finished_ms': raf + 3, 'presented': count}
            for tick, count, raf in [(30, 1, 0), (31, 2, 16), (34, 3, 66), (35, 4, 82)]
        ]
        [callback_miss] = chrome_callback_misses(callbacks, [], 31, 34, False)
        [present_gap] = chrome_present_gaps(callbacks, [], 31, 34, False, 0)
        self.assertEqual(callback_miss['kind'], 'animation callback interval')
        self.assertEqual(present_gap['kind'], 'game present gap')
        self.assertEqual(present_gap['duration_ms'], 50)
        self.assertEqual(present_gap['callbacks_without_present'], [])


if __name__ == '__main__':
    unittest.main()
