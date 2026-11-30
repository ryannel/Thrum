"""Account for capture-off V1 runs and verify their compact offline baseline."""

import argparse
from collections import Counter, defaultdict
from copy import deepcopy
import csv
from datetime import datetime
import json
import math
from pathlib import Path
import re
import sys

import run_v1_showcase as showcase
from showcase_cost_capture import OUTPUT, PANEL, ROOT, ROUTES, ROWS, chrome_route_presents
from showcase_frames import read_flushed_rows

FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/baseline.json'
FIRST_FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/first.json'
# WP2's trial draws the 16 m cascade once. Its three shifted outlines leave
# the graph and the 4 m and 8 m cascades keep their four drawings.
REMOVED_OUTLINES = frozenset(f'synthetic Sun cascade 2 outline {sample}' for sample in (1, 2, 3))
KEPT_OUTLINES = frozenset(f'synthetic Sun cascade {cascade} outline {sample}'
                          for cascade in (0, 1) for sample in (1, 2, 3))
SECOND_FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/second.json'
HORIZON_DECISION_FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/horizon-decision.json'
# WP3's trial keeps an unchanged Sun horizon height layer in the target. Its
# pass then reports a skip, and the air shadow heights pass reads the kept layer.
HORIZON = 'synthetic Sun horizon heights'
AIR_HEIGHTS = 'synthetic Sun air shadow heights'
SECOND_COMPARED = ('horizon heights', 'air shadow heights', 'Sun shadow products', 'forward opaque (shared)',
                   'GPU span', 'present interval', 'scene encode and submit', 'mapping and upload')
BUILDS = ('parent', 'candidate')
PAIR_ARMS = [(round_number, build, arm) for round_number in (1, 2)
             for build in BUILDS for arm in ('control', 'detailed')]
# Measures compared per row. Each is a (source, key, statistic) path into a take summary.
COMPARED = ('removed outline work', 'Sun shadow products', 'forward opaque (shared)', 'GPU span',
            'present interval', 'scene encode and submit')
UNMEASURED_VALLEY = {'camera culling stats', 'contribution upload',
                     'timestamp query resolve/readback'}
# The shipped valley and exit use the graph's atmosphere charts without a
# sky overlay contribution. These stages remain declared when cached.
SHIPPING_ATMOSPHERE = frozenset({
    'atmosphere transmittance', 'atmosphere multiple scattering', 'atmosphere ground irradiance',
    'atmosphere sky view', 'atmosphere diffuse irradiance', 'atmosphere aerial perspective',
    'atmosphere DFG integration', *(f'atmosphere reflection mip {mip}' for mip in range(7)),
})
NATIVE_INTERVAL = re.compile(r'Timed\(\[([0-9.]+), ([0-9.]+)\]\)')
ARMS = [(round_number, arm) for round_number in (1, 2) for arm in ('control', 'detailed')]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def read(path):
    return json.loads(path.read_text())


def distribution(values):
    ordered = sorted(values)
    if not ordered:
        return {'n': 0}
    count = len(ordered)
    return {'n': count, 'p50': ordered[math.ceil(count / 2) - 1],
            'p95': ordered[math.ceil(count * .95) - 1], 'max': ordered[-1]}


def csv_dict(path):
    with path.open() as stream:
        return list(csv.DictReader(stream, delimiter='\t'))


def histogram(values):
    return [{'value': key, 'count': count} for key, count in sorted(Counter(values).items())]


def window(route):
    first = route['origin_tick']
    return first, first + route['keys'][-1]['tick']


def mac_route_refreshes(folder, callbacks, route_frames):
    live = [row for row in callbacks if route_frames[0]['sequence'] <= row['sequence'] <= route_frames[-1]['sequence']]
    require(live, 'Missing Mac display callbacks for the authored route')
    intervals = [(float(row['target_media_seconds']), row['place']) for row in csv_dict(folder / 'refresh-account.tsv')
                 if live[0]['target'] - 1e-8 <= float(row['target_media_seconds']) <= live[-1]['target'] + 1e-8]
    require(intervals, 'Missing Mac refresh opportunity account')
    return live, intervals


def normal_refreshes(intervals):
    return [(target, place) for (previous, _), (target, place) in zip(intervals, intervals[1:])
            if abs(target - previous - 1 / 120) < .0005]


def mac_inputs(folder, recipe, first, last):
    frames = read_flushed_rows(folder / 'frames.jsonl')
    callbacks = read_flushed_rows(folder / 'display.jsonl')
    display = read_flushed_rows(folder / 'display/frames.jsonl')
    prepared = read(folder / 'prepared.json')
    content = read(folder / 'drawn.json')
    rate = read(folder / 'requested-frame-rate.json')
    require(rate == {'fixed': True, 'forced': True, 'preferred_hz': 120}, 'Mac request was not forced 120 Hz')
    require(not list(folder.rglob('*.png')), 'Mac image capture was active')
    presents = [row for row in frames if row['presented']]
    require(presents[0]['world_tick'] < first < last < presents[-1]['world_tick'],
            'Mac presents must bracket both authored route endpoints')
    route_frames = [row for row in frames if first <= row['world_tick'] <= last]
    source_rows = {row['submission']: row for row in frames if row['presented']}
    require(all(row['backing_extent'] == PANEL and row['output_extent'] == OUTPUT and
                row['output_scale'] == 67 and row['output_scale_forced']
                for row in presents), 'Mac presented a different output or panel')
    history = {row['sequence']: row['world_tick'] for row in frames}
    live, intervals = mac_route_refreshes(folder, callbacks, route_frames)
    opportunities = [(row['media'] * 1_000, history.get(row['sequence']), row['sequence']) for row in live]
    active_display = [row for row in display if row.get('presented')]
    edr = recipe == 'mac-apple'
    require(active_display and all((row['format'].startswith('Rgba16Float') if edr
                                    else row['format'].startswith(('Bgra8', 'Rgba8')))
                                   and row['headroom'] == (2 if edr else 1)
                                   for row in active_display), 'Mac display format or headroom changed')
    states = [row['governor'] for row in route_frames]
    governed = states[0]['state'] is not None
    require(all((state['state'] is not None) == governed for state in states),
            'Mac governor selection changed within the route')
    selection = {'recipe': prepared['recipe'].removeprefix('Ok(').removesuffix(')'),
                 'reconstruction': prepared['reconstruction'], 'display': 'Edr' if edr else 'Sdr',
                 'governor': governed, 'culling': prepared['culling']}
    metadata = {
        'selection': selection, 'adapter': prepared['adapter'], 'registry_digest': prepared['registry_digest'],
        'cooked_root': content['cooked_root'], 'cooked_generation': content['generation'],
        'device_generation': content['device_generation'], 'output_extent': OUTPUT, 'canvas_extent': None,
        'backing_extent': PANEL, 'output_scale': 67, 'forced_rate': rate,
        'run_ticks': [frames[0]['world_tick'], frames[-1]['world_tick']],
        'warmup_presents': sum(row['world_tick'] < first for row in presents),
        'post_route_presents': sum(row['world_tick'] > last for row in presents),
        'startup_proxy': {'scope': 'first display callback to first present',
                          'elapsed_ms': (presents[0]['present_media'] - callbacks[0]['dispatched']) * 1_000},
        'pre_post_present_ticks': [presents[0]['world_tick'], presents[-1]['world_tick']],
        'shell_timing_requested': states[-1]['shell_timing_requested'],
        'effective_scene_timing': states[-1]['effective_scene_timing'],
        'timing_batches': states[-1]['timing_batches'] - states[0]['timing_batches'],
        'batch_refusals': states[-1]['timing_batch_refusals'] - states[0]['timing_batch_refusals'],
        'refresh_outcomes': dict(Counter(place for _, place in intervals)),
        'normal_refresh_outcomes': dict(Counter(place for _, place in normal_refreshes(intervals))),
        'thermal': sorted({state['platform_thermal'] for state in states}),
        'pending_frames': histogram(state['pending_frames'] for state in states),
        'capture': 'off',
    }
    route_presents = [row for row in presents if first <= row['world_tick'] <= last]
    workload = []
    for row in route_presents:
        state = row['governor']['state']
        scale = state['scale'] if state else 100
        workload.append((tuple((axis * scale + 50) // 100 for axis in row['output_extent']),
                         state['tier'] if state else 0))
    by_submission = {}
    for delivery in frames:
        for sample in delivery['governor']['samples']:
            if first <= sample['tick'] <= last:
                source = source_rows.get(sample['submission'])
                if source and sample['presented']:
                    state = source['governor']['state']
                    expected_extent = [(axis * (state['scale'] if state else 100) + 50) // 100
                                       for axis in source['output_extent']]
                    require(sample['render_extent'] == expected_extent and
                            (sample['quality'] or {}).get('tier') == (state or {}).get('tier'),
                            'Mac submitted extent or tier differs from its live receipt')
                    finish = delivery['work'][-1][2]
                    start = source['work'][0][1]
                    sample['envelope_ms'] = (finish - start) * 1_000
                    sample['callback_or_sequence'] = source['sequence']
                    sample['completion_callback_or_sequence'] = delivery['sequence']
                    by_submission[sample['submission']] = sample
    host_cpu = defaultdict(list)
    for row in route_frames:
        host_cpu['worker'].append(row['wall_ms'])
        for stage, start, finish in row['work']:
            host_cpu[stage].append((finish - start) * 1_000)
    present_sources = [(row['present_media'] * 1_000, row['submission'], row['world_tick'], row['sequence'])
                       for row in presents]
    return metadata, workload, list(by_submission.values()), host_cpu, opportunities, present_sources, intervals


def chrome_inputs(folder, first, last):
    runtime = read(folder / 'browser/runtime.json')
    manifest = read(folder / 'browser/manifest.json')
    callbacks = runtime['opportunities']
    active = [row for row in callbacks if first <= row['tick'] <= last]
    presents = chrome_route_presents(runtime)
    require(runtime['complete'] and manifest['control'] == 'off' and manifest['observer_only'] and
            not manifest['records'] and not manifest['encoded_bytes'] and
            callbacks[0]['tick'] <= first < last < callbacks[-1]['tick'] and
            presents[0]['tick'] <= first < last < presents[-1]['tick'],
            'Chrome did not complete the authored capture-off route')
    require(runtime['canvas_extent'] == OUTPUT and runtime['final_report']['extent'] == OUTPUT and
            all(row['cost']['output_extent'] == OUTPUT for row in active), 'Chrome canvas or output differs')
    require(runtime['initial_report']['generation'] == runtime['final_report']['generation'],
            'Chrome device changed during the route')
    require(runtime['effective_route'] == read(folder / 'route.json'), 'Chrome modified the admitted route')
    gpu = manifest['gpu']['gpu']
    require(gpu['featureStatus']['webgpu'] == 'enabled' and
            'Apple M3 Max' in json.dumps(gpu['devices']) and
            'Metal' in json.dumps(gpu['devices']), 'Chrome used a different WebGPU adapter')
    state = active[-1]['cost']
    content = runtime['exit_cooked']
    metadata = {
        'selection': runtime['exit_selections'], 'adapter': gpu['devices'][0]['deviceString'],
        'wgpu_adapter': state['adapter'],
        'registry_digest': state['registry_digest'], 'cooked_root': content['cooked_root'],
        'cooked_generation': content['drawn'], 'device_generation': runtime['final_report']['generation'],
        'output_extent': state['output_extent'], 'canvas_extent': runtime['canvas_extent'],
        'backing_extent': runtime['canvas_extent'], 'output_scale': 100, 'forced_rate': None,
        'run_ticks': [callbacks[0]['tick'], callbacks[-1]['tick']],
        'warmup_presents': sum(row['tick'] < first for row in presents),
        'post_route_presents': sum(row['tick'] > last for row in presents),
        'pre_post_present_ticks': [presents[0]['tick'], presents[-1]['tick']],
        'shell_timing_requested': state['shell_timing_requested'],
        'effective_scene_timing': state['effective_scene_timing'],
        'timing_batches': state['timing_batches'] - active[0]['cost']['timing_batches'],
        'batch_refusals': state['timing_batch_refusals'] - active[0]['cost']['timing_batch_refusals'],
        'queue_timestamp_period_ns': state['timestamp_period_ns'],
        'pending_frames': histogram(row['cost']['pending_frames'] for row in active),
        'capture': 'off', 'instantiated_wasm_sha256': manifest['instantiated_wasm_sha256'],
        'startup_proxy': runtime.get('startup_proxy'),
    }
    route_presents = [row for row in presents if first <= row['tick'] <= last]
    workload = [(tuple(row['cost']['render_extent']), row['cost']['tier']) for row in route_presents]
    by_submission = {row['cost']['submission']: row for row in presents}
    samples = []
    for sample in runtime.get('exit_frames', []):
        if sample['presented'] and first <= sample['tick'] <= last:
            source = by_submission.get(sample['submission'])
            if source is None:
                continue
            require(sample['render_extent'] == source['cost']['render_extent'] and
                    sample['tier'] == source['cost']['tier'], 'Chrome submitted extent or tier differs from its live receipt')
            finish = callbacks[sample['completed_callback']]['returned_ms']
            sample['envelope_ms'] = finish - source['requested_ms']
            sample['callback_or_sequence'] = source['ordinal']
            sample['completion_callback_or_sequence'] = sample['completed_callback']
            samples.append(sample)
    host_cpu = defaultdict(list)
    for row in active:
        host_cpu['page frame call'].append(row['returned_ms'] - row['requested_ms'])
        host_cpu['post-frame observer and drain'].append(row['drain_finished_ms'] - row['returned_ms'])
        for stage, ms in zip(('acquire', 'surface encode and submit', 'present', 'post-submit completion polling'),
                             row['cost']['cpu'] or (), strict=False):
            if ms is not None:
                host_cpu[stage].append(ms)
    opportunities = [(row['raf_ms'], row['tick'], row['ordinal']) for row in active]
    present_sources = [(row['raf_ms'], row['cost']['submission'], row['tick'], row['ordinal']) for row in presents]
    return metadata, workload, samples, host_cpu, opportunities, present_sources, []


def intervals(opportunities):
    differences = [(right[0] - left[0], right[1], right[2]) for left, right in zip(opportunities, opportunities[1:])]
    require(differences and all(row[0] > 0 for row in differences), 'Nonmonotonic or absent clock intervals')
    worst = max(differences, key=lambda row: row[0])
    return {'ms': distribution(row[0] for row in differences), 'worst_tick': worst[1],
            'worst_callback_or_sequence': worst[2],
            'cause': 'Unresolved from cadence alone. Join raw callback, slot and CPU stage records by sequence.'}


def normalized(sample, *, legacy_atmosphere=False):
    passes = sample['gpu_pass_ns']
    skips = sample['gpu_not_run']
    if legacy_atmosphere and passes is not None:
        # The retained WP1 releases reported effect skips only. Recover omitted
        # skips in completed batches from the authored routes' declared graph.
        skips = sorted(set(skips) | SHIPPING_ATMOSPHERE.difference(passes))
    native = sample.get('native_segment')
    segment = None
    if native:
        match = NATIVE_INTERVAL.fullmatch(native['outcome'])
        segment = {'pass': native['pass'],
                   'ns': (float(match[2]) - float(match[1])) * 1e9 if match else None}
    return {
        'submission': sample['submission'], 'tick': sample['tick'], 'alpha': sample['alpha'],
        'callback': sample['callback_or_sequence'], 'completion_callback': sample['completion_callback_or_sequence'],
        'source_passes_ns': passes, 'native_pass': segment, 'source_skips': skips,
        'timed_order': sample['gpu_pass_order'], 'span_ns': sample['gpu_span_ns'],
        'envelope_ms': sample['envelope_ms'], 'extent': sample['render_extent'],
        'tier': sample.get('tier', (sample.get('quality') or {}).get('tier', 0)),
        'timing_fault': sample['timing_fault'], 'upload_bytes': sample['upload_bytes'],
        'chart_position': sample.get('chart_position', (sample.get('quality') or {}).get('chart_position')),
        'chart_update': sample.get('chart_update', (sample.get('quality') or {}).get('chart_update')),
        'culling_counts': sample['culling_counts'],
        'cpu_ns': {stage: sample[field] for stage, field in (
            ('simulation', 'tick_cpu_ns'), ('extract and draw preparation', 'extract_cpu_ns'),
            ('mapping and upload', 'upload_cpu_ns'), ('scene encode and submit', 'encode_cpu_ns'))},
    }


def feature(name):
    text = name.lower()
    if 'sun' in text or 'caster' in text:
        return 'Sun shadow products'
    if text == 'atmosphere dfg integration' or text.startswith('atmosphere reflection') or any(
            word in text for word in ('chart', 'sky view', 'irradiance', 'transmittance', 'scattering')):
        return 'atmosphere charts and reflection'
    if 'aerial' in text:
        return 'aerial perspective'
    if 'stars' in text:
        return 'stars'
    if 'cull' in text or 'camera visibility' in text:
        return 'camera visibility'
    if 'cluster' in text:
        return 'local lights'
    if 'contribution' in text:
        return 'cooked contribution'
    if 'forward' in text:
        return 'forward opaque (shared)'
    if any(word in text for word in ('temporal', 'reconstruct', 'taau', 'metalfx')):
        return 'reconstruction'
    if any(word in text for word in ('tone', 'output', 'present', 'exposure')):
        return 'output and exposure'
    return 'other transfer and frame work'


def pass_account(samples, precision):
    """Aggregate independently clocked pass durations; retain unresolved shared envelopes."""
    counted = defaultdict(Counter)
    values = defaultdict(list)
    grouped = defaultdict(list)
    span_samples = []
    envelopes = []
    for sample in samples:
        passes = sample['source_passes_ns']
        if passes is None:
            continue
        envelopes.append(sample['envelope_ms'])
        if sample['span_ns'] is not None:
            span_samples.append(sample)
        measured = defaultdict(float)
        for name in sample['source_skips']:
            counted[name]['skipped'] += 1
        work = dict(passes)
        if native := sample['native_pass']:
            work[native['pass']] = native['ns']
        for name, ns in work.items():
            if ns is None:
                counted[name]['unmeasured'] += 1
                continue
            counted[name]['timed'] += 1
            if ns == 0:
                counted[name]['zero_at_resolution'] += 1
            values[name].append(ns / 1e6)
            measured[feature(name)] += ns / 1e6
        for group, value in measured.items():
            grouped[group].append(value)
    batch_count = len(envelopes)
    uncertainty = {'group': 'frame preparation through receipt delivery',
                   'upper_ms': max(envelopes, default=0), 'envelope_ms': distribution(envelopes),
                   'unresolved': 'Entire envelope is shared with measured and overlapping work. '
                                 'It includes host dispatch and readback notification.'}
    accounts = {}
    for name, counts in sorted(counted.items()):
        accounts[name] = {'executed': counts['timed'] + counts['unmeasured'],
                          'timed': counts['timed'], 'unmeasured': counts['unmeasured'],
                          'skipped': counts['skipped'], 'absent': batch_count - sum(
                              counts[key] for key in ('timed', 'unmeasured', 'skipped')),
                          'zero_at_resolution': counts['zero_at_resolution'],
                          'executions_per_reported_batch': (counts['timed'] + counts['unmeasured']) / batch_count,
                          'measurements_ms': distribution(values[name])}
        if counts['unmeasured']:
            accounts[name]['bound'] = uncertainty['group']
        if counts['zero_at_resolution']:
            accounts[name]['zero_bound_ns'] = precision
    worst = max(span_samples, key=lambda sample: sample['span_ns'], default=None)
    feature_ms = {key: distribution(values + [0] * (batch_count - len(values)))
                  for key, values in sorted(grouped.items())}
    return {
        'batches_in_samples': batch_count, 'missing_batches_in_samples': len(samples) - batch_count,
        'pass': accounts, 'feature_ms': feature_ms,
        'unmeasured_group': uncertainty,
        'gpu_span_ms': distribution(sample['span_ns'] / 1e6 for sample in span_samples),
        'worst_gpu_span_sample': {key: worst[key] for key in ('submission', 'tick', 'alpha', 'callback',
                                                           'completion_callback')} if worst else None,
        'span_endpoints': [list(pair) for pair in sorted(
            {(sample['timed_order'][0], sample['timed_order'][-1]) for sample in span_samples})],
        'gap': 'Unresolved. The retained receipt contains durations and a span; durations can overlap.',
    }


def take(folder, recipe, scene, arm, *, held=False, legacy_atmosphere=False, link_presents=False):
    route = read(folder / 'route.json' if held else ROUTES[scene])
    first, last = window(route)
    args = chrome_inputs(folder, first, last) if recipe == 'chrome' else mac_inputs(folder, recipe, first, last)
    meta, workload, raw_samples, cpu, callbacks, present_sources, refreshes = args
    presents = [(ms, tick, sequence) for ms, _, tick, sequence in present_sources if first <= tick <= last]
    launch = read(folder / 'launch.json')
    load = read(folder / 'host-load.json')
    meta.update(detailed_records=len(raw_samples), route_ticks=[first, last], presented_submissions=len(presents),
                route_sha256=launch['authored_route_sha256'], observed_start=load['start'],
                observed_end=load['end'])
    require(launch['route'] == scene and launch['row'] == recipe and launch['arm'] == arm,
            f'{folder.name}: receipt differs from the requested launch')
    require([(first, last), (route['cooked_root'], route['cooked_generation'])] ==
            [tuple(meta['route_ticks']), (meta['cooked_root'], meta['cooked_generation'])], 'Cooked identity drift')
    require(bool(raw_samples) == (arm in ('detailed', 'fixed')), f'{folder.name}: wrong detailed record count')
    samples = sorted((normalized(sample, legacy_atmosphere=legacy_atmosphere) for sample in raw_samples),
                     key=lambda row: row['submission'])
    actual_precision = 0
    if recipe == 'chrome':
        for sample in samples:
            for value in (sample['source_passes_ns'] or {}).values():
                if value is not None:
                    actual_precision = math.gcd(actual_precision, round(value))
        require(not samples or actual_precision > 0, 'Chrome has no resolved GPU clock samples')
    meta['gpu_timestamp_quantum_ns'] = actual_precision or None
    for sample in samples:
        for key, ns in sample['cpu_ns'].items():
            cpu[key].append(ns / 1e6)
    coverage = pass_account(samples, meta['gpu_timestamp_quantum_ns'])
    if samples:
        coverage['chart_refresh_starts_in_samples'] = sum(
            sample['chart_position'] is not None and sample['chart_position'][1] == 0
            for sample in samples)
        coverage['missing_present_samples'] = len(presents) - len(samples)
        require(coverage['missing_present_samples'] >= 0, 'More detailed samples than presents')
        require(coverage['batches_in_samples'] > 0, 'No timed presented submissions')
    measured = {'meta': meta, 'workload': histogram(workload), 'callbacks': intervals(callbacks),
                'present_intervals': intervals(presents), 'cpu_ms': {key: distribution(value) for key, value in cpu.items()},
                'coverage': coverage,
                'workload_transitions': sum(a != b for a, b in zip(workload, workload[1:])),
                'culling_counts': [distribution(sample['culling_counts'][i] for sample in samples
                                                if sample['culling_counts'] is not None) for i in range(3)],
                'upload_bytes': distribution(sample['upload_bytes'] for sample in samples),
                'host_load': load}
    if link_presents:
        measured.update(present_sources=present_sources, route_refreshes=refreshes)
    return measured, samples


def token(receipt, samples):
    usable = [sample for sample in samples if sample['source_passes_ns']]
    chosen = []
    if usable:
        indexes = {0, len(usable) // 2, len(usable) - 1}
        chosen = [usable[index] for index in sorted(indexes)]
    meta = receipt['meta']
    return {key: receipt[key] for key in ('meta', 'workload', 'callbacks', 'present_intervals')} | {
        'samples': chosen, 'compact_account': pass_account(chosen, meta['gpu_timestamp_quantum_ns']),
    }


def account(session, fixture, *, legacy_atmosphere=False):
    identity = read(session / 'session.json')
    compiled = {'session': session.name, 'identity': identity, 'rows': {}}
    compact = {'stage': 'baseline', 'session': session.name, 'builds': identity['source'], 'rows': {}}
    for recipe, scene in ROWS:
        row = f'{recipe}/{scene}'
        takes = {}
        reduced = {}
        for round_number, arm in ARMS:
            name = f'{round_number}-{recipe}-{scene}-{arm}'
            record, samples = take(session / name, recipe, scene, arm, legacy_atmosphere=legacy_atmosphere)
            takes[f'{round_number}-{arm}'] = record
            reduced[f'{round_number}-{arm}'] = token(record, samples)
        compiled['rows'][row] = takes
        compact['rows'][row] = reduced
    verify(compact)
    showcase.write_json(session / 'account.json', compiled)
    fixture.parent.mkdir(parents=True, exist_ok=True)
    showcase.write_json(fixture, compact)


def check_sample(sample, first, last, entry):
    require(first <= sample['tick'] <= last and sample['submission'] > 0 and
            sample['callback'] <= sample['completion_callback'],
            f'{entry}: sample belongs to another route or queue clock')
    source = sample['source_passes_ns']
    require(isinstance(source, dict) and source and sample['span_ns'] is not None and
            math.isfinite(sample['span_ns']) and sample['span_ns'] > 0 and sample['envelope_ms'] > 0,
            f'{entry}: missing timed route sample')
    skips = set(sample['source_skips'])
    require(len(sample['timed_order']) == len(set(sample['timed_order'])) and
            set(sample['timed_order']) == {name for name, ns in source.items() if ns is not None} and
            all(ns is None or (math.isfinite(ns) and ns >= 0) for ns in source.values()) and
            len(skips) == len(sample['source_skips']) and skips.isdisjoint(source),
            f'{entry}: inconsistent source execution states')
    require(all(name in skips or source.get(name) is not None for name in SHIPPING_ATMOSPHERE),
            f'{entry}: a declared atmosphere stage lacks an execution or skip')


def check_arm(run, recipe, scene, arm, builds, selection):
    meta = run['meta']
    entry = f'{recipe}/{scene}/{arm}'
    route = read(ROUTES[scene])
    first, last = window(route)
    require(meta['selection'] == selection and 'Apple M3 Max' in meta['adapter'] and
            meta['cooked_root'] == route['cooked_root'] and meta['cooked_generation'] == route['cooked_generation']
            and meta['route_sha256'] == showcase.sha256(ROUTES[scene]) and meta['device_generation'] == 1,
            f'{entry}: resolved workload/route identity differs')
    require(meta['route_ticks'] == [first, last] and meta['run_ticks'][0] <= first < last < meta['run_ticks'][1] and
            meta['pre_post_present_ticks'][0] <= first < last < meta['pre_post_present_ticks'][1],
            f'{entry}: incomplete authored route')
    web = recipe == 'chrome'
    require(meta['output_extent'] == OUTPUT and meta['backing_extent'] == (OUTPUT if web else PANEL) and
            meta['output_scale'] == (100 if web else 67), f'{entry}: unlike output workload')
    if web:
        require(meta['canvas_extent'] == OUTPUT and meta['forced_rate'] is None and
                meta['instantiated_wasm_sha256'] == builds['wasm_sha256'], f'{entry}: unlike canvas or loaded Wasm')
    else:
        require(meta['forced_rate'] == {'fixed': True, 'forced': True, 'preferred_hz': 120},
                f'{entry}: unlike Mac display rate')
    detailed = arm in ('detailed', 'fixed')
    effective = detailed or selection['governor']
    require(meta['capture'] == 'off' and meta['effective_scene_timing'] is effective and
            meta['shell_timing_requested'] is detailed and (meta['timing_batches'] > 0) is effective and
            0 <= meta['detailed_records'] <= meta['presented_submissions'] and
            (meta['detailed_records'] > 0) is detailed and bool(run['samples']) is detailed,
            f'{entry}: wrong observer or timing behaviour')
    require(run['callbacks']['ms']['n'] > 0 and run['present_intervals']['ms']['n'] > 0 and
            sum(bucket['count'] for bucket in run['workload']) == meta['presented_submissions'],
            f'{entry}: missing cadence or drawn workload')
    workload = Counter()
    for bucket in run['workload']:
        extent, tier = bucket['value']
        key = tuple(extent), tier
        if arm == 'fixed':
            require(key == ((1158, 749), 2), f'{entry}: unlike fixed drawn workload')
        elif selection['governor']:
            require(tier in (0, 1, 2) and any(
                key[0] == tuple((axis * scale + 50) // 100 for axis in OUTPUT)
                for scale in (50, 67, 75, 85, 100)), f'{entry}: invalid drawn workload')
        else:
            require(key == (tuple(OUTPUT), 0), f'{entry}: unlike static drawn workload')
        require(key not in workload and bucket['count'] > 0, f'{entry}: invalid workload bucket')
        workload[key] = bucket['count']
    samples = run['samples']
    require(len({sample['submission'] for sample in samples}) == len(samples) <= meta['detailed_records'],
            f'{entry}: duplicate or excess samples')
    if web and detailed:
        require(meta['gpu_timestamp_quantum_ns'] > 0, f'{entry}: missing Chrome timestamp precision')
    for sample in samples:
        check_sample(sample, first, last, entry)
    retained_workload = Counter((tuple(sample['extent']), sample['tier']) for sample in samples)
    require(all(count <= workload[key] for key, count in retained_workload.items()),
            f'{entry}: retained sample extent or tier contradicts its take')
    require(run['compact_account'] == pass_account(samples, meta['gpu_timestamp_quantum_ns']),
            f'{entry}: pass account does not match source timing states')


def verify(data):
    require(data['stage'] == 'baseline' and bool(data['session']) and
            set(data['rows']) == {f'{recipe}/{scene}' for recipe, scene in ROWS},
            'Missing or extra baseline row')
    builds = data['builds']
    require(builds['dirty'] is False and builds['built_by_this_run'] is True and
            all(re.fullmatch(r'[0-9a-f]{64}', builds[key]) for key in ('wasm_sha256', 'v1_game_sha256', 'thrum_cook_sha256'))
            and re.fullmatch(r'[0-9a-f]{40}', builds['commit']), 'Invalid build identity')
    configs = showcase.exit_rows()
    for recipe, scene in ROWS:
        row = data['rows'][f'{recipe}/{scene}']
        require(set(row) == {f'{number}-{arm}' for number, arm in ARMS}, 'Missing or extra observer arm')
        digests = set()
        for number, arm in ARMS:
            run = row[f'{number}-{arm}']
            check_arm(run, recipe, scene, arm, builds, configs[recipe]['expect'])
            digests.add(run['meta']['registry_digest'])
        require(len(digests) == 1, f'{recipe}/{scene}: registry digest changed between arms')
    earlier_end = None
    for number, order, arms in ((1, ROWS, ('control', 'detailed')),
                                (2, reversed(ROWS), ('detailed', 'control'))):
        for recipe, scene in order:
            for arm in arms:
                meta = data['rows'][f'{recipe}/{scene}'][f'{number}-{arm}']['meta']
                start, end = (datetime.fromisoformat(meta[key]) for key in ('observed_start', 'observed_end'))
                require(start < end and (earlier_end is None or earlier_end <= start),
                        'Takes overlapped or departed from the serial, reversed comparison')
                earlier_end = end
    ordinary = data['rows']['mac-apple/valley']['1-detailed']['samples']
    require(any(all(name in sample['source_passes_ns'] and sample['source_passes_ns'][name] is None
                    for name in UNMEASURED_VALLEY) for sample in ordinary),
            'Missing the three executed, unmeasured ordinary valley passes')


def negative_controls(data):
    entry = 'mac-apple/valley'
    variants = []
    missing_row = deepcopy(data)
    del missing_row['rows'][entry]
    variants.append(('missing row', missing_row))
    unlike = deepcopy(data)
    unlike['rows'][entry]['1-control']['meta']['output_extent'][0] -= 1
    variants.append(('unlike output workload', unlike))
    static = deepcopy(data)
    static['rows']['mac-portable/valley']['1-control']['workload'][0]['value'][0] = [1158, 749]
    variants.append(('unlike static drawn workload', static))
    sample_mismatch = deepcopy(data)
    sample_mismatch['rows']['mac-portable/valley']['1-detailed']['samples'][0]['extent'] = [1158, 749]
    variants.append(('sample outside its drawn workload', sample_mismatch))
    missing_skip = deepcopy(data)
    run = missing_skip['rows'][entry]['1-detailed']
    name = next(name for name in run['samples'][0]['source_skips'] if name in SHIPPING_ATMOSPHERE)
    run['samples'][0]['source_skips'].remove(name)
    run['compact_account'] = pass_account(run['samples'], run['meta']['gpu_timestamp_quantum_ns'])
    variants.append(('missing declared atmosphere skip', missing_skip))
    for name, value in [('dropped executed entry', None), ('fabricated zero', 0)]:
        changed = deepcopy(data)
        account_row = changed['rows'][entry]['1-detailed']['compact_account']['pass']
        if value is None:
            del account_row['contribution upload']
        else:
            account_row['contribution upload']['measurements_ms'] = distribution([value])
        variants.append((name, changed))
    for name, malformed in variants:
        try:
            verify(malformed)
        except ValueError:
            continue
        raise ValueError(f'Negative control accepted: {name}')


def check(stage, target):
    if stage == 'integrated':
        from showcase_cost_integrated import check_integrated
        check_integrated(target)
        return
    if stage == 'repair':
        from showcase_cost_repair import check_repair
        check_repair(target)
        return
    if stage == 'horizon-decision':
        check_horizon_decision(target)
        return
    if stage == 'frame-headroom':
        from showcase_cost_headroom import check_headroom
        check_headroom(target)
        return
    if stage == 'residual':
        from showcase_cost_residual import check_residual
        check_residual(target)
        return
    if stage == 'first':
        data = read(FIRST_FIXTURE)
        verify_first(data)
        controls = first_negative_controls(data)
        recipes = ('mac-apple', 'mac-portable') if target == 'mac-metal' else ('chrome',)
        for recipe in recipes:
            for scene in ROUTES:
                for name, entry in data['rows'][f'{recipe}/{scene}']['comparison'].items():
                    if 'p50_delta_by_round' in entry:
                        print(f'{recipe}/{scene} {name} ({entry["arm"]}): candidate-parent p50 '
                              f'{entry["p50_delta_by_round"]} p95 {entry["p95_delta_by_round"]} ms, '
                              f'parent repeat spread p50 {entry["p50_parent_repeat_spread"]} ms')
        print(f'PASS: {target} {len(recipes) * 2} rows, parent and candidate complete routes in alternating '
              f'order, the three 16 m outlines removed in every candidate batch, and {controls} rejection controls')
        return
    if stage == 'second':
        data = read(SECOND_FIXTURE)
        verify_second(data)
        controls = second_negative_controls(data)
        recipes = ('mac-apple', 'mac-portable') if target == 'mac-metal' else ('chrome',)
        for recipe in recipes:
            for scene in ROUTES:
                row = data['rows'][f'{recipe}/{scene}']
                reuse = [row[f'{number}-candidate-detailed']['summary']['executions'][HORIZON]
                         for number in (1, 2)]
                print(f'{recipe}/{scene} candidate horizon executed/skipped by round: '
                      f'{[(entry["executed"], entry["skipped"]) for entry in reuse]}')
                for name, entry in row['comparison'].items():
                    if 'p50_delta_by_round' in entry:
                        print(f'{recipe}/{scene} {name} ({entry["arm"]}): candidate-parent p50 '
                              f'{entry["p50_delta_by_round"]} p95 {entry["p95_delta_by_round"]} ms, '
                              f'parent repeat spread p50 {entry["p50_parent_repeat_spread"]} ms')
        print(f'PASS: {target} {len(recipes) * 2} rows, parent and candidate complete routes in alternating '
              f'order, the parent drawing the horizon layer in every batch, the candidate reporting each '
              f'batch drawn or kept, and {controls} rejection controls')
        return
    if stage != 'baseline':
        raise ValueError(f'No verified {stage} cost comparison is available')
    data = read(FIXTURE)
    verify(data)
    negative_controls(data)
    rows = 4 if target == 'mac-metal' else 2
    print(f'PASS: {target} {rows} capture-off baseline rows, paired repeat controls, '
          'source execution states and seven rejection controls')


def check_horizon_decision(target):
    decision = read(HORIZON_DECISION_FIXTURE)
    require(decision['disposition'] == 'redraw', 'The shipping disposition must restore redraw')
    build = decision['build']
    require(not build['dirty'] and build['built_by_this_run'] and re.fullmatch(r'[0-9a-f]{40}', build['commit'])
            and all(re.fullmatch(r'[0-9a-f]{64}', build[key]) for key in ('v1_game_sha256', 'wasm_sha256')),
            'Missing shipping build identity')
    require(set(decision['rows']) == {f'{recipe}/{scene}' for recipe, scene in ROWS},
            'Missing or extra shipping route')
    configs = showcase.exit_rows()
    for recipe, scene in ROWS:
        if (target == 'chrome-webgpu') != (recipe == 'chrome'):
            continue
        name = f'{recipe}/{scene}'
        row = decision['rows'][name]
        require(row['credited_saving_ms'] == 0, f'{name}: dropped trial received recovery credit')
        arm = 'detailed' if recipe == 'mac-portable' else 'fixed'
        key = 'wasm_sha256' if recipe == 'chrome' else 'v1_game_sha256'
        require(row['artifact_sha256'] == build[key], f'{name}: route used another artifact')
        check_arm(row, recipe, scene, arm, build, configs[recipe]['expect'])
        # One state pair per completed batch, grouped by the horizon producer and its air reader.
        batches = row['timed_execution_states']
        require(batches == [{'horizon': 'drawn', 'air': 'drawn', 'count': row['batch_count']}]
                and row['batch_count'] == row['meta']['detailed_records'],
                f'{name}: the horizon or its air reader skipped or lacked execution evidence')
        require(all(all(sample['source_passes_ns'].get(pass_name) is not None
                        for pass_name in (HORIZON, AIR_HEIGHTS)) for sample in row['samples']),
                f'{name}: sample contradicts the redraw record')
        print(f'{name}: {row["batch_count"]} timed redraws, zero skips, 0 ms credited')
    if target == 'mac-metal':
        witnesses = decision['mac_sun_maps']
        require(set(witnesses) == {'AppleTile', 'Portable'}, 'Missing Mac Sun map witness recipe')
        for recipe, slots in witnesses.items():
            require([slot['index'] for slot in slots] == [0, 1]
                    and slots[0]['submission'] < slots[1]['submission'],
                    f'{recipe}: missing distinct in-flight submissions')
            for slot in slots:
                width, height, layers = slot['extent']
                require(slot['format'] == 'Depth32Float' and [width, height, layers] == [2048, 2048, 20],
                        f'{recipe}: incompatible Sun map receipt')
                textures, other_bytes = slot['shadow_off']
                expected = [textures + 1, other_bytes + width * height * layers * 4]
                require(slot['storage_report'] == slot['frame_extent'] == expected,
                        f'{recipe}: submitted Sun map must count once in each report')
            print(f'{recipe}: two in-flight readable Sun maps, each counted once in both reports')
    print(f'PASS: {target} restored horizon redraw on both routes')


def route_summary(receipt, samples):
    """Whole-route measures of one take, from every retained submission."""
    coverage = receipt['coverage']
    summary = {'present interval': receipt['present_intervals']['ms'],
               'callback interval': receipt['callbacks']['ms'],
               'cpu_ms': receipt['cpu_ms']}
    if samples:
        removed = [sum(sample['source_passes_ns'].get(name) or 0 for name in REMOVED_OUTLINES) / 1e6
                   for sample in samples if sample['source_passes_ns'] is not None]
        summary.update({
            'removed outline work': distribution(removed),
            'GPU span': coverage['gpu_span_ms'],
            'feature_ms': coverage['feature_ms'],
            'executions': {name: {key: entry[key] for key in ('executed', 'timed', 'unmeasured', 'skipped', 'absent')}
                           for name, entry in coverage['pass'].items()},
            'batches': coverage['batches_in_samples'],
            'missing_batches': coverage['missing_batches_in_samples'],
            'unmeasured_group': coverage['unmeasured_group'],
        })
    return summary


def measure(summary, name):
    if name == 'removed outline work' or name == 'GPU span' or name == 'present interval':
        return summary.get(name)
    if name == 'scene encode and submit':
        return summary['cpu_ms'].get(name) or summary['cpu_ms'].get('surface encode and submit')
    return summary.get('feature_ms', {}).get(name)


def comparison(row):
    """Parent and candidate per round, with the repeat spread of each build."""
    result = {}
    for name in COMPARED:
        arm = 'control' if name == 'present interval' else 'detailed'
        entry = {}
        for build in BUILDS:
            values = [measure(row[f'{number}-{build}-{arm}']['summary'], name) for number in (1, 2)]
            entry[build] = [{'p50': value['p50'], 'p95': value['p95']} if value and value['n'] else None
                            for value in values]
        if all(value is not None for build in BUILDS for value in entry[build]):
            for statistic in ('p50', 'p95'):
                parent = [value[statistic] for value in entry['parent']]
                candidate = [value[statistic] for value in entry['candidate']]
                entry[f'{statistic}_delta_by_round'] = [round(c - q, 6) for c, q in zip(candidate, parent)]
                entry[f'{statistic}_parent_repeat_spread'] = round(max(parent) - min(parent), 6)
        entry['arm'] = arm
        result[name] = entry
    return result


def first_account(session, fixture):
    identity = read(session / 'session.json')
    compiled = {'session': session.name, 'identity': identity, 'rows': {}}
    compact = {'stage': 'first', 'session': session.name, 'builds': identity['builds'],
               'removed_passes': sorted(REMOVED_OUTLINES), 'kept_outlines': sorted(KEPT_OUTLINES),
               'unaffected_rows': {},
               'affected_scope': 'SUN_OUTLINE_RADIUS in thrum-render shader_constants.rs sets the outline count '
                                 'for every recipe and both routes, so all six rows are affected.',
               'rows': {}}
    for recipe, scene in ROWS:
        row = f'{recipe}/{scene}'
        takes, reduced = {}, {}
        for number, build, arm in PAIR_ARMS:
            key = f'{number}-{build}-{arm}'
            record, samples = take(session / f'{number}-{recipe}-{scene}-{build}-{arm}', recipe, scene, arm)
            record['summary'] = route_summary(record, samples)
            takes[key] = record
            reduced[key] = token(record, samples) | {'summary': record['summary']}
        compact['rows'][row] = reduced
        compiled['rows'][row] = takes
        compact['rows'][row]['comparison'] = comparison(reduced)
        compiled['rows'][row]['comparison'] = compact['rows'][row]['comparison']
    verify_first(compact)
    showcase.write_json(session / 'account.json', compiled)
    fixture.parent.mkdir(parents=True, exist_ok=True)
    showcase.write_json(fixture, compact)


def verify_first(data):
    require(data['stage'] == 'first' and bool(data['session']) and
            set(data['rows']) == {f'{recipe}/{scene}' for recipe, scene in ROWS} and not data['unaffected_rows'],
            'Missing or extra trial row')
    require(set(data['removed_passes']) == REMOVED_OUTLINES and set(data['kept_outlines']) == KEPT_OUTLINES,
            'The trial names other passes')
    builds = data['builds']
    require(set(builds) == set(BUILDS), 'Missing parent or candidate build')
    for label in BUILDS:
        found = builds[label]
        require(found['dirty'] is False and found['built_by_this_run'] is True and
                re.fullmatch(r'[0-9a-f]{40}', found['commit']) and
                all(re.fullmatch(r'[0-9a-f]{64}', found[key]) for key in ('wasm_sha256', 'v1_game_sha256')),
                f'Invalid {label} build identity')
    require(builds['parent']['commit'] != builds['candidate']['commit'] and
            builds['parent']['v1_game_sha256'] != builds['candidate']['v1_game_sha256'] and
            builds['parent']['wasm_sha256'] != builds['candidate']['wasm_sha256'],
            'Parent and candidate are the same build')
    configs = showcase.exit_rows()
    for recipe, scene in ROWS:
        row = data['rows'][f'{recipe}/{scene}']
        require(set(row) == {f'{n}-{b}-{a}' for n, b, a in PAIR_ARMS} | {'comparison'},
                f'{recipe}/{scene}: missing or extra trial arm')
        digests = set()
        for number, build, arm in PAIR_ARMS:
            run = row[f'{number}-{build}-{arm}']
            entry = f'{recipe}/{scene}/{number}-{build}-{arm}'
            check_arm(run, recipe, scene, arm, builds[build], configs[recipe]['expect'])
            digests.add(run['meta']['registry_digest'])
            summary = run['summary']
            require(summary['present interval'] == run['present_intervals']['ms'],
                    f'{entry}: summary cadence differs from the take')
            if arm != 'detailed':
                continue
            executions = summary['executions']
            batches = summary['batches']
            require(batches > 0, f'{entry}: no timed batches')
            for name in KEPT_OUTLINES:
                require(executions.get(name, {}).get('executed') == batches,
                        f'{entry}: a 4 m or 8 m outline did not draw in every batch')
            removed = [executions.get(name, {}).get('executed', 0) for name in REMOVED_OUTLINES]
            if build == 'parent':
                require(removed == [batches] * 3, f'{entry}: the parent skipped a 16 m outline')
            else:
                require(removed == [0] * 3 and summary['removed outline work']['p95'] == 0,
                        f'{entry}: the candidate drew a 16 m outline')
            for sample in run['samples']:
                drawn = REMOVED_OUTLINES & set(sample['source_passes_ns'])
                require(drawn == (REMOVED_OUTLINES if build == 'parent' else set()),
                        f'{entry}: a retained submission contradicts the trial')
        require(len(digests) == 1, f'{recipe}/{scene}: registry digest changed between arms')
        require(row['comparison'] == comparison(row), f'{recipe}/{scene}: comparison does not match its takes')
    verify_pair_order(data)


def first_negative_controls(data):
    variants = []
    missing = deepcopy(data)
    del missing['rows']['mac-apple/exit']
    variants.append(('missing row', missing))
    same = deepcopy(data)
    same['builds']['candidate'] = same['builds']['parent']
    variants.append(('same build on both arms', same))
    drawn = deepcopy(data)
    run = drawn['rows']['mac-apple/valley']['1-candidate-detailed']
    run['summary']['executions']['synthetic Sun cascade 2 outline 1'] = {
        'executed': run['summary']['batches'], 'timed': run['summary']['batches'],
        'unmeasured': 0, 'skipped': 0, 'absent': 0}
    variants.append(('candidate draws a removed outline', drawn))
    kept = deepcopy(data)
    del kept['rows']['chrome/exit']['2-candidate-detailed']['summary']['executions']['synthetic Sun cascade 1 outline 3']
    variants.append(('candidate drops an 8 m outline', kept))
    order = deepcopy(data)
    row = order['rows']['mac-portable/exit']
    row['1-parent-detailed']['meta'], row['1-candidate-detailed']['meta'] = (
        row['1-candidate-detailed']['meta'], row['1-parent-detailed']['meta'])
    variants.append(('arms out of alternating order', order))
    forged = deepcopy(data)
    forged['rows']['mac-apple/exit']['comparison']['GPU span']['candidate'][0]['p50'] -= 1
    variants.append(('comparison differs from its takes', forged))
    unaffected = deepcopy(data)
    unaffected['unaffected_rows']['chrome/valley'] = 'claimed'
    variants.append(('unsupported unaffected row', unaffected))
    for name, malformed in variants:
        try:
            verify_first(malformed)
        except (ValueError, KeyError):
            continue
        raise ValueError(f'Negative control accepted: {name}')
    return len(variants)


def second_summary(receipt, samples):
    """Whole-route measures of one WP3 take. A kept horizon layer counts as zero work."""
    coverage = receipt['coverage']
    summary = {'present interval': receipt['present_intervals']['ms'],
               'callback interval': receipt['callbacks']['ms'],
               'cpu_ms': receipt['cpu_ms']}
    if samples:
        timed = [sample for sample in samples if sample['source_passes_ns'] is not None]
        summary.update({
            'horizon heights': distribution((sample['source_passes_ns'].get(HORIZON) or 0) / 1e6
                                            for sample in timed),
            'air shadow heights': distribution((sample['source_passes_ns'].get(AIR_HEIGHTS) or 0) / 1e6
                                               for sample in timed),
            'GPU span': coverage['gpu_span_ms'],
            'feature_ms': coverage['feature_ms'],
            'executions': {name: {key: entry[key] for key in ('executed', 'timed', 'unmeasured', 'skipped', 'absent')}
                           for name, entry in coverage['pass'].items()},
            'batches': coverage['batches_in_samples'],
            'missing_batches': coverage['missing_batches_in_samples'],
            'unmeasured_group': coverage['unmeasured_group'],
        })
    return summary


def second_measure(summary, name):
    if name in ('horizon heights', 'air shadow heights', 'GPU span', 'present interval'):
        return summary.get(name)
    if name == 'scene encode and submit':
        return summary['cpu_ms'].get(name) or summary['cpu_ms'].get('surface encode and submit')
    if name == 'mapping and upload':
        return summary['cpu_ms'].get(name)
    return summary.get('feature_ms', {}).get(name)


def second_comparison(row):
    """Parent and candidate per round, with the repeat spread of each build."""
    result = {}
    for name in SECOND_COMPARED:
        arm = 'control' if name == 'present interval' else 'detailed'
        entry = {}
        for build in BUILDS:
            values = [second_measure(row[f'{number}-{build}-{arm}']['summary'], name) for number in (1, 2)]
            entry[build] = [{'p50': value['p50'], 'p95': value['p95']} if value and value['n'] else None
                            for value in values]
        if all(value is not None for build in BUILDS for value in entry[build]):
            for statistic in ('p50', 'p95'):
                parent = [value[statistic] for value in entry['parent']]
                candidate = [value[statistic] for value in entry['candidate']]
                entry[f'{statistic}_delta_by_round'] = [round(c - q, 6) for c, q in zip(candidate, parent)]
                entry[f'{statistic}_parent_repeat_spread'] = round(max(parent) - min(parent), 6)
        entry['arm'] = arm
        result[name] = entry
    return result


SECOND_SCOPE = ('The horizon height layer and its retention are recipe-independent thrum-render code, so all six '
                'rows are affected. On the valley the grounded movers change the drawn rows every tick, so the '
                'candidate keeps few or no layers there; the exit moves only aloft balloons.')


def second_account(session, fixture):
    identity = read(session / 'session.json')
    compiled = {'session': session.name, 'identity': identity, 'rows': {}}
    compact = {'stage': 'second', 'session': session.name, 'builds': identity['builds'],
               'trial_pass': HORIZON, 'consumer_pass': AIR_HEIGHTS, 'unaffected_rows': {},
               'affected_scope': SECOND_SCOPE, 'rows': {}}
    for recipe, scene in ROWS:
        row = f'{recipe}/{scene}'
        takes, reduced = {}, {}
        for number, build, arm in PAIR_ARMS:
            key = f'{number}-{build}-{arm}'
            record, samples = take(session / f'{number}-{recipe}-{scene}-{build}-{arm}', recipe, scene, arm)
            record['summary'] = second_summary(record, samples)
            takes[key] = record
            reduced[key] = token(record, samples) | {'summary': record['summary']}
        compact['rows'][row] = reduced
        compiled['rows'][row] = takes
        compact['rows'][row]['comparison'] = second_comparison(reduced)
        compiled['rows'][row]['comparison'] = compact['rows'][row]['comparison']
    verify_second(compact)
    showcase.write_json(session / 'account.json', compiled)
    fixture.parent.mkdir(parents=True, exist_ok=True)
    showcase.write_json(fixture, compact)


def verify_pair_order(data):
    earlier_end = None
    for number, order, builds_order, arms in (
            (1, ROWS, BUILDS, ('detailed', 'control')),
            (2, list(reversed(ROWS)), tuple(reversed(BUILDS)), ('control', 'detailed'))):
        for recipe, scene in order:
            for arm in arms:
                for build in builds_order:
                    meta = data['rows'][f'{recipe}/{scene}'][f'{number}-{build}-{arm}']['meta']
                    start, end = (datetime.fromisoformat(meta[key]) for key in ('observed_start', 'observed_end'))
                    require(start < end and (earlier_end is None or earlier_end <= start),
                            'Takes overlapped or departed from the alternating, reversed comparison')
                    earlier_end = end


def verify_second(data):
    require(data['stage'] == 'second' and bool(data['session']) and
            set(data['rows']) == {f'{recipe}/{scene}' for recipe, scene in ROWS} and not data['unaffected_rows'],
            'Missing or extra trial row')
    require(data['trial_pass'] == HORIZON and data['consumer_pass'] == AIR_HEIGHTS, 'The trial names other passes')
    builds = data['builds']
    require(set(builds) == set(BUILDS), 'Missing parent or candidate build')
    for label in BUILDS:
        found = builds[label]
        require(found['dirty'] is False and found['built_by_this_run'] is True and
                re.fullmatch(r'[0-9a-f]{40}', found['commit']) and
                all(re.fullmatch(r'[0-9a-f]{64}', found[key]) for key in ('wasm_sha256', 'v1_game_sha256')),
                f'Invalid {label} build identity')
    require(builds['parent']['commit'] != builds['candidate']['commit'] and
            builds['parent']['v1_game_sha256'] != builds['candidate']['v1_game_sha256'] and
            builds['parent']['wasm_sha256'] != builds['candidate']['wasm_sha256'],
            'Parent and candidate are the same build')
    configs = showcase.exit_rows()
    for recipe, scene in ROWS:
        row = data['rows'][f'{recipe}/{scene}']
        require(set(row) == {f'{n}-{b}-{a}' for n, b, a in PAIR_ARMS} | {'comparison'},
                f'{recipe}/{scene}: missing or extra trial arm')
        digests = set()
        for number, build, arm in PAIR_ARMS:
            run = row[f'{number}-{build}-{arm}']
            entry = f'{recipe}/{scene}/{number}-{build}-{arm}'
            check_arm(run, recipe, scene, arm, builds[build], configs[recipe]['expect'])
            digests.add(run['meta']['registry_digest'])
            summary = run['summary']
            require(summary['present interval'] == run['present_intervals']['ms'],
                    f'{entry}: summary cadence differs from the take')
            if arm != 'detailed':
                continue
            batches = summary['batches']
            require(batches > 0, f'{entry}: no timed batches')
            horizon = summary['executions'].get(HORIZON, {})
            require(horizon.get('absent') == 0 and horizon.get('unmeasured') == 0 and
                    summary['executions'].get(AIR_HEIGHTS, {}).get('executed') == batches,
                    f'{entry}: the horizon layer or its air shadow reader lacks a state in a batch')
            if build == 'parent':
                require(horizon['executed'] == batches and horizon['skipped'] == 0,
                        f'{entry}: the parent kept a horizon layer')
            else:
                require(horizon['executed'] + horizon['skipped'] == batches and horizon['executed'] > 0,
                        f'{entry}: the candidate never drew its horizon layer')
                if scene == 'exit':
                    require(horizon['skipped'] > horizon['executed'],
                            f'{entry}: the candidate kept too few exit horizon layers')
            for sample in run['samples']:
                drawn = HORIZON in sample['source_passes_ns']
                kept = HORIZON in sample['source_skips']
                require(drawn != kept and (drawn or build == 'candidate'),
                        f'{entry}: a retained submission contradicts the trial')
        require(len(digests) == 1, f'{recipe}/{scene}: registry digest changed between arms')
        require(row['comparison'] == second_comparison(row), f'{recipe}/{scene}: comparison does not match its takes')
    verify_pair_order(data)


def second_negative_controls(data):
    variants = []
    missing = deepcopy(data)
    del missing['rows']['mac-apple/exit']
    variants.append(('missing row', missing))
    same = deepcopy(data)
    same['builds']['candidate'] = same['builds']['parent']
    variants.append(('same build on both arms', same))
    kept = deepcopy(data)
    run = kept['rows']['mac-portable/exit']['1-parent-detailed']['summary']['executions'][HORIZON]
    run['executed'] -= 1
    run['timed'] -= 1
    run['skipped'] += 1
    variants.append(('parent keeps a horizon layer', kept))
    dropped = deepcopy(data)
    run = dropped['rows']['chrome/exit']['2-candidate-detailed']['summary']['executions'][HORIZON]
    run['skipped'] -= 1
    run['absent'] += 1
    variants.append(('candidate drops a horizon layer without a skip', dropped))
    never = deepcopy(data)
    run = never['rows']['mac-apple/exit']['1-candidate-detailed']['summary']
    run['executions'][HORIZON] = {'executed': 0, 'timed': 0, 'unmeasured': 0,
                                  'skipped': run['batches'], 'absent': 0}
    variants.append(('candidate never draws its layer', never))
    order = deepcopy(data)
    row = order['rows']['mac-portable/valley']
    row['1-parent-detailed']['meta'], row['1-candidate-detailed']['meta'] = (
        row['1-candidate-detailed']['meta'], row['1-parent-detailed']['meta'])
    variants.append(('arms out of alternating order', order))
    forged = deepcopy(data)
    forged['rows']['mac-apple/exit']['comparison']['GPU span']['candidate'][0]['p50'] -= 1
    variants.append(('comparison differs from its takes', forged))
    unaffected = deepcopy(data)
    unaffected['unaffected_rows']['chrome/valley'] = 'claimed'
    variants.append(('unsupported unaffected row', unaffected))
    for name, malformed in variants:
        try:
            verify_second(malformed)
        except (ValueError, KeyError):
            continue
        raise ValueError(f'Negative control accepted: {name}')
    return len(variants)


def diagnostic_account(session, *, legacy_atmosphere=False):
    identity = read(session / 'session.json')
    rows = {}
    for folder in sorted(path for path in session.iterdir() if (path / 'launch.json').is_file()):
        launch = read(folder / 'launch.json')
        receipt, samples = take(folder, launch['row'], launch['route'], 'fixed',
                                held=launch['held_pose'], legacy_atmosphere=legacy_atmosphere)
        require(all(extent == (1158, 749) and tier == 2
                    for extent, tier in (bucket['value'] for bucket in receipt['workload'])),
                f'{folder.name}: fixed-workload diagnostic selected another extent or tier')
        require(all(sample['extent'] == [1158, 749] and sample['tier'] == 2 for sample in samples),
                f'{folder.name}: fixed-workload diagnostic submitted another extent or tier')
        receipt['meta']['artifact_sha256'] = launch['artifact_sha256']
        rows[folder.name] = receipt
    require(rows, 'No fixed-workload diagnostic receipts')
    showcase.write_json(session / 'account.json', {'identity': identity, 'rows': rows})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('session', type=Path)
    parser.add_argument('--legacy-atmosphere', action='store_true',
                        help='recover cached graph stages for the retained WP1 release receipts')
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--fixture', type=Path)
    mode.add_argument('--diagnostic', action='store_true')
    mode.add_argument('--first', type=Path, metavar='FIXTURE', help='account for a WP2 parent and candidate session')
    mode.add_argument('--second', type=Path, metavar='FIXTURE', help='account for a WP3 parent and candidate session')
    args = parser.parse_args()
    if args.first:
        first_account(args.session, args.first)
    elif args.second:
        second_account(args.session, args.second)
    elif args.diagnostic:
        diagnostic_account(args.session, legacy_atmosphere=args.legacy_atmosphere)
    else:
        account(args.session, args.fixture, legacy_atmosphere=args.legacy_atmosphere)


if __name__ == '__main__':
    main()
