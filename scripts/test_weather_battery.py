"""Receipt and tick admission for the weather comparison runner."""
import copy
import unittest

from weather_battery import check_ticks, select


class WeatherTests(unittest.TestCase):
    def setUp(self):
        self.take = dict(target='metal', passage='closing', step=3, frames=4)
        self.submitted = dict(frames=[dict(tick=3*i, submission=4+i, clouds={'eye_rain': 0.1*i})
                                      for i in range(4)])
        self.log = dict(passage='closing', stride=6,
                        samples=[dict(tick=3*i, eye={'local': [0, 0, 0.1*i]}) for i in (0, 2, 3)])

    def test_selects_each_requested_comparison_once(self):
        cases = [dict(event=e, view=v) for e in ('veil', 'ridge') for v in ('fixed', 'control')]
        self.assertEqual(select(cases, ['ridge', 'ridge'], ['control']), cases[-1:])
        self.assertEqual(select(cases, [], []), cases)
        with self.assertRaises(ValueError):
            select(cases, ['ridge'], ['unavailable'])

    def test_keeps_the_endpoint_and_checks_the_observers_rain(self):
        self.assertEqual(check_ticks(self.take, self.submitted, self.log), 0)
        self.log['samples'][-1]['eye']['local'][2] = 0
        with self.assertRaisesRegex(ValueError, 'precipitation'):
            check_ticks(self.take, self.submitted, self.log)
        self.log['samples'].pop()
        with self.assertRaisesRegex(ValueError, 'ticks'):
            check_ticks(self.take, self.submitted, self.log)

    def test_refuses_a_gap_even_between_survey_samples(self):
        for key in ('submission', 'tick'):
            other = copy.deepcopy(self.submitted)
            other['frames'][1][key] += 1
            with self.assertRaisesRegex(ValueError, 'non-consecutive'):
                check_ticks(self.take, other, self.log)
        self.submitted['omissions'] = 1
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            check_ticks(self.take, self.submitted, self.log)

    def test_deferral_counts_attempts_without_changing_the_comparison(self):
        self.take['target'] = 'chrome'
        self.submitted['instantiated_wasm'] = {'sha256': 'downloaded'}
        self.submitted['passed'] = True
        for frame in self.submitted['frames']:
            frame['identity'] = 'presented=true'
        self.submitted['frames'][0]['deferrals'] = 2
        self.assertEqual(check_ticks(self.take, self.submitted, self.log), 2)
        self.submitted['frames'][2]['identity'] = 'presented=false'
        with self.assertRaisesRegex(ValueError, 'presentation'):
            check_ticks(self.take, self.submitted, self.log)


if __name__ == '__main__':
    unittest.main()
