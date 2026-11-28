"""Validate water timing comparisons without opening a device."""
import copy
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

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


if __name__ == '__main__':
    unittest.main()
