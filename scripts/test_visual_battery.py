"""Exercise the review loop without a graphics device."""
from concurrent.futures import ThreadPoolExecutor
from argparse import Namespace
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from capture_weather import walk_controls
from player_routes import ROUTES, replay, store, cargo
import player_sdk
import river_bend
from visual_battery import comparison, digest, inspect, player, schedule
from visual_findings import rank, report, shared_report


def observation(key, impact=4, view='crossing/metal', tick=60):
    return dict(view=view, key=key, impact=impact, tick=tick,
                seen='A visible defect.', expect='A testable outcome.')


class Review(unittest.TestCase):
    def setUp(self):
        shots = schedule('classic')
        for shot in shots:
            shot['views'] = {t: dict(movie=f"{shot['id']}/{t}/weather.mp4",
                                     sha256=hashlib.sha256(b'fixture').hexdigest())
                             for t in ['metal', 'chrome']}
        self.run_data = dict(commit='123456abc', shots=shots, extent=[960, 540],
                             fps=30, quality='high')
        self.run_data['round'] = digest(self.run_data)
        self.watched = [s['id'] + '/metal' for s in shots]

    def review(self, name, *issues):
        return dict(round=self.run_data['round'], reviewer=name,
                    watched=list(self.watched), issues=list(issues))

    def test_release_scene_breaks_a_tie_without_hiding_more_severe_issues(self):
        data = self.run_data
        data['shots'][0]['release'] = True
        other = self.watched[1]
        review = self.review('pilot', observation('release'), observation('elsewhere', 4, other),
                             observation('higher', 5, other))
        ordered = rank(data, [review], {})['findings']
        self.assertEqual([item['key'] for item in ordered], ['higher', 'release', 'elsewhere'])

    def test_journeys_require_the_full_battery_before_ranking(self):
        shots = schedule()
        self.assertEqual((len(shots), sum(s['seconds'] for s in shots)), (13, 262))
        self.assertEqual(shots[0]['passage'], river_bend.PASSAGE)
        self.assertEqual(shots[1:], schedule('engine'))
        self.assertEqual([s['id'] for s in schedule('transition')[13:]], ['yard', 'door'])
        self.assertEqual(len(schedule('original')), 8)
        self.assertEqual(len(shots), len({s['id'] for s in shots}))
        self.assertEqual({s['rate'] for s in shots}, {1})
        for shot in shots:
            shot['views'] = {'chrome': {}, 'metal': {}}
        run = dict(shots=shots, fps=30, round='player')
        review = dict(round='player', reviewer='watcher', watched=[s['id']+'/metal' for s in shots], issues=[])
        self.assertFalse(rank(run, [review], {})['findings'])
        review['watched'].pop()
        with self.assertRaisesRegex(ValueError, 'every scene'):
            rank(run, [review], {})

    def test_river_bend_checks_clock_contact_and_flow_across_the_handoff(self):
        job = Namespace(**schedule()[0], target='metal', full=False, fps=30)
        replay = river_bend.replay(job) | {'commit': 'v1'}
        frames = []
        for i in range(replay['frames']):
            walked = max(0, i - replay['hold'] + 1)
            distance = walked / 16
            foot = [0, 0, distance]
            contact = dict(ticks=2 * walked, foot=foot, travelM=distance, wadedM=distance / 2,
                           blocked=0, grounded=True, maxDepthM=.23, leg=1)
            frames.append(dict(tick=2*i, simulationUs=(i + replay['settle'])*1_000_000//30, submission=39+i,
                               eye=[0, 1.6, distance], at=[0, 1.6, distance+1], foam=[2*i-1, 2*i+1],
                               player=contact if walked else None, travelM=distance, history=i != replay['hold']))
        metal = dict(replay=replay, commit='v1', source='a'*64, extent=replay['extent'], frames=frames,
                     target='metal', device='Metal offscreen', project={'delivery': {'id': 'river-bend'}})
        river_bend.check(metal, job, 'v1')
        chrome = copy.deepcopy(metal)
        chrome.update(target='chrome', device='metal-3')
        job.target = 'chrome'
        for i, frame in enumerate(chrome['frames']):
            frame.update(submission=i+66, simulationUs=round((i+16)*1e6/30), history=True)
        river_bend.check(chrome, job, 'v1')
        river_bend.compare(metal, chrome)
        start = replay['hold']
        for field in ('simulationUs', 'submission', 'tick'):
            changed = copy.deepcopy(chrome)
            changed['frames'][start][field] += 2
            with self.assertRaisesRegex(ValueError, 'tick 150'):
                river_bend.check(changed, job, 'v1')
        for field in ('eye', 'at', 'foot', 'foam'):
            changed = copy.deepcopy(chrome)
            sample = changed['frames'][start]
            (sample['player'] if field == 'foot' else sample)[field][0] += 1
            with self.assertRaisesRegex(ValueError, 'tick 150'):
                river_bend.compare(metal, changed)

    def test_room_and_deck_clearance_on_the_full_world_clock(self):
        # Half widths of the posts and furniture along the aisle. Check the
        # in-between ticks too, including the red post that hid the first turn.
        obstacles = [(-1, 1.8, .14), (0, -1.2, .14), (1, -4.2, .14), (-.2, 2.5, .45),
                     (-2.3, 2.2, .45), (-2, 5.5, .4), (-1.79, -10.22, .4), (-1.79, -11.05, .4),
                     (1.55, -10.54, .4), (1.55, -11.37, .4), (1.44, -13.91, .45)]
        for tick in range(23 * 60 + 1):
            c = store(tick / 60)
            x, z = c['camera.x'], c['camera.z']
            if abs(z + 9.1) < .45:
                self.assertLessEqual(abs(x), .3)
            for px, pz, radius in obstacles:
                self.assertGreater(max(abs(x - px), abs(z - pz)) - radius, .3)
        for tick in range(8 * 60 + 1):
            self.assertGreater(cargo(tick / 60)['camera.z'], -1.2)

    def test_sdk_ticks_hud_input_and_camera_are_tied_to_the_submissions(self):
        names = {'sdk.bay': 'bodies_sdk::rules::Bay', 'sdk.gap': 'horde_sweep::rules::Close',
                 'sdk.ember': 'night_street::rules::Street'}
        for passage, (_, _, hz) in player_sdk.GAMES.items():
            job = Namespace(passage=passage, seconds=1, fps=30, target='metal', full=False)
            plan = player_sdk.replay(job) | {'commit': 'v1'}
            frames = []
            for i in range(31):
                time = (2*i+1) * .016666667
                tick = int(time*hz)
                frames.append(dict(tick=2*i, source_tick=tick, game_tick=tick, timeline=0, submission=i,
                                   observed_seconds=time, alpha=time*hz-tick, pose=None, view=[1, 2, 3, 4],
                                   scene=names[passage], text=[]))
            inputs = [dict(frame=6, key='D', down=True)] if passage == 'sdk.bay' else []
            data = dict(replay=plan, target='metal', extent=plan['extent'], commit='v1', device='test',
                        inputs=inputs, browser=None, frames=frames)
            player_sdk.check(data, job, 'v1')
            player_sdk.compare(data, copy.deepcopy(data))
            changed = copy.deepcopy(data)
            changed['frames'][12]['source_tick'] += 1
            with self.assertRaisesRegex(ValueError, 'clock'):
                player_sdk.check(changed, job, 'v1')
            with self.assertRaisesRegex(ValueError, 'input'):
                player_sdk.check(dict(data, inputs=[{}]), job, 'v1')
            with self.assertRaisesRegex(ValueError, 'input'):
                player_sdk.compare(data, dict(data, inputs=[{}]))
            changed = copy.deepcopy(data)
            changed['frames'][12]['scene'] = 'default'
            with self.assertRaisesRegex(ValueError, 'scene'):
                player_sdk.check(changed, job, 'v1')
            for delta in [dict(view=[0, 0, 3, 4]), dict(text=['Hits 2']), dict(pose=[0, 0])]:
                changed = copy.deepcopy(data)
                changed['frames'][12].update(delta)
                with self.assertRaisesRegex(ValueError, 'tick 24'):
                    player_sdk.compare(data, changed)

    def test_same_controls_at_each_tick_on_both_hosts(self):
        for shot in schedule('transition'):
            if shot['passage'] not in ROUTES:
                continue
            job = Namespace(**shot, target='metal', quality='high', full=False, fps=30)
            track = replay(job)
            job.target = 'chrome'
            self.assertEqual(track, replay(job))
            self.assertEqual(track['step'], 2)
            self.assertEqual(len(track['edits']), shot['seconds'] * 30 + 1)
            if shot['id'] == 'bank':
                self.assertEqual(track['route'], '?rain=slanted-shelter&quality=high')
                self.assertFalse(any(track['edits']))
            else:
                self.assertTrue(track['edits'][0])
            if shot['id'] == 'yard':
                state = {}
                for n, edits in enumerate(track['edits']):
                    state.update(edits)
                    if n == 360:
                        self.assertEqual((state['rain.walk'], state['rain.east']), (1, 3))
                    if n == 492:
                        self.assertEqual((state['rain.east'], state['rain.time_scale']), (5.64, 1))
                self.assertEqual((state['rain.walk'], state['rain.rate']), (0, 0))

    def test_recording_is_bound_to_the_actual_route_and_build(self):
        job = Namespace(passage='player.door', seconds=1, fps=30, target='metal', quality='high', full=False)
        track = replay(job) | {'commit': 'v1'}
        take = dict(target='metal', quality='high', passage=job.passage, step=2, fps=30, clouds=False,
                    extent=track['extent'], frames=31, dirty=False, commit='v1', sha256=hashlib.sha256(b'').hexdigest())
        frames = [dict(tick=2*i, submission=i+1, exposure_words=[1065353216, 1065353216, 0, 0, 0, i, 0, 0])
                  for i in range(31)]
        submitted = dict(replay=track, game=track['game'], target='mac-metal', extent=track['extent'], frames=frames)
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            (path / 'weather.mp4').touch()
            (path / 'take.json').write_text(json.dumps(take))
            receipt = path / 'fixed.json'
            receipt.write_text(json.dumps(submitted))
            self.assertEqual(inspect(path, job, 'v1'), take)
            for change in [{'commit': 'v0'}, {'route': '?gi=off'}, {'edits': track['edits'][:-1]}]:
                receipt.write_text(json.dumps(submitted | {'replay': track | change}))
                with self.assertRaisesRegex(ValueError, 'wrong scene input track'):
                    inspect(path, job, 'v1')

    def test_one_vote_per_person_and_equivalent_defects_share_one_rank(self):
        a = self.review('a', observation('mist'), observation('bank', 5, 'river/metal'),
                        observation('mist', 5), observation('other', 4))
        b = self.review('b', observation('fog', 3))
        result = rank(self.run_data, [b, a], {'fog': 'mist', 'bank': 'mist'})
        first, second = result['findings']
        self.assertEqual((first['key'], first['impact'], first['scenes'], first['reviewers']),
                         ('mist', 4, 2, 2))
        self.assertEqual(len(first['evidence']), 4)
        self.assertEqual(second['key'], 'other')
        self.assertEqual(result['findings'], rank(self.run_data, [a, b],
                                                  {'fog': 'mist', 'bank': 'mist'})['findings'])

    def test_no_forced_findings_and_no_fictitious_views(self):
        r = self.review('A')
        self.assertEqual(rank(self.run_data, [r], {})['findings'], [])
        for bad in [dict(round='another'), dict(watched=self.watched[1:]), dict(reviewer=' ')]:
            with self.assertRaises(ValueError):
                rank(self.run_data, [r | bad], {})
        with self.assertRaises(ValueError):
            rank(self.run_data, [r, r | {'reviewer':'a'}], {})
        for bad in [dict(tick=1), dict(tick=-2), dict(tick=99990), dict(view='reef/chrome'),
                    dict(key=''), dict(expect=' '), dict(impact=True), dict(impact=6)]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                rank(self.run_data, [self.review('a', observation('sky') | bad)], {})

    def test_blind_player_and_ranked_links(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            player(path, self.run_data, None)
            who = self.review('A', *(observation(k, n) for n, k in
                                     enumerate(['a', 'b', 'c', 'd'], 1)))
            report(path, [who], {})
            self.assertNotIn('A visible defect.', (path / 'watch.html').read_text())
            self.assertIn('A visible defect.', (path / 'ranked.html').read_text())
            self.assertIn('watch.html#crossing/metal/60', (path / 'findings.md').read_text())
            self.assertIn('## Remaining findings', (path / 'findings.md').read_text())
            rows = json.loads((path / 'ranked.json').read_text())['findings']
            self.assertEqual([r['key'] for r in rows], list('dcba'))

    def test_proven_fixture_issues_keep_all_sightings_outside_engine_priorities(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / 'round'
            path.mkdir()
            player(path, self.run_data, None)
            a = self.review('A', observation('stride', 5), observation('flash', 2))
            b = self.review('B', observation('shoe', 4))
            for ballot in (a, b):
                (path / f"review-{ballot['reviewer']}.json").write_text(json.dumps(ballot))
            (path / 'aliases.json').write_text(json.dumps({'shoe': 'stride'}))
            notes = path / 'fixture-notes.json'
            reason = 'The source clip has the same reversed rotation.'
            notes.write_text(json.dumps({'stride': reason}))
            shared_report(path)
            result = json.loads((path / 'ranked.json').read_text())
            self.assertEqual([item['key'] for item in result['findings']], ['flash'])
            self.assertEqual(len(result['fixtures'][0]['evidence']), 2)
            self.assertEqual(result['fixtures'][0]['reason'], reason)
            self.assertIn(reason, (path.parent / 'FINDINGS.md').read_text())
            self.assertNotIn(reason, (path / 'watch.html').read_text())
            self.assertIn(reason, (path / 'ranked.html').read_text())
            self.assertEqual(json.loads((path / 'review-A.json').read_text()), a)
            for bad in [{'stride': ' '}, {'shoe': reason}, {'unknown': reason}, ['stride'], None]:
                notes.write_text(json.dumps(bad))
                with self.assertRaisesRegex(ValueError, 'fixture'):
                    shared_report(path)
            self.assertEqual(json.loads((path / 'ranked.json').read_text()), result)

    def test_shared_reproduction_history_survives_parallel_updates_and_retries(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            first, second = path / '01', path / '02'
            history = path / 'FINDINGS.md'
            for folder in (first, second):
                folder.mkdir()
                run = self.run_data | {'round': folder.name}
                player(folder, run, None)
                review = self.review('A', observation('mist')) | {'round': folder.name}
                (folder / 'review-a.json').write_text(json.dumps(review))
            with ThreadPoolExecutor(max_workers=2) as pool:
                list(pool.map(shared_report, (first, second)))
            extra = self.review('B-1', observation('fog', 2)) | {'round': '01'}
            (first / 'review-b.json').write_text(json.dumps(extra))
            (first / 'aliases.json').write_text(json.dumps({'fog': 'mist'}))
            shared_report(first)
            saved = history.read_text()
            self.assertEqual(saved.count('01/watch.html#crossing/metal/60'), 2)
            self.assertEqual(saved.count('02/watch.html#crossing/metal/60'), 1)
            self.assertIn('Impact 3/5 · 2 reviewers', saved)
            self.assertIn('crossing.pair.broken', saved)
            self.assertIn('A visible defect.', saved)
            self.assertIn('A testable outcome.', saved)
            shared_report(first)
            self.assertEqual(history.read_text(), saved)
            (first / 'review-b.json').unlink()
            with self.assertRaisesRegex(ValueError, 'missing reviews'):
                shared_report(first)
            self.assertEqual(history.read_text(), saved)
            (first / 'review-a.json').write_text((second / 'review-a.json').read_text())
            (first / 'round.json').write_text((second / 'round.json').read_text())
            with self.assertRaisesRegex(ValueError, 'fresh directory'):
                shared_report(first)
            self.assertEqual(history.read_text(), saved)

    def test_previous_round_requires_matched_clocks_and_movies(self):
        with tempfile.TemporaryDirectory() as temp:
            previous = Path(temp)
            old = copy.deepcopy(self.run_data)
            del old['round']
            old['commit'] = '789xyz'
            old['round'] = digest(old)
            for shot in old['shots']:
                for view in shot['views'].values():
                    film = previous / view['movie']
                    film.parent.mkdir(parents=True)
                    film.write_bytes(b'fixture')
            def compare():
                (previous / 'round.json').write_text(json.dumps(old))
                return comparison(self.run_data, previous, previous / 'new')
            self.assertEqual(compare()['shots'][0]['views']['metal']['movie'],
                             '../crossing/metal/weather.mp4')
            extra = dict(old['shots'][0], id='extra')
            self.run_data['shots'].append(extra)
            self.assertEqual(len(compare()['shots']), len(old['shots']))
            self.run_data['shots'].pop()
            shots = self.run_data['shots']
            self.run_data['shots'] = [extra, shots[3], shots[0]]
            self.assertEqual([s['id'] for s in compare()['shots']], [shots[0]['id'], shots[3]['id']])
            self.run_data['shots'] = [extra]
            with self.assertRaisesRegex(ValueError, 'matching'):
                compare()
            self.run_data['shots'] = shots
            old['shots'][0]['seconds'] += 1
            with self.assertRaisesRegex(ValueError, 'matching'):
                compare()
            old['shots'][0]['seconds'] -= 1
            old['shots'][0]['controls'] = 'another route'
            with self.assertRaisesRegex(ValueError, 'matching'):
                compare()
            del old['shots'][0]['controls']
            old['commit'] = 'other'
            with self.assertRaisesRegex(ValueError, 'manifest'):
                compare()
            old['commit'] = '789xyz'
            film.write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'changed'):
                compare()

    def test_walk_selectors_and_controls(self):
        self.assertEqual(walk_controls('walk.sea'), {})
        self.assertEqual(walk_controls('walk.reef.across'), {'walk.across':True})
        self.assertEqual(walk_controls('walk.river.across.low'),
                         {'walk.across':True, 'walk.height':0.68})
        for name in ['walk.unknown', 'walk.river.low', 'walk.reef.across.across']:
            with self.assertRaises(ValueError):
                walk_controls(name)


if __name__ == '__main__':
    unittest.main()
