"""Receipt and tick admission for the weather comparison runner."""
import copy
import struct
import unittest

from weather_battery import check_ticks, meter, select


class WeatherTests(unittest.TestCase):
    def setUp(self):
        self.take = dict(target='metal', passage='closing', step=3, frames=4)
        values = list(struct.unpack('<4I', struct.pack('<4f', 0.25, 1.0, -0.5, 82.0)))
        self.submitted = dict(frames=[dict(tick=3*i, submission=4+i, clouds={'eye_rain': 0.1*i},
                                           exposure_words=values + [32, i, 0, 0])
                                      for i in range(4)])
        self.log = dict(passage='closing', stride=6,
                        samples=[dict(tick=3*i, eye={'local': [0, 0, 0.1*i]}) for i in (0, 2, 3)])

    def test_checks_exposure_between_survey_samples(self):
        frame = self.submitted['frames'][1]
        self.assertEqual(meter(frame), (-0.5, 82.0))
        values = frame['exposure_words']
        for field, invalid in ((0, 0), (1, 0x7f800000), (2, 0x7fc00000), (3, 0xbf800000),
                               (4, 4), (4, 8), (5, -1), (7, None)):
            frame['exposure_words'] = values.copy()
            frame['exposure_words'][field] = invalid
            with self.assertRaisesRegex(ValueError, 'exposure'):
                check_ticks(self.take, self.submitted, self.log)
        del frame['exposure_words']
        with self.assertRaisesRegex(ValueError, 'exposure'):
            check_ticks(self.take, self.submitted, self.log)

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
