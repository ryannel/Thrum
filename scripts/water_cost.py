#!/usr/bin/env python3
"""Paired water cost record. Timing numbers are tripwires, never pass thresholds."""
import argparse
import json
import math
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import tempfile

import water_review

ROOT = Path(__file__).resolve().parents[1]
# The first-frame and island records are test data later checks compare with; record writes a new take to the
# working folder, and promoting it is copying it over the fixture.
RECORDS = {'first-frame': ROOT / 'tests/fixtures/waters/first-frame-cost.json',
           'gale': ROOT / 'examples/water/tests/fixtures/gale-cost-prior.json',
           'island': ROOT / 'tests/fixtures/waters/island-cost.json',
           'wake': ROOT / '.orchestrate/evidence/WATERS/M6/cost.json',
           'foam': ROOT / '.orchestrate/evidence/WATERS/M7/cost.json',
           'surf': ROOT / '.orchestrate/evidence/WATERS/WP21/surf-cost.json',
           'channel': ROOT / '.orchestrate/evidence/WATERS/WP9/channel-cost.json',
           'river-calm': ROOT / '.orchestrate/evidence/RIVERS/WP5/river-calm-cost.json',
           'river-all': ROOT / '.orchestrate/evidence/RIVERS/WP7/river-all-cost.json',
           'fall': ROOT / '.orchestrate/evidence/RIVERS/WP6/fall-cost.json',
           'river': ROOT / '.orchestrate/evidence/RIVERS/WP4/river-cost.json',
           'rain-puddles': ROOT / 'tests/fixtures/puddles/yard-water-cost.json',
           'rain-rings': ROOT / 'tests/fixtures/puddles/rain-rings-cost.json',
           'rain-ground': ROOT / '.orchestrate/evidence/PUDDLES/WP5/rain-ground-cost.json',
           'rain-all': ROOT / '.orchestrate/evidence/PUDDLES/WP7/yard-cost.json',
           'rain-footfall': ROOT / '.orchestrate/evidence/PUDDLES/WP8/rain-footfall-cost.json',
           'rain-moving-boat': ROOT / '.orchestrate/evidence/PUDDLES/WP11/rain-moving-boat-cost.json',
           'rain-slanted-shelter': ROOT / '.orchestrate/evidence/PUDDLES/WP10/rain-slanted-shelter-cost.json',
           'under': ROOT / 'tests/fixtures/waters/dive-cost-prior.json',
           'under-light': ROOT / 'tests/fixtures/waters/under-light-wp15.json',
           'shallow-beams': ROOT / 'examples/water/tests/fixtures/shallow-beams-wp16.json',
           'optics': ROOT / 'tests/fixtures/waters/optics-cost-prior.json',
           'mirror': ROOT / 'tests/fixtures/waters/island-cost.json'}
WORKING = ROOT / '.orchestrate/evidence/WATERS'
# The island record taken before the records moved to fixtures names the first-frame record by its old path,
# which ends in this name.
FIRST_FRAME_FORMER = '/WATERS/M2-cost.json'
WAKE_HISTORY = ROOT / 'examples/water/tests/fixtures/wake-cost-prior.json'
SURF_HISTORY = ROOT / 'examples/water/tests/fixtures/surf-cost-prior.json'
RIVER_HISTORY = ROOT / 'examples/water/tests/fixtures/river-cost-wp4.json'
FLOW_HISTORY = ROOT / 'examples/water/tests/fixtures/river-cost-wp5.json'
WP13_SURF = ROOT / 'examples/water/tests/fixtures/surf-cost-wp13.json'
SURF_CACHE_INVESTIGATION = ROOT / 'examples/water/tests/fixtures/surf-cache-investigation.json'
WAKE_ROUTE = {'wind': 'trade', 'view': 'overhead', 'speed_mps': 6}
WAKE_ARMS = {'with-wake': (True, True), 'without-wake': (True, False),
             'water-absent': (False, False)}
GALE_ROUTE = {'wind': 'gale', 'view': 'overhead', 'speed_mps': 6, 'recipe': 'portable'}
GALE_ARMS = {'full': (True, True, True), 'no-water': (False, False, False)}


def run(command, **kwargs):
    return subprocess.run(command, cwd=ROOT, check=True, **kwargs)


def measure(scene):
    island = scene == 'island'
    channel = scene == 'channel'
    calm_river = scene == 'river-calm'
    river_all = scene == 'river-all'
    fall = scene == 'fall'
    river = scene in ('river', 'river-calm', 'river-all', 'fall')
    output = ROOT / ({
        'fall': 'tmp/rivers-wp6/cost-current',
        'river-all': 'tmp/rivers-wp7/cost-current',
        'river-calm': 'tmp/rivers-wp5/cost-current',
        'river': 'tmp/rivers-wp4/cost-current', 'channel': 'tmp/waters-wp9/cost-current', 'island': 'tmp/waters-M4/cost-current',
    }.get(scene, 'tmp/waters-M2/cost-current'))
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, THRUM_WATER_PROOF='cost', THRUM_WATER_OUTPUT=str(output))
    if channel:
        env['THRUM_WATER_CHANNEL'] = 'trade'
    else:
        env.pop('THRUM_WATER_CHANNEL', None)
    if fall:
        env['THRUM_WATER_FALL'] = 'calm'
    if river and not fall:
        env['THRUM_WATER_RIVER'] = 'calm' if (calm_river or river_all) else 'trade'
    elif channel:
        env.pop('THRUM_WATER_RIVER', None)
    if island:
        env['THRUM_WATER_ISLAND'] = 'trade'
    else:
        env.pop('THRUM_WATER_ISLAND', None)
    store = output / 'store'
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--', 'cook', 'examples/water/assets', str(store)])
    env['THRUM_ASSET_STORE'] = str(store)
    products = None
    if river:
        with tempfile.TemporaryDirectory(prefix='solve-', dir=output) as directory:
            solved = run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'water-scene',
                          '--', '--prepare-rivers', directory], text=True, capture_output=True)
            products = river_products(solved, Path(directory))
            # Keep measured products beside the cooked store for both GPU arms.
            river_store = output / 'rivers'
            river_store.mkdir(exist_ok=True)
            for product in products:
                key = product['key']
                (Path(directory) / f'{key}.river').replace(river_store / f'{key}.river')
            env['THRUM_WATER_RIVER_STORE'] = str(river_store)
    fall_product = None
    if fall:
        prepared = run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'water-scene',
                        '--', '--prepare-fall-river', str(river_store)], text=True, capture_output=True)
        key = prepared.stdout.strip()
        fall_product = {'key': key, 'bytes': (river_store / f'{key}.river').stat().st_size}
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene', '--test', 'it', 'proof_gpu::'], env=env)
    data = json.loads((output / 'cost.json').read_text())
    data['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    data['host'] = platform.platform()
    data['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
    data['build'] = 'release; concurrent machine load, not qualified cadence'
    data['refresh_hz'] = 120
    data['view'] = ('40 m island overlook in trade wind at noon; same cooked ground and sky at identical world times'
                    if island else 'camera at 2 m, bearing 90 degrees, noon; camera record gives origin and lens; identical calibration float and sky in both arms at identical world times')
    if channel:
        data['view'] = 'Narrows camera under trade wind; same cooked outlet terrain, float, post and sky in both arms'
    if river:
        data['view'] = ('Spring sill and narrows in calm with flow bands, foam, shadow and caustics, paired with identical terrain, floats and sky in both arms'
                        if river_all else
                        'Spring sill and narrows in a calm, with identical terrain, floats and sky in both arms'
                        if calm_river else
                        'Both rivers from above the lake in trade wind, with identical terrain, floats and sky in both arms')
        data['river_files'] = products
    if fall:
        data['view'] = 'Fall cost overlook at 1440p, paired with identical cooked terrain and sky'
        data['fall_product'] = fall_product
    data['scene'] = scene
    data['estimates'] = {'surface_vertices': 200000, 'surface_gpu_ms': 'unmeasured in design; largest term', 'long_cache_gpu_ms': '0.2-0.3', 'previous_inverted_cache_gpu_ms': 3.6, 'broadsides_surface_ms': 10.5}
    data['summary'] = []
    for arm in data['arms']:
        for tick in [True, False]:
            frames = [f for f in arm['frames'] if f['tick_frame'] == tick]
            if not frames:
                raise ValueError('missing tick or repeat frames')
            submitted = frames
            frames = timed_frames(submitted)
            names = set().union(*(f['passes_ms'] for f in frames))
            passes = {name: statistics.median(f['passes_ms'][name] for f in frames if name in f['passes_ms']) for name in sorted(names)}
            data['summary'].append({'water': arm['water'], 'tick_frame': tick, 'samples': len(submitted), 'timestamped_samples': len(frames), 'gpu_ms': statistics.median(f['gpu_ms'] for f in frames), 'cpu_wall_ms': statistics.median(f['cpu_wall_ms'] for f in submitted), 'completion_upper_ms': statistics.median(f['completion_upper_ms'] for f in submitted), 'passes_ms': passes})
    data['investigations'] = []
    for row in data['summary']:
        if row['timestamped_samples'] < row['samples']:
            data['investigations'].append(dict(wire='missing pass timestamps', water=row['water'], tick_frame=row['tick_frame']))
        if max(row['gpu_ms'], row['completion_upper_ms']) > 1000 / data['refresh_hz']:
            largest = max(row['passes_ms'], key=row['passes_ms'].get)
            paired = next(r for r in data['summary'] if r['water'] != row['water'] and r['tick_frame'] == row['tick_frame'])
            water_ms = sum(v for k, v in row['passes_ms'].items() if k.startswith('effect '))
            data['investigations'].append(dict(
                wire='whole frame exceeds refresh interval', water=row['water'], tick_frame=row['tick_frame'],
                measurement=dict(gpu_ms=row['gpu_ms'], paired_ms=paired['gpu_ms'], effect_ms=water_ms,
                                 largest_pass=largest, completion_upper_ms=row['completion_upper_ms'])))
    if island:
        first = water_review.prior(RECORDS['first-frame'])
        previous = {row['tick_frame']: {
            label.rsplit(': ', 1)[-1]: timing for label, timing in row['passes_ms'].items()
        } for row in first['summary'] if row['water']}
        data['first_frame_record'] = str(RECORDS['first-frame'].relative_to(ROOT))
        sea_arm = next(arm for arm in data['arms'] if arm['water'])
        data['body_pixels'] = dict(zip((name for name, _ in data['body_vertices']), sea_arm['body_pixels']))
        for row in (row for row in data['summary'] if row['water']):
            old = previous[row['tick_frame']]
            for key, new_time in row['passes_ms'].items():
                old_time = old.get(key.rsplit(': ', 1)[-1])
                if old_time and key.startswith('effect ') and new_time >= old_time * 1.25:
                    data['investigations'].append({
                        'wire': 'pass grew by at least 25% compared to first-frame',
                        'water': True, 'tick_frame': row['tick_frame'],
                        'measurement': f'{key}: {old_time:.3f} -> {new_time:.3f} ms; vertices {first["vertices"]} -> {data["vertices"]}; visible coverage {sea_arm["water_pixels_shaded"]} at the island overlook.',
                        'pass': key,
                    })
    if channel:
        prior = water_review.prior(RECORDS['island'])
        data['island_record'] = {
            'path': str(RECORDS['island'].relative_to(ROOT)),
            'commit': prior['commit'], 'view': prior['view'], 'summary': prior['summary'],
        }
        data['investigations'].extend(channel_investigations(data['summary'], prior['summary']))
    if scene == 'river':
        # Keep the current channel comparison in memory and preserve its saved record.
        channel_record = measure('channel')
        data['channel_record'] = {key: channel_record[key] for key in ('view', 'commit', 'summary')}
        for row, label, baseline, duration in channel_growth(data['summary'], channel_record['summary']):
            opposite = next(arm for arm in data['summary']
                            if arm['water'] != row['water'] and arm['tick_frame'] == row['tick_frame'])
            data['investigations'].append({
                'wire': 'pass grew by at least 25% compared to channel',
                'water': row['water'], 'tick_frame': row['tick_frame'], 'pass': label,
                'measurement': f'{label} grew from {baseline:.3f} ms to {duration:.3f} ms.',
                'paired_ms': opposite['passes_ms'].get(label),
            })
    if calm_river:
        prior = water_review.prior(RIVER_HISTORY)
        data['wp4'] = prior
        for row, label, baseline, duration in channel_growth(data['summary'], prior['summary']):
            data['investigations'].append({
                'wire': 'pass grew by at least 25% compared to WP4',
                'water': row['water'], 'tick_frame': row['tick_frame'], 'pass': label,
                'measurement': f'{label} grew from {baseline:.3f} ms to {duration:.3f} ms.',
            })
        for row in data['summary']:
            if row['water']:
                new_passes = {label: ms for label, ms in row['passes_ms'].items()
                              if 'river flow bands' in label or 'whitewater' in label}
                data['investigations'].append({
                    'wire': 'added river passes', 'water': True, 'tick_frame': row['tick_frame'],
                    'measurement': new_passes,
                })
    if river_all:
        prior = water_review.prior(FLOW_HISTORY)
        data['wp5'] = {key: prior[key] for key in ('extent', 'view', 'commit', 'summary')}
        for row, label, baseline, duration in channel_growth(data['summary'], prior['summary']):
            data['investigations'].append({
                'wire': 'pass grew by at least 25% compared to WP5',
                'water': row['water'], 'tick_frame': row['tick_frame'], 'pass': label,
                'measurement': f'{label} grew from {baseline:.3f} ms to {duration:.3f} ms.',
            })
        for row in data['summary']:
            if row['water']:
                new_passes = {label: ms for label, ms in row['passes_ms'].items()
                              if 'caustic' in label or 'river flow bands' in label or 'whitewater' in label}
                data['investigations'].append({
                    'wire': 'added river passes', 'water': True, 'tick_frame': row['tick_frame'],
                    'measurement': new_passes,
                })
    if fall:
        prior = water_review.prior(FLOW_HISTORY)
        data['wp5'] = {key: prior[key] for key in ('extent', 'view', 'commit', 'summary')}
        for row, label, baseline, duration in channel_growth(data['summary'], prior['summary']):
            data['investigations'].append({
                'wire': 'pass grew by at least 25% compared to WP5',
                'water': row['water'], 'tick_frame': row['tick_frame'], 'pass': label,
                'measurement': f'{label} grew from {baseline:.3f} ms to {duration:.3f} ms.',
            })
    return data


def river_products(solved, directory):
    by_name = {}
    for name, gauge, seconds, steps, rate, imbalance in re.findall(
        r'river sample (.+?) gauge=([\d.]+) seconds=([\d.]+) steps=(\d+) '
        r'level_rate=([\d.e+-]+) imbalance=([\d.e+-]+)', solved.stderr
    ):
        by_name.setdefault(name, []).append({
            'gauge': float(gauge), 'seconds': float(seconds), 'steps': int(steps),
            'level_rate': float(rate), 'imbalance': float(imbalance),
        })
    return [
        {'name': name, 'key': key, 'bytes': (directory / f'{key}.river').stat().st_size,
         'samples': by_name[name]}
        for name, key in zip(('Spring stream', 'Lake river'), solved.stdout.splitlines(), strict=True)
    ]


def comparable_pass(label):
    # Contribution indices depend on what the scene declares. Fixed scene
    # passes retain their complete name.
    return label.rsplit(': ', 1)[-1] if label.startswith('effect ') else label


def channel_growth(summary, island):
    prior = {(row['water'], row['tick_frame']): row['passes_ms'] for row in island}
    for row in summary:
        old = {comparable_pass(label): duration
               for label, duration in prior[row['water'], row['tick_frame']].items()}
        for label, duration in row['passes_ms'].items():
            baseline = old.get(comparable_pass(label))
            if baseline and duration >= baseline * 1.25:
                yield row, label, baseline, duration


def channel_investigations(summary, island):
    arms = {(row['water'], row['tick_frame']): row for row in summary}
    for row, label, baseline, duration in channel_growth(summary, island):
        paired = arms[not row['water'], row['tick_frame']]
        other = paired['passes_ms'].get(label)
        control = f' Paired arm {other:.3f} ms.' if other is not None else ' Absent in the paired arm.'
        yield {
            'wire': 'pass grew by at least 25% compared to island',
            'water': row['water'], 'tick_frame': row['tick_frame'], 'pass': label,
            'island_ms': baseline, 'channel_ms': duration, 'paired_ms': other,
            'measurement': (f'{label}: {baseline:.3f} -> {duration:.3f} ms.' + control
                            + f" Channel frame pass sum {row['gpu_ms']:.3f} ms, "
                            + f"completion upper bracket {row['completion_upper_ms']:.3f} ms."),
        }


def validate(data, scene):
    assert data['target'] == 'mac-metal' and data['extent'] == [2560, 1440]
    assert data['capture'] is False and data['vertices'] > 0
    assert data['resources'] and data['load'] and data['commit']
    assert {arm['water'] for arm in data['arms']} == {True, False}
    for arm in data['arms']:
        assert arm['calibration_float'] == (scene == 'first-frame')
        assert arm['frames'] and arm['storage']
        assert {f['tick_frame'] for f in arm['frames']} == {True, False}
        if arm['water']:
            assert arm['water_pixels_shaded'] > 0
            assert all(any('water surface' in p for p in f['passes_ms']) for f in timed_frames(arm['frames']))
        else:
            assert all(not any('water surface' in p for p in f['passes_ms']) for f in arm['frames'])
    for row in data['summary']:
        assert row['gpu_ms'] > 0 and row['passes_ms'] and row['samples'] > 0
        if max(row['gpu_ms'], row['completion_upper_ms']) > 1000 / data['refresh_hz']:
            assert any(i['water'] == row['water'] and i['tick_frame'] == row['tick_frame'] and i['measurement'] for i in data['investigations'])
    if scene == 'channel':
        assert data['island_record']['summary']
        investigated = {(item['water'], item['tick_frame'], item['pass'])
                        for item in data['investigations']
                        if item['wire'] == 'pass grew by at least 25% compared to island'
                        and item.get('measurement')}
        for row, label, _, _ in channel_growth(data['summary'], data['island_record']['summary']):
            assert (row['water'], row['tick_frame'], label) in investigated, label
        assert dict(data['body_vertices'])['Lake outlet'] > 0
    if scene == 'river':
        assert [len(file['samples']) for file in data['river_files']] == [3, 5]
        assert all(file['bytes'] > 0 and all(sample['steps'] > 0 for sample in file['samples'])
                   for file in data['river_files'])
        investigated = {(item['water'], item['tick_frame'], item['pass'])
                        for item in data['investigations']
                        if item['wire'] == 'pass grew by at least 25% compared to channel'
                        and item.get('measurement')}
        for row, label, _, _ in channel_growth(data['summary'], data['channel_record']['summary']):
            assert (row['water'], row['tick_frame'], label) in investigated, label
        for name in ['Spring stream', 'Lake river']:
            assert any(n.startswith(name) and count > 0 for n, count in data['body_vertices'])
    if scene == 'river-calm':
        assert data['extent'] == [2560, 1440] == data['wp4']['extent']
        wet = [row for row in data['summary'] if row['water']]
        assert all(any('river flow bands' in label for label in row['passes_ms']) for row in wet)
        assert any('whitewater' in label for row in wet for label in row['passes_ms'])
        investigated = {(item['water'], item['tick_frame'], item['pass'])
                        for item in data['investigations']
                        if item['wire'] == 'pass grew by at least 25% compared to WP4'}
        for row, label, _, _ in channel_growth(data['summary'], data['wp4']['summary']):
            assert (row['water'], row['tick_frame'], label) in investigated, label
    if scene == 'river-all':
        assert data['extent'] == [2560, 1440] == data['wp5']['extent']
        wet = [row for row in data['summary'] if row['water']]
        assert all(any('river flow bands' in label for label in row['passes_ms']) for row in wet)
        assert any('whitewater' in label for row in wet for label in row['passes_ms'])
        assert any('caustic' in label for row in wet for label in row['passes_ms'])
        investigated = {(item['water'], item['tick_frame'], item['pass'])
                        for item in data['investigations']
                        if item['wire'] == 'pass grew by at least 25% compared to WP5'}
        for row, label, _, _ in channel_growth(data['summary'], data['wp5']['summary']):
            assert (row['water'], row['tick_frame'], label) in investigated, label
    if scene == 'fall':
        assert data['wp5']['extent'] == [2560, 1440]
        wet = [row for row in data['summary'] if row['water']]
        assert all(any('waterfall sheet' in label for label in row['passes_ms']) for row in wet)
        assert any('interaction waves' in label for row in wet for label in row['passes_ms'])
        assert any('whitewater' in label for row in wet for label in row['passes_ms'])
        investigated = {(item['water'], item['tick_frame'], item['pass'])
                        for item in data['investigations']
                        if item['wire'] == 'pass grew by at least 25% compared to WP5'}
        for row, label, _, _ in channel_growth(data['summary'], data['wp5']['summary']):
            assert (row['water'], row['tick_frame'], label) in investigated, label
    if scene == 'island':
        named = data['first_frame_record']
        assert named == str(RECORDS['first-frame'].relative_to(ROOT)) or named.endswith(FIRST_FRAME_FORMER)
        assert set(data['body_pixels']) == {'Sea', 'Lake', 'Pond'}
        assert all(count > 0 for count in data['body_pixels'].values())
        assert len(data['body_vertices']) == 3 and sum(n for _, n in data['body_vertices']) == data['vertices']
        assert all(n > 0 for _, n in data['body_vertices'])


def timestamp_gaps(frames, **dimensions):
    count = len(timed_frames(frames))
    if count == len(frames):
        return []
    return [dict(wire='missing pass timestamps', timestamped_samples=count,
                 submitted_samples=len(frames), **dimensions)]


def timed_frames(frames):
    timed = [f for f in frames if f.get('gpu_ms') is not None and f.get('passes_ms')
             and not f.get('timing_fault')]
    if any(not math.isfinite(f['gpu_ms']) or f['gpu_ms'] <= 0 for f in timed):
        raise ValueError('invalid GPU timing')
    if not timed:
        raise ValueError('missing GPU timing for entire group')
    return timed


def wake_summary(frames):
    summary = {}
    for name, step in [('step', True), ('repeat', False)]:
        group = [frame for frame in frames if frame['tick_frame'] == step]
        timed = timed_frames(group)
        assert group and all(frame['completion_upper_ms'] > 0 for frame in group)
        assert all(frame['gpu_ms'] > 0 and frame['passes_ms'] for frame in timed)
        passes = {}
        for frame in timed:
            for label, elapsed in frame['passes_ms'].items():
                passes.setdefault(label.rsplit(': ', 1)[-1], []).append(elapsed)
        spans = [frame['whole_timed_gpu_ms'] for frame in timed
                 if frame.get('whole_timed_gpu_ms') is not None]
        if any(not math.isfinite(ms) or ms <= 0 for ms in spans):
            raise ValueError(f'{name}: invalid GPU span')
        summary[name] = {
            'samples': len(group), 'timestamped_samples': len(timed),
            'span_samples': len(spans),
            'gpu_span_ms': statistics.median(spans) if spans else None,
            'gpu_ms': statistics.median(frame['gpu_ms'] for frame in timed) if timed else None,
            'completion_upper_ms': statistics.median(frame['completion_upper_ms'] for frame in group),
            'passes_ms': {key: statistics.median(values) for key, values in sorted(passes.items())},
        }
    return summary


def gale_view(record, commit):
    assert record['target'] == 'mac-metal' and record['extent'] == [2560, 1440]
    assert record['capture'] is False and record['commit'] == commit
    assert record['recipe'] == GALE_ROUTE['recipe']
    reference = [(f['tick'], f['alpha']) for f in record['arms'][0]['frames']]
    results = {}
    for (name, expected), arm in zip(GALE_ARMS.items(), record['arms'], strict=True):
        assert (arm['water'], arm['wake'], arm['foam']) == expected
        assert [(f['tick'], f['alpha']) for f in arm['frames']] == reference
        assert bool(arm['water_pixels_shaded']) == expected[0]
        assert all(('interaction' in frame) == expected[1] for frame in arm['frames'])
        assert all(('foam' in frame) == expected[2] for frame in arm['frames'])
        if expected[2]:
            assert all(frame['foam']['pattern'] is not None for frame in arm['frames'])
        summary = wake_summary(arm['frames'])
        measured = set().union(*(phase['passes_ms'] for phase in summary.values()))
        if measured:
            assert ('water surface' in measured) == expected[0]
            assert ('water gather' in measured) == expected[0]
            assert ('interaction waves' in measured) == expected[1]
            assert ('whitewater' in measured) == expected[2]
        results[name] = summary
    return results


def gale_investigations(current, prior):
    investigations = []
    for arm, phases in current.items():
        for phase, row in phases.items():
            peers = {name: take[phase] for name, take in current.items() if name != arm}
            old = prior[arm][phase]
            passes = row['passes_ms']
            measurements = {'arm': arm, 'phase': phase, 'previous_gpu_ms': old['gpu_ms'],
                            'gpu_ms': row['gpu_ms'], 'completion_upper_ms': row['completion_upper_ms'],
                            'paired_completion_upper_ms': {
                                name: other['completion_upper_ms'] for name, other in peers.items()}}
            if row['timestamped_samples'] != row['samples']:
                investigations.append(dict(measurements, wire='missing pass timestamps',
                    timestamped_samples=row['timestamped_samples'], submitted_samples=row['samples']))
            if max(row['gpu_ms'] or 0, row['completion_upper_ms']) > 1000 / 120:
                largest = sorted(passes.items(), key=lambda entry: entry[1], reverse=True)[:3]
                investigations.append(dict(measurements, wire='frame or completion bracket exceeds one refresh',
                    largest_passes_ms=dict(largest)))
            for term, after in {'gpu_ms': row['gpu_ms'], 'completion_upper_ms': row['completion_upper_ms'],
                                **passes}.items():
                before = old.get(term, old['passes_ms'].get(term))
                if before and after is not None and after >= 1.25 * before:
                    paired = {name: other.get(term, other['passes_ms'].get(term))
                              for name, other in peers.items()}
                    investigations.append(dict(measurements, wire='same-view cost grew by at least 25%',
                        term=term, before_ms=before, after_ms=after, paired_ms=paired))
    return investigations


def measure_gale(action):
    commit = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    prior = water_review.prior(RECORDS['gale']) if action == 'check' else None
    record = dict(commit=commit, target='mac-metal', extent=[2560, 1440], capture=False,
                  route=GALE_ROUTE, host=platform.platform(), views={},
                  load=run(['uptime'], capture_output=True, text=True).stdout.strip())
    if prior is not None:
        for key in ('target', 'extent', 'capture', 'route'):
            assert prior[key] == record[key], key
        assert set(prior['views']) == {'sea', 'lake'}
        record['prior'] = {key: prior[key] for key in ('commit', 'host', 'load')}
    scratch = ROOT / 'tmp/waters-wp10'
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='gale-cost-', dir=scratch) as staging:
        store = Path(staging) / 'store'
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
             'cook', 'examples/water/assets', str(store)])
        env = {key: value for key, value in os.environ.items() if not key.startswith('THRUM_WATER_')}
        env.update(THRUM_WATER_PROOF='gale-cost', THRUM_WATER_COMMIT=commit,
                   THRUM_WATER_OUTPUT=staging, THRUM_ASSET_STORE=str(store), THRUM_REQUIRE_GPU='1',
                   THRUM_WATER_RECIPE=GALE_ROUTE['recipe'], THRUM_WATER_FOAM=GALE_ROUTE['wind'],
                   THRUM_WATER_VIEW=GALE_ROUTE['view'], THRUM_WATER_SPEED=str(GALE_ROUTE['speed_mps']))
        for location in ('sea', 'lake'):
            run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
                 '--test', 'it', 'proof_gpu::'], env=dict(env, THRUM_WATER_LOCATION=location))
            submitted = json.loads((Path(staging) / 'gale-cost.json').read_text())
            summary = gale_view(submitted, commit)
            view = dict(summary=summary)
            if prior is not None:
                previous = prior['views'][location]['summary']
                view.update(previous=previous, current_frames=submitted['arms'],
                            investigations=gale_investigations(summary, previous))
            record['views'][location] = view
    destination = WORKING / 'WP10'
    destination.mkdir(parents=True, exist_ok=True)
    name = 'gale-cost-prior' if prior is None else 'gale-cost'
    path = destination / f'{name}-{commit[:12]}.json'
    path.write_text(json.dumps(record, indent=2) + '\n')
    return record


def showcase_gale_extent():
    routes = ROOT / 'examples/v1-game/routes'
    extents = {tuple(json.loads((routes / route).read_text())['render_extent'])
               for route in ['exit-flythrough.json', 'exit-held.json', 'exit-fast-yaw.json']}
    assert len(extents) == 1, 'Showcase Mac routes do not share an extent'
    return list(extents.pop())


def gale_over_budget(row, hz):
    # A pass sum may include overlapping work. A span can include gaps.
    # Completion also includes untimed commands, the queue and host work.
    readings = {'pass_sum_ms': row['gpu_ms'], 'gpu_span_ms': row['gpu_span_ms'],
                'completion_upper_ms': row['completion_upper_ms']}
    return {key: ms for key, ms in readings.items() if ms is not None and ms > 1000 / hz}


def showcase_gale_pair(take, extent, resolved):
    assert take['target'] == 'mac-metal' and take['capture'] is False
    assert take['extent'] == extent
    assert (take['resolved_recipe'], take['reconstruction']) == resolved
    assert take['water_kernels'] == 'portable-wgsl'
    assert take['shadow_calibration']
    full, dry = take['arms']
    def chronology(arm):
        return [(row['tick'], row['alpha'], row['tick_frame']) for row in arm['frames']]
    assert chronology(full) == chronology(dry)
    assert (full['water'], full['wake'], full['foam']) == (True, True, True)
    assert (dry['water'], dry['wake'], dry['foam']) == (False, False, False)
    assert full['water_resources'] and not dry['water_resources']
    assert all(row['foam']['pattern'] is not None and bool(row['interaction']['endpoints'])
               for row in full['frames'])
    arms = {name: wake_summary(arm['frames']) for name, arm in (('full', full), ('absent', dry))}
    for phase in ('step', 'repeat'):
        wet, absent = (arms[name][phase] for name in ('full', 'absent'))
        for row in (wet, absent):
            assert 0 < row['timestamped_samples'] <= row['samples'], (resolved, phase, row)
        assert 'water surface' in wet['passes_ms'] and 'water surface' not in absent['passes_ms']
    for name, arm in (('full', full), ('absent', dry)):
        for phase, is_tick in (('step', True), ('repeat', False)):
            segments = [row['native_segment']['ms'] for row in arm['frames']
                        if row['tick_frame'] == is_tick and row.get('native_segment', {}).get('ms') is not None]
            arms[name][phase]['native_segment_ms'] = statistics.median(segments) if segments else None
    investigations = []
    for phase in ('step', 'repeat'):
        wet, absent = (arms[name][phase] for name in ('full', 'absent'))
        for label, row in (('full', wet), ('absent', absent)):
            if row['timestamped_samples'] < row['samples']:
                investigations.append(dict(tripwire='missing pass timestamps', phase=phase, arm=label))
            if row['span_samples'] < row['timestamped_samples']:
                investigations.append(dict(tripwire='missing GPU span', phase=phase, arm=label))
            if over := gale_over_budget(row, 120):
                hot = sorted(row['passes_ms'].items(), key=lambda pair: pair[1], reverse=True)[:5]
                investigations.append({
                    'tripwire': 'one 120 Hz interval', 'phase': phase, 'arm': label, 'over': over,
                    'largest_passes_ms': dict(hot),
                    'wet_minus_absent_gpu_ms': wet['gpu_ms'] - absent['gpu_ms'],
                    'absent_is_over_on_gpu': absent['gpu_ms'] > 1000 / 120,
                })
    return {'phases': arms, 'investigations': investigations, 'submitted': take}


def measure_showcase_gale(quality=None):
    extent = showcase_gale_extent()
    commit = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()

    def load():
        return run(['uptime'], capture_output=True, text=True).stdout.strip()

    view = 'chase' if quality else 'overhead'
    record = dict(commit=commit, extent=extent, target='mac-metal', capture=False,
                  host=platform.platform(), load_before=load(), recipes={},
                  route={'wind': 'gale', 'view': view, 'speed_mps': 12})
    if quality:
        record['quality'] = quality
    scratch = ROOT / 'tmp/waters-wp11'
    scratch.mkdir(parents=True, exist_ok=True)
    env = {key: value for key, value in os.environ.items() if not key.startswith('THRUM_WATER_')}
    env.update(THRUM_WATER_PROOF='gale-recipe-cost', THRUM_WATER_COMMIT=commit,
               THRUM_REQUIRE_GPU='1', THRUM_WATER_PRESENTATION='recipe', THRUM_WATER_FOAM='gale',
               THRUM_WATER_VIEW=view, THRUM_WATER_SPEED='12', THRUM_WATER_LOCATION='sea')
    if quality:
        env['THRUM_WATER_QUALITY'] = quality
    destination = WORKING / ('WP36' if quality else 'WP11')
    destination.mkdir(parents=True, exist_ok=True)
    incomplete = {}
    with tempfile.TemporaryDirectory(prefix='gale-showcase-', dir=scratch) as out:
        staging = Path(out)
        store = staging / 'store'
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
             'cook', 'examples/water/assets', str(store)])
        for device, alias, resolved in [('apple-tile', 'native', ('AppleTile', 'MetalFx')),
                                        ('portable', 'portable', ('Portable', 'Taau'))]:
            before = load()
            run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
                 '--test', 'it', 'proof_gpu::'], env=dict(env, THRUM_RECIPE=device,
                 THRUM_WATER_RECIPE=alias, THRUM_ASSET_STORE=store, THRUM_WATER_OUTPUT=staging))
            take = json.loads((staging / 'gale-recipe-cost.json').read_text())
            assert take['commit'] == commit
            suffix = f'-{quality}' if quality else ''
            raw = destination / f'gale-showcase-{commit[:12]}{suffix}-{device}.json'
            raw.write_text(json.dumps(take, indent=2) + '\n')
            try:
                pair = showcase_gale_pair(take, extent, resolved)
            except AssertionError as error:
                # A refusal is retained on its own target and does not erase the other recipe.
                incomplete[device] = str(error) or 'scene or timing receipt did not validate'
                pair = {'submitted': take, 'unqualified': incomplete[device]}
            if quality and 'unqualified' not in pair:
                resolved_quality = take['arms'][0].get('water_quality') or {}
                if resolved_quality.get('asked') != quality:
                    incomplete[device] = f'water prepared {resolved_quality} for {quality}'
            record['recipes'][device] = dict(pair, load_before=before, load_after=load())
    record['load_after'] = load()
    suffix = f'-{quality}' if quality else ''
    path = destination / f'gale-showcase-{commit[:12]}{suffix}.json'
    if quality:
        path.write_text(json.dumps(record, indent=2) + '\n')
        return record, path, incomplete
    path.write_text(json.dumps(record, indent=2) + '\n')
    if incomplete:
        raise SystemExit(f'Unqualified paired recipe record at {path.relative_to(ROOT)}: {incomplete}')
    return record


def wake_view(record, prior):
    summaries = {}
    reference = [(f['tick'], f['alpha'], f['tick_frame']) for f in record['arms'][0]['frames']]
    for (name, (water, wake)), arm in zip(WAKE_ARMS.items(), record['arms'], strict=True):
        assert (arm['water'], arm['wake']) == (water, wake)
        assert bool(arm['water_vertices']) == water and bool(arm['water_resources']) == water
        assert bool(arm['water_pixels_shaded']) == water
        assert [(f['tick'], f['alpha'], f['tick_frame']) for f in arm['frames']] == reference
        for frame in arm['frames']:
            assert ('interaction' in frame) == wake
            if wake:
                interaction = frame['interaction']
                assert interaction['endpoints'] and interaction['labelling_cpu_ms'] >= 0
                assert all(0 <= n <= 16 for n in interaction['solves']) and sum(interaction['solves']) > 0
                assert all(n > 0 for n in interaction['regions'])
            if frame['gpu_ms'] is not None:
                names = [name.rsplit(': ', 1)[-1] for name in frame['passes_ms']]
                assert ('water surface' in names) == water
                assert ('sea long waves' in names) == water
                assert ('interaction waves' in names) == (wake and frame['tick_frame'])
        summaries[name] = wake_summary(arm['frames'])

    comparisons = {}
    investigations = []
    for name, summary in summaries.items():
        if name not in prior:
            comparisons[name] = {'availability': 'No prior water-absent arm for this view. The former baseline still drew ambient water.'}
        else:
            comparisons[name] = {}
        for phase, row in summary.items():
            paired = {arm: summaries[arm][phase] for arm in WAKE_ARMS if arm != name}
            passes = row['passes_ms']
            largest = sorted(passes.items(), key=lambda item: item[1], reverse=True)[:3]
            current = {'arm': name, 'phase': phase, 'current_ms': {
                'gpu': row['gpu_ms'], 'completion_upper': row['completion_upper_ms']}}
            if row['timestamped_samples'] != row['samples']:
                investigations.append(dict(current, wire='missing pass timestamps',
                    measurement={'timestamped_samples': row['timestamped_samples'], 'submitted_samples': row['samples'],
                                 'paired_completion_upper_ms': {arm: pair['completion_upper_ms'] for arm, pair in paired.items()}}))
            if max(row['gpu_ms'] or 0, row['completion_upper_ms']) > 1000 / 120:
                investigations.append(dict(current, wire='whole frame exceeds refresh interval',
                    measurement={'largest_timed_passes_ms': dict(largest),
                                 'wake_pass_ms': passes.get('interaction waves'),
                                 'paired_gpu_ms': {arm: pair['gpu_ms'] for arm, pair in paired.items()},
                                 'paired_completion_upper_ms': {arm: pair['completion_upper_ms'] for arm, pair in paired.items()}}))
            if name not in prior:
                continue
            old = prior[name][phase]
            common = passes.keys() & old['passes_ms'].keys()
            comparisons[name][phase] = {
                'previous': old,
                'completion_upper_delta_ms': row['completion_upper_ms'] - old['completion_upper_ms'],
                'gpu_delta_ms': row['gpu_ms'] - old['gpu_ms'] if row['gpu_ms'] is not None and old['gpu_ms'] is not None else None,
                'common_pass_deltas_ms': {key: passes[key] - old['passes_ms'][key] for key in sorted(common)},
            }
            for key in sorted(common):
                before, after = old['passes_ms'][key], passes[key]
                if before > 0 and after >= before * 1.25:
                    investigations.append(dict(current, wire='pass grew by at least 25% from same-view record',
                        measurement={'pass': key, 'prior_ms': before, 'current_ms': after,
                                     'paired_pass_ms': {arm: pair['passes_ms'].get(key) for arm, pair in paired.items()}}))
    return {'arms': record['arms'], 'resources': record['resources'], 'summary': summaries,
            'historical_comparison': comparisons, 'tripwire_investigations': investigations}


def measure_wake():
    """Repeat the previous wake views and also measure each scene without water."""
    output = ROOT / 'tmp/waters-M6/cost'
    output.mkdir(parents=True, exist_ok=True)
    store = output / 'store'
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', str(store)])
    env = dict(os.environ, THRUM_WATER_PROOF='cost', THRUM_ASSET_STORE=str(store),
               THRUM_WATER_WAKE=WAKE_ROUTE['wind'], THRUM_WATER_VIEW=WAKE_ROUTE['view'],
               THRUM_WATER_SPEED=str(WAKE_ROUTE['speed_mps']))
    env['THRUM_WATER_COMMIT'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    env.pop('THRUM_WATER_ISLAND', None)
    env.pop('THRUM_WATER_STONE', None)
    prior = water_review.prior(WAKE_HISTORY)
    assert prior['route'] == WAKE_ROUTE and prior['target'] == 'mac-metal'
    assert prior['extent'] == [2560, 1440] and prior['capture'] is False
    result = {'target': 'mac-metal', 'extent': [2560, 1440], 'capture': False, 'route': WAKE_ROUTE,
              'commit': env['THRUM_WATER_COMMIT'],
              'host': platform.platform(), 'load': run(['uptime'], capture_output=True, text=True).stdout.strip(),
              'history': {'record': str(WAKE_HISTORY.relative_to(ROOT)), 'commit': prior['commit'],
                          'host': prior['host'], 'load': prior['load']}, 'views': {}}
    for location in ('sea', 'lake'):
        view = output / location
        env.update(THRUM_WATER_OUTPUT=str(view), THRUM_WATER_LOCATION=location)
        run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
             '--test', 'it', 'proof_gpu::'], env=env)
        record = json.loads((view / 'cost.json').read_text())
        assert record['target'] == 'mac-metal' and record['extent'] == [2560, 1440]
        assert record['capture'] is False and record['commit'] == result['commit']
        result['views'][location] = wake_view(record, prior['views'][location])
    path = RECORDS['wake']
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(result, indent=2) + '\n')
    return result


def measure_foam():
    """Run same-view controls and keep timestamp faults and comparison context."""
    output = ROOT / 'tmp/waters-M7/cost'
    output.mkdir(parents=True, exist_ok=True)
    store = output / 'store'
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', str(store)])
    env = dict(os.environ, THRUM_WATER_PROOF='cost', THRUM_ASSET_STORE=str(store),
               THRUM_WATER_FOAM='gale', THRUM_WATER_VIEW='overhead', THRUM_WATER_SPEED='6')
    for key in ('THRUM_WATER_ISLAND', 'THRUM_WATER_STONE', 'THRUM_WATER_WAKE', 'THRUM_WATER_BODIES'):
        env.pop(key, None)
    env['THRUM_WATER_COMMIT'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    prior_sea = water_review.prior(WAKE_HISTORY)
    prior_island = water_review.prior(RECORDS['island'])
    result = {'target': 'mac-metal', 'extent': [2560, 1440], 'capture': False,
              'commit': env['THRUM_WATER_COMMIT'], 'host': platform.platform(),
              'load': run(['uptime'], capture_output=True, text=True).stdout.strip(),
              'comparison': 'Each record includes the gale scene at the same camera and ticks with foam off. Earlier modules measured the overhead sea in trade wind and the island from the hill. Those historical records are kept with their differing forcing or camera.',
              'prior': {
                  'sea': {'path': str(WAKE_HISTORY.relative_to(ROOT)), 'route': prior_sea['route'],
                          'commit': prior_sea['commit'], 'summary': prior_sea['views']['sea']},
                  'island': {'path': str(RECORDS['island'].relative_to(ROOT)), 'route': prior_island['view'],
                             'commit': prior_island['commit'], 'summary': prior_island['summary']},
              }, 'views': {}}
    for location in ('sea', 'beach'):
        view = output / location
        env.update(THRUM_WATER_OUTPUT=str(view), THRUM_WATER_LOCATION=location)
        run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
             '--test', 'it', 'proof_gpu::'], env=env)
        record = json.loads((view / 'cost.json').read_text())
        assert record['target'] == 'mac-metal' and record['extent'] == [2560, 1440]
        assert record['capture'] is False and record['commit'] == result['commit']
        names = ('foam', 'foam-absent', 'water-absent')
        arms = dict(zip(names, record['arms'], strict=True))
        counters = [[(f['tick'], f['alpha']) for f in arm['frames']] for arm in arms.values()]
        assert counters[0] == counters[1] == counters[2]
        summary = {}
        for (name, arm), (water, foam) in zip(arms.items(), ((True, True), (True, False), (False, False)), strict=True):
            assert (arm['water'], arm['foam']) == (water, foam)
            assert all(('foam' in frame) == foam for frame in arm['frames'])
            if foam:
                assert all(frame['foam']['pattern'] is not None for frame in arm['frames'])
                assert any(frame['foam']['endpoints'][0] < frame['foam']['endpoints'][1] for frame in arm['frames'])
            summary[name] = wake_summary(arm['frames'])
            for frame in arm['frames']:
                if frame['gpu_ms'] is not None:
                    assert any(label.endswith('shore film') for label in frame['passes_ms']) == (foam and location == 'beach')
                    assert any(label.endswith('whitewater') for label in frame['passes_ms']) == (foam and frame['tick_frame'])
        investigations = []
        for phase in ('step', 'repeat'):
            active = summary['foam'][phase]
            control = summary['foam-absent'][phase]
            empty = summary['water-absent'][phase]
            if active['completion_upper_ms'] > 1000 / 120 or (active['gpu_ms'] or 0) > 1000 / 120:
                investigations.append({
                    'wire': '120 Hz interval', 'phase': phase,
                    'completion_ms': {name: rows[phase]['completion_upper_ms'] for name, rows in summary.items()},
                    'water_passes_ms': {label: active['passes_ms'].get(label) for label in ('whitewater', 'shore film', 'water surface')},
                })
            if not all(row['timestamped_samples'] == row['samples'] for row in (active, control, empty)):
                investigations.append({
                    'wire': 'timestamp availability', 'phase': phase,
                    'timed': {name: rows[phase]['timestamped_samples'] for name, rows in summary.items()},
                    'faults': {name: sorted(set(str(frame.get('timing_fault')) for frame in arm['frames'] if frame['gpu_ms'] is None))
                               for name, arm in arms.items()},
                })
            for name, elapsed in active['passes_ms'].items():
                base = control['passes_ms'].get(name, 0)
                if base > 0 and elapsed >= 1.25 * base:
                    investigations.append({'wire': '25 percent paired pass increase', 'phase': phase,
                                           'pass': name, 'foam_ms': elapsed, 'foam_off_ms': base,
                                       })
        result['views'][location] = {'summary': summary, 'investigations': investigations, 'record': record}
    path = RECORDS['foam']
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(result, indent=2) + '\n')
    return result


def measure_surf_arm(mode, arm=None):
    scratch = ROOT / ('tmp/waters-WP21' if arm else 'tmp/waters-WP19')
    scratch.mkdir(parents=True, exist_ok=True)
    revision = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    load_before = run(['uptime'], capture_output=True, text=True).stdout.strip()
    with tempfile.TemporaryDirectory(dir=scratch, prefix=mode + '-') as directory:
        output = Path(directory)
        store = output / 'store'
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
             'cook', 'examples/water/assets', str(store)])
        env = dict(os.environ, THRUM_WATER_PROOF=mode, THRUM_ASSET_STORE=str(store),
                   THRUM_WATER_OUTPUT=str(output), THRUM_REQUIRE_GPU='1')
        if arm:
            env['THRUM_WATER_SURF_ARM'] = arm
        run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
             '--test', 'it', 'proof_gpu::', '--', '--nocapture'], env=env)
        record = json.loads((output / (mode + '.json')).read_text())
    record.update(commit=revision, host=platform.platform(), load_before=load_before,
                  load=run(['uptime'], capture_output=True, text=True).stdout.strip(),
                  recipe='portable' if env.get('THRUM_WATER_RECIPE') == 'portable' else 'native')
    return record


def save_surf_record(record, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent, prefix='surf-record-') as directory:
        staged = Path(directory) / path.name
        staged.write_text(json.dumps(record, indent=2) + '\n')
        staged.replace(path)


def late_stations_by_interval(arm, maximum_age):
    ticks = arm['ticks']
    batches = arm['batches']
    assert len(batches) == ticks
    assert len(arm['views']) == arm['frames_submitted']
    assert sum('completed_s' in view for view in arm['views']) == arm['frames_completed']
    counts = [0] * (maximum_age + 1)
    late = dict(before_submission=0, between_submission_and_publication=0, after_publication=0)
    refusals = {event['tick']: event for event in arm['tick_refusals']}
    for index, batch in enumerate(batches):
        posted = batch['posted']
        assert posted == batches[0]['posted'] + index
        submitted, published = batch['submitted'], batch['published']
        assert submitted is None or submitted >= posted
        assert published is None or submitted is not None and published >= submitted
        if submitted is None or submitted > posted:
            batch['refusal'] = refusals.get(posted, 'no submission at the posting tick')
        assert len(batch['first_drains']) == 8
        for delivered in batch['first_drains']:
            if delivered is not None:
                assert published is not None and delivered >= published
                counts[delivered - posted] += 6
            if delivered is None or delivered - posted > 2:
                # Publication records the latest tick whose drain had begun.
                if submitted != posted:
                    interval = 'before_submission'
                elif published is None or published >= posted + 2:
                    interval = 'between_submission_and_publication'
                else:
                    interval = 'after_publication'
                late[interval] += 6
    assert counts == arm['age']
    assert sum(late.values()) == 48 * ticks - sum(counts[1:3])
    return late


def measure_surf_running(arm_name=None):
    record = measure_surf_arm('surf-running', arm_name)
    assert record['target'] == 'mac-metal'
    assert record['step_hz'] == 60 and 0 < record['maximum_age'] <= 8
    problems = []
    for name in (('open_water',) if arm_name else ('open_water', 'breakers')):
        arm = record[name]
        ticks = arm['ticks']
        assert ticks >= 600 and arm['extent'] == record['extent']
        assert arm['wall_seconds'] >= ticks / record['step_hz']
        assert arm['frames_completed'] > 0
        view_times = arm['view_completion_ms']
        assert len(view_times) == arm['frames_completed']
        arm['view_completion_summary_ms'] = {
            'median': statistics.median(view_times), 'max': max(view_times),
        }
        assert len(arm['age']) == record['maximum_age'] + 1 and arm['age'][0] == 0
        expected = 48 * ticks
        arm['delivery_share'] = {
            'one': arm['age'][1] / expected, 'two': arm['age'][2] / expected,
            'older': sum(arm['age'][3:]) / expected, 'not_drained': (expected - sum(arm['age'])) / expected,
        }
        if arm['delivery_share']['one'] + arm['delivery_share']['two'] < 0.90:
            problems.append(f"{name} missed the 90% window: {arm['delivery_share']}")
        for key in ('fallback', 'unavailable', 'blocking_reads', 'refused'):
            if arm[key]:
                problems.append(f"{name} reported {arm[key]} {key}")
        nodes = arm['nodes']
        if len(nodes) != ticks:
            problems.append(f"{name} recorded {len(nodes)} node counts for {ticks} ticks")
        if name == 'breakers':
            if arm['completed_batch_ticks'] != ticks or not all(coarse > 0 and fine > 0 for coarse, fine in nodes):
                problems.append('breakers did not show cuts on every measured tick')
        elif arm['completed_cut_nodes'] != [0, 0]:
            problems.append('open water unexpectedly made cuts')
        arm['node_summary'] = {
            phase: {'min': min(column), 'mean': statistics.mean(column), 'max': max(column)}
            for phase, column in zip(('coarse', 'fine'), zip(*nodes), strict=True)
        }
        arm['late_stations_by_interval'] = late_stations_by_interval(arm, record['maximum_age'])
    if arm_name:
        record['problems'] = problems
        path = WORKING / 'WP21/surf-running-open-water.json'
        save_surf_record(record, path)
        assert not problems, '; '.join(problems) + f" ({path.relative_to(ROOT)})"
        print(f'PASS wall-clock Metal open-water query: {path.relative_to(ROOT)}')
        return
    for witness in record['witness']:
        if len(witness['stations']) != 48 or witness['max_error_m'] > record['tolerance_m']:
            problems.append(f"model agreement failed at measured post {witness['post_index']}: "
                            f"{len(witness['stations'])} stations, {witness['max_error_m']} m error")
    assert len(record['witness']) == 3
    control, surf = (record[name] for name in ('open_water', 'breakers'))
    control_late, surf_late = (arm['delivery_share']['older'] + arm['delivery_share']['not_drained']
                              for arm in (control, surf))
    record['investigations'] = []
    if surf_late > control_late:
        comparison_keys = ('delivery_share', 'node_summary', 'busy', 'dropped_views',
                           'view_completion_summary_ms', 'late_stations_by_interval')
        record['investigations'].append({
            'wire': 'breakers later than open water',
            'open_water': {key: control[key] for key in comparison_keys},
            'breakers': {key: surf[key] for key in comparison_keys},
        })
    record['problems'] = problems
    path = WORKING / 'WP19/surf-running.json'
    save_surf_record(record, path)
    assert not problems, '; '.join(problems) + f" ({path.relative_to(ROOT)})"
    print(f'PASS paired wall-clock Metal surf query: {path.relative_to(ROOT)}')


def measured_cache_ms(value, source, phase):
    if type(value) not in (int, float) or not math.isfinite(value) or value < 0:
        raise ValueError(f'{source}: missing or invalid surf field cache timing for {phase}: {value!r}')
    return value


def surf_cache_investigation(record, table, wp13):
    history = water_review.prior(SURF_CACHE_INVESTIGATION)
    assert all(record[key] == history[key] for key in ('camera', 'extent', 'wind'))
    work = record['cache_work']
    assert work['texels_per_full_cell_stage'] == 56 and work['texels_per_lag_cell_stage'] == 48
    footprints = {'own_cell', 'swash_contour', 'across_cell_edge', 'ring_edge', 'previous_stage', 'distant_lattice'}
    for state in ('stable_stage', 'moved_stage'):
        frame = work[state]
        for domain in ('mesh', 'distant_lattice'):
            evaluated, allocated = (frame[domain][key] for key in ('evaluated', 'allocated'))
            assert type(evaluated) is int and type(allocated) is int and 0 < evaluated <= allocated
        assert frame['texels'].keys() == footprints
        assert all(type(count) is int and count >= 0 for count in frame['texels'].values())
    assert work['stable_stage']['texels']['previous_stage'] == 0
    assert work['moved_stage']['texels']['previous_stage'] > 0
    ablations = history['ablations']
    assert ablations.keys() == {'unmodified', 'without_table_reads', 'half_components', 'half_nodes'}
    label = 'surf field cache'
    timings = {}
    for phase in ('step', 'repeat'):
        pre_change = {}
        for name, variant in ablations.items():
            samples = variant['cache_samples_ms'].get(phase)
            if not isinstance(samples, list) or len(samples) != 12:
                raise ValueError(f'{name}: expected 12 pre-change cache measurements for {phase}')
            pre_change[name] = statistics.median(measured_cache_ms(ms, name, phase) for ms in samples)
        timings[phase] = {
            'current': measured_cache_ms(table['surf'][phase]['passes_ms'].get(label), 'current', phase),
            'wp13': measured_cache_ms(wp13['summary']['surf'][phase]['passes_ms'].get(label), 'WP13', phase),
            'wp19_review_fix': measured_cache_ms(history['wp19_review_fix']['cache_ms'].get(phase),
                                                 'WP19 review fix', phase),
            'pre_change': pre_change,
        }
    return {
        'wire': 'surf field cache cost',
        'history': history,
        'cache_ms': timings,
        'changes': [
            'Read packed lag layers by sector pair and share the exposure layer across two pairs. The component loop performs no shore-table texture loads.',
            'Prepare the wave and shore parameters for both presentations in one component loop at equal stage. Read the previous stage separately when it changes.',
            'Skip mesh nodes outside the displaced triangle and normal footprint and nodes inside undrawn ring holes. Use only the coarser nodes at a ring edge. Retain the distant lattice cull.',
        ],
        'work': work,
    }


def surf_pass_investigation(label, phase, arms):
    samples_by_arm = {}
    for name, arm in arms.items():
        samples = [ms for frame in arm['frames'] if frame['tick_frame'] == (phase == 'step')
                   for key, ms in frame['passes_ms'].items() if key.rsplit(': ', 1)[-1] == label]
        if samples:
            samples_by_arm[name] = dict(count=len(samples), low_ms=min(samples),
                                        median_ms=statistics.median(samples), high_ms=max(samples))
    return dict(arms=samples_by_arm)


def measure_surf():
    record = measure_surf_arm('surf-cost')
    prior = water_review.prior(SURF_HISTORY)
    wp13 = water_review.prior(WP13_SURF)
    assert record['target'] == 'mac-metal' and record['extent'] == prior['extent'] == [2560, 1440]
    assert record['capture'] is False and record['camera'] == prior['camera']
    assert record['wind'] == prior['wind'] == 'Gale'
    assert record['camera'] == wp13['camera'] and record['extent'] == wp13['extent']
    record.update(prior=prior, wp13=wp13,
                  comparison='The current arms and WP13 share the camera, gale forcing and extent. '
                             'The M7 reference used the earlier swell forcing.')
    arms = dict(zip(('surf', 'surf-disabled', 'water-absent'), record['arms'], strict=True))
    control = arms['surf-disabled']['frames']
    phases = [(f['tick'], f['alpha']) for f in control]
    table = {}
    query_frames = {}
    for (name, arm), (water, surf) in zip(arms.items(), ((True, True), (True, False), (False, False)), strict=True):
        assert (arm['water'], arm['surf']) == (water, surf)
        assert [(f['tick'], f['alpha']) for f in arm['frames']] == phases
        resources = dict(arm['resources'])
        for key in ('surf lags', 'surf exposures'):
            assert (resources.get(key, 0) > 0) == surf
        cut_scratch = resources.get('water query coarse lattice', 0)
        assert (cut_scratch > 0) == surf
        table[name] = wake_summary(arm['frames'])
        for frame in arm['frames']:
            labels = frame['passes_ms']
            if frame['gpu_ms'] is not None:
                assert any(label.endswith('surf field cache') for label in labels) == surf
            if 'fleet_query' in frame:
                assert name not in query_frames and frame['tick_frame']
                assert frame['fleet_query']['floats'] == 8 and frame['fleet_query']['stations'] == 48
                counts = frame['fleet_query']
                assert counts['cut_nodes'] == counts['coarse_nodes'] + counts['fine_nodes']
                assert (counts['coarse_nodes'] > 0) == (counts['fine_nodes'] > 0) == surf
                if surf:
                    # Coarse nodes alone occupy one 16-byte record each. The
                    # retained allocation also includes the jobs and fine work.
                    assert cut_scratch >= 16 * counts['coarse_nodes'], (
                        f'{cut_scratch} scratch bytes cannot hold {counts["coarse_nodes"]} coarse nodes')
                query_frames[name] = frame['fleet_query']
                elapsed = next((value for label, value in labels.items()
                                if label.endswith('water body query')), None)
                if elapsed is None and frame['gpu_ms'] is not None:
                    raise ValueError(f'{name} query timestamp unavailable')
                query_frames[name]['gpu_ms'] = elapsed
    assert set(query_frames) == {'surf', 'surf-disabled'}
    record['query'] = query_frames
    record['summary'] = table
    investigations = [surf_cache_investigation(record, table, wp13)]
    for phase in ('step', 'repeat'):
        treatment = table['surf'][phase]
        paired = table['surf-disabled'][phase]
        old = prior['summary']['foam'][phase]
        previous = wp13['summary']['surf'][phase]
        if max(treatment['completion_upper_ms'], treatment['gpu_ms'] or 0) > 1000 / 120:
            investigations.append({
                'wire': '120 Hz interval', 'phase': phase,
                'arms': {name: {k: rows[phase][k] for k in ('gpu_ms', 'completion_upper_ms')}
                         for name, rows in table.items()},
                'surf_cache_ms': treatment['passes_ms'].get('surf field cache'),
                'largest_passes': {name: sorted(rows[phase]['passes_ms'].items(),
                                                key=lambda item: item[1], reverse=True)[:5]
                                   for name, rows in table.items()},
            })
        if any(rows[phase]['timestamped_samples'] != rows[phase]['samples'] for rows in table.values()):
            investigations.append({
                'wire': 'timestamp availability', 'phase': phase,
                'faults': {name: sorted({str(f.get('timing_fault')) for f in arm['frames']
                                         if f['gpu_ms'] is None and f['tick_frame'] == (phase == 'step')})
                           for name, arm in arms.items()},
            })
        for label, elapsed in treatment['passes_ms'].items():
            for baseline, row in (('surf-disabled', paired), ('M7', old), ('WP13', previous)):
                before = row['passes_ms'].get(label, 0)
                if before > 0 and elapsed >= 1.25 * before:
                    investigations.append({
                        'wire': '25 percent pass increase', 'phase': phase, 'pass': label,
                        'baseline': baseline, 'before_ms': before, 'current_ms': elapsed,
                        **surf_pass_investigation(label, phase, arms),
                    })
    if (query_frames['surf']['gpu_ms'] or 0) > 0.1:
        investigations.append({
            'wire': 'body query time', 'arms': query_frames, 'wp13_query': wp13['query'],
        })
    record['investigations'] = investigations
    path = RECORDS['surf']
    save_surf_record(record, path)
    return record


def optics_key(view):
    return f"{view['view']}/{view['wind']}/{view['body_count']}"


def optics_summary(data, states):
    assert data['target'] == 'mac-metal' and data['extent'] == [2560, 1440]
    assert data['capture'] is False and data['commit']
    views = {optics_key(view): view for view in data['views']}
    expected = {f'sea/{wind}/{count}' for wind in ('Calm', 'Gale') for count in (0, 1, 9)}
    assert views.keys() == expected | {'lake/Calm/None'}
    summary = {}
    for named, view in views.items():
        arms = {row['enabled']: row for row in view['arms']}
        assert arms.keys() == states
        sources = None
        observed_view = None
        summary[named] = {}
        for enabled, arm in arms.items():
            frames = arm['frames']
            timeline = [(frame['tick'], frame['alpha']) for frame in frames]
            assert sources is None or sources == timeline
            sources = timeline
            if view['body_count'] is not None:
                witness = arm['visibility']
                assert len(witness['fleet_centres_ndc']) == view['body_count'], named
                plane = witness['separating_plane']
                assert 0 <= plane < 6 and len(witness['caster_clip_corners']) == 8
                for x, y, z, w in witness['caster_clip_corners']:
                    assert (w+x, w-x, w+y, w-y, z, w-z)[plane] < 0, named
                assert all(-1 < x < 1 and -1 < y < 1 and 0 < z < 1
                           for x, y, z in witness['fleet_centres_ndc']), named
                assert observed_view is None or observed_view == witness, named
                observed_view = witness
            phases = wake_summary(frames)
            for row in phases.values():
                assert row['timestamped_samples'] > 0, f'{named}: {arm["timing"]}'
                assert 'water surface' in row['passes_ms']
                capture_needed = enabled and view['body_count'] != 0
                assert ('water gather' in row['passes_ms']) == capture_needed, named
            summary[named]['optics' if enabled else 'control'] = phases
    return summary


def measure_optics(action):
    output = ROOT / 'tmp/wp8/paired-cost'
    output.mkdir(parents=True, exist_ok=True)
    store = output / 'store'
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', str(store)])
    commit = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    env = dict(os.environ, THRUM_WATER_PROOF='optics-cost', THRUM_WATER_COMMIT=commit,
               THRUM_WATER_OUTPUT=str(output), THRUM_ASSET_STORE=str(store))
    env['THRUM_WATER_OPTICS_COST_ARM'] = 'prior' if action == 'record' else 'paired'
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'proof_gpu::'], env=env)
    data = json.loads((output / 'optics-cost.json').read_text())
    data['host'] = platform.platform()
    data['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
    data['summary'] = optics_summary(data, {False} if action == 'record' else {False, True})
    destination = WORKING / 'WP8'
    destination.mkdir(parents=True, exist_ok=True)
    if action == 'record':
        path = destination / f'optics-cost-prior-{commit[:12]}.json'
    else:
        prior = water_review.prior(RECORDS['optics'])
        data['prior_record'] = str(RECORDS['optics'].relative_to(ROOT))
        data['prior_summary'] = optics_summary(prior, {False})
        data['investigations'] = optics_investigations(data['summary'], data['prior_summary'])
        path = destination / f'optics-cost-{commit[:12]}.json'
    path.write_text(json.dumps(data, indent=2) + '\n')
    return data


def optics_investigations(summary, prior):
    investigations = []
    for view, pair in summary.items():
        for phase, current in pair['optics'].items():
            control = pair['control'][phase]
            historical = prior[view]['control'][phase]
            surface = current['passes_ms']['water surface']
            unchanged_surface = control['passes_ms']['water surface']
            gather = current['passes_ms'].get('water gather', 0.0)
            facts = dict(view=view, phase=phase, surface_ms=surface, gather_ms=gather,
                         rays_and_composition_delta_ms=surface-unchanged_surface,
                         control_surface_ms=unchanged_surface,
                         prior_surface_ms=historical['passes_ms']['water surface'],
                         completion_upper_ms=current['completion_upper_ms'],
                         paired_completion_upper_ms=control['completion_upper_ms'])
            for arm, row in (('optics', current), ('control', control)):
                if row['timestamped_samples'] != row['samples']:
                    investigations.append(dict(facts, wire='timestamp batch rejected', arm=arm))
            if max(current['gpu_ms'], current['completion_upper_ms']) > 1000 / 120:
                investigations.append(dict(facts, wire='frame exceeds one refresh interval'))
            for name, value in current['passes_ms'].items():
                previous = historical['passes_ms'].get(name)
                if previous is not None and value >= previous * 1.25:
                    investigations.append(dict(facts, wire='pass grows by at least 25% from the prior view',
                        pass_name=name, prior_ms=previous, current_ms=value,
                        paired_ms=control['passes_ms'].get(name)))
    return investigations


def dive_summary(record, location):
    assert record['target'] == 'mac-metal' and record['extent'] == [2560, 1440]
    assert record['capture'] is False and record['commit']
    assert record['location'] == location and record['wind'] == 'Calm'
    summary = {}
    expected = {'above': -2.0, 'half': 0.0, 'under': 2.0}
    assert len(record['views']) == len(expected)
    for view in record['views']:
        name = view['view']
        assert name not in summary and view['depth_m'] == expected[name]
        frames = view['frames']
        assert len(frames) == 12
        timed = timed_frames(frames)
        passes = {}
        for frame in timed:
            assert any(label.endswith(': water surface') for label in frame['passes_ms'])
            assert any(label.endswith(': water gather') for label in frame['passes_ms'])
            for label, elapsed in frame['passes_ms'].items():
                passes.setdefault(label, []).append(elapsed)
        terms = {label: statistics.median(passes[label]) for label in sorted(passes)}
        summary[name] = {'samples': len(frames), 'timestamped_samples': len(timed), 'gpu_ms': statistics.median(f['gpu_ms'] for f in timed),
                         'cpu_wall_ms': statistics.median(f['cpu_wall_ms'] for f in frames),
                         'pass_samples': {label: len(passes[label]) for label in terms},
                         'passes_ms': terms}
    return summary


def dive_investigations(summary, prior):
    investigations = []
    above = summary['above']
    prior_passes = {comparable_pass(label): (label, duration)
                    for label, duration in prior['passes_ms'].items()}
    above_passes = {comparable_pass(label): duration for label, duration in above['passes_ms'].items()}
    for view, current in summary.items():
        water = {comparable_pass(key): duration for key, duration in current['passes_ms'].items()
                 if key.endswith((': water gather', ': water surface'))}
        facts = dict(view=view, gpu_ms=current['gpu_ms'], above_gpu_ms=above['gpu_ms'],
                     prior_above_gpu_ms=prior['gpu_ms'], cpu_wall_ms=current['cpu_wall_ms'],
                     water_gather_ms=water['water gather'], water_surface_ms=water['water surface'])
        if current.get('timestamped_samples') != current.get('samples'):
            investigations.append(dict(facts, wire='missing pass timestamps'))
        if current['gpu_ms'] > 1000 / 120:
            largest = max(current['passes_ms'], key=current['passes_ms'].get)
            investigations.append(dict(facts, wire='GPU pass sum exceeds one refresh interval',
                largest_pass=largest, largest_ms=current['passes_ms'][largest]))
        for label, value in current['passes_ms'].items():
            name = comparable_pass(label)
            historical = prior_passes.get(name)
            if historical is not None and historical[1] > 0 and value >= historical[1] * 1.25:
                prior_label, previous = historical
                investigations.append(dict(facts, wire='pass grows at least 25% from the prior above view',
                    pass_name=label, prior_pass_name=prior_label, prior_ms=previous, current_ms=value,
                    paired_above_ms=above_passes.get(name)))
    return investigations


def dive_wake_summary(record, commit):
    assert record['target'] == 'mac-metal' and record['extent'] == [2560, 1440]
    assert record['capture'] is False and record['commit'] == commit
    assert record['height_m'] == 5.0 and record['speed_mps'] == 6.0 and record['wind'] == 'Calm'
    assert [arm['live'] for arm in record['arms']] == [False, True]
    summary = {}
    for arm in record['arms']:
        frames = arm['frames']
        assert len(frames) == 12 and all(frame['completion_upper_ms'] > 0 for frame in frames)
        assert all(frame['underwater_admitted'] is arm['live'] for frame in frames)
        timed = timed_frames(frames)
        terms = {}
        for frame in timed:
            passes = frame['passes_ms']
            assert any(label.endswith(': water surface') for label in passes)
            assert any(label.endswith(': water lens cut') for label in passes) == arm['live']
            if arm['live']:
                assert any(label.endswith(': water gather') for label in passes)
            for label, elapsed in passes.items():
                terms.setdefault(label, []).append(elapsed)
        summary['live' if arm['live'] else 'clear'] = {
            'gpu_ms': statistics.median(frame['gpu_ms'] for frame in timed) if timed else None,
            'cpu_wall_ms': statistics.median(frame['cpu_wall_ms'] for frame in frames),
            'completion_upper_ms': statistics.median(frame['completion_upper_ms'] for frame in frames),
            'timestamped_samples': len(timed),
            'timing_stats': arm['timing_stats'],
            'passes_ms': {label: statistics.median(samples) for label, samples in terms.items()},
        }
    clear, live = summary['clear'], summary['live']
    investigations = []
    for arm, measurement in summary.items():
        if measurement['timestamped_samples'] != 12:
            investigations.append(dict(arm=arm, wire='missing pass timestamps',
                timing_stats=measurement['timing_stats']))
        if max(measurement['gpu_ms'] or 0.0, measurement['completion_upper_ms']) > 1000 / 120:
            largest = max(measurement['passes_ms'], key=measurement['passes_ms'].get, default=None)
            investigations.append(dict(arm=arm, wire='measured frame or completion bracket exceeds one refresh interval',
                gpu_ms=measurement['gpu_ms'], largest_pass=largest,
                largest_ms=measurement['passes_ms'].get(largest),
                completion_upper_ms=measurement['completion_upper_ms']))
    for label, current in live['passes_ms'].items():
        previous = clear['passes_ms'].get(label)
        if previous is None or current >= 1.25 * previous:
            investigations.append(dict(arm='live', wire='additional pass or at least 25% growth',
                pass_name=label, clear_ms=previous, live_ms=current))
    return dict(record=record, summary=summary, investigations=investigations)


def measure_dive(action):
    prior = None if action == 'record' else water_review.prior(RECORDS['under'])
    if prior is not None:
        assert prior['extent'] == [2560, 1440] and prior['target'] == 'mac-metal'
        assert prior['capture'] is False and prior['wind'] == 'Calm'
        assert set(prior['locations']) == {'lake', 'sea'}
    commit = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    proof = ['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
             '--test', 'it', 'proof_gpu::']
    scratch = ROOT / 'tmp/waters-wp15'
    scratch.mkdir(parents=True, exist_ok=True)
    locations = {}
    wake = None
    with tempfile.TemporaryDirectory(prefix='dive-cost-', dir=scratch) as staging:
        store = Path(staging) / 'store'
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
             'cook', 'examples/water/assets', str(store)])
        env = dict(os.environ, THRUM_WATER_PROOF='dive-cost', THRUM_WATER_COMMIT=commit,
                   THRUM_WATER_OUTPUT=staging, THRUM_ASSET_STORE=str(store),
                   THRUM_REQUIRE_GPU='1', THRUM_WATER_DIVE='calm')
        for location in ('lake', 'sea'):
            run(proof, env=dict(env, THRUM_WATER_LOCATION=location))
            inputs = json.loads((Path(staging) / f'{location}-dive-cost.json').read_text())
            summary = dive_summary(inputs, location)
            locations[location] = {'commit': commit, 'above': summary['above']}
            if prior is not None:
                history = prior['locations'][location]
                assert history['commit'] and history['above']['samples'] == 12
                locations[location].update(views=inputs['views'], summary=summary, prior=history,
                    investigations=dive_investigations(summary, history['above']))
        if prior is not None:
            run(proof, env=dict(env, THRUM_WATER_PROOF='dive-wake-cost'))
            wake = dive_wake_summary(json.loads((Path(staging) / 'wake-dive-cost.json').read_text()), commit)
    record = dict(commit=commit, extent=[2560, 1440], target='mac-metal', capture=False, wind='Calm',
                  host=platform.platform(), load=run(['uptime'], capture_output=True, text=True).stdout.strip(),
                  locations=locations)
    if wake is not None:
        record['wake'] = wake
    destination = WORKING / 'WP15'
    destination.mkdir(parents=True, exist_ok=True)
    path = destination / f'dive-cost{"-prior" if prior is None else ""}-{commit[:12]}.json'
    path.write_text(json.dumps(record, indent=2) + '\n')
    return record



def under_light_summary(record, enabled):
    assert record['target'] == 'mac-metal' and record['extent'] == [2560, 1440]
    assert record['capture'] is False and record['under_light'] is enabled
    depth, pitch = (-2.0, -73.0) if record['location'] == 'swash' else (3.0, 0.0)
    assert record['depth_m'] == depth and record['pitch_degrees'] == pitch
    assert record['wind'] == 'Trade' and len(record['frames']) == 12
    passes = {}
    timed = timed_frames(record['frames'])
    for frame in timed:
        assert frame['gpu_ms'] > 0.0
        for label, elapsed in frame['passes_ms'].items():
            passes.setdefault(comparable_pass(label), []).append(elapsed)
    assert ('water caustic rung 1' in passes) is enabled
    if record['location'] != 'swash' or not enabled:
        assert ('underwater Sun shafts' in passes) is enabled, (record['location'], enabled, passes.keys())
    if enabled:
        assert 'water caustic columns' in passes
    shaft_pass = 'capability disabled'
    if enabled:
        shaft_pass = 'measured' if 'underwater Sun shafts' in passes else 'dry lens above the beach'
    return dict(gpu_ms=statistics.median(frame['gpu_ms'] for frame in timed),
                passes_ms={name: statistics.median(samples) for name, samples in passes.items()},
                samples_by_pass={name: len(samples) for name, samples in passes.items()},
                shafts=shaft_pass)


def under_light_samples(arm, name):
    timings = []
    for record in arm:
        step, repeat = [], []
        for frame in timed_frames(record['frames']):
            group = step if frame['tick_frame'] else repeat
            group.extend(value for label, value in frame['passes_ms'].items()
                         if comparable_pass(label) == name)
        samples = step + repeat
        if samples:
            timings.append(dict(median_ms=statistics.median(samples),
                                range_ms=[min(samples), max(samples)],
                                step_ms=statistics.median(step) if step else None,
                                repeat_ms=statistics.median(repeat) if repeat else None))
    return timings


def under_light_investigations(arms, historical):
    rows = []
    on = arms['enabled'][0]['summary']
    off = arms['disabled'][0]['summary']
    previous = historical['summary']
    new_passes = {name: value for name, value in on['passes_ms'].items()
                  if name.startswith('water caustic ') or name == 'underwater Sun shafts'}
    cohorts = {name: [batch['record'] for batch in batches] for name, batches in arms.items()}
    cohorts['wp15'] = [historical['record']]
    for name, batches in arms.items():
        for index, batch in enumerate(batches):
            rows.extend(timestamp_gaps(batch['record']['frames'], arm=name, batch=index))
        times = [batch['summary']['gpu_ms'] for batch in batches]
        if max(times) > 1000 / 120:
            rows.append(dict(wire='GPU pass sum exceeds one refresh interval', arm=name,
                             batch_medians_ms=times, wp15_ms=previous['gpu_ms'],
                             same_revision_off_ms=off['gpu_ms'], under_light_passes_ms=new_passes,
                             longest_passes=sorted(batches[0]['summary']['passes_ms'].items(),
                                                   key=lambda pair: -pair[1])[:5]))
    for name, added in on['passes_ms'].items():
        current = under_light_samples(cohorts['enabled'], name)
        for baseline, summary in (('disabled', off), ('wp15', previous)):
            reference = under_light_samples(cohorts[baseline], name)
            if not reference:
                continue
            old = summary['passes_ms'][name]
            paired = reference if baseline == 'disabled' else reference * len(current)
            if not any(after['median_ms'] >= before['median_ms'] * 1.25 > 0
                       for after, before in zip(current, paired, strict=True)):
                continue
            disabled = under_light_samples(cohorts['disabled'], name)
            rows.append(dict(wire='Matched pass costs at least 25% more', pass_name=name,
                             baseline=baseline, with_light_ms=added, baseline_ms=old,
                             measurements=dict(enabled=current, disabled=disabled, baseline=reference),
                             sample_comparison='Each cohort retains tick-step and repeated-tick medians with the full frame range.'))
    return rows


def measure_under_light():
    commit = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    prior = water_review.prior(RECORDS['under-light'])
    scratch = ROOT / 'tmp/waters-wp16'
    scratch.mkdir(parents=True, exist_ok=True)
    sites = {}
    with tempfile.TemporaryDirectory(prefix='under-light-cost-', dir=scratch) as staging:
        store = Path(staging) / 'store'
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
             'cook', 'examples/water/assets', str(store)])
        proof = ['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
                 '--test', 'it', 'proof_gpu::']
        env = dict(os.environ, THRUM_WATER_PROOF='under-light-cost', THRUM_WATER_COMMIT=commit,
                   THRUM_WATER_OUTPUT=staging, THRUM_ASSET_STORE=str(store), THRUM_REQUIRE_GPU='1',
                   THRUM_WATER_DIVE='trade')
        for site in ('sea', 'lake', 'swash'):
            arms = {'disabled': [], 'enabled': []}
            for enabled in (False, True, True, False):
                load = run(['uptime'], capture_output=True, text=True).stdout.strip()
                run(proof, env=dict(env, THRUM_WATER_LOCATION=site,
                                    THRUM_WATER_UNDER_LIGHT_ARM='on' if enabled else 'off'))
                record = json.loads((Path(staging) / f'{site}-{str(enabled).lower()}.json').read_text())
                arm = 'enabled' if enabled else 'disabled'
                arms[arm].append(dict(record=record, summary=under_light_summary(record, enabled), load=load))
            historical = prior['locations'][site]
            assert historical['commit'] == prior['commit'] and prior['commit'] != commit
            history = dict(record=historical, summary=under_light_summary(historical, False))
            for batches in arms.values():
                for batch in batches:
                    row = batch['record']
                    assert all(row[field] == historical[field] for field in (
                        'location', 'wind', 'extent', 'depth_m', 'pitch_degrees', 'capture'))
                    for field in ('camera_position_m', 'camera_forward'):
                        assert all(abs(a - b) < 0.001 for a, b in zip(row[field], historical[field], strict=True))
            sites[site] = dict(arms=arms, prior_wp15=history,
                               investigations=under_light_investigations(arms, history))
    destination = WORKING / 'WP16'
    destination.mkdir(parents=True, exist_ok=True)
    path = destination / f'under-light-cost-{commit[:12]}.json'
    path.write_text(json.dumps(dict(commit=commit, target='mac-metal', extent=[2560, 1440],
                                    host=platform.platform(), wp15_provenance=prior['provenance'],
                                    locations=sites), indent=2) + '\n')
    return json.loads(path.read_text())


def shallow_beams_metrics(take, shafts):
    summary = under_light_summary(take, True)
    for frame in take['frames']:
        assert all(math.isfinite(value) and value >= 0 for value in frame['passes_ms'].values())
    totals = [sum(value for label, value in frame['passes_ms'].items()
                  if comparable_pass(label) in shafts) for frame in timed_frames(take['frames'])]
    assert min(totals) > 0, 'The signed shafts pass must have timings on every frame'
    return {**summary['passes_ms'], 'all shafts passes': statistics.median(totals),
            'timed frame GPU pass sum': summary['gpu_ms']}


def shallow_beams_compare(baseline, enabled, disabled, refresh_hz, shafts, changed):
    old_takes = [shallow_beams_metrics(take, {'underwater Sun shafts'}) for take in baseline]
    new_takes = [shallow_beams_metrics(take, shafts) for take in enabled]
    off_takes = [under_light_summary(take, False) for take in disabled]
    for previous, current, off in zip(baseline, enabled, disabled, strict=True):
        for field in ('location', 'extent', 'wind', 'depth_m', 'pitch_degrees',
                      'camera_position_m', 'camera_forward'):
            assert previous[field] == current[field] == off[field], f'Mismatched shallow beams cost view: {field}'
        assert current['commit'] == off['commit'], 'Mismatched shallow beams light-on and light-off revisions'
    limit = 1000 / refresh_hz
    over_budget = [
        dict(arm=arm, take=take_index, frame=frame_index, gpu_ms=frame['gpu_ms'],
             longest_passes=sorted(frame['passes_ms'].items(), key=lambda pair: -pair[1])[:5])
        for arm, takes in (('on', enabled), ('off', disabled))
        for take_index, take in enumerate(takes)
        for frame_index, frame in enumerate(take['frames'])
        if frame.get('gpu_ms') is not None and frame['gpu_ms'] > limit
    ]
    rows = {}
    investigations = {}
    for name in sorted(set().union(*old_takes, *new_takes)):
        old = [take[name] for take in old_takes if name in take]
        new = [take[name] for take in new_takes if name in take]
        rows[name] = dict(wp16_ms=old or None, current_ms=new or None,
                          change=changed.get(name, 'added' if not old else 'removed' if not new else None))
        frame_sum = name == 'timed frame GPU pass sum'
        if frame_sum:
            if over_budget:
                investigations[name] = dict(limit_ms=limit, frames=over_budget,
                    shafts_ms=[take['all shafts passes'] for take in new_takes],
                    paired_light_off_ms=[take['gpu_ms'] for take in off_takes])
        elif old and new and max(new) >= 1.25 * statistics.median(old) > 0:
            off = [take['passes_ms'].get(name) for take in off_takes]
            investigations[name] = dict(reference_ms=statistics.median(old), paired_light_off_ms=off,
                remedy_change=rows[name]['change'])
    trips = {name for name, row in rows.items() if row['current_ms'] and (
        bool(over_budget) if name == 'timed frame GPU pass sum' else
        row['wp16_ms'] and max(row['current_ms']) >= 1.25 * statistics.median(row['wp16_ms']) > 0)}
    assert trips == investigations.keys()
    for arm, takes in (('on', enabled), ('off', disabled)):
        for index, take in enumerate(takes):
            for gap in timestamp_gaps(take['frames']):
                investigations[f'{arm} take {index} missing pass timestamps'] = gap
    return dict(passes=rows, tripped_wires=sorted(investigations), investigations=investigations)


def measure_shallow_beams():
    prior = water_review.prior(RECORDS['shallow-beams'])
    commit = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    assert prior['commit'] and set(prior['locations']) == {'lake', 'sea'}
    sites = {}
    scratch = ROOT / 'tmp/waters-wp26'
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='shallow-beams-cost-', dir=scratch) as directory:
        staging = Path(directory)
        store = staging / 'store'
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
             'cook', 'examples/water/assets', str(store)])
        proof = ['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
                 '--test', 'it', 'proof_gpu::']
        env = dict(os.environ, THRUM_WATER_PROOF='under-light-cost', THRUM_WATER_COMMIT=commit,
                   THRUM_WATER_OUTPUT=staging, THRUM_ASSET_STORE=str(store), THRUM_REQUIRE_GPU='1',
                   THRUM_WATER_DIVE='trade')
        for site in ('lake', 'sea'):
            baseline = prior['locations'][site]
            assert len(baseline) == 2 and all(take['commit'] == prior['commit'] for take in baseline)
            arms = {'on': [], 'off': []}
            for arm in ('off', 'on', 'on', 'off'):
                run(proof, env=dict(env, THRUM_WATER_LOCATION=site, THRUM_WATER_UNDER_LIGHT_ARM=arm))
                take = json.loads((staging / f'{site}-{str(arm == "on").lower()}.json').read_text())
                take['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
                arms[arm].append(take)
            sites[site] = dict(arms=arms, **shallow_beams_compare(
                baseline, arms['on'], arms['off'], prior['refresh_hz'], {'underwater Sun shafts'}, {}))
    destination = WORKING / 'WP26' / f'shallow-beams-cost-{commit[:12]}.json'
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(json.dumps(dict(commit=commit, baseline=prior['commit'],
        fixture=str(RECORDS['shallow-beams'].relative_to(ROOT)), refresh_hz=prior['refresh_hz'],
        target='mac-metal', extent=[2560, 1440], host=platform.platform(), locations=sites), indent=2) + '\n')
    return json.loads(destination.read_text())


def rain_yard_cost(action):
    output = ROOT / 'tmp/puddles-wp3/cost-current'
    store = output / 'store'
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, THRUM_WATER_RAIN='calm', THRUM_WATER_PROOF='rain-puddles-cost',
               THRUM_WATER_OUTPUT=str(output), THRUM_ASSET_STORE=str(store), THRUM_REQUIRE_GPU='1')
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', str(store)])
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'proof_gpu::'], env=env)
    data = json.loads((output / 'rain-puddles-cost.json').read_text())
    data['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    data['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
    data['host'] = platform.platform()
    baseline = water_review.prior(RECORDS['island'])
    data['island_record'] = {'path': str(RECORDS['island'].relative_to(ROOT)),
                             'commit': baseline['commit'], 'summary': baseline['summary']}
    prior = {(row['water'], row['tick_frame']): row for row in baseline['summary']}
    for fill in data['fills']:
        bare, water = fill['arms']
        fill['yard_pixels'] = water['reactive_pixels'] - bare['reactive_pixels']
        fill['summary'] = []
        for arm in fill['arms']:
            for tick in (False, True):
                frames = [row for row in arm['frames'] if row['tick_frame'] == tick]
                submitted = frames
                frames = timed_frames(submitted)
                old = prior[arm['water'], tick]
                passes = {key: statistics.median(row['passes_ms'][key] for row in frames
                                                  if key in row['passes_ms'])
                          for key in sorted(set().union(*(row['passes_ms'] for row in frames)))}
                gpu_ms = statistics.median(row['gpu_ms'] for row in frames)
                upper = statistics.median(row['completion_upper_ms'] for row in submitted)
                largest = max(passes, key=passes.get)
                investigation = timestamp_gaps(submitted)
                if max(gpu_ms, upper) > 1000 / 120:
                    investigation.append(dict(wire='120 Hz interval', largest_pass=largest))
                if gpu_ms >= old['gpu_ms'] * 1.25 > 0:
                    investigation.append(dict(wire='25% over island', island_ms=old['gpu_ms']))
                fill['summary'].append({'water': arm['water'], 'tick_frame': tick, 'gpu_ms': gpu_ms,
                                        'completion_upper_ms': upper, 'passes_ms': passes,
                                        'investigations': investigation})
    validate_rain_yard(data)
    if action == 'record':
        path = ROOT / '.orchestrate/evidence/PUDDLES/WP3/yard-water-cost.json'
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data, indent=2) + '\n')
    else:
        path = RECORDS['rain-puddles']
        validate_rain_yard(water_review.prior(path))
    return data


def validate_rain_yard(data):
    assert data['target'] == 'mac-metal' and data['extent'] == [2560, 1440] and data['capture'] is False
    assert data['commit'] and data['load'] and data['island_record']['summary']
    assert [fill['name'] for fill in data['fills']] == ['first', 'separate', 'brim']
    assert data['dry_vertices'] == [0, 0]
    counts = [fill['arms'][1]['vertices'] for fill in data['fills']]
    assert 0 < counts[0] < counts[1] < counts[2] < 128_000
    for fill in data['fills']:
        bare, water = fill['arms']
        assert not bare['water'] and water['water'] and fill['yard_pixels'] > 0
        assert not bare['vertices'] and not bare['hollows_bytes']
        assert water['vertices'] > 0 and water['hollows_bytes'] > 0 and water['levels'] == bare['levels']
        assert len(fill['summary']) == 4
        assert all(row['gpu_ms'] > 0 and row['passes_ms'] for row in fill['summary'])


def rain_rings_cost(action):
    output = ROOT / 'tmp/puddles-wp4/cost'
    output.mkdir(parents=True, exist_ok=True)
    store = output / 'store'
    env = dict(os.environ, THRUM_WATER_PROOF='rain-rings-cost',
               THRUM_WATER_OUTPUT=str(output), THRUM_ASSET_STORE=str(store), THRUM_REQUIRE_GPU='1')
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', str(store)])
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'proof_gpu::'], env=env)
    data = json.loads((output / 'rain-rings-cost.json').read_text())
    prior_path = RECORDS['rain-puddles']
    prior = water_review.prior(prior_path)
    data['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    data['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
    data['host'] = platform.platform()
    data['wp3'] = {'path': str(prior_path.relative_to(ROOT)), 'commit': prior['commit'],
                   'brim': prior['fills'][-1]['summary']}
    controls = {}
    for arm in data['arms']:
        for view in arm['views']:
            summary = []
            for tick in (False, True):
                frames = [row for row in view['frames'] if row['tick_frame'] == tick]
                submitted = frames
                frames = timed_frames(submitted)
                passes = {name.split(': ')[-1]: statistics.median(row['passes_ms'][name] for row in frames
                                                                  if name in row['passes_ms'])
                          for name in sorted(set().union(*(row['passes_ms'] for row in frames)))}
                gpu = statistics.median(row['gpu_ms'] for row in frames)
                upper = statistics.median(row['completion_upper_ms'] for row in submitted)
                upload = statistics.median(row['upload_cpu_ms'] for row in submitted)
                key = (view['name'], tick)
                investigations = timestamp_gaps(submitted)
                if max(gpu, upper) > 1000 / 120:
                    largest = max(passes, key=passes.get)
                    investigations.append(dict(wire='120 Hz interval', largest_pass=largest))
                if arm['rings']:
                    control = controls[key]
                    rain_ms = sum(value for name, value in passes.items() if name.startswith('rain '))
                    investigations.append(dict(wire='rain dispatch and mips', rain_ms=rain_ms, control_upload_ms=control['upload_cpu_ms']))
                    for name, previous in control['passes_ms'].items():
                        if passes.get(name, 0) >= 1.25 * previous > 0:
                            investigations.append(dict(wire='25% over control', pass_name=name, previous_ms=previous))
                row = {'tick_frame': tick, 'gpu_ms': gpu, 'completion_upper_ms': upper,
                       'upload_cpu_ms': upload, 'passes_ms': passes, 'investigations': investigations}
                if arm['water'] and not arm['rings']:
                    controls[key] = row
                summary.append(row)
            view['summary'] = summary
    for row, investigations in rain_brim_investigations(data):
        row['investigations'].extend(investigations)
    summarize_fleet(data['fleet'])
    validate_rain_rings(data)
    evidence = ROOT / '.orchestrate/evidence/PUDDLES/WP4/rain-rings-cost.json'
    evidence.parent.mkdir(parents=True, exist_ok=True)
    evidence.write_text(json.dumps(data, indent=2) + '\n')
    if action == 'check':
        validate_rain_rings(water_review.prior(RECORDS['rain-rings']))
    return data


def rain_brim_investigations(data):
    """Compare like-sized yard views at matching frame kinds and water settings."""
    prior = {(row['water'], row['tick_frame']): row for row in data['wp3']['brim']}
    yard = {(arm['water'], arm['rings']): arm['views'][0]['summary'] for arm in data['arms']}
    for (water, rings), rows in yard.items():
        for row, control in zip(rows, yard[water, False], strict=True):
            old = prior[water, row['tick_frame']]
            investigations = []
            for name, previous in old['passes_ms'].items():
                current = row['passes_ms'].get(name, 0)
                if previous <= 0 or current < 1.25 * previous:
                    continue
                dry_band_ms = control['passes_ms'][name]
                investigations.append(dict(wire='25% over WP3', pass_name=name, previous_ms=previous, control_ms=dry_band_ms))
            yield row, investigations


def summarize_fleet(fleet):
    dry, wet = fleet['arms']
    for arm in (dry, wet):
        times = arm['drain_ns']
        arm['median_ns'] = statistics.median(times)
        arm['max_ns'] = max(times)
        arm['investigations'] = []
    for tick, elapsed in enumerate(wet['drain_ns']):
        if elapsed <= fleet['step_ns'] / 10:
            continue
        wet['investigations'].append(dict(wire='drain over tenth of tick', tick=tick + 2, elapsed_ns=elapsed, dry_ns=dry['drain_ns'][tick]))


def validate_rain_rings(data):
    assert data['target'] == 'mac-metal' and data['extent'] == [2560, 1440]
    assert data['capture'] is False and data['rate_mm_h'] == 50
    assert data['commit'] and data['load'] and data['wp3']['brim']
    assert [(arm['water'], arm['rings']) for arm in data['arms']] == [
        (False, False), (True, False), (True, True)]
    assert len({tuple(arm['fills'][-1]['levels']) for arm in data['arms']}) == 1
    for arm in data['arms']:
        assert len(arm['fills']) >= 3
        assert any(row['label_ms'] > 0 for row in arm['fills']) == arm['water']
        assert [view['name'] for view in arm['views']] == ['yard', 'lake']
        assert bool(arm['resources']) == arm['water']
        for view in arm['views']:
            assert [row['tick_frame'] for row in view['summary']] == [False, True]
            for row in view['summary']:
                passes = row['passes_ms']
                assert row['gpu_ms'] > 0 and passes
                assert ('water surface' in passes) == arm['water']
                assert ('rain bands' in passes) == arm['rings']
                if arm['rings'] or max(row['gpu_ms'], row['completion_upper_ms']) > 1000 / 120:
                    assert row['investigations']
    fleet = data['fleet']
    assert fleet['stations'] == 54 and fleet['step_ns'] == 16_666_667
    assert fleet['footprint_prepare_ms'] > 0
    dry, wet = fleet['arms']
    assert [dry['rate_mm_h'], wet['rate_mm_h']] == [0, 50]
    assert len(dry['drain_ns']) == len(wet['drain_ns']) >= 60
    for arm in (dry, wet):
        assert min(arm['drain_ns']) > 0
        assert arm['median_ns'] == statistics.median(arm['drain_ns'])
        assert arm['max_ns'] == max(arm['drain_ns'])
    crossings = sum(elapsed > fleet['step_ns'] / 10 for elapsed in wet['drain_ns'])
    assert len(wet['investigations']) == crossings
    for row, investigations in rain_brim_investigations(data):
        if 'historical_investigation_author' not in data:
            assert all(entry in row['investigations'] for entry in investigations)


def compare_footfall_cost(row, control, comparison, fine=False):
    passes = row['passes_ms']
    investigations = row['investigations']
    row.setdefault('comparisons', {})[comparison] = {
        'gpu_ms_delta': row['gpu_ms'] - control['gpu_ms'],
        'completion_upper_ms_delta': row['completion_upper_ms'] - control['completion_upper_ms'],
        'added_passes_ms': {name: duration for name, duration in passes.items()
                            if name not in control['passes_ms']},
    }
    for name, old in control['passes_ms'].items():
        new = passes.get(name, 0)
        if old > 0 and new >= old * 1.25:
            investigations.append(dict(wire='25% over paired pass', comparison=comparison, pass_name=name, control_ms=old))
    if fine and row['tick_frame'] and row['labelling_cpu_ms'] > max(0.05, control['labelling_cpu_ms'] * 1.25):
        investigations.append(dict(wire='labelling CPU', comparison=comparison, control_ms=control['labelling_cpu_ms']))


def boat_timing(rows, wet, tick, location):
    group = [f for f in rows if f['tick_frame'] == tick]
    assert len(group) == 12
    timed = timed_frames(group)
    # Inserting rain shifts the outer effect indices, including the two
    # cloud passes. Retain the nested producer name. Never conflate passes.
    labelled = []
    for row in timed:
        by_pass = {re.sub(r'^effect (?:after )?\d+: ', '', key): ms
                   for key, ms in row['passes_ms'].items()}
        assert len(by_pass) == len(row['passes_ms'])
        labelled.append(by_pass)
    names = set().union(*labelled)
    passes = {name: statistics.median(row[name] for row in labelled if name in row)
              for name in sorted(names)}
    for suffix in ('rain streaks', 'rain bands'):
        assert any(p.endswith(suffix) for p in passes) == wet, (location, suffix, wet)
    assert any(p.endswith('water surface') for p in passes)
    cpu = ['completion_upper_ms', 'cpu_wall_ms', 'render_cpu_ms', 'tick_cpu_ms', 'upload_cpu_ms']
    summary = {k: statistics.median(row[k] for row in group) for k in cpu}
    for key in ['gpu_ms', 'whole_timed_gpu_ms']:
        summary[key] = statistics.median(row[key] for row in timed)
    assert all(math.isfinite(v) and v >= 0 for v in [*summary.values(), *passes.values()])
    assert (summary['tick_cpu_ms'] > 0) == tick
    return dict(summary, tick_frame=tick, passes_ms=passes,
                investigations=timestamp_gaps(group, wet=wet, tick=tick, view=location))


def investigate_boat_pair(dry, wet):
    for arm in [dry, wet]:
        flags = arm['investigations']
        if max(arm['whole_timed_gpu_ms'], arm['completion_upper_ms']) > 1000 / 120:
            flags.append(dict(wire='120 Hz interval', completion_ms=arm['completion_upper_ms'],
                              tick_ms=arm['tick_cpu_ms'], preparation_ms=arm['render_cpu_ms'],
                              span_ms=arm['whole_timed_gpu_ms'], largest_passes_ms=sorted(
                                  arm['passes_ms'].items(), key=lambda p: -p[1])[:4]))
    deltas = {key: value - dry['passes_ms'].get(key, 0)
              for key, value in wet['passes_ms'].items()}
    top = sorted(deltas.items(), key=lambda p: -p[1])[:4]
    for key in ['whole_timed_gpu_ms', 'render_cpu_ms', 'tick_cpu_ms', 'upload_cpu_ms', 'completion_upper_ms']:
        if wet[key] > 1.25 * dry[key] > 0:
            wet['investigations'].append(dict(wire='25% over dry', term=key, dry=dry[key], wet=wet[key],
                                               delta_ms=wet[key] - dry[key], largest_gpu_deltas_ms=top))
    for name in sorted(dry['passes_ms'].keys() & wet['passes_ms'].keys()):
        before, after = dry['passes_ms'][name], wet['passes_ms'][name]
        if after > 1.25 * before > 0:
            wet['investigations'].append(dict(wire='25% over dry pass', pass_name=name,
                                               dry=before, wet=after, delta_ms=after-before))


def boat_cost_pairs(take):
    assert take['target'] == 'mac-metal' and take['extent'] == [2560, 1440]
    assert take['scene'] == 'rain-moving-boat' and take['capture'] is False
    assert [p['passage'] for p in take['pairs']] == ['tower.pair.at1450', 'tower.quarter.at1450']
    for pair in take['pairs']:
        dry, wet = pair['arms']
        assert dry['wet'] is False and wet['wet'] is True
        # The water pipeline reports its texture count only for a rain
        # layout. Both forward shaders can always be inspected.
        assert dry['surface_sampled_textures'] is None
        assert 0 < wet['surface_sampled_textures'] <= min(16, wet['sampled_texture_limit'])
        for arm in (dry, wet):
            assert 0 < arm['forward_sampled_textures'] <= min(16, arm['sampled_texture_limit'])
        assert wet['forward_sampled_textures'] == dry['forward_sampled_textures'] + 1
        assert [(v['view'], v['start']) for v in dry['views']] == [('downwind', 124), ('turn', 358), ('wake', 594)]
        for control, storm in zip(dry['views'], wet['views'], strict=True):
            assert all(control[k] == storm[k] for k in ['view', 'start'])
            assert len(control['frames']) == 24
            for i, (a, b) in enumerate(zip(control['frames'], storm['frames'], strict=True)):
                assert all(a[k] == b[k] for k in ['tick', 'alpha', 'tick_frame'])
                # The eye travels with a physical boat. The lake gains
                # millimetre waves in the wet arm. Compare that sampling
                # difference separately from front identity and quality.
                assert a['front'][1:] == b['front'][1:]
                assert 0 < a['front'][0] <= 1 and 0 < b['front'][0] <= 1
                assert abs(a['front'][0] - b['front'][0]) < 1e-5
                assert math.dist(a['eye'], b['eye']) < 0.01
                assert a['tick'] == control['start'] + (i+1)//2
                assert a['front'][3] == 0 and a['front'][1] > 0
                assert not any(a['events']) and not any(a['bands'] or [])
                assert all(b['bands']) and all(n > 0 for n in b['events'][:3])
            if control['view'] != 'wake':
                assert all(any(f['events'][i] > 0 for f in storm['frames']) for i in [3, 4, 5])
            for view in (control, storm):
                view['summary'] = [boat_timing(view['frames'], view is storm, step, view['view'])
                                   for step in (False, True)]
            for a, b in zip(control['summary'], storm['summary'], strict=True):
                investigate_boat_pair(a, b)


def rain_moving_boat_cost():
    output = ROOT / 'tmp/puddles-wp11/cost'
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, THRUM_WATER_PROOF='rain-moving-boat-cost',
               THRUM_WATER_OUTPUT=str(output), THRUM_WATER_QUALITY='high', THRUM_REQUIRE_GPU='1')
    start = run(['uptime'], capture_output=True, text=True).stdout.strip()
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene', '--test', 'it', 'proof_gpu::'], env=env)
    take = json.loads((output / 'rain-moving-boat-cost.json').read_text())
    take['load'] = [start, run(['uptime'], capture_output=True, text=True).stdout.strip()]
    take['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    boat_cost_pairs(take)
    evidence = RECORDS['rain-moving-boat']
    evidence.parent.mkdir(parents=True, exist_ok=True)
    evidence.write_text(json.dumps(take, indent=2, allow_nan=False) + '\n')
    print(f"Recorded rain on both launch passages at {evidence}")
    return take


def storm_summary(arm, view, tick):
    rows = [f for f in view['frames'] if f['tick_frame'] == tick]
    assert len(rows) == 12
    timed = timed_frames(rows)
    names = set().union(*(row['passes_ms'] for row in timed))
    passes = {name.split(': ')[-1]: statistics.median(
        row['passes_ms'][name] for row in timed if name in row['passes_ms'])
        for name in sorted(names)}
    assert {'water surface', 'shore film', 'rain bands'} <= set(passes)
    assert ('rain streaks' in passes) == (arm != 'Off')
    assert all(f['cloud_streaks'] == 0 and all(f['bands']) for f in rows)
    assert all(all(n > 0 if arm != 'Off' else n == 0 for n in f['events']) for f in rows)
    cpu = ['completion_upper_ms', 'cpu_wall_ms', 'render_cpu_ms', 'tick_cpu_ms', 'upload_cpu_ms']
    medians = {k: statistics.median(row[k] for row in rows) for k in cpu}
    assert all(math.isfinite(v) and v >= 0 for v in medians.values())
    assert (medians['tick_cpu_ms'] > 0) == tick
    for k in ['gpu_ms', 'whole_timed_gpu_ms']:
        medians[k] = statistics.median(row[k] for row in timed)
    return dict(medians, tick_frame=tick, passes_ms=passes,
                investigations=timestamp_gaps(rows, arm=arm, view=view['view']))


def storm_cost_pairs(take):
    assert take['target'] == 'mac-metal' and take['extent'] == [2560, 1440]
    assert take['scene'] == 'rain-slanted-shelter' and take['capture'] is False
    assert [(a['arm'], a['level']) for a in take['arms']] == [('Off', 0), ('Medium', 2), ('Ultra', 4)]
    reference = take['arms'][0]['views']
    assert [v['view'] for v in reference] == ['eave', 'peak', 'paving', 'lake']
    for arm in take['arms']:
        for k in ['forward_sampled_textures', 'surface_sampled_textures']:
            assert 0 < arm[k] <= arm['sampled_texture_limit']
        for view, control in zip(arm['views'], reference, strict=True):
            for k in ['view', 'start', 'incident', 'puddles', 'lake', 'balance']:
                assert view[k] == control[k], f"unpaired storm {arm['arm']} {view['view']} {k}"
            assert abs(view['balance']) < 1e-9 and view['incident'] > 0
            for frame, off in zip(view['frames'], control['frames'], strict=True):
                assert all(frame[k] == off[k] for k in ['tick', 'alpha', 'bands', 'tick_frame'])
            view['summary'] = [storm_summary(arm['arm'], view, tick) for tick in (False, True)]
            for before, after in zip(control['summary'], view['summary'], strict=True):
                flags = after['investigations']
                if max(after['whole_timed_gpu_ms'], after['completion_upper_ms']) > 1000 / 120:
                    flags.append(dict(wire='120 Hz interval', largest_passes_ms=sorted(
                        after['passes_ms'].items(), key=lambda p: -p[1])[:4]))
                for term in ['whole_timed_gpu_ms', 'render_cpu_ms', 'tick_cpu_ms']:
                    if after[term] > 1.25 * before[term] > 0:
                        flags.append(dict(wire='25% over Off', term=term, control=before[term], value=after[term]))
                for name, old in before['passes_ms'].items():
                    new = after['passes_ms'][name]
                    if new > 1.25 * old > 0:
                        flags.append(dict(wire='25% over Off pass', pass_name=name, control=old, value=new))


def rain_slanted_shelter_cost():
    output = ROOT / 'tmp/puddles-wp10/cost'
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, THRUM_WATER_PROOF='rain-slanted-shelter-cost',
               THRUM_WATER_OUTPUT=str(output), THRUM_WATER_RAIN='slanted-shelter',
               THRUM_WATER_QUALITY='high', THRUM_ASSET_STORE=str(output / 'store'), THRUM_REQUIRE_GPU='1')
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', env['THRUM_ASSET_STORE']])
    load = run(['uptime'], capture_output=True, text=True).stdout.strip()
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'proof_gpu::'], env=env)
    take = json.loads((output / 'rain-slanted-shelter-cost.json').read_text())
    take['load'] = [load, run(['uptime'], capture_output=True, text=True).stdout.strip()]
    take['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    storm_cost_pairs(take)
    evidence = RECORDS['rain-slanted-shelter']
    evidence.parent.mkdir(parents=True, exist_ok=True)
    evidence.write_text(json.dumps(take, indent=2, allow_nan=False) + '\n')
    print(f"Recorded rain impacts on the bank at {evidence}")
    return take


def rain_all_cost():
    output = ROOT / 'tmp/puddles-wp7/cost'
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, THRUM_WATER_PROOF='rain-all-cost', THRUM_WATER_OUTPUT=str(output),
               THRUM_ASSET_STORE=str(output / 'store'), THRUM_REQUIRE_GPU='1')
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', env['THRUM_ASSET_STORE']])
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'proof_gpu::'], env=env)
    take = json.loads((output / 'rain-all-cost.json').read_text())
    screen, all_rain = take['arms']
    assert take['target'] == 'mac-metal' and take['extent'] == [2560, 1440]
    assert take['capture'] is False and take['rain_rate_mm_h'] == 10
    assert screen['levels'] == all_rain['levels'] and all(all_rain['levels'])
    assert screen['provider'] and all_rain['provider'] and not screen['mirrors'] and all_rain['mirrors']
    assert screen['disturbance_edit'] == all_rain['disturbance_edit'] == {'rain.walk': 1, 'rain.stone_right': 1}
    assert screen['before_disturbance'] == all_rain['before_disturbance']
    assert [frame['disturbance'] for frame in screen['frames']] == [
        frame['disturbance'] for frame in all_rain['frames']], 'matched submitted disturbance'
    for arm in take['arms']:
        assert {frame['disturbance']['dropped_ticks'] for frame in arm['frames']} == {
            arm['before_disturbance']['dropped_ticks']}, (
            'no missed fine interaction ticks during the timed window')
        arm['summary'] = []
        for tick in (False, True):
            rows = [frame for frame in arm['frames'] if frame['tick_frame'] == tick]
            assert len(rows) >= 5
            submitted = rows
            rows = timed_frames(submitted)
            assert any(row['disturbance']['regions'] > 0 for row in rows), 'visible live disturbance'
            if tick:
                assert any(row['disturbance']['solves'] > 0 for row in rows), 'a submitted fine solve'
            passes = {}
            for key in set().union(*(row['passes_ms'] for row in rows)):
                passes[key.split(': ')[-1]] = statistics.median(
                    row['passes_ms'][key] for row in rows if key in row['passes_ms'])
            assert {'shore film', 'water surface', 'rain bands'} <= set(passes)
            assert ('water mirror filter' in passes) == arm['mirrors']
            arm['summary'].append({'tick_frame': tick, 'passes_ms': passes,
                                   'whole_timed_gpu_ms': statistics.median(row['whole_timed_gpu_ms'] for row in rows),
                                   'gpu_ms': statistics.median(row['gpu_ms'] for row in rows),
                                   'completion_upper_ms': statistics.median(row['completion_upper_ms'] for row in submitted),
                                   'investigations': timestamp_gaps(submitted)})
    take['investigations'] = []
    for before, after in zip(screen['summary'], all_rain['summary'], strict=True):
        for arm, row in [('screen', before), ('mirrors', after)]:
            if max(row['whole_timed_gpu_ms'], row['completion_upper_ms']) > 1000 / 120:
                highest = sorted(row['passes_ms'].items(), key=lambda entry: -entry[1])[:4]
                take['investigations'].append({'tick': row['tick_frame'], 'arm': arm,
                    'whole_timed_gpu_ms': row['whole_timed_gpu_ms'], 'completion_upper_ms': row['completion_upper_ms'],
                    'largest_passes_ms': highest,
                    'wire': '120 Hz interval'})
        if after['whole_timed_gpu_ms'] >= before['whole_timed_gpu_ms'] * 1.25 > 0:
            take['investigations'].append({'tick': after['tick_frame'], 'whole_span': True,
                'screen_ms': before['whole_timed_gpu_ms'], 'mirrors_ms': after['whole_timed_gpu_ms'],
                    'wire': '25% over screen span'})
        for name, old in before['passes_ms'].items():
            new = after['passes_ms'].get(name, 0)
            if new >= old * 1.25 > 0:
                take['investigations'].append({'tick': after['tick_frame'], 'pass': name,
                    'screen_ms': old, 'mirrors_ms': new,
                    'wire': '25% over screen pass'})
    take['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    take['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
    prior = RECORDS['rain-ground']
    take['wp5_recipe_repeat'] = {
        'scope': 'Screen baseline at the WP5 camera, fill, rate and extent, with the same live disturbance as the mirror arm',
        'summary': screen['summary'],
    }
    if prior.exists():
        wp5 = water_review.prior(prior)
        take['wp5_historical'] = {'path': str(prior.relative_to(ROOT)), 'commit': wp5['commit'],
                                 'summary': wp5['arms'][-1]['summary']}
    record = ROOT / '.orchestrate/evidence/PUDDLES/WP7/yard-cost.json'
    record.parent.mkdir(parents=True, exist_ok=True)
    record.write_text(json.dumps(take, indent=2) + '\n')
    return take


def rain_ground_cost():
    output = ROOT / 'tmp/puddles-wp5/cost'
    output.mkdir(parents=True, exist_ok=True)
    store = output / 'store'
    env = dict(os.environ, THRUM_WATER_PROOF='rain-ground-cost',
               THRUM_WATER_OUTPUT=str(output), THRUM_ASSET_STORE=str(store), THRUM_REQUIRE_GPU='1')
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', str(store)])
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'proof_gpu::'], env=env)
    data = json.loads((output / 'rain-ground-cost.json').read_text())
    data['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    data['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
    assert data['extent'] == [2560, 1440] and data['target'] == 'mac-metal'
    assert data['capture'] is False and data['rain_rate_mm_h'] == 10
    control, active = data['arms']
    assert control['provider'] is False and active['provider'] is True
    assert control['levels'] == active['levels'] and any(active['levels']), 'paired soaked water levels'
    assert active['forward_sampled_textures'] == control['forward_sampled_textures'] + 1
    for arm in data['arms']:
        assert 0 < arm['forward_sampled_textures'] <= arm['sampled_texture_limit']
        assert 0 < arm['surface_sampled_textures'] <= arm['sampled_texture_limit']
        arm['summary'] = []
        for tick_frame in (False, True):
            frames = [f for f in arm['frames'] if f['tick_frame'] == tick_frame]
            assert len(frames) >= 5
            submitted = frames
            frames = timed_frames(submitted)
            passes = {}
            for name in set().union(*(frame['passes_ms'] for frame in frames)):
                passes[name.split(': ')[-1]] = statistics.median(
                    frame['passes_ms'][name] for frame in frames if name in frame['passes_ms'])
            assert 'synthetic forward opaque' in passes, sorted(passes)
            assert ('shore film' in passes) == arm['provider']
            arm['summary'].append(dict(tick_frame=tick_frame, passes_ms=passes,
                gpu_ms=statistics.median(f['gpu_ms'] for f in frames),
                completion_upper_ms=statistics.median(f['completion_upper_ms'] for f in submitted),
                investigations=timestamp_gaps(submitted)))
    for row, baseline in zip(active['summary'], control['summary'], strict=True):
        for name in sorted(row['passes_ms'].keys() & baseline['passes_ms'].keys()):
            new = row['passes_ms'][name]
            old = baseline['passes_ms'][name]
            if new >= old * 1.25 > 0:
                observations = []
                for arm in (control, active):
                    samples = [value for frame in arm['frames'] if frame['tick_frame'] == row['tick_frame']
                               for key, value in frame['passes_ms'].items() if key.split(': ')[-1] == name]
                    observations.append({'n': len(samples), 'min_ms': min(samples), 'max_ms': max(samples)})
                row.setdefault('pass_tripwires', {})[name] = {
                    'control_ms': old, 'active_ms': new, 'observations': observations,
                    'changed_work': name in ('synthetic forward opaque', 'water gather'),
                }
                row['investigations'].append(dict(wire='25% over control', pass_name=name))
        for arm in (row, baseline):
            if max(arm['gpu_ms'], arm['completion_upper_ms']) > 1000 / 120:
                largest = max(arm['passes_ms'], key=arm['passes_ms'].get)
                arm['investigations'].append(dict(wire='120 Hz interval', largest_pass=largest))
    prior_path = RECORDS['rain-rings']
    prior = water_review.prior(prior_path)
    data['wp4'] = {'path': str(prior_path.relative_to(ROOT)), 'commit': prior['commit'],
        'yard': prior['arms'][-1]['views'][0]['summary'],
        'comparison': 'WP4 used 50 mm/h and the overhead yard view. WP5 uses 10 mm/h and an eye-height view.'}
    browser = ROOT / '.orchestrate/evidence/PUDDLES/WP5/chrome/run.json'
    if browser.exists():
        chrome = json.loads(browser.read_text())
        if chrome.get('passed'):
            data['chrome'] = {'layout': chrome['ground']['layout'], 'commit': chrome['commit'],
                              'wasm': chrome['wasm'], 'path': str(browser.relative_to(ROOT))}
    evidence = RECORDS['rain-ground']
    evidence.parent.mkdir(parents=True, exist_ok=True)
    evidence.write_text(json.dumps(data, indent=2) + '\n')
    return data


def rain_footfall_cost():
    output = ROOT / 'tmp/puddles-wp8/cost'
    output.mkdir(parents=True, exist_ok=True)
    store = output / 'store'
    env = dict(os.environ, THRUM_WATER_PROOF='rain-footfall-cost',
               THRUM_WATER_OUTPUT=str(output), THRUM_ASSET_STORE=str(store), THRUM_REQUIRE_GPU='1')
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook', '--',
         'cook', 'examples/water/assets', str(store)])
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'proof_gpu::'], env=env)
    data = json.loads((output / 'rain-footfall-cost.json').read_text())
    data['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    data['load'] = run(['uptime'], capture_output=True, text=True).stdout.strip()
    data['host'] = platform.platform()
    wp4_file = RECORDS['rain-rings']
    wp4 = json.loads(wp4_file.read_text())
    data['wp4'] = {'path': str(wp4_file.relative_to(ROOT)), 'commit': wp4['commit'],
                   'rate_mm_h': wp4['rate_mm_h'], 'yard': wp4['arms'][-1]['views'][0]['summary'],
                   'comparison': 'WP4 used 50 mm/h and a stationary overhead camera. The matched '
                                 'WP8 arms use 10 mm/h and the moving marker at eye height.'}
    assert data['target'] == 'mac-metal' and data['extent'] == [2560, 1440]
    assert data['capture'] is False and data['rate_mm_h'] == 10
    arms = {(arm['water'], arm['fine']): arm for arm in data['arms']}
    assert list(arms) == [(False, False), (True, False), (True, True)]
    assert len(arms) == len(data['arms'])
    schedules = [[(frame['elapsed_s'], frame['tick_frame']) for frame in arm['frames']]
                 for arm in arms.values()]
    assert all(schedule == schedules[0] for schedule in schedules)
    for arm in arms.values():
        arm['summary'] = []
        for tick_frame in (False, True):
            frames = [frame for frame in arm['frames'] if frame['tick_frame'] == tick_frame]
            assert len(frames) == 24
            submitted = frames
            frames = timed_frames(submitted)
            assert all((frame['fine'] is not None) == arm['fine'] for frame in frames)
            for frame in frames:
                labels = {name.split(': ')[-1] for name in frame['passes_ms']}
                for label in ('rain bands', 'water gather', 'water surface'):
                    assert (label in labels) == arm['water']
            names = set().union(*(frame['passes_ms'] for frame in frames))
            passes = {name.split(': ')[-1]: statistics.median(
                frame['passes_ms'][name] for frame in frames if name in frame['passes_ms'])
                for name in sorted(names)}
            row = {key: statistics.median(frame[key] for frame in frames) for key in
                   ('gpu_ms', 'completion_upper_ms', 'upload_cpu_ms', 'labelling_cpu_ms')}
            row['completion_upper_ms'] = statistics.median(f['completion_upper_ms'] for f in submitted)
            row.update(tick_frame=tick_frame, passes_ms=passes, investigations=timestamp_gaps(submitted))
            if arm['fine'] and tick_frame:
                assert any(frame['fine']['regions'] > 0 and frame['fine']['solves'] > 0 for frame in frames)
                assert all(frame['fine']['steps'] <= 2 for frame in frames)
                row['fine_regions'] = sorted({frame['fine']['regions'] for frame in frames})
                row['fine_solves'] = sorted({frame['fine']['solves'] for frame in frames})
                row['fine_steps'] = sorted({frame['fine']['steps'] for frame in frames})
            investigations = row['investigations']
            if max(row['gpu_ms'], row['completion_upper_ms']) > 1000 / 120:
                largest = max(passes, key=passes.get)
                investigations.append(dict(wire='120 Hz interval', largest_pass=largest))
            arm['summary'].append(row)
    without_water, base_levels, fine_level = arms.values()
    for candidate, control, comparison in [
        (base_levels, without_water, 'water without the fine level versus water absent'),
        (fine_level, base_levels, 'fine level enabled versus disabled'),
        (fine_level, without_water, 'water with the fine level versus water absent'),
    ]:
        for row, baseline in zip(candidate['summary'], control['summary'], strict=True):
            compare_footfall_cost(row, baseline, comparison, fine=(control is base_levels))
    evidence = RECORDS['rain-footfall']
    evidence.parent.mkdir(parents=True, exist_ok=True)
    evidence.write_text(json.dumps(data, indent=2) + '\n')
    return data


def mirror_pass_medians(frames):
    by_name = {}
    for frame in frames:
        for name, value in frame['passes_ms'].items():
            by_name.setdefault(name.split(': ')[-1], []).append(value)
    return {name: statistics.median(values) for name, values in by_name.items()}


def mirror_cost():
    destination = WORKING / 'WP14'
    destination.mkdir(parents=True, exist_ok=True)
    scratch = ROOT / 'tmp/waters-wp14'
    scratch.mkdir(parents=True, exist_ok=True)
    commit = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    with tempfile.TemporaryDirectory(prefix='cost-', dir=scratch) as directory:
        store = Path(directory) / 'store'
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook',
             '--', 'cook', 'examples/water/assets', str(store)])
        env = dict(os.environ, THRUM_WATER_PROOF='mirror-cost', THRUM_WATER_OUTPUT=directory,
                   THRUM_ASSET_STORE=str(store), THRUM_WATER_RECIPE='portable',
                   THRUM_REQUIRE_GPU='1', THRUM_WATER_COMMIT=commit)
        run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
             '--test', 'it', 'proof_gpu::', '--', '--nocapture'], env=env)
        data = json.loads((Path(directory) / 'mirror-cost.json').read_text())
    assert data['target'] == 'mac-metal' and data['extent'] == [2560, 1440] and not data['capture']
    data['host'] = platform.platform()
    data['load'] = os.getloadavg()
    for view in data['views']:
        prior = view['prior']
        assert prior['optics_enabled'] and not prior['scene_mirror_enabled']
        assert all(arm['camera'] == prior['camera'] for arm in view['arms']), 'cost camera changed between treatments'
        assert all(not frame['active_levels'] for frame in prior['frames'])
        assert all(any(name.endswith(': water gather') for name in frame['passes_ms'])
                   for frame in timed_frames(prior['frames'])), 'reference must draw the screen-space gather'
        prior_passes = mirror_pass_medians(timed_frames(prior['frames']))
        prior.update({
            'commit': commit,
            'treatment': 'Pre-mirror screen-space optics reconstructed on this revision at the same camera',
            'main_opaque_median_ms': prior_passes['synthetic forward opaque'],
            'pass_medians_ms': prior_passes,
        })
        zero_passes = mirror_pass_medians(view['arms'][0]['frames'])
        view['summary'] = []
        view['investigations'] = timestamp_gaps(prior['frames'], arm='prior')
        for arm in view['arms']:
            frames = arm['frames']
            view['investigations'].extend(timestamp_gaps(frames, arm=arm['count']))
            frames = timed_frames(frames)
            expected = arm['count']
            actual = {len(frame['active_levels']) for frame in frames}
            assert all(sorted(frame['active_levels']) == sorted(view['levels'][:expected]) for frame in frames), (
                f'{view["name"]}: mismatched active water levels with count {expected}'
            )
            pass_medians = mirror_pass_medians(frames)
            by_phase = {}
            for name, advances in [('tick', True), ('repeat', False)]:
                phase = [frame for frame in frames if frame['tick_frame'] == advances]
                assert phase, f'missing {name} work'
                by_phase[name] = {'frames': len(phase),
                                  'total_median_ms': statistics.median(frame['gpu_ms'] for frame in phase)}
            summary = {
                'samples_by_phase': by_phase,
                'pass_medians_ms': pass_medians,
                'requested_count': expected, 'active_counts': sorted(actual),
                'main_opaque_median_ms': statistics.median(frame['passes_ms']['synthetic forward opaque'] for frame in frames),
                'secondary_opaque_median_ms': statistics.median(
                    sum(value for name, value in frame['passes_ms'].items() if 'secondary view opaque' in name)
                    for frame in frames),
                'filter_median_ms': statistics.median(
                    sum(value for name, value in frame['passes_ms'].items() if name.endswith('water mirror filter'))
                    for frame in frames),
                'total_median_ms': statistics.median(frame['gpu_ms'] for frame in frames),
            }
            assert all(
                sum('secondary view opaque' in name for name in frame['passes_ms'])
                == len(frame['active_levels']) for frame in frames
            ), 'secondary draw timings do not match the live requests'
            view['summary'].append(summary)
            assert actual == {expected}, f'{view["name"]}: expected {expected} live mirror views, observed {actual}'
            for name, reading in pass_medians.items():
                previous_ms = prior_passes.get(name, 0)
                if previous_ms > 0 and reading >= 1.25 * previous_ms:
                    view['investigations'].append({
                        'tripwire': 'pass cost at least 25% above the prior view',
                        'pass': name, 'arm': expected, 'previous_ms': previous_ms,
                        'current_ms': reading, 'zero_view_ms': zero_passes.get(name),
                    })
            if summary['total_median_ms'] > 1000 / 120:
                view['investigations'].append({
                    'tripwire': '120 Hz interval', 'arm': expected,
                    'main_opaque_ms': summary['main_opaque_median_ms'],
                    'secondary_opaque_ms': summary['secondary_opaque_median_ms'],
                    'mirror_filter_ms': summary['filter_median_ms'],
                    'five_largest_passes_ms': sorted(pass_medians.items(), key=lambda row: -row[1])[:5],
                })
        _, one, two = view['summary']
        for field in ('secondary_opaque_median_ms', 'filter_median_ms'):
            if two[field] > 2.0 * one[field]:
                view['investigations'].append({
                    'tripwire': 'higher than double the cost for two viewports at the same extent',
                    'measure': field, 'one_view_ms': one[field], 'two_view_ms': two[field],
                })
    path = destination / f'mirror-cost-{commit[:12]}.json'
    path.write_text(json.dumps(data, indent=2) + '\n')
    return data


PRESETS = ['low', 'medium', 'high', 'ultra']


def preset_rows(record):
    """One row per recipe and phase: the whole frame beside the water-absent run, by pass."""
    rows = {}
    for device, pair in record['recipes'].items():
        if 'phases' not in pair:
            rows[device] = {'unqualified': pair.get('unqualified')}
            continue
        rows[device] = {}
        for phase, label in (('step', 'tick frames'), ('repeat', 'repeat frames')):
            wet, absent = (pair['phases'][arm][phase] for arm in ('full', 'absent'))
            water_passes = {name: ms for name, ms in wet['passes_ms'].items()
                            if name not in absent['passes_ms']}
            span = wet['gpu_span_ms']
            rows[device][label] = {
                'gpu_span_ms': span,
                'water_absent_gpu_span_ms': absent['gpu_span_ms'],
                'gpu_pass_sum_ms': wet['gpu_ms'],
                'water_absent_gpu_pass_sum_ms': absent['gpu_ms'],
                'completion_upper_ms': wet['completion_upper_ms'],
                'water_absent_completion_upper_ms': absent['completion_upper_ms'],
                'water_passes_ms': dict(sorted(water_passes.items(), key=lambda pair: -pair[1])),
                'all_passes_ms': wet['passes_ms'],
                'beside_display_8_33_ms': None if span is None else span - 1000 / 120,
                'beside_floor_33_3_ms': None if span is None else span - 1000 / 30,
                'inside_display': None if span is None else span <= 1000 / 120,
                'inside_floor': None if span is None else span <= 1000 / 30,
            }
    return rows


def measure_showcase_quality():
    """WP36.5: the paired Showcase-extent Gale chase at each preset on both Mac recipes."""
    summary = {'presets': {}, 'targets_ms': {'display_120hz': 1000 / 120, 'floor_30fps': 1000 / 30},
               'note': ('Taken under the gpu lock while other builders work, with the machine loaded. '
                        'Review flagged rows against the paired measurement.')}
    failures = {}
    for preset in PRESETS:
        record, path, incomplete = measure_showcase_gale(preset)
        if incomplete:
            failures[preset] = incomplete
        investigations = []
        for device, pair in record['recipes'].items():
            for item in pair.get('investigations', []):
                investigations.append(dict(item, recipe=device))
            for phase in ('step', 'repeat'):
                if 'phases' not in pair:
                    continue
                wet = pair['phases']['full'][phase]
                if over := gale_over_budget(wet, 30):
                    hot = sorted(wet['passes_ms'].items(), key=lambda row: -row[1])[:5]
                    investigations.append({
                        'tripwire': 'the 33.3 ms floor', 'recipe': device, 'phase': phase, 'over': over,
                        'largest_passes_ms': dict(hot),
                        'water_absent_gpu_ms': pair['phases']['absent'][phase]['gpu_ms'],
                    })
        summary['presets'][preset] = {
            'record': str(path.relative_to(ROOT)), 'commit': record['commit'], 'take': record,
            'load_before': record['load_before'], 'load_after': record['load_after'],
            'recipes': preset_rows(record), 'investigations': investigations,
        }
    summary['commit'] = run(['git', 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip()
    path = WORKING / 'WP36' / f'gale-quality-{summary["commit"][:12]}.json'
    path.write_text(json.dumps(summary, indent=2) + '\n')
    for preset, entry in summary['presets'].items():
        for device, phases in entry['recipes'].items():
            for label, row in phases.items():
                if isinstance(row, dict) and 'gpu_span_ms' in row:
                    def ms(field):
                        value = row[field]
                        return ' n/a ' if value is None else f'{value:5.2f}'
                    print(f"{preset:7} {device:10} {label:13} span {ms('gpu_span_ms')} ms "
                          f"(absent {ms('water_absent_gpu_span_ms')}) sum {ms('gpu_pass_sum_ms')} "
                          f"completion upper {ms('completion_upper_ms')} ms")
    if failures:
        raise SystemExit(f'Unqualified preset records at {path.relative_to(ROOT)}: {failures}')
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['record', 'check', 'running'])
    parser.add_argument('--scene', choices=list(RECORDS), required=True)
    parser.add_argument('--arm', choices=['open-water'])
    parser.add_argument('--extent', choices=['showcase'])
    parser.add_argument('--recipes', action='store_true')
    parser.add_argument('--quality', choices=['all'])
    args = parser.parse_args()
    if args.action == 'check':
        options = {key: value for key, value in vars(args).items() if key != 'action'}
        try:
            water_review.check(ROOT, WORKING / 'cost' / args.scene, options,
                               lambda: dispatch(args, parser))
        except ValueError as error:
            raise SystemExit(str(error)) from error
    else:
        dispatch(args, parser)


def dispatch(args, parser):
    if args.quality:
        if (args.scene, args.extent, args.recipes, args.arm) != ('gale', 'showcase', True, None) or args.action == 'running':
            parser.error('--quality all takes the paired Showcase Gale record at each preset')
        return measure_showcase_quality()
    if args.extent or args.recipes:
        if (args.scene, args.extent, args.recipes, args.arm) != ('gale', 'showcase', True, None) or args.action == 'running':
            parser.error('--extent showcase --recipes selects the paired Gale record')
        return measure_showcase_gale()
    if args.arm and args.action != 'running':
        parser.error('--arm is only available for a running proof')
    if args.action == 'running':
        if args.scene != 'surf':
            parser.error('running is only available for surf')
        measure_surf_running(args.arm)
        return
    if args.scene == 'wake':
        return measure_wake()
    if args.scene == 'gale':
        return measure_gale(args.action)
    if args.scene == 'foam':
        return measure_foam()
    if args.scene == 'mirror':
        return mirror_cost()
    if args.scene == 'optics':
        return measure_optics(args.action)
    if args.scene == 'under-light':
        return measure_under_light()
    if args.scene == 'shallow-beams':
        return measure_shallow_beams()
    if args.scene == 'under':
        return measure_dive(args.action)
    if args.scene == 'surf':
        return measure_surf()
    if args.scene == 'rain-moving-boat':
        return rain_moving_boat_cost()
    if args.scene == 'rain-slanted-shelter':
        return rain_slanted_shelter_cost()
    if args.scene == 'rain-all':
        return rain_all_cost()
    if args.scene == 'rain-ground':
        return rain_ground_cost()
    if args.scene == 'rain-footfall':
        return rain_footfall_cost()
    if args.scene == 'rain-rings':
        return rain_rings_cost(args.action)
    if args.scene == 'rain-puddles':
        return rain_yard_cost(args.action)
    record = RECORDS[args.scene]
    data = measure(args.scene)
    validate(data, args.scene)
    if args.scene in ('channel', 'river', 'river-calm', 'river-all', 'fall'):
        record = Path(os.environ.get('THRUM_WATER_OUTPUT', record))
        if record.is_dir():
            record /= f'{args.scene}-cost.json'
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_text(json.dumps(data, indent=2) + '\n')
    elif args.action == 'record':
        record = WORKING / f'{args.scene}-cost.json'
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_text(json.dumps(data, indent=2) + '\n')
    else:
        validate(water_review.prior(record), args.scene)
    return data


if __name__ == '__main__':
    main()
