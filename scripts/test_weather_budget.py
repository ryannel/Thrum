import copy
import unittest

from weather_budget import analyse, fixed_passage


class BudgetTests(unittest.TestCase):
    def setUp(self):
        def sample(i):
            return dict(submission=i, tick=i, render_extent=[960, 540],
                        render_cpu_ms=2, tick_cpu_ms=0.1, timing_requested=False, timing_fault=False)
        self.record = dict(
            capture=False, instrumented=False, clock='elapsed-120', extent=[2560, 1440],
            warmup_ms=2000, end_ms=2100, reconstruction='Taau',
            calls=[dict(start_ms=t, end_ms=t + 1, submission=i, dropped=i is None,
                        index=index, skipped=skipped)
                   for t, i, index, skipped in [(1800, 4, 216, 215), (2001, 5, 240, 23),
                       (2025, None, 243, 2), (2051, 6, 246, 2), (2069, 7, 248, 1)]],
            frames=[sample(i) for i in [4, 5, 6, 7]],
            storage='unique textures/nominal bytes=(4, 500)\nunique textures/nominal bytes=(4, 700)',
            cloud_resources=[['light', 100], ['noise', 200]])

    def test_stationary_observations_keep_the_budget_clock_and_one_start(self):
        for case in ('squall.at758', 'crossing', 'drift.across', 'hollow.broken.across.at47736',
                     'hollow.damp.broken.seed39.at420'):
            self.assertTrue(fixed_passage(case))
        for case in ('hollow.at', 'drift.walk', 'hollow.rate60', 'hollow.seed1.seed3',
                     'hollow.at47000.at10', 'hollow..at400', '../crossing', 'fog/shore'):
            self.assertFalse(fixed_passage(case))

    def test_crossing_keeps_both_launches_on_their_original_clock(self):
        for name in ('crossing.pair', 'crossing.pair.solar'):
            self.assertTrue(fixed_passage(name))
        for name in ('mist.pair', 'crossing.pair.at10', 'crossing.pair.pair',
                     'crossing.across.pair', 'crossing.pair.rate8'):
            self.assertFalse(fixed_passage(name))

    def test_output_must_match_the_requested_height_and_aspect(self):
        for height in (720, 1080):
            record = dict(self.record, extent=[height * 16 // 9, height])
            self.assertEqual(analyse(record, height)['extent'], record['extent'])
            with self.assertRaises(ValueError):
                analyse(record)
            record['extent'][0] += 1
            with self.assertRaises(ValueError):
                analyse(record, height)

    def test_separates_late_requests_dropped_views_and_long_gaps(self):
        result = analyse(self.record)
        self.assertEqual((result['requests'], result['host_misses'], result['missed_views']), (4, 8, 1))
        self.assertEqual(result['gap_ms'], dict(median=34, p95=50, max=50))
        self.assertEqual(result['gaps_over_30hz'], 1)
        self.assertEqual(result['submitted_hz'], 30)
        self.assertEqual(result['edges_ms'], [2, 30])
        self.assertEqual(result['target_bytes'], 1200)
        self.assertEqual(result['cloud_bytes'], 300)
        self.assertIsNone(result['gpu_span_ms'])

    def test_counts_stall_in_last_submission(self):
        self.record['calls'][-1]['end_ms'] = 2200
        self.assertEqual(analyse(self.record)['submitted_hz'], 15)

    def test_counts_only_scheduled_slots_and_includes_a_stall_without_a_submission(self):
        warmup = self.record['calls'][0]
        warmup.update(index=239, skipped=238, start_ms=2000, end_ms=2001)
        self.record['calls'][1]['skipped'] = 0
        self.record['calls'].append(dict(start_ms=2099, end_ms=2299, submission=None,
                                         index=251, skipped=2, dropped=True))
        result = analyse(self.record)
        self.assertEqual((result['requests'], result['host_misses']), (5, 7))
        self.assertEqual(result['edges_ms'], [2, 229])
        self.assertEqual(result['edges_over_30hz'], 1)
        self.record['calls'][1]['skipped'] = 1
        with self.assertRaises(ValueError):
            analyse(self.record)

    def test_reports_absent_timestamps_even_if_requested(self):
        self.record['instrumented'] = True
        for f in self.record['frames']:
            f.update(timing_requested=True, timing_fault=True)
        result = analyse(self.record)
        self.assertEqual(result['missing_timings'], 3)
        self.assertIsNone(result['gpu_span_ms'])
        self.assertEqual(result['timing_faults'], 3)

    def test_animation_callbacks_do_not_assume_a_refresh_rate(self):
        self.record['clock'] = 'requestAnimationFrame'
        for call in self.record['calls']:
            call['timestamp_ms'] = call['start_ms']
        self.assertIsNone(analyse(self.record)['host_misses'])

    def test_requires_matching_completions_and_observer_state(self):
        missing = copy.deepcopy(self.record)
        missing['frames'].pop()
        duplicate = copy.deepcopy(self.record)
        duplicate['frames'].append(duplicate['frames'][0])
        for record in [missing, duplicate, dict(self.record, capture=True), dict(self.record, instrumented=True)]:
            with self.assertRaises(ValueError):
                analyse(record)

    def test_keeps_the_overlapping_pass_sum_out_of_the_span(self):
        self.record['instrumented'] = True
        for f in self.record['frames']:
            f.update(timing_requested=True, whole_timed_gpu_ms=10, passes_ms=[['a', 8], ['b', 8]])
        result = analyse(self.record)
        self.assertEqual(result['gpu_span_ms']['median'], 10)
        self.assertEqual(result['passes_ms']['a']['p95'], 8)
        self.assertEqual(result['timed_frames'], 3)


if __name__ == '__main__':
    unittest.main()
