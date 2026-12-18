"""Receipt and tick admission for the weather comparison runner."""
import copy
import json
from pathlib import Path
from unittest.mock import patch
import struct
import unittest

from weather_battery import check_ticks, meter, select
from weather_review import compare, mist_profile, page, storm_profile, transitions


class WeatherTests(unittest.TestCase):
    def setUp(self):
        self.take = dict(target='metal', passage='closing', step=3, frames=4)
        values = list(struct.unpack('<4I', struct.pack('<4f', 0.25, 1.0, -0.5, 82.0)))
        self.submitted = dict(frames=[dict(tick=3*i, submission=4+i,
                                           clouds=dict(eye_rain=0.1*i, extent=[480, 270], quality=2,
                                                       parcels=4, uploaded=640, streaks=12*i),
                                           exposure_words=values + [32, i, 0, 0])
                                      for i in range(4)])
        self.log = dict(passage='closing', stride=6,
                        samples=[dict(tick=3*i, eye={'local': [0, 0, 0.1*i]}) for i in (0, 2, 3)])

    def test_mist_uses_the_submitted_bank_and_wake_count(self):
        for frame in self.submitted['frames']:
            frame['clouds'].update(ground_peak=0.024, air_wakes=5)
        with self.assertRaisesRegex(ValueError, 'unexpected ground'):
            check_ticks(self.take, self.submitted, self.log)
        for row in self.log['samples']:
            row['mist'] = dict(peak_m_inv=0.024000001, uploaded_wakes=5)
        self.assertEqual(check_ticks(self.take, self.submitted, self.log), 0)
        data = self.submitted['frames'][2]['clouds']
        for values in (dict(ground_peak=0), dict(air_wakes=6), dict(ground_peak=float('inf'))):
            data.update(ground_peak=0.024, air_wakes=5)
            data.update(values)
            with self.assertRaisesRegex(ValueError, 'mist'):
                check_ticks(self.take, self.submitted, self.log)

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

    def test_web_checks_the_submitted_front_even_between_survey_samples(self):
        self.take.update(target='chrome')
        self.submitted.update(instantiated_wasm=True)
        for frame in self.submitted['frames']:
            frame.update(identity='presented=true')
        self.assertEqual(check_ticks(self.take, self.submitted, self.log), 0)
        data = self.submitted['frames'][1]['clouds']
        for k, bad in [('eye_rain', float('nan')), ('streaks', 0), ('extent', [0, 5]),
                       ('quality', False), ('uploaded', 0), ('parcels', -1)]:
            with patch.dict(data, {k: bad}), self.assertRaisesRegex(ValueError, 'front'):
                check_ticks(self.take, self.submitted, self.log)
        other = self.submitted['frames'][2]['clouds']
        with patch.dict(other, eye_rain=0.25), self.assertRaisesRegex(ValueError, 'precipitation'):
            check_ticks(self.take, self.submitted, self.log)
        self.submitted['frames'][1]['clouds'] = None
        with self.assertRaisesRegex(ValueError, 'missing submitted front'):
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

    def test_exposure_cannot_repeat_an_old_serial_at_a_new_tick(self):
        frames = self.submitted['frames']
        for i, frame in enumerate(frames):
            frame['exposure_words'][5:7] = [*struct.unpack('<2I', struct.pack('<Q', 2**32 - 2 + i))]
        check_ticks(self.take, self.submitted, self.log)
        frames[2]['exposure_words'] = frames[1]['exposure_words']
        with self.assertRaisesRegex(ValueError, 'exposure serial'):
            check_ticks(self.take, self.submitted, self.log)

    def test_cues_use_observations_and_ignore_a_setting_sun(self):
        def sample(i, direct, visible, rain):
            air = dict(direct_fraction=direct, local=[0, 0, rain], cloud_tau_to_eye=visible,
                       ranges_m=[[], [], []])
            return dict(tick=i * 6, sun={'elevation_deg': 2.5-i}, far=air)
        samples = [sample(0, 1, 0, 0), sample(1, 0.4, 0, 0), sample(2, 0.1, 1, 0.3),
                   sample(3, 1, 2, 0.3), sample(4, 1, 0, 0)]
        self.assertEqual(transitions(samples, 'far', 3),
                         [[2, 'Sun below 50%'], [4, 'Rain at station'], [4, 'View below 50%'],
                          [8, 'Rain ends here'], [8, 'View above 50%']])

    def test_distant_shower_is_distinct_from_rain_at_the_station(self):
        def sample(i, low, high):
            return dict(tick=i * 30, storm_100m=[low, high])
        dry, rain, water, ice = [0, 0, 0], [0, 0, 0.464], [1, 0, 0], [0.001, 0.4, 0]
        storm = storm_profile([sample(0, dry, dry), sample(1, dry, water),
                               sample(2, rain, ice), sample(3, dry, ice)], 3)
        self.assertEqual(storm['columns'][2], [[0, 0, 464], [0, 400, 0]])
        self.assertEqual(storm['cues'], [[10, 'Liquid forms'], [20, 'Liquid clears'],
                                         [20, 'Ice forms'], [20, 'Rain forms'],
                                         [30, 'Rain clears']])
        with self.assertRaisesRegex(ValueError, 'profile'):
            storm_profile([sample(0, dry, dry), sample(1, dry, [0, 1.1, 0])], 3)

    def test_surface_instruments_follow_local_clearing_along_the_line(self):
        def sample(tick, peaks):
            line = dict(step_m=2., z_m=0., station_x_m=[0., 4.], peak_m_inv=peaks,
                        liquid_mg_m3=[round(peaks[0] * 100), 12, round(peaks[1] * 100)])
            return dict(tick=tick, wind_m_s=[0, 3], mist=dict(
                liquid_g_m3=0.16, uploaded_wakes=0, tau_50m=0.5, transect=line))
        data = [sample(0, [0.2, 0.1]), sample(12, [0., 0.3]), sample(24, [0., 0.])]
        result = mist_profile(data, {}, 3)
        self.assertEqual(result['cues'], [[4, '0 m clears'], [8, '4 m clears']])
        self.assertEqual(result['section']['rows'][1], [0, 12, 30])
        self.assertEqual((result['section']['maximum'], result['section']['span']), (30, 4))
        self.assertNotIn('liquid_mg_m3', result['data'][0]['transect'])
        self.assertIn('liquid_mg_m3', data[0]['mist']['transect'])
        data[1]['mist']['transect']['z_m'] = 1.
        with self.assertRaisesRegex(ValueError, 'inconsistent lake'):
            mist_profile(data, {}, 3)
        del data[1]['mist']['transect']
        with self.assertRaisesRegex(ValueError, 'incomplete lake'):
            mist_profile(data, {}, 3)

    def test_mist_review_keeps_the_wind_and_the_body_on_the_weather_clock(self):
        air = dict(liquid_g_m3=0.36, uploaded_wakes=5, tau_50m=0.7)
        data = [dict(tick=12 * i, wind_m_s=[i, 1],
                     mist=dict(air, liquid_g_m3=liquid, uploaded_wakes=n))
                for i, (liquid, n) in enumerate([(0, 0), (0.25, 0), (0.3, 5), (0.11, 0), (0, 0)])]
        result = mist_profile(data, {'change': {'tick': 33}}, 3)
        self.assertEqual(result['cues'], [[4, 'Mist forms'], [8, 'Wake enters'], [11, 'Wind turns'],
                                          [12, 'Wake clears'], [16, 'Evaporates']])
        self.assertEqual(result['data'][3]['wind_m_s'], [3, 1])
        self.assertAlmostEqual(result['data'][1]['through'], 0.496585304)
        self.assertEqual((result['water'], result['wakes']), (0.3, 5))
        self.assertNotIn('through', data[0]['mist'])
        del data[0]['mist']
        with self.assertRaisesRegex(ValueError, 'incomplete surface survey'):
            mist_profile(data, {}, 3)

    def test_changing_sunlight_crosses_the_thermal_loss_on_the_survey_clock(self):
        air = dict(liquid_g_m3=0.16, uploaded_wakes=0, tau_50m=0.5)
        data = [dict(tick=12 * i, wind_m_s=[-0.6, 0.27], mist=dict(air, radiation=dict(
            reference_w_m2=80., longwave_w_m2=70., absorbed_w_m2=solar)))
            for i, solar in enumerate([69., 70., 89., 48., 66., 78.])]
        result = mist_profile(data, {}, 3)
        self.assertEqual(result['cues'], [[8, 'Net gain'], [12, 'Net loss'], [20, 'Net gain']])
        self.assertEqual(result['sun'], 89.)
        for bad in [None, {}, dict(data[0]['mist']['radiation'], absorbed_w_m2=-1.)]:
            data[1]['mist']['radiation'] = bad
            with self.assertRaisesRegex(ValueError, 'surface radiation'):
                mist_profile(data, {}, 3)

    def test_review_uses_matching_frames_and_escapes_the_scene_record(self):
        self.take.update(commit='1256789abc', fps=20, extent=[960, 540], quality='high')
        station = dict(direct_fraction=1, local=[0, 0, 0.3], point_m=[0, 17, 0],
                       cloud_tau_to_eye=0, ranges_m=[[[100, 210]], [], []])
        self.log.update(forcing={'example': '</script>'})
        for row in self.log['samples']:
            row.update(eye=station, near=station, shoulder=station, far=station,
                       age_s=row['tick'], sun={'elevation_deg': 0})
        native = dict(survey=self.log, path=Path('.'), take=self.take, meters=[(0, 4)] * 4,
                      fronts=[f['clouds'] for f in self.submitted['frames']])
        pair = dict(metal=native, chrome=copy.deepcopy(native))
        rows = [([5, 6, 12, 12], [0, 1, 6, 0]), ([5, 11, 12, 11], [0, 6, 1, 1])]
        with patch('weather_review.light_changes', side_effect=rows):
            shot = compare({'passage': 'closing'}, pair)
        self.assertEqual((shot['jumps'], shot['disparity']), ([2, 1], 1))
        self.assertEqual(shot['rows'][1][3], [1, 0.3, 17, 1, [[[100, 210]], [], []]])
        html = page([shot])
        self.assertEqual(html.count('</script>'), 1)
        payload = html.split('const shots = ', 1)[1].splitlines()[0].removesuffix(';')
        self.assertEqual(json.loads(payload), [shot])
        self.assertEqual(shot['fronts']['chrome'][1], [480, 270, 2, 4, 640, 0.1, 12])
        front = pair['chrome']['fronts'][1]
        for key, bad in [('eye_rain', 0.2), ('quality', 1), ('extent', [288, 162])]:
            with patch.dict(front, {key: bad}), self.assertRaisesRegex(ValueError, 'frame 1'):
                compare({'passage': 'closing'}, pair)
        self.log['samples'].pop()
        with self.assertRaisesRegex(ValueError, 'inconsistent survey'):
            compare({'passage': 'closing'}, pair)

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
