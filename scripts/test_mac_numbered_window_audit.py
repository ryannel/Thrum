"""Known-answer refresh joins without a display or GPU."""
import unittest

from mac_numbered_window_audit import RefreshIntervals, calls_in_interval


class RefreshJoinTests(unittest.TestCase):
    def test_delivered_target_and_projection_use_different_intervals_across_gap(self):
        intervals = RefreshIntervals([
            dict(target=1.0, interval_start=.875, first_interval_end=1.0),
            dict(target=1.40625, interval_start=1.28125, first_interval_end=1.15625),
            dict(target=1.40625, interval_start=None, first_interval_end=None),
            dict(target=1.50, interval_start=1.40625, first_interval_end=1.50),
        ])
        self.assertEqual(intervals.for_request(1.0, 1.0, .90), (.875, 1.0))
        self.assertEqual(intervals.for_request(1.0, 1.125, 1.02), (1.0, 1.15625))
        self.assertIsNone(intervals.for_request(1.0, 1.125, 1.15625))
        self.assertEqual(intervals.for_request(1.40625, 1.40625, 1.40), (1.28125, 1.40625))
        self.assertEqual(intervals.for_request(1.40625, 1.53125, 1.42), (1.40625, 1.50))
        self.assertIsNone(intervals.for_request(1.50, 1.625, 1.55))

    def test_calls_at_boundaries_and_calls_from_skipped_intervals(self):
        intervals = RefreshIntervals([
            dict(target=1.0, interval_start=.875, first_interval_end=1.0),
            dict(target=1.375, interval_start=1.25, first_interval_end=1.125),
        ])
        calls = [1.124, 1.125, 1.20, 1.25, 1.375]
        bounds = intervals.for_request(1.375, 1.375, 1.32)
        self.assertEqual(calls_in_interval(calls, calls, bounds), [1.25])
        bounds = intervals.for_request(1.0, 1.125, 1.02)
        self.assertEqual(calls_in_interval(calls, calls, bounds), [1.124])
        self.assertIsNone(calls_in_interval(calls, calls, None))

    def test_legacy_replay_keeps_fixed_and_variable_gap_thresholds_distinct(self):
        callbacks = [dict(target=1.0), dict(target=1.203125)]
        fixed = RefreshIntervals(callbacks, legacy_fixed_rate=True, legacy_period_hz=8)
        unforced = RefreshIntervals(callbacks, legacy_period_hz=8)
        self.assertEqual(fixed.for_request(1.203125, 1.203125, 1.20), (1.078125, 1.203125))
        self.assertEqual(unforced.for_request(1.203125, 1.203125, 1.20), (1.0, 1.203125))
        self.assertEqual(fixed.for_request(1.0, 1.125, 1.02), (1.0, 1.078125))


if __name__ == "__main__":
    unittest.main()
