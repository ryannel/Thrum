"""Measure the mapped Sun repair on complete routes and verify the retained receipts."""

import argparse
from bisect import bisect_right
from collections import defaultdict
from datetime import datetime
import gzip
import json
import math
from pathlib import Path
import re

import run_v1_showcase as showcase
from showcase_cost import (
    AIR_HEIGHTS, BUILDS, HORIZON, PAIR_ARMS, check_arm, csv_dict, distribution,
    read, read_flushed_rows, require, take, token, window,
)
from showcase_cost_capture import ROOT, ROUTES, ROWS

FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/repair.json.gz'
FORWARD = 'synthetic forward opaque'
SHADERS = {
    'crates/thrum-render/src/synthetic.wgsl',
    'crates/thrum-render/src/synthetic/forward/default_sun.wgsl',
    'crates/thrum-render/src/synthetic/forward/material_lighting.wgsl',
}
BUDGET_MS = 8.33
PHASE_TOLERANCE = 0.125
FIXED_ROWS = [row for row in ROWS if row[0] != 'mac-portable']
FIXED_ARMS = [(number, build, 'fixed') for number in (1, 2) for build in BUILDS]


def arm_key(number, build, arm):
    return f'{number}-{build}-{arm}'


def present_receipt(folder, recipe, scene):
    """Read route presents on the host clock with their submission identity."""
    first, last = window(read(ROUTES[scene]))
    if recipe == 'chrome':
        runtime = read(folder / 'browser/runtime.json')
        return [(row['raf_ms'], row['cost']['submission'], row['tick'], row['ordinal'])
                for prior, row in zip(runtime['opportunities'], runtime['opportunities'][1:])
                if row['presented'] > prior['presented'] and first <= row['tick'] <= last]
    return [(frame['present_media'] * 1000, frame['submission'], frame['world_tick'], frame['sequence'])
            for frame in read_flushed_rows(folder / 'frames.jsonl')
            if frame['presented'] and first <= frame['world_tick'] <= last]


def tail_account(folder, recipe, presents, samples):
    by_submission = {sample['submission']: sample for sample in samples}

    def details(present):
        _, submission, tick, sequence = present
        sample = by_submission.get(submission)
        return {'submission': submission, 'tick': tick, 'sequence': sequence,
                'gpu_span_ns': sample['span_ns'] if sample else None,
                'encode_submit_ns': sample['cpu_ns']['scene encode and submit'] if sample else None}

    intervals = [(right[0] - left[0], left, right) for left, right in zip(presents, presents[1:])]
    slow = sorted(intervals, reverse=True)[:12]
    tails = {'longest_present_gaps': [{'ms': ms, 'previous': details(left), 'next': details(right)}
                                       for ms, left, right in slow]}
    if recipe != 'chrome':
        refresh = csv_dict(folder / 'refresh-account.tsv')
        times = [row[0] for row in presents]
        missed = []
        for previous, row in zip(refresh, refresh[1:]):
            target = float(row['target_media_seconds'])
            if row['place'] == 'served' or abs(target - float(previous['target_media_seconds']) - 1/120) >= .0005:
                continue
            index = bisect_right(times, target * 1000)
            if 0 < index < len(times):
                missed.append({'target_media_seconds': target, 'place': row['place'],
                               'previous': details(presents[index - 1]),
                               'next': details(presents[index])})
        tails['ordinary_missed_refreshes'] = missed
    return tails


def reduced_samples(samples):
    # Ordered by submission. Retain matched-pose and GPU span inputs in addition to
    # the full pass evidence and the verifier's representative submission joins.
    return [[s['submission'], s['tick'], s['alpha'], s['extent'], s['tier'], s['culling_counts'],
             s['span_ns'], s['source_passes_ns'][FORWARD]]
            for s in samples if s['source_passes_ns'] and s['source_passes_ns'].get(FORWARD) is not None]


def matched_forward(parent, candidate):
    """Unique same-tick samples at a common extent, tier, visible workload and nearby phase."""
    def pose(row):
        return row[1], tuple(row[3]), row[4], tuple(row[5] or ())
    index = defaultdict(list)
    for row in candidate:
        index[pose(row)].append(row)
    matches = []
    for before in parent:
        choices = index.get(pose(before), [])
        if not choices:
            continue
        after = min(choices, key=lambda row: abs(row[2] - before[2]))
        if abs(after[2] - before[2]) <= PHASE_TOLERANCE:
            choices.remove(after)
            matches.append(round((before[7] - after[7]) / 1e6, 6))
    return distribution(matches)


def paired_metric(takes, arm, name):
    values = {build: [takes[arm_key(number, build, arm)]['summary'][name] for number in (1, 2)]
              for build in BUILDS}
    comparison = {'takes': values}
    for quantile in ('p50', 'p95'):
        parent, repair = ([value[quantile] for value in values[build]] for build in BUILDS)
        savings = [round(before - after, 6) for before, after in zip(parent, repair)]
        spread = round(max(abs(parent[1] - parent[0]), abs(repair[1] - repair[0])), 6)
        comparison[quantile] = {'savings_ms': savings, 'repeat_spread_ms': spread,
                                'resolved_improvement': min(savings) > spread,
                                'remaining_deficit_ms': [round(max(0, value - BUDGET_MS), 6) for value in repair]}
    return comparison


def workload_distance(parent, candidate):
    def fractions(run):
        total = run['meta']['presented_submissions']
        return {(tuple(bucket['value'][0]), bucket['value'][1]): bucket['count'] / total
                for bucket in run['workload']}
    before, after = fractions(parent), fractions(candidate)
    return round(.5 * sum(abs(before.get(key, 0) - after.get(key, 0)) for key in sorted(before.keys() | after.keys())), 6)


def compare(row):
    result = {'cadence': paired_metric(row, 'control', 'cadence_ms'),
              'GPU span': paired_metric(row, 'detailed', 'gpu_span_ms')}
    for arm in ('detailed', 'control', 'fixed'):
        pairs = [(row[arm_key(number, 'parent', arm)], row[arm_key(number, 'candidate', arm)])
                 for number in (1, 2) if arm_key(number, 'parent', arm) in row]
        if not pairs:
            continue
        result[f'{arm} workload distance'] = [workload_distance(before, after) for before, after in pairs]
        if arm != 'control':
            result[f'{arm} matched forward savings ms'] = [
                matched_forward(before['forward'], after['forward']) for before, after in pairs]
    if 'fixed workload distance' in result:
        result['fixed GPU span'] = paired_metric(row, 'fixed', 'gpu_span_ms')
    span = result['GPU span']['p50']
    fixed = result.get('fixed GPU span', {}).get('p50')
    # Fixed workload is an attribution witness. Only the governed whole-frame
    # observations can earn release recovery credit.
    result['credited_gpu_p50_saving_ms'] = (
        min(span['savings_ms']) if span['resolved_improvement'] and
        (fixed is None or min(fixed['savings_ms']) > 0) else 0.0
    )
    result['diagnostic_bypass_credit_ms'] = 0.0
    return result


def build_row(folder, recipe, scene, arm, build):
    receipt, samples = take(folder, recipe, scene, arm)
    launch = read(folder / 'launch.json')
    require(launch['build'] == build, f'{folder}: wrong build label')
    presents = present_receipt(folder, recipe, scene)
    retained = token(receipt, samples)
    retained.update(artifact_sha256=launch['artifact_sha256'], forward=reduced_samples(samples),
                    host_samples={'before': receipt['host_load']['before_load_1_5_15'],
                                  'after': receipt['host_load']['after_load_1_5_15'],
                                  'process_records': len((folder / 'process-load.jsonl').read_text().splitlines())},
                    cadence_intervals_ms=[right[0] - left[0] for left, right in zip(presents, presents[1:])])
    retained['summary'] = {'cadence_ms': receipt['present_intervals']['ms'],
                           'gpu_span_ms': receipt['coverage']['gpu_span_ms'],
                           'cpu_ms': receipt['cpu_ms'],
                           'forward_ms': receipt['coverage']['pass'].get(FORWARD, {}).get('measurements_ms'),
                           'air_consumer_ms': receipt['coverage']['pass'].get(AIR_HEIGHTS, {}).get('measurements_ms'),
                           'horizon': receipt['coverage']['pass'].get(HORIZON)}
    receipt.update(summary=retained['summary'], tails=tail_account(folder, recipe, presents, samples),
                   raw_directory=str(folder.relative_to(ROOT)))
    return retained, receipt


def verify_order(row, arms):
    for number in (1, 2):
        builds = BUILDS if number == 1 else tuple(reversed(BUILDS))
        order = [(build, arm) for arm in arms[number - 1] for build in builds]
        ranges = [tuple(datetime.fromisoformat(row[arm_key(number, build, arm)]['meta'][key])
                        for key in ('observed_start', 'observed_end')) for build, arm in order]
        require(all(start < end for start, end in ranges) and
                all(left[1] <= right[0] for left, right in zip(ranges, ranges[1:])),
                'The complete pairs overlap or were taken out of order')


def verify_take(run, recipe, scene, arm, build):
    check_arm(run, recipe, scene, arm, build, showcase.exit_rows()[recipe]['expect'])
    meta, summary = run['meta'], run['summary']
    artifact = build['wasm_sha256' if recipe == 'chrome' else 'v1_game_sha256']
    require(run['artifact_sha256'] == artifact, 'The launched artifact differs from its staged build')
    require(run['host_samples']['process_records'] > 0 and
            all(len(run['host_samples'][key]) == 3 for key in ('before', 'after')), 'Missing host samples')
    cadence = run['cadence_intervals_ms']
    require(len(cadence) + 1 == meta['presented_submissions'] and min(cadence) > 0 and
            summary['cadence_ms'] == distribution(cadence) == run['present_intervals']['ms'], 'Invalid cadence data')
    if arm == 'control':
        require(not run['forward'] and summary['gpu_span_ms'] == {'n': 0},
                'Capture-off control contains detailed observations')
        return
    details = run['forward']
    require(details and len({s[0] for s in details}) == len(details) <= meta['detailed_records'],
            'Missing or duplicate detailed observations')
    first, last = meta['route_ticks']
    allowed = {(tuple(entry['value'][0]), entry['value'][1]) for entry in run['workload']}
    require(all(first <= s[1] <= last and 0 <= s[2] <= 1 and (tuple(s[3]), s[4]) in allowed and s[7] > 0
                for s in details), 'A detailed submission differs from its launched workload')
    require(distribution(s[6] / 1e6 for s in details if s[6] is not None) == summary['gpu_span_ms'] and
            distribution(s[7] / 1e6 for s in details) == summary['forward_ms'] and summary['gpu_span_ms']['n'] > 0,
            'GPU distributions do not match submitted observations')
    require(summary['air_consumer_ms']['n'] > 0 and summary['horizon']['executed'] > 0 and
            summary['horizon']['absent'] == 0 and summary['cpu_ms'], 'Missing producer, air reader or CPU stages')


def verify(data):
    require(data['stage'] == 'repair' and set(data['rows']) == {'/'.join(row) for row in ROWS},
            'Missing complete workload rows')
    builds = data['builds']
    require(set(builds) == set(BUILDS), 'Missing parent or repair release')
    for build in builds.values():
        require(build['dirty'] is False and build['built_by_this_run'] is True and
                re.fullmatch('[0-9a-f]{40}', build['commit']) and all(
                    re.fullmatch('[0-9a-f]{64}', build[key]) for key in ('wasm_sha256', 'v1_game_sha256')),
                'Invalid staged release identity')
    parent, repair = (builds[key] for key in BUILDS)
    require(all(parent[key] != repair[key] for key in ('commit', 'wasm_sha256', 'v1_game_sha256')) and
            parent['shader_constants_sha256'] == repair['shader_constants_sha256'] and
            {name for name in parent['shader_sha256'].keys() | repair['shader_sha256'].keys()
             if parent['shader_sha256'].get(name) != repair['shader_sha256'].get(name)} == SHADERS,
            'The pair does not isolate the mapped Sun shader')
    for recipe, scene in ROWS:
        row = data['rows'][f'{recipe}/{scene}']
        arms = PAIR_ARMS + (FIXED_ARMS if (recipe, scene) in FIXED_ROWS else [])
        require(set(row) == {arm_key(*entry) for entry in arms} | {'comparison'}, 'Missing comparison order')
        for number, label, arm in arms:
            verify_take(row[arm_key(number, label, arm)], recipe, scene, arm, builds[label])
        require(len({row[arm_key(*entry)]['meta']['registry_digest'] for entry in arms}) == 1, 'Registry changed')
        verify_order(row, (('detailed', 'control'), ('control', 'detailed')))
        if (recipe, scene) in FIXED_ROWS:
            verify_order(row, (('fixed',), ('fixed',)))
        computed = compare(row)
        matched = computed.get('fixed matched forward savings ms', computed['detailed matched forward savings ms'])
        require(all(entry['n'] > 0 for entry in matched), 'A comparison order is missing matched poses')
        require(row['comparison'] == computed, 'Recomputed timing comparison or recovery credit differs')


def account(governed, fixed, retakes, fixture, output):
    builds = read(governed / 'session.json')['builds']
    compact = {'stage': 'repair', 'builds': builds, 'rows': {}}
    full = {'builds': builds, 'rows': {}}
    folders = {}
    for session in [governed, fixed, *retakes]:
        identity = read(session / 'session.json')
        require(identity['builds'] == builds, f'{session}: unrelated build identities')
        for folder in session.iterdir():
            if (folder / 'launch.json').is_file() and '-interrupted-' not in folder.name:
                folders[folder.name] = folder
    for recipe, scene in ROWS:
        key = f'{recipe}/{scene}'
        row, detail = {}, {}
        compact['rows'][key], full['rows'][key] = row, detail
        arms = PAIR_ARMS + (FIXED_ARMS if (recipe, scene) in FIXED_ROWS else [])
        for number, build, arm in arms:
            name = arm_key(number, build, arm)
            folder = folders[f'{number}-{recipe}-{scene}-{build}-{arm}']
            row[name], detail[name] = build_row(folder, recipe, scene, arm, build)
        row['comparison'] = detail['comparison'] = compare(row)
    verify(compact)
    fixture.write_bytes(gzip.compress(json.dumps(compact, separators=(',', ':')).encode(), mtime=0))
    showcase.write_json(output, full)


def check_repair(target):
    with gzip.open(FIXTURE, 'rt') as stream:
        data = json.load(stream)
    verify(data)
    rejection_count = reject_invalid_receipts(data)
    for (recipe, scene) in ROWS:
        if (recipe == 'chrome') != (target == 'chrome-webgpu'):
            continue
        row = data['rows'][f'{recipe}/{scene}']['comparison']
        for metric in ('GPU span', 'cadence'):
            result = row[metric]
            print(f'{recipe}/{scene} {metric}: parent → repair savings p50 {result["p50"]["savings_ms"]} '
                  f'p95 {result["p95"]["savings_ms"]} ms, p50 repeat spread {result["p50"]["repeat_spread_ms"]} ms')
        print(f'  credited GPU p50 saving {row["credited_gpu_p50_saving_ms"]} ms, '
              f'GPU p50 deficit by repair repeat {row["GPU span"]["p50"]["remaining_deficit_ms"]} ms')
    print(f'PASS: {target} complete capture-off and detailed parent/repair pairs in both orders, '
          f'{rejection_count} rejected invalid receipts')


def reject_invalid_receipts(data):
    row = data['rows']['mac-apple/valley']
    fixed = row['1-candidate-fixed']
    comparison = row['comparison']
    variations = [
        {**row, '1-candidate-fixed': {**fixed, 'workload': [
            {'value': [[1158, 749], 1], 'count': fixed['meta']['presented_submissions']}]}},
        {**row, '2-parent-detailed': row['2-candidate-detailed']},
        {**row, 'comparison': {**comparison, 'diagnostic_bypass_credit_ms': 1}},
        {**row, 'comparison': {**comparison, 'credited_gpu_p50_saving_ms': 20}},
    ]
    for invalid in variations:
        try:
            verify({**data, 'rows': {**data['rows'], 'mac-apple/valley': invalid}})
        except ValueError:
            continue
        raise ValueError('Accepted mismatched workload, build or recovery credit')
    return len(variations)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('governed', type=Path)
    parser.add_argument('fixed', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--retake', action='append', type=Path, default=[])
    parser.add_argument('--fixture', type=Path, default=FIXTURE)
    args = parser.parse_args()
    account(args.governed.resolve(), args.fixed.resolve(), [folder.resolve() for folder in args.retake],
            args.fixture, args.output)
