"""Validate water timing comparisons without opening a device."""
from contextlib import redirect_stdout
import copy
import io
import math
import subprocess
import water_review
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch

import water_cost
import valley_cost
import valley_depth
import valley_replay
import valley_fragments as fragments
from rain_valley_cost import check_resources, resource_rows


class StormCosts(unittest.TestCase):
    @staticmethod
    def take():
        arms = []
        for arm, level in [('Off', 0), ('Medium', 2), ('Ultra', 4)]:
            views = []
            for view in ['eave', 'peak', 'paving', 'lake']:
                passes = {'rain bands': 0.3, 'water surface': 2.0, 'shore film': 0.1}
                if level:
                    passes['rain streaks'] = 1.0
                frames = [dict(tick=i // 2, alpha=(i % 2) / 2, tick_frame=i % 2 == 0,
                               gpu_ms=4.0, whole_timed_gpu_ms=3.0, passes_ms=passes,
                               render_cpu_ms=2.0 + level / 4, tick_cpu_ms=float(i % 2 == 0),
                               upload_cpu_ms=0.1, cpu_wall_ms=4, completion_upper_ms=6,
                               events=[level] * 3, cloud_streaks=0, bands=[20, 40]) for i in range(24)]
                views.append(dict(view=view, start=0, frames=frames, incident=1, puddles=0.1,
                                  lake=0.5, balance=0))
            arms.append(dict(arm=arm, level=level, views=views, sampled_texture_limit=16,
                             forward_sampled_textures=12, surface_sampled_textures=15))
        return dict(target='mac-metal', scene='rain-slanted-shelter', extent=[2560, 1440],
                    capture=False, arms=arms)

    def test_comparison_tracks_tick_and_repeat_costs_and_requires_paired_storms(self):
        take = self.take()
        water_cost.storm_cost_pairs(take)
        flags = list(water_review.flags(take, 'storm'))
        self.assertEqual(len(flags), 8)
        self.assertTrue(all('render_cpu_ms' in f and 'Ultra' in f for f in flags))
        for key, value in [('bands', [3, 10]), ('tick', 99), ('cloud_streaks', 1), ('tick_cpu_ms', 0)]:
            bad = self.take()
            for frame in bad['arms'][1]['views'][0]['frames']:
                frame[key] = value
            with self.assertRaises(AssertionError):
                water_cost.storm_cost_pairs(bad)


class ValleyReplay(unittest.TestCase):
    @staticmethod
    def take(name, impact):
        # Independent CPU example. Overlap means a pair of pass durations can
        # add up to more than the interval between the first and last samples.
        frames = []
        for i in range(191):
            serial = 32 + i
            time = serial * 16_666_667
            t = min(max(i - 118, 0), 190 - i) / 36
            turn = t ** 2 * (3 - 2 * t)
            control = {"walk.auto": False, "walk.progress": min(1., max(0., (i - 23) / 95)),
                       "walk.contact": False, "walk.pan": -11. + 16 * turn,
                       "walk.tilt": -14. + 83 * turn, "sun.azimuth": 332., "sun.elevation": 29.}
            cpu = dict.fromkeys(("prepare_ns", "encode_submit_ns", "ticks_ns", "extract_ns",
                                 "render_ns", "wall_ns"), 500)
            frame = dict(generation=7, submission=serial, tick=serial, alpha=0.,
                         observation_ns=time)
            timer = dict(frame, host_submission=serial, requested=True, fault=False, cpu=cpu,
                         lead_ns=0, queued_ticks=0, render_extent=[1280, 720], jitter=i % 8,
                         span_ns=(10 + impact) * 1_000_000, present_ns=17,
                         passes_ns={"first": 9e6, "second": 9e6, "copy": None, "cleared": 0.},
                         absent=["optional"])
            water = None if name in ("weather", "empty") else dict(time=time / 1e9, topology=120, indices=60)
            air = None if name in ("water", "empty") else dict(clock=[serial, time / 1e9], ground=True,
                      mist=1., coverage=0.726)
            frames.append(dict(frame, run=name, index=i, controls=control,
                               projection=[[float(a == b) for a in range(4)] for b in range(4)],
                               eye=[2, 1, -control["walk.progress"]], weather=air, water=water,
                               timing=timer, host_ns=1 + i * 200_000, in_flight=2))
        return dict(version=1, arm=name, run=name, reach="bend", backend="Metal",
                    adapter="fixture", recipe="Portable", reconstruction="Taau",
                    quality="high", settings={}, extent=[1280, 720], warmup=32, peak=2,
                    elapsed_ns=50_000_000, generation=7, rows=frames,
                    policy=dict(capacity=2, readback="delayed-timestamps", images=False,
                                timing=True, work_counts=True, instrumented_fragments=False,
                                step_ns=16_666_667))

    def setUp(self):
        self.arms = {arm: self.take(arm, n)
                     for arm, n in {"empty": 0, "weather": 2, "water": 3, "full": 7}.items()}

    def test_depth_receipts_never_accept_skips_or_substituted_recipes(self):
        text = ("water guard query Portable Full\n" * 3 +
                "water guard query Portable Play\nwater guard depth Portable Full\n"
                "water guard depth Portable Play\ntest result: ok. 2 passed; 0 failed; 0 ignored;")
        valley_depth.check_output(text, "Portable")
        for changed in ("AppleTile", "Portable Full", "skip"):
            with self.assertRaises(ValueError):
                valley_depth.check_output(text.replace("Portable Play", changed, 1), "Portable")
        with self.assertRaises(ValueError):
            valley_depth.check_output(text.replace("2 passed", "1 passed"), "Portable")

    def test_pairs_by_identity_preserving_skipped_unknown_and_zero(self):
        counts = valley_replay.validate(self.arms)
        self.assertEqual(counts["full"]["cleared"], 191)
        self.assertNotIn("optional", counts["full"])
        self.assertNotIn("copy", counts["full"])
        summary = valley_replay.comparisons(self.arms, range(191))
        self.assertEqual(summary["water_weather_interaction_ms"]["median"], 2.)
        self.assertEqual(summary["span_ms"]["full"]["median"], 17.)

    def test_chart_comparison_rejects_non_geometry_changes_and_ineffective_culling(self):
        full = self.arms["full"]
        data = {a: copy.deepcopy(full) for a in ("full", "wide", "rectangle", "wide_rectangle")}
        for i, (name, take) in enumerate(data.items()):
            take["arm"] = name
            take["settings"] = {"quality": "high"}
            for row in take["rows"]:
                row["water"].update(indices=60 + 6*i, topology=120 + 18*i,
                                    mirrors=[[0., [640, 360]], None])
        report = valley_replay.chart_comparison(data)
        self.assertEqual(report["full"], dict(prepared=120, submitted=60*191))
        for field, value in (("topology", 126), ("mirrors", [None, None]), ("time", 1.0)):
            candidate = copy.deepcopy(data)
            candidate["wide"]["rows"][5]["water"][field] = value
            with self.assertRaises(ValueError):
                valley_replay.chart_comparison(candidate)
        for row in data["rectangle"]["rows"]:
            row["water"]["indices"] = 60
        with self.assertRaises(ValueError):
            valley_replay.chart_comparison(data)

    def test_matches_effect_paths_and_requires_the_same_roundoff(self):
        for take in self.arms.values():
            r = take["rows"][5]
            r["alpha"] = r["timing"]["alpha"] = math.ulp(37)
            r["timing"]["passes_ns"]["effect after 7: effect 0: effect 1: water surface"] = 110
        self.assertEqual(valley_replay.validate(self.arms)["full"]["water surface"], 1)
        full = self.arms["full"]["rows"][5]
        for fraction in (0., -math.ulp(37), 2 * math.ulp(37)):
            full["alpha"] = full["timing"]["alpha"] = fraction
            with self.assertRaises(ValueError):
                valley_replay.validate(self.arms)
        with self.assertRaises(ValueError):
            valley_replay.check_run(self.arms["full"], "full")

    def test_observer_counts_are_reconciled_without_timing_the_copy(self):
        bins = dict.fromkeys(fragments.STEPS + fragments.EXITS + fragments.OTHERS, 0)
        bins.update(trial_0=1, trial_1=1, trial_3=1, lost_owner=1, bracket=1, eligible=1,
                    residual=1, resample=4, reuse=1, crossing=1)
        data = dict(bins=bins, distinct=2)
        fragments.check_frame(data, b"\x05", True)
        self.assertEqual(fragments.counts(bins), (3, 4))
        for change in (dict(trial_0=0), dict(trial_1=-1), dict(extra=0), dict(resample=3),
                       dict(eligible=0), dict(residual=2), dict(bracket=False), dict(transformed=3)):
            with self.assertRaises(ValueError):
                fragments.check_frame(dict(data, bins=dict(bins, **change)), b"\x05", True)
        with self.assertRaises(ValueError):
            fragments.check_frame(data, b"\x02", True)
        with self.assertRaises(ValueError):
            fragments.check_frame(data, b"\x05", False)
        take = copy.deepcopy(self.arms["full"])
        take["arm"] = take["run"] = "full_work"
        for row in take["rows"]:
            row.update(run=take["run"], fragments=data)
        with self.assertRaises(ValueError):
            valley_replay.check_run(take, "full_work", counting=True)
        take["policy"].update(instrumented_fragments=True, readback="fragment-copy")
        valley_replay.check_run(take, "full_work", counting=True)
        with self.assertRaises(ValueError):
            valley_replay.check_run(take, "full_work")
        with patch.object(fragments, "SIZE", 1):
            raw = b"\x05" * 191
            bins.update(bracket=0, eligible=0, trial_cap=1)
            report = fragments.measure(take, self.arms["full"], raw)
            self.assertEqual(report["trials"], 191 * 4)
            self.assertEqual(report["by_view"]["hold"]["distinct"], 48)
            with self.assertRaises(ValueError):
                fragments.measure(take, self.arms["full"], raw[:-1])
            take["rows"][4]["water"]["indices"] -= 3
            with self.assertRaises(ValueError):
                fragments.measure(take, self.arms["full"], raw)

    def test_rejects_mismatched_submission_pacing_and_camera(self):
        bad = [
            lambda t: t["rows"].pop(),
            lambda t: t["rows"].__setitem__(12, t["rows"][13]),
            lambda t: t["rows"].__setitem__(slice(1, 3), t["rows"][1:3][::-1]),
            lambda t: t["rows"][27].update(tick=6),
            lambda t: t["rows"][5].update(eye=[1, 2, 3]),
            lambda t: t["rows"][28]["controls"].update({"walk.tilt": 1}),
            lambda t: t["rows"][1]["projection"][2].__setitem__(0, 0.2),
            lambda t: t["rows"][2]["timing"].update(render_extent=[960, 540]),
            lambda t: t["policy"].update(timing=False),
            lambda t: t["policy"].update(instrumented_fragments=True),
            lambda t: t["policy"].update(capacity=3),
            lambda t: t["rows"][4]["timing"].update(submission=37),
            lambda t: t["rows"][5]["timing"].update(generation=6),
            lambda t: t["rows"][0]["timing"].update(fault=True, span_ns=None),
            lambda t: t["rows"][3]["timing"].update(absent=["cleared"]),
            lambda t: t["rows"][1]["timing"]["passes_ns"].update(first=float("nan")),
            lambda t: t["rows"][1].update(host_ns=1),
            lambda t: t["rows"][0].update(run="water"),
        ]
        for n, change in enumerate(bad):
            with self.subTest(case=n):
                take = copy.deepcopy(self.arms["empty"])
                change(take)
                with self.assertRaises(ValueError):
                    valley_replay.validate({**self.arms, "empty": take})

    def test_rejects_changed_emission_and_simulation_clock(self):
        for arm, medium, field, value in (("water", "water", "time", 1.5),
                                          ("weather", "weather", "clock", [35, 91.])):
            with self.subTest(arm=arm):
                take = copy.deepcopy(self.arms[arm])
                take["rows"][3][medium][field] = value
                with self.assertRaises(ValueError):
                    valley_replay.validate({**self.arms, arm: take})


class ValleyRevision(unittest.TestCase):
    def test_engine_changes_date_a_record_and_scene_changes_void_it(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)

            def commit(path, text):
                file = root / path
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(text)
                valley_cost.git("add", path, root=root)
                valley_cost.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                                "commit", "-qm", path, root=root)
                return valley_cost.git("rev-parse", "HEAD", root=root).decode().strip()

            valley_cost.git("init", "-q", root=root)
            commit("crates/engine.rs", "one")
            rev = commit(valley_cost.SCENE[0], "scene")
            record = dict(revision=rev, inputs=valley_cost.digest(rev, root))
            self.assertEqual(valley_cost.check_revision(record, root), [])
            commit("crates/engine.rs", "two")
            self.assertEqual(valley_cost.check_revision(record, root), ["crates/engine.rs"])
            for changed in (dict(inputs="0" * 64), dict(revision="0" * 40), dict(revision="HEAD")):
                with self.assertRaises(ValueError):
                    valley_cost.check_revision(dict(record, **changed), root)
            commit(valley_cost.SCENE[0], "another scene")
            with self.assertRaisesRegex(ValueError, "scene or its recorder"):
                valley_cost.check_revision(record, root)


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
