"""Validate cloud cost tripwire dispositions without opening a device."""
import copy
import io
import json
from contextlib import redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import cloud_cost

REFRESH_NS = 1e9 / 120
BELOW_REFRESH_NS = 4_000_000.0
ABOVE_REFRESH_NS = 12_000_000.0


def load_fixture(path):
    return json.loads(Path(path).read_text())


def strip_legacy(record):
    cleaned = copy.deepcopy(record)
    cleaned.pop('disposition_origin', None)
    cleaned.pop('investigation', None)
    cleaned.pop('investigations', None)
    cleaned.pop('tripwire_dispositions', None)
    for row in cleaned.get('runs', []):
        if isinstance(row, dict):
            row.pop('investigations', None)
    return cleaned


def make_clean_shade():
    record = strip_legacy(load_fixture(cloud_cost.FIXTURES['shade']))
    references = record['references']
    # Pick minimum reference timing per pass so no >= 1.25x reference wire trips.
    min_ref_pass = {}
    for ref in references:
        for arm in ref['runs']:
            if arm['selection'] == 'shade':
                speed = arm['weather_speed']
                for name, value in cloud_cost.named_passes(arm).items():
                    key = (speed, name)
                    min_ref_pass[key] = min(min_ref_pass.get(key, value), value)
    for row in record['runs']:
        row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
        if row['selection'] == 'shade':
            speed = row['weather_speed']
            row['maximum_weather_volume_fill_ns'] = 1_000_000.0
            row['maximum_sun_refill_ns'] = 1_000_000.0
            for full_name in list(row['pass_gpu_ns']):
                short = full_name.rsplit(': ', 1)[-1]
                ref_val = min_ref_pass.get((speed, short), 100_000.0)
                row['pass_gpu_ns'][full_name] = min(row['pass_gpu_ns'][full_name], ref_val)
            # Keep work equal across speeds so work-scaling wire never trips.
            for name in list(row['pass_work']):
                row['pass_work'][name] = 1000
                row['pass_total_gpu_ns'][name] = 100_000.0
    assert cloud_cost.shade_tripwires(record) == {}
    return record


def make_clean_first_frame():
    record = strip_legacy(load_fixture(cloud_cost.FIXTURES['first-frame']))
    for row in record['runs']:
        row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
        row['first_submission']['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
    assert cloud_cost.first_frame_tripwires(record) == {}
    return record


def make_clean_decks():
    record = strip_legacy(load_fixture(cloud_cost.FIXTURES['decks']))
    fair = record['runs'][1]
    for row in record['runs']:
        row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
        row['first_submission']['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
    for row in record['runs'][2:]:
        row['pass_gpu_ns'] = copy.deepcopy(fair['pass_gpu_ns'])
        row['ray_statistics'] = copy.deepcopy(fair['ray_statistics'])
    record['deck_tripwires'] = cloud_cost.deck_tripwires(record['runs'])
    assert cloud_cost.deck_tripwire_flags(record['runs'], record['deck_tripwires']) == {}
    return record


def make_clean_overcast():
    record = strip_legacy(load_fixture(cloud_cost.FIXTURES['overcast-lit']))
    off, sky, lit = record['runs']
    prior = record['wp7_overcast']['arm']
    for row in (off, sky, lit):
        row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
        row['first_submission']['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
    # Keep lit passes at or below both WP7 and Sky, and overlay <= 50_000 ns.
    prior_named = cloud_cost.named_passes(prior)
    sky_named = cloud_cost.named_passes(sky)
    for full_name in list(lit['pass_gpu_ns']):
        short = full_name.rsplit(': ', 1)[-1]
        cap = lit['pass_gpu_ns'][full_name]
        if short in prior_named:
            cap = min(cap, prior_named[short])
        if short in sky_named:
            cap = min(cap, sky_named[short])
        if short == 'cloud sky overlay':
            cap = min(cap, 40_000.0)
        lit['pass_gpu_ns'][full_name] = cap
    lit['ray_statistics'] = copy.deepcopy(prior['ray_statistics'])
    sky['ray_statistics'] = copy.deepcopy(prior['ray_statistics'])
    record['world_light_pass_gpu_ns'] = {
        name: value for name, value in lit['pass_gpu_ns'].items()
        if name.rsplit(': ', 1)[-1] in cloud_cost.WORLD_LIGHT_PASSES
    }
    record['tripwires'] = cloud_cost.overcast_tripwires(record)
    assert record['tripwires'] == {}
    return record


def make_clean_mist_day():
    record = strip_legacy(load_fixture(cloud_cost.MIST_DAY_FIXTURE))
    far_mist = record['paired_wp15']['run']
    for row, off in zip(record['runs'], record['clouds_absent']):
        row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
        off['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
        for name in list(row['pass_gpu_ns']):
            cap = row['pass_gpu_ns'][name]
            if name in far_mist['pass_gpu_ns']:
                cap = min(cap, far_mist['pass_gpu_ns'][name])
            if name in off['pass_gpu_ns']:
                cap = min(cap, off['pass_gpu_ns'][name])
            row['pass_gpu_ns'][name] = cap
    # Match 8x and 60x passes to 1x so rate-vs-1x never trips.
    one_x = record['runs'][0]['pass_gpu_ns']
    for row in record['runs'][1:]:
        for name in list(row['pass_gpu_ns']):
            if name in one_x:
                row['pass_gpu_ns'][name] = min(row['pass_gpu_ns'][name], one_x[name])
    assert cloud_cost.mist_day_record_tripwires(record, far_mist) == {}
    return record


def make_clean_sea():
    record = strip_legacy(load_fixture(cloud_cost.SEA_FIXTURE))
    absent, visible = record['arms']
    prior = record['previous_visible']
    absent_med = cloud_cost.sea_pass_medians(absent)
    prior_med = cloud_cost.sea_pass_medians(prior)
    for frame in visible['frames']:
        frame['gpu_ms'] = 4.0
        capped = []
        for name, value in frame['passes_ms']:
            short = name.rsplit(': ', 1)[-1]
            cap = value
            if short in absent_med:
                cap = min(cap, absent_med[short])
            if short in prior_med:
                cap = min(cap, prior_med[short])
            capped.append([name, cap])
        frame['passes_ms'] = capped
    cloud_cost.summarize_sea(record)
    assert record['tripwires'] == []
    return record


class TripwireDispositionTests(unittest.TestCase):
    def assert_disposition_lifecycle(self, scene, record, expected_flag, expected_row):
        """Verify all five WP48.1 builder-file rules for one tripped flag."""
        with TemporaryDirectory() as tmp:
            rec_path = Path(tmp) / f'{scene}-cost.json'
            disp_path = cloud_cost.disposition_path(rec_path)
            rec_path.write_text(json.dumps(record, indent=2) + '\n')

            # (1) Open flag with no disposition file fails check and names scene and row.
            with self.assertRaises(ValueError) as missing:
                cloud_cost.check_record_file(scene, rec_path)
            message = str(missing.exception)
            self.assertIn(scene, message)
            self.assertIn(expected_row, message)
            self.assertIn(expected_flag, message)

            # (4) Empty / incomplete dispositions (including placeholder follow_up) are refused.
            for bad_entry in (
                '',
                '   ',
                {},
                {'found': '', 'follow_up': 'CLOUDS WP29'},
                {'found': 'Measured under load.', 'follow_up': '   '},
                {'found': 'Measured under load.', 'follow_up': 'later'},
                {'found': 'Measured under load.', 'follow_up': 'none'},
            ):
                disp_path.write_text(json.dumps({expected_flag: bad_entry}))
                with self.subTest(bad_entry=bad_entry):
                    with self.assertRaisesRegex(ValueError, 'empty or incomplete'):
                        cloud_cost.check_record_file(scene, rec_path)

            # (3) A disposition for a flag that did not trip is refused as stale.
            disp_path.write_text(json.dumps({
                expected_flag: {
                    'found': 'Measured isolated pass increase from new volume sampling.',
                    'follow_up': 'CLOUDS WP29',
                },
                'not/a/tripped/flag': {
                    'found': 'Left over from an earlier run.',
                    'follow_up': 'CLOUDS WP29',
                },
            }))
            with self.assertRaisesRegex(ValueError, 'stale'):
                cloud_cost.check_record_file(scene, rec_path)

            # (2) Valid builder disposition passes, and the record carries text and source file.
            disp_path.write_text(json.dumps({
                expected_flag: {
                    'found': 'Measured isolated pass increase from new volume sampling.',
                    'follow_up': 'CLOUDS WP29',
                },
            }))
            checked = cloud_cost.check_record_file(scene, rec_path)
            self.assertEqual(checked['disposition_origin'], cloud_cost.DISPOSITION_ORIGIN_BUILDER)
            entry = checked['tripwire_dispositions'][expected_flag]
            self.assertEqual(entry['status'], 'closed')
            self.assertEqual(entry['found'], 'Measured isolated pass increase from new volume sampling.')
            self.assertEqual(entry['follow_up'], 'CLOUDS WP29')
            self.assertEqual(Path(entry['source']).name, disp_path.name)

    def test_disposition_whole_frame_over_refresh(self):
        # First-frame scene: whole frame over refresh interval.
        record = make_clean_first_frame()
        record['runs'][1]['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        row_label = cloud_cost.first_frame_row_label(record['runs'][1], 1)
        self.assert_disposition_lifecycle(
            'first-frame', record, f'{row_label}/refresh interval', row_label)

    def test_disposition_shade_pass_over_refresh(self):
        # Shade scene: weather volume fill and Sun path fill over refresh interval.
        record = make_clean_shade()
        record['runs'][1]['maximum_weather_volume_fill_ns'] = ABOVE_REFRESH_NS
        self.assert_disposition_lifecycle(
            'shade', record, '1x weather volume fill', 'shade 1x')

        record2 = make_clean_shade()
        record2['runs'][2]['maximum_sun_refill_ns'] = ABOVE_REFRESH_NS
        self.assert_disposition_lifecycle(
            'shade', record2, '8x Sun path fill', 'shade 8x')

    def test_disposition_pass_over_reference(self):
        # Shade scene: pass >= 25% over reference.
        record = make_clean_shade()
        ref = record['references'][0]
        prior_1x = next(arm for arm in ref['runs'] if arm['selection'] == 'shade' and arm['weather_speed'] == 1)
        prior_map = cloud_cost.named_passes(prior_1x)['cloud weather map']
        target_key = next(k for k in record['runs'][1]['pass_gpu_ns'] if k.endswith('cloud weather map'))
        record['runs'][1]['pass_gpu_ns'][target_key] = prior_map * 1.5
        # Ensure we only trip against references where it exceeds 1.25x.
        flags = cloud_cost.shade_tripwires(record)
        self.assertTrue(any('cloud weather map vs' in key for key in flags))
        expected_flag = f'1x cloud weather map vs {ref["label"]}'
        if len(flags) == 1:
            self.assert_disposition_lifecycle('shade', record, expected_flag, 'shade 1x')
        else:
            # Keep only the first reference so exactly one flag trips.
            record['references'] = [ref]
            with patch.object(cloud_cost, 'shade_references', return_value=[ref]):
                self.assert_disposition_lifecycle('shade', record, expected_flag, 'shade 1x')

        # Overcast-lit scene: overlay budget and pass >= 25% over reference.
        overcast = make_clean_overcast()
        overlay_key = next(k for k in overcast['runs'][2]['pass_gpu_ns'] if k.endswith('cloud sky overlay'))
        overcast['runs'][2]['pass_gpu_ns'][overlay_key] = 90_000.0
        overcast['world_light_pass_gpu_ns'][overlay_key] = 90_000.0
        overcast['tripwires'] = cloud_cost.overcast_tripwires(overcast)
        self.assert_disposition_lifecycle('overcast-lit', overcast, 'overlay_budget', 'world-light/overcast')

        # Sea scene: pass >= 25% over reference.
        sea = make_clean_sea()
        for frame in sea['arms'][1]['frames']:
            frame['passes_ms'] = [
                [name, value * 2.0 if name.endswith('water surface') else value]
                for name, value in frame['passes_ms']
            ]
        cloud_cost.summarize_sea(sea)
        self.assert_disposition_lifecycle('sea', sea, 'water surface', 'visible')

    def test_disposition_time_outgrows_work(self):
        # Shade scene: time grows faster than counted work between 1x and 8x.
        record = make_clean_shade()
        record['runs'][1]['pass_work']['cloud weather map'] = 1000
        record['runs'][1]['pass_total_gpu_ns']['cloud weather map'] = 100_000.0
        record['runs'][2]['pass_work']['cloud weather map'] = 2000
        record['runs'][2]['pass_total_gpu_ns']['cloud weather map'] = 300_000.0
        self.assert_disposition_lifecycle(
            'shade', record, '1x → 8x cloud weather map scaling', 'shade 1x → 8x')

    def test_disposition_deck_tripwires(self):
        # (a) Deck refresh excess.
        record = make_clean_decks()
        record['runs'][2]['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        record['deck_tripwires'] = cloud_cost.deck_tripwires(record['runs'])
        self.assert_disposition_lifecycle('decks', record, 'broken/refresh interval', 'broken')

        # (b) Deck pass >= 25% over fair.
        record2 = make_clean_decks()
        target_key = next(k for k in record2['runs'][3]['pass_gpu_ns'] if k.endswith('cloud compose'))
        record2['runs'][3]['pass_gpu_ns'][target_key] *= 1.5
        record2['deck_tripwires'] = cloud_cost.deck_tripwires(record2['runs'])
        self.assert_disposition_lifecycle(
            'decks', record2, f'overcast/pass over fair/{target_key}', 'overcast')

        # (c) Deck trace cost outgrows work (raise ray samples on fair so overcast trace/work ratio >= 1.25).
        record3 = make_clean_decks()
        record3['runs'][3]['ray_statistics']['mean_samples'] *= 0.5
        record3['deck_tripwires'] = cloud_cost.deck_tripwires(record3['runs'])
        self.assert_disposition_lifecycle('decks', record3, 'overcast/trace cost outgrows work', 'overcast')

    def test_disposition_mist_day_tripwires(self):
        # (a) Mist-day whole frame over refresh.
        record = make_clean_mist_day()
        record['runs'][1]['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        self.assert_disposition_lifecycle('mist-day', record, '8x/whole frame', '8x')

        # (b) Mist-day pass >= 25% over reference.
        record2 = make_clean_mist_day()
        pass_name = next(name for name in record2['runs'][2]['pass_gpu_ns']
                         if name in record2['runs'][0]['pass_gpu_ns'])
        record2['runs'][2]['pass_gpu_ns'][pass_name] = record2['runs'][0]['pass_gpu_ns'][pass_name] * 1.5
        self.assert_disposition_lifecycle('mist-day', record2, f'60x/{pass_name}', '60x')

    def test_disposition_clean_record_needs_no_file(self):
        # (5) A record that trips nothing needs no companion file, and still refuses stale entries.
        for scene, maker in (
            ('shade', make_clean_shade),
            ('first-frame', make_clean_first_frame),
            ('decks', make_clean_decks),
            ('overcast-lit', make_clean_overcast),
            ('mist-day', make_clean_mist_day),
            ('sea', make_clean_sea),
        ):
            with self.subTest(scene=scene), TemporaryDirectory() as tmp:
                rec_path = Path(tmp) / f'{scene}-cost.json'
                disp_path = cloud_cost.disposition_path(rec_path)
                rec_path.write_text(json.dumps(maker(), indent=2) + '\n')
                self.assertFalse(disp_path.exists())
                checked = cloud_cost.check_record_file(scene, rec_path)
                self.assertEqual(checked['tripwire_dispositions'], {})

                disp_path.write_text(json.dumps({
                    'stale/flag': {'found': 'Old finding.', 'follow_up': 'CLOUDS WP29'},
                }))
                with self.assertRaisesRegex(ValueError, 'stale'):
                    cloud_cost.check_record_file(scene, rec_path)

    def test_disposition_legacy_pre_wp48_records_keep_text_and_check(self):
        # (6) Every pre-WP48 record keeps its text, marked as written by the script, and still checks.
        fixtures = [
            ('shade', cloud_cost.FIXTURES['shade']),
            ('first-frame', cloud_cost.FIXTURES['first-frame']),
            ('low-sun', cloud_cost.FIXTURES['low-sun']),
            ('placed', cloud_cost.FIXTURES['placed']),
            ('decks', cloud_cost.FIXTURES['decks']),
            ('overcast-lit', cloud_cost.FIXTURES['overcast-lit']),
            ('range', cloud_cost.FIXTURES['range']),
            ('library', cloud_cost.FIXTURES['library']),
            ('mist-near', cloud_cost.MIST_NEAR_FIXTURE),
            ('mist-far', cloud_cost.MIST_FAR_FIXTURE),
            ('mist-day', cloud_cost.MIST_DAY_FIXTURE),
            ('sea', cloud_cost.SEA_FIXTURE),
        ]
        for scene, path in fixtures:
            with self.subTest(scene=scene):
                checked = cloud_cost.check_record_file(scene, path)
                self.assertEqual(checked['disposition_origin'], cloud_cost.DISPOSITION_ORIGIN_SCRIPT_LEGACY)
                # Confirm legacy text is preserved.
                if scene in ('mist-far', 'mist-day'):
                    self.assertTrue(any(row.get('investigations') for row in checked['runs']))
                elif scene in ('mist-near', 'sea'):
                    self.assertTrue(checked.get('investigations'))
                else:
                    self.assertTrue(checked.get('investigation'))

    def test_disposition_range_library_and_mist_near_far(self):
        # Range scene: trace scales faster than counted samples & refresh interval.
        rec_range = strip_legacy(load_fixture(cloud_cost.FIXTURES['range']))
        refs = rec_range['references']
        for row in rec_range['runs']:
            row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
            row['first_submission']['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
            if row['preset'] is not None:
                view = row['view_id']
                min_pass = {}
                max_work = 0.0
                min_trace = None
                for ref in refs[view]:
                    for arm in ref['rows']:
                        if arm['selection'] == 'off' or arm.get('preset') not in (None, row['preset']):
                            continue
                        for name, val in cloud_cost.named_passes(arm).items():
                            min_pass[name] = min(min_pass.get(name, val), val)
                        work = arm['ray_statistics']['rays_traced'] * arm['ray_statistics']['mean_samples']
                        max_work = max(max_work, work)
                        tr = cloud_cost.named_passes(arm)['cloud trace']
                        min_trace = tr if min_trace is None else min(min_trace, tr)
                for full_name in list(row['pass_gpu_ns']):
                    short = full_name.rsplit(': ', 1)[-1]
                    if short in min_pass:
                        row['pass_gpu_ns'][full_name] = min(row['pass_gpu_ns'][full_name], min_pass[short])
                if max_work > 0:
                    row['ray_statistics']['rays_traced'] = int(max_work)
                    row['ray_statistics']['mean_samples'] = 2.0
        rec_range['tripwires'] = cloud_cost.range_tripwires(rec_range['runs'], refs)
        self.assertEqual(rec_range['tripwires'], {})
        # Trip trace scales faster than counted samples on noon/fair.
        noon_fair = next(r for r in rec_range['runs'] if r['view_id'] == 'noon' and r['preset'] == 'fair')
        noon_fair['ray_statistics']['mean_samples'] = 0.01
        rec_range['tripwires'] = cloud_cost.range_tripwires(rec_range['runs'], refs)
        scaling_flag = next(k for k in rec_range['tripwires'] if k.endswith('trace scales faster than counted samples'))
        self.assert_disposition_lifecycle('range', rec_range, scaling_flag, 'noon/fair')

        # Mist-near scene: whole frame over refresh.
        mist_near = strip_legacy(load_fixture(cloud_cost.MIST_NEAR_FIXTURE))
        off, clear, mist = mist_near['runs']
        for row in (off, clear, mist):
            row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
        for name in list(mist['pass_gpu_ns']):
            if name in clear['pass_gpu_ns']:
                mist['pass_gpu_ns'][name] = min(mist['pass_gpu_ns'][name], clear['pass_gpu_ns'][name])
        mist['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        self.assert_disposition_lifecycle('mist-near', mist_near, 'whole frame', 'ground-mist-bank')

        # Mist-far scene: pass >= 25% over reference.
        mist_far = strip_legacy(load_fixture(cloud_cost.MIST_FAR_FIXTURE))
        earlier = mist_far['paired_wp14']['run']
        off_far = mist_far['runs'][0]
        for row in mist_far['runs']:
            row['whole_frame_gpu_ns'] = BELOW_REFRESH_NS
            for name in list(row['pass_gpu_ns']):
                cap = row['pass_gpu_ns'][name]
                if name in off_far['pass_gpu_ns']:
                    cap = min(cap, off_far['pass_gpu_ns'][name])
                if name in earlier['pass_gpu_ns']:
                    cap = min(cap, earlier['pass_gpu_ns'][name])
                row['pass_gpu_ns'][name] = cap
        target_pass = next(n for n in mist_far['runs'][1]['pass_gpu_ns'] if n in earlier['pass_gpu_ns'])
        mist_far['runs'][1]['pass_gpu_ns'][target_pass] = earlier['pass_gpu_ns'][target_pass] * 1.5
        self.assert_disposition_lifecycle(
            'mist-far', mist_far, f'ground-mist-far/{target_pass}', 'ground-mist-far')

    def test_disposition_timing_size_alone_never_fails_and_cli_unchanged(self):
        # A large timing (200 ms) passes check once its builder disposition is supplied,
        # while a missing/zero measurement still fails; check CLI is unchanged.
        record = make_clean_first_frame()
        record['runs'][1]['whole_frame_gpu_ns'] = 200_000_000.0
        row_label = cloud_cost.first_frame_row_label(record['runs'][1], 1)
        flag = f'{row_label}/refresh interval'
        with TemporaryDirectory() as tmp:
            rec_path = Path(tmp) / 'first-frame-cost.json'
            disp_path = cloud_cost.disposition_path(rec_path)
            rec_path.write_text(json.dumps(record, indent=2) + '\n')
            disp_path.write_text(json.dumps({
                flag: {
                    'found': 'Measured 200 ms under deliberate heavy synthetic load.',
                    'follow_up': 'CLOUDS WP29',
                },
            }))
            with patch.object(cloud_cost, 'measure', return_value=copy.deepcopy(record['runs'])):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    cloud_cost.main(['check', '--scene', 'first-frame', '--output', str(rec_path)])
            # Both stdout and the persisted record on disk carry closed dispositions and source.
            printed = json.loads(buf.getvalue().splitlines()[-1])
            self.assertEqual(len(printed['runs']), len(record['runs']))
            self.assertEqual(printed['tripwire_dispositions'][flag]['status'], 'closed')
            self.assertEqual(printed['tripwire_dispositions'][flag]['follow_up'], 'CLOUDS WP29')
            self.assertEqual(Path(printed['tripwire_dispositions'][flag]['source']).name, disp_path.name)
            on_disk = json.loads(rec_path.read_text())
            self.assertEqual(on_disk['tripwire_dispositions'][flag]['status'], 'closed')
            self.assertEqual(on_disk['tripwire_dispositions'][flag]['found'],
                             'Measured 200 ms under deliberate heavy synthetic load.')
            self.assertEqual(Path(on_disk['tripwire_dispositions'][flag]['source']).name, disp_path.name)

            # Missing/collapsed measurement (0 ns) still fails even with a disposition file.
            broken = copy.deepcopy(record)
            broken['runs'][1]['whole_frame_gpu_ns'] = 0.0
            rec_path.write_text(json.dumps(broken, indent=2) + '\n')
            with self.assertRaises(ValueError):
                cloud_cost.check_record_file('first-frame', rec_path)

    def test_disposition_cli_check_lifecycle_persists_and_survives_load_drift(self):
        # Exercise main(['check', ...]) across scenes: open -> fail, answered -> pass,
        # closed dispositions persisted to disk and printed on stdout, and load drift
        # on the fresh re-measurement does not spuriously fail an answered record.
        cases = [
            ('first-frame', make_clean_first_frame(), 'measure'),
            ('low-sun', strip_legacy(load_fixture(cloud_cost.FIXTURES['low-sun'])), 'measure'),
            ('placed', strip_legacy(load_fixture(cloud_cost.FIXTURES['placed'])), 'measure'),
            ('shade', make_clean_shade(), 'measure'),
            ('decks', make_clean_decks(), 'measure'),
            ('overcast-lit', make_clean_overcast(), 'measure'),
            ('range', strip_legacy(load_fixture(cloud_cost.FIXTURES['range'])), 'measure'),
            ('library', strip_legacy(load_fixture(cloud_cost.FIXTURES['library'])), 'measure_library'),
            ('mist-near', strip_legacy(load_fixture(cloud_cost.MIST_NEAR_FIXTURE)), 'mist_near_cost'),
            ('mist-far', strip_legacy(load_fixture(cloud_cost.MIST_FAR_FIXTURE)), 'mist_far_cost'),
            ('mist-day', strip_legacy(load_fixture(cloud_cost.MIST_DAY_FIXTURE)), 'mist_day_cost'),
        ]
        # Trip at least one wire on the clean base records so every scene exercises disposition closure.
        cases[0][1]['runs'][1]['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        cases[0][1]['runs'][2]['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        cases[3][1]['runs'][1]['maximum_weather_volume_fill_ns'] = ABOVE_REFRESH_NS
        cases[4][1]['runs'][2]['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        cases[4][1]['deck_tripwires'] = cloud_cost.deck_tripwires(cases[4][1]['runs'])
        cases[5][1]['runs'][2]['whole_frame_gpu_ns'] = ABOVE_REFRESH_NS
        cases[5][1]['tripwires'] = cloud_cost.overcast_tripwires(cases[5][1])

        for scene, record, hook in cases:
            with self.subTest(scene=scene), TemporaryDirectory() as tmp:
                rec_path = Path(tmp) / f'{scene}-cost.json'
                disp_path = cloud_cost.disposition_path(rec_path)
                # Write open record as `record` would.
                open_rec = copy.deepcopy(record)
                if scene == 'range':
                    cloud_cost.validate_range(open_rec, open_rec['references'], require_dispositions=False)
                elif scene == 'library':
                    cloud_cost.validate_library(open_rec, open_rec['references'], require_dispositions=False)
                elif scene == 'overcast-lit':
                    cloud_cost.validate_overcast(
                        open_rec, open_rec['wp7_overcast']['arm'], require_dispositions=False)
                elif scene == 'mist-near':
                    cloud_cost.validate_mist_near(open_rec, require_dispositions=False)
                elif scene == 'mist-far':
                    cloud_cost.validate_mist_far(open_rec, require_dispositions=False)
                elif scene == 'mist-day':
                    cloud_cost.validate_mist_day(open_rec, require_dispositions=False)
                else:
                    cloud_cost.validate(open_rec, scene, require_dispositions=False)
                rec_path.write_text(json.dumps(open_rec, indent=2) + '\n')
                open_flags = list(open_rec['tripwire_dispositions'])
                self.assertTrue(open_flags, f'expected at least one tripped flag for {scene}')

                # Drifted fresh measurement (higher frame time under load) must not fail check.
                drifted = copy.deepcopy(open_rec)
                if 'runs' in drifted:
                    for row in drifted['runs']:
                        row['whole_frame_gpu_ns'] = row['whole_frame_gpu_ns'] * 1.4
                mock_value = drifted if hook.endswith('_cost') else drifted['runs']

                def fake_run(cmd, **kwargs):
                    if cmd[:2] == ['git', 'rev-parse']:
                        return open_rec['commit']
                    if cmd[:2] == ['git', 'status']:
                        return ''
                    if cmd[:2] == ['git', 'diff']:
                        return ''
                    return ''

                with patch.object(cloud_cost, hook, return_value=mock_value), \
                        patch.object(cloud_cost, 'run', side_effect=fake_run):
                    # Without companion file, CLI check fails before touching disk.
                    with self.assertRaises(ValueError):
                        cloud_cost.main(['check', '--scene', scene, '--output', str(rec_path)])

                    # Supply valid builder dispositions for every tripped flag.
                    disp_path.write_text(json.dumps({
                        flag: {
                            'found': f'Measured {scene} under shared load.',
                            'follow_up': 'CLOUDS WP29',
                        }
                        for flag in open_flags
                    }, indent=2) + '\n')

                    buf = io.StringIO()
                    with redirect_stdout(buf):
                        cloud_cost.main(['check', '--scene', scene, '--output', str(rec_path)])

                # Disk record is now closed with text and source file.
                disk_rec = json.loads(rec_path.read_text())
                for flag in open_flags:
                    entry = disk_rec['tripwire_dispositions'][flag]
                    self.assertEqual(entry['status'], 'closed')
                    self.assertEqual(entry['found'], f'Measured {scene} under shared load.')
                    self.assertEqual(entry['follow_up'], 'CLOUDS WP29')
                    self.assertEqual(Path(entry['source']).name, disp_path.name)

                # Stdout JSON also carries closed dispositions and source file.
                stdout_rec = json.loads(buf.getvalue().strip())
                self.assertEqual(stdout_rec['disposition_origin'], cloud_cost.DISPOSITION_ORIGIN_BUILDER)
                for flag in open_flags:
                    self.assertEqual(stdout_rec['tripwire_dispositions'][flag]['status'], 'closed')
                    self.assertEqual(Path(stdout_rec['tripwire_dispositions'][flag]['source']).name,
                                     disp_path.name)

                # Refuse subcommand also works on post-WP48 records for mist-far, mist-day, first-frame.
                if scene in ('first-frame', 'mist-far', 'mist-day'):
                    with redirect_stdout(io.StringIO()):
                        cloud_cost.main(['refuse', '--scene', scene, '--output', str(rec_path)])

    def test_disposition_cli_check_and_refuse_post_wp48_sea(self):
        sea = strip_legacy(load_fixture(cloud_cost.SEA_FIXTURE))
        cloud_cost.summarize_sea(sea)
        open_flags = list(sea['tripwire_dispositions'])
        self.assertTrue(open_flags)
        with TemporaryDirectory() as tmp:
            rec_path = Path(tmp) / 'sea-cost.json'
            disp_path = cloud_cost.disposition_path(rec_path)
            rec_path.write_text(json.dumps(sea, indent=2) + '\n')

            with self.assertRaises(ValueError):
                cloud_cost.main(['refuse', '--scene', 'sea', '--output', str(rec_path)])

            disp_path.write_text(json.dumps({
                flag: {'found': 'Measured sea reflection pass under load.', 'follow_up': 'CLOUDS WP29'}
                for flag in open_flags
            }, indent=2) + '\n')

            with redirect_stdout(io.StringIO()):
                cloud_cost.main(['refuse', '--scene', 'sea', '--output', str(rec_path)])

            # Simulate sea_cost('check', rec_path) writing scratch/cost.json.
            scratch_dir = cloud_cost.ROOT / 'tmp/clouds-wp11/cost'
            scratch_dir.mkdir(parents=True, exist_ok=True)
            cost_json = scratch_dir / 'cost.json'
            raw_sea = copy.deepcopy(sea)
            raw_sea.pop('previous_visible', None)
            raw_sea.pop('tripwire_dispositions', None)
            raw_sea.pop('disposition_origin', None)
            cost_json.write_text(json.dumps(raw_sea))
            try:
                def fake_run(cmd, **kwargs):
                    if cmd[:2] == ['git', 'rev-parse']:
                        return sea['commit']
                    if cmd[:2] == ['sysctl', '-n']:
                        return sea['adapter']
                    return ''

                buf = io.StringIO()
                with patch.object(cloud_cost, 'run', side_effect=fake_run), redirect_stdout(buf):
                    cloud_cost.main(['check', '--scene', 'sea', '--output', str(rec_path)])
            finally:
                cost_json.unlink(missing_ok=True)

            disk_rec = json.loads(rec_path.read_text())
            stdout_rec = json.loads(buf.getvalue())
            for rec in (disk_rec, stdout_rec):
                for flag in open_flags:
                    self.assertEqual(rec['tripwire_dispositions'][flag]['status'], 'closed')
                    self.assertEqual(Path(rec['tripwire_dispositions'][flag]['source']).name, disp_path.name)

    def test_disposition_cli_check_passes_on_all_pre_wp48_fixtures(self):
        # Running CLI `check --scene <scene>` with no companion file succeeds on pre-WP48 fixtures.
        legacy_cases = [
            ('shade', cloud_cost.FIXTURES['shade'], 'measure'),
            ('first-frame', cloud_cost.FIXTURES['first-frame'], 'measure'),
            ('low-sun', cloud_cost.FIXTURES['low-sun'], 'measure'),
            ('placed', cloud_cost.FIXTURES['placed'], 'measure'),
            ('decks', cloud_cost.FIXTURES['decks'], 'measure'),
            ('overcast-lit', cloud_cost.FIXTURES['overcast-lit'], 'measure'),
            ('range', cloud_cost.FIXTURES['range'], 'measure'),
            ('library', cloud_cost.FIXTURES['library'], 'measure_library'),
            ('mist-near', cloud_cost.MIST_NEAR_FIXTURE, 'mist_near_cost'),
            ('mist-far', cloud_cost.MIST_FAR_FIXTURE, 'mist_far_cost'),
            ('mist-day', cloud_cost.MIST_DAY_FIXTURE, 'mist_day_cost'),
        ]
        for scene, fixture_path, hook in legacy_cases:
            with self.subTest(scene=scene):
                saved = load_fixture(fixture_path)
                mock_value = copy.deepcopy(saved) if hook.endswith('_cost') else copy.deepcopy(saved['runs'])

                def fake_run(cmd, **kwargs):
                    if cmd[:2] == ['git', 'rev-parse']:
                        return saved['commit']
                    return ''

                buf = io.StringIO()
                with patch.object(cloud_cost, hook, return_value=mock_value), \
                        patch.object(cloud_cost, 'run', side_effect=fake_run), \
                        redirect_stdout(buf):
                    cloud_cost.main(['check', '--scene', scene])
                out = json.loads(buf.getvalue().strip())
                self.assertEqual(out['disposition_origin'], cloud_cost.DISPOSITION_ORIGIN_SCRIPT_LEGACY)

    def test_disposition_record_command_leaves_flags_open_without_prose(self):
        # record writes measurements with open flags and attaches no script prose.
        record = make_clean_shade()
        record['runs'][1]['maximum_weather_volume_fill_ns'] = ABOVE_REFRESH_NS
        with TemporaryDirectory() as tmp:
            out_path = Path(tmp) / 'shade-cost.json'
            with patch.object(cloud_cost, 'measure', return_value=copy.deepcopy(record['runs'])):
                with redirect_stdout(io.StringIO()):
                    cloud_cost.main(['record', '--scene', 'shade', '--output', str(out_path)])
            written = json.loads(out_path.read_text())
            self.assertEqual(written['disposition_origin'], cloud_cost.DISPOSITION_ORIGIN_BUILDER)
            self.assertNotIn('investigation', written)
            self.assertEqual(written['tripwire_dispositions']['1x weather volume fill']['status'], 'open')
            self.assertIsNone(written['tripwire_dispositions']['1x weather volume fill']['found'])
            self.assertIsNone(written['tripwire_dispositions']['1x weather volume fill']['follow_up'])
            self.assertIsNone(written['tripwire_dispositions']['1x weather volume fill']['source'])


if __name__ == '__main__':
    unittest.main()
