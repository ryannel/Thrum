"""Validate water timing comparisons without opening a device."""
from contextlib import redirect_stdout
import copy
import io
import subprocess
import water_review
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch

import water_cost
from rain_valley_cost import check_resources, resource_rows


class ValleyGatherAllocations(unittest.TestCase):
    def test_requires_both_graph_owned_targets(self):
        rain = {'submitted_hollow_vertices': 3, 'resources': [['water gather regions', 3216]]}
        forward_bytes = 4096
        targets = [
            dict(format='Rgba16Float', extent=[1920, 1080], layers=1, mips=1, samples=1,
                 transient_slot=4, nominal_bytes=16_588_800),
            dict(format='R32Float', extent=[1920, 1080], layers=1, mips=1, samples=1,
                 transient_slot=5, nominal_bytes=8_294_400),
        ]
        resources = resource_rows(rain, forward_bytes, targets)
        check_resources('soaked', rain, forward_bytes, targets, resources)
        for target in targets:
            with self.subTest(omitted=target['format']):
                remaining = [other for other in targets if other != target]
                with self.assertRaisesRegex(ValueError, 'both water gather textures'):
                    check_resources('soaked', rain, forward_bytes, remaining,
                                    resource_rows(rain, forward_bytes, remaining))
        with self.assertRaisesRegex(ValueError, 'allocated in the off arm'):
            check_resources('off', None, None, targets, resource_rows(None, None, targets))


class DiveComparison(unittest.TestCase):
    def test_pass_numbers_do_not_hide_surface_tripwires(self):
        old = 'effect after 1: effect 1: water surface'
        new = 'effect after 2: effect 1: water surface'
        gather = 'effect after 0: effect 1: water gather'
        prior = {'gpu_ms': 25.0, 'passes_ms': {old: 20.0}}
        summary = {
            name: {'gpu_ms': 50.0, 'cpu_wall_ms': 2.0,
                   'passes_ms': {new: surface, gather: 1.0}}
            for name, surface in [('above', 40.0), ('half', 24.0), ('under', 30.0)]
        }
        surface = [row for row in water_cost.dive_investigations(summary, prior)
                   if row.get('pass_name') == new]
        self.assertEqual([(row['view'], row['prior_pass_name'], row['prior_ms'],
                           row['current_ms'], row['paired_above_ms']) for row in surface],
                         [('above', old, 20.0, 40.0, 40.0), ('under', old, 20.0, 30.0, 40.0)])


class ShallowBeamsComparison(unittest.TestCase):
    def test_new_shaft_pass_counts_toward_total_and_has_no_wp16_timing(self):
        prior = json.loads(water_cost.RECORDS['shallow-beams'].read_text())['locations']['lake']
        enabled = copy.deepcopy(prior)
        disabled = copy.deepcopy(prior)
        shaft = 'underwater Sun shafts'
        extra = 'shaft refinement'
        for on, off in zip(enabled, disabled, strict=True):
            for on_frame, off_frame in zip(on['frames'], off['frames'], strict=True):
                passes = on_frame['passes_ms']
                existing = next(label for label in passes if water_cost.comparable_pass(label) == shaft)
                passes[extra] = 2.0 * passes[existing]
                off_frame['passes_ms'] = {name: time for name, time in off_frame['passes_ms'].items()
                                          if 'caustic' not in name and 'Sun shafts' not in name}
                on_frame['gpu_ms'] = off_frame['gpu_ms'] = 7.0
            off['under_light'] = False
        disabled[0]['frames'][3]['gpu_ms'] = 9.0
        result = water_cost.shallow_beams_compare(
            prior, enabled, disabled, 120, {shaft, extra}, {extra: 'added by this test'})
        self.assertIsNone(result['passes'][extra]['wp16_ms'])
        self.assertIn('all shafts passes', result['tripped_wires'])
        self.assertIn('all shafts passes', result['investigations'])
        frames = result['investigations']['timed frame GPU pass sum']['frames']
        self.assertEqual([(frame['arm'], frame['take'], frame['frame'], frame['gpu_ms'])
                          for frame in frames], [('off', 0, 3, 9.0)])


class SurfCacheComparison(unittest.TestCase):
    def test_requires_wp19_timings_in_both_phases(self):
        history = json.loads(water_cost.SURF_CACHE_INVESTIGATION.read_text())
        wp13 = json.loads(water_cost.WP13_SURF.read_text())
        # A minimal instrumented frame with all six counters.
        texels = dict(own_cell=56, swash_contour=0, across_cell_edge=0,
                      ring_edge=0, previous_stage=0, distant_lattice=56)
        nodes = dict(evaluated=1, allocated=2)
        stable = dict(mesh=nodes, distant_lattice=nodes, texels=texels)
        moved = dict(stable, texels=dict(texels, previous_stage=56))
        record = {key: history[key] for key in ('camera', 'extent', 'wind')}
        record['cache_work'] = dict(texels_per_full_cell_stage=56, texels_per_lag_cell_stage=48,
                                    stable_stage=stable, moved_stage=moved)
        table = {'surf': {phase: {'passes_ms': {'surf field cache': 200.0}}
                          for phase in ('step', 'repeat')}}

        with TemporaryDirectory() as directory:
            fixture = Path(directory) / 'history.json'
            fixture.write_text(json.dumps(history))
            with patch.object(water_cost, 'SURF_CACHE_INVESTIGATION', fixture):
                result = water_cost.surf_cache_investigation(record, table, wp13)
                for phase, value in history['wp19_review_fix']['cache_ms'].items():
                    self.assertEqual(result['cache_ms'][phase]['wp19_review_fix'], value)
                    self.assertEqual(result['cache_ms'][phase]['current'], 200.0)

                for phase in ('step', 'repeat'):
                    for invalid in ({}, {phase: None}, {phase: float('nan')}, {phase: True}):
                        with self.subTest(phase=phase, invalid=invalid):
                            times = dict(history['wp19_review_fix']['cache_ms'])
                            del times[phase]
                            times.update(invalid)
                            changed = dict(history, wp19_review_fix=dict(history['wp19_review_fix'],
                                                                        cache_ms=times))
                            fixture.write_text(json.dumps(changed))
                            with self.assertRaisesRegex(ValueError, f'WP19 review fix: .* {phase}'):
                                water_cost.surf_cache_investigation(record, table, wp13)


class GaleTiming(unittest.TestCase):
    def test_overlap_gaps_and_queue_are_reported_separately(self):
        def phases(total, elapsed, upper):
            return water_cost.wake_summary([
                dict(tick_frame=step, gpu_ms=total, whole_timed_gpu_ms=elapsed,
                     completion_upper_ms=upper, passes_ms={'present': total})
                for step in (True, False)])

        full = phases(41, 22, 28)
        absent = phases(2, 4, 9)
        entry = dict(recipes={'portable': dict(phases=dict(full=full, absent=absent))})
        row = water_cost.preset_rows(entry)['portable']['tick frames']
        self.assertEqual((row['gpu_span_ms'], row['water_absent_gpu_span_ms']), (22, 4))
        self.assertEqual((row['gpu_pass_sum_ms'], row['completion_upper_ms']), (41, 28))
        self.assertTrue(row['inside_floor'])
        self.assertEqual(water_cost.gale_over_budget(full['step'], 30), {'pass_sum_ms': 41})
        self.assertEqual(water_cost.gale_over_budget(absent['step'], 120), {'completion_upper_ms': 9})
        self.assertEqual(water_cost.gale_over_budget(phases(7, 11, 12)['step'], 120),
                         {'gpu_span_ms': 11, 'completion_upper_ms': 12})
        full.update(phases(41, None, 28))
        missing = water_cost.preset_rows(entry)['portable']['repeat frames']
        self.assertIsNone(missing['inside_floor'])
        self.assertIsNone(missing['gpu_span_ms'])
        with self.assertRaisesRegex(ValueError, 'invalid GPU span'):
            phases(1, float('nan'), 2)


class CostReview(unittest.TestCase):
    def setUp(self):
        scratch = TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.folder = self.root / 'proof'
        self.shader = self.root / 'crates/thrum-water/test.wgsl'
        self.shader.parent.mkdir(parents=True)
        self.shader.write_text('original')
        self.git('init', '-q')
        self.commit()
        self.options = dict(scene='gale', extent='showcase', recipes=True, quality='all', arm=None)
        self.output = io.StringIO()
        self.enterContext(redirect_stdout(self.output))

    def git(self, *args):
        subprocess.run(['git', *args], check=True, cwd=self.root)

    def commit(self):
        self.git('add', 'crates')
        self.git('-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
                 'commit', '-qm', 'inputs')

    def check(self, measure):
        water_review.check(self.root, self.folder, self.options, measure)

    def test_disposition_each_tripwire_and_repeated_cli(self):
        row = dict(gpu_ms=8, completion_upper_ms=9, passes_ms={'surface': 5},
                   timestamped_samples=3, samples=4)
        old = dict(row, passes_ms={'surface': 4})
        items = water_cost.gale_investigations({'full': {'step': row}}, {'full': {'step': old}})
        items += list(water_cost.channel_investigations(
            [dict(row, water=wet, tick_frame=True) for wet in (True, False)],
            [dict(old, water=wet, tick_frame=True) for wet in (True, False)]))
        items.append(dict(tripwire='the 33.3 ms floor', phase='repeat'))
        take = dict(presets={'high': dict(recipes={'portable': dict(investigations=items)})})
        self.assertEqual(len(items), 6)
        self.assertNotIn('disposition', json.dumps(take))
        self.assertNotIn('finding', json.dumps(take))
        argv = ['water_cost.py', 'check', '--scene', 'gale', '--extent', 'showcase',
                '--recipes', '--quality', 'all']
        with patch.object(water_cost, 'ROOT', self.root), patch.object(water_cost, 'WORKING', self.folder), \
                patch('sys.argv', argv), patch.object(water_cost, 'measure_showcase_quality',
                                                      side_effect=[take, {'different': True}]) as measure:
            with self.assertRaises(SystemExit) as failure:
                water_cost.main()
            path, = self.folder.rglob('*.take.json')
            record = json.loads(path.read_text())
            self.assertEqual(record['measurement'], take)
            self.assertIn(str(path), self.output.getvalue())
            names = list(water_review.flags(take, 'gale'))
            self.assertEqual(len(set(names)), len(items))
            for name in names:
                self.assertIn('gale/presets/high/recipes/portable', name)
                self.assertIn(name, str(failure.exception))
            answers = path.with_suffix('.dispositions.json')
            row = dict(flags=names, finding='The paired pass grew in both arms.', follow_up='WATERS WP37')
            for update, error in [({'flags': ['unknown']}, 'stale'), ({'finding': ' '}, 'finding'),
                                  ({'follow_up': ''}, 'follow_up'), ({'flags': names[:-1]}, 'open flags')]:
                answers.write_text(json.dumps(dict(record=record['id'], dispositions=[dict(row, **update)])))
                with self.assertRaisesRegex(SystemExit, error):
                    water_cost.main()
            answers.write_text(json.dumps(dict(record=record['id'], dispositions=[row])))
            water_cost.main()
            water_cost.main()
            self.assertEqual(measure.call_count, 1)
            for value in (str(answers), row['finding'], row['follow_up']):
                self.assertIn(value, self.output.getvalue())

    def test_disposition_current_and_copied_answers(self):
        measure = Mock(return_value=dict(investigations=[dict(wire='floor', phase='step')]))
        with self.assertRaisesRegex(ValueError, 'open flags'):
            self.check(measure)
        first, = self.folder.glob('*.take.json')
        response = dict(record=json.loads(first.read_text())['id'], dispositions=[
            dict(flags=['gale floor phase=step'], finding='GPU bound', follow_up='WP37')])
        first.with_suffix('.dispositions.json').write_text(json.dumps(response))
        self.check(measure)
        self.shader.write_text('edited')
        with self.assertRaisesRegex(ValueError, 'open flags'):
            self.check(measure)
        self.commit()
        with self.assertRaisesRegex(ValueError, 'open flags'):
            self.check(measure)
        newest = max(self.folder.glob('*.take.json'))
        newest.with_suffix('.dispositions.json').write_text(json.dumps(response))
        with self.assertRaisesRegex(ValueError, 'stale record'):
            self.check(measure)
        self.assertEqual(measure.call_count, 3)

    def test_disposition_no_flags_options_and_legacy(self):
        self.folder.mkdir()
        legacy = self.folder / 'old.json'
        old = dict(investigations=[dict(disposition='script text')])
        legacy.write_text(json.dumps(old))
        prior = water_review.prior(legacy)
        self.assertEqual(prior['historical_investigation_author'], 'script')
        self.assertEqual(prior['investigations'], old['investigations'])
        measure = Mock(return_value=dict(prior=prior, investigations=[]))
        self.check(measure)
        self.check(measure)
        self.options['quality'] = None
        self.check(measure)
        self.assertEqual(measure.call_count, 2)

    def test_disposition_partial_timestamps_keep_completion(self):
        frames = [dict(tick_frame=step, gpu_ms=ms, completion_upper_ms=upper,
                       passes_ms={'surface': ms} if ms else {})
                  for step in (True, False) for ms, upper in [(1, 2), (None, 8)]]
        for row in water_cost.wake_summary(frames).values():
            self.assertEqual((row['gpu_ms'], row['completion_upper_ms']), (1, 5))
            self.assertEqual((row['timestamped_samples'], row['samples']), (1, 2))
        with self.assertRaisesRegex(ValueError, 'missing GPU'):
            water_cost.wake_summary(frames[1::2])


if __name__ == '__main__':
    unittest.main()
