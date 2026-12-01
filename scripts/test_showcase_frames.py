"""Known answers for the exit frame reporter's deadline and callback accounting."""

import unittest

from showcase_cost_capture import iostat_idle_samples, verify_observer_host, verify_paired_host
from showcase_frames import chrome_callback_misses, chrome_present_gaps, mac_opportunities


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
