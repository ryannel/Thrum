"""Account for the governed V1 routes on WP3's selected redraw build."""

import argparse
from bisect import bisect_right
from collections import Counter
import gzip
import json
from pathlib import Path
import re

import run_v1_showcase as showcase
from showcase_cost import (
    AIR_HEIGHTS, ARMS, HORIZON, HORIZON_DECISION_FIXTURE, distribution, normal_refreshes,
    read, read_flushed_rows, require, take, token, verify,
)
from showcase_cost_capture import ROOT, ROWS, check_route_coverage
from showcase_cost_repair import BUDGET_MS, compact_miss_links, tail_account

FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/residual.json.gz'


def gpu_receipt(sample):
    passes = sample['source_passes_ns'] or {}
    return [sample['submission'], sample['span_ns'], passes.get(HORIZON), passes.get(AIR_HEIGHTS),
            sample['timing_fault']]


def worker_record(frame, target):
    return {
        'sequence': frame['sequence'], 'submission': frame['submission'],
        'tick': frame['world_tick'], 'status': frame['status'],
        'pending_at_reply': frame['governor']['pending_frames'],
        'phase_at_deadline': next((name for name, start, end in frame['work'] if start <= target <= end), None),
        'phase_ms': {name: (end - start) * 1000 for name, start, end in frame['work']},
    }


def join_mac_worker(folder, misses):
    callbacks = {round(row['target'], 6): row for row in read_flushed_rows(folder / 'display.jsonl')}
    frames = [row for row in read_flushed_rows(folder / 'frames.jsonl') if row['work']]
    by_sequence = {row['sequence']: row for row in frames}
    starts = [row['work'][0][1] for row in frames]
    for miss in misses:
        target = miss['target_media_seconds']
        callback = callbacks.get(round(target, 6))
        miss['callback'] = callback
        requested = by_sequence.get(callback['sequence']) if callback else None
        if requested is not None:
            miss['worker_for_request'] = worker_record(requested, target)
        index = bisect_right(starts, target) - 1
        if index >= 0 and target <= frames[index]['work'][-1][2]:
            miss['worker_at_deadline'] = worker_record(frames[index], target)


def build_take(folder, recipe, scene, arm, *, legacy_atmosphere=False):
    launch = read(folder / 'launch.json')
    receipt, samples = take(folder, recipe, scene, arm, link_presents=True,
                            legacy_atmosphere=legacy_atmosphere)
    presents = receipt.pop('present_sources')
    refreshes = receipt.pop('route_refreshes')
    first, last = receipt['meta']['route_ticks']
    active = [row for row in presents if first <= row[2] <= last]
    tails = tail_account(active, presents, refreshes, samples)
    if refreshes:
        join_mac_worker(folder, tails['ordinary_missed_refreshes'])
    retained = token(receipt, samples)
    host = receipt['host_load']
    retained.update(
        artifact_sha256=launch['artifact_sha256'], build=launch['build'], locks_held=launch['locks_held'],
        fixed_workload=(launch['command'][launch['command'].index('--frame-cost') + 1] == 'fixed'
                        if recipe == 'chrome' else bool(launch['switches'].get('THRUM_FIXED_FRAME_COST'))),
        presents=presents, refreshes=refreshes, miss_links=compact_miss_links(tails),
        gpu_receipts=[gpu_receipt(sample) for sample in samples],
        gpu_span_ms=receipt['coverage']['gpu_span_ms'],
        host={key: host[key] for key in ('before_load_1_5_15', 'after_load_1_5_15')},
        process_samples=len(read_flushed_rows(folder / 'process-load.jsonl')),
    )
    if launch.get('pair_attempt') is not None:
        retained['pair_attempt'] = launch['pair_attempt']
    receipt.update(tails=tails, artifact_sha256=retained['artifact_sha256'],
                   process_samples=retained['process_samples'],
                   source_receipt=folder.name)
    return retained, receipt


def verify_residual(data):
    require(data['stage'] == 'residual', 'Expected the governed residual account')
    # The same serial six-row matrix and shipping observer controls apply as for the baseline.
    verify({**data, 'stage': 'baseline'})
    selected = read(HORIZON_DECISION_FIXTURE)
    build = data['builds']
    require(selected['disposition'] == 'redraw' and
            all(build[key] == value for key, value in selected['build'].items()),
            'The governed receipts must use the recorded WP3 shipping release')
    require(re.fullmatch(r'[0-9a-f]{40}', data['evaluator']), 'Missing evaluator source identity')
    for key in ('shader_sha256', 'shader_constants_sha256'):
        require(data['shader_inputs'][key] == build[key], f'The running release used different {key}')
    for recipe, scene in ROWS:
        target = f'{recipe}/{scene}'
        artifact = build['wasm_sha256' if recipe == 'chrome' else 'v1_game_sha256']
        for number, arm in ARMS:
            name = f'{target}/{number}-{arm}'
            run = data['rows'][target][f'{number}-{arm}']
            verify_run(run, name, recipe, arm, artifact, build['commit'])


def verify_run(run, name, recipe, arm, artifact, build_id):
    require(run['artifact_sha256'] == artifact and run['build'] == build_id and
            run['locks_held'] is True and run['fixed_workload'] is (arm == 'fixed'),
            f'{name}: unlike launched take')
    require(run['process_samples'] > 0 and all(len(series) == 3 for series in run['host'].values()),
            f'{name}: missing host samples')
    meta = run['meta']
    first, last = meta['route_ticks']
    presents = run['presents']
    check_route_coverage(recipe, [(row[0], row[2]) for row in presents], first, last)
    require(all(left[0] < right[0] and left[1] < right[1] and left[2] <= right[2]
                for left, right in zip(presents, presents[1:])), f'{name}: unordered present receipt')
    active = [row for row in presents if first <= row[2] <= last]
    require(len(active) == meta['presented_submissions'] and
            run['present_intervals']['ms'] == distribution(
                right[0] - left[0] for left, right in zip(active, active[1:])),
            f'{name}: cadence differs from submitted presents')
    tails = tail_account(active, presents, run['refreshes'], run['samples'])
    require(run['miss_links'] == compact_miss_links(tails), f'{name}: refresh miss links differ')
    if recipe != 'chrome':
        refreshes = run['refreshes']
        normal = normal_refreshes(refreshes)
        require(normal and all(left[0] < right[0] for left, right in zip(refreshes, refreshes[1:])) and
                Counter(place for _, place in refreshes) == meta['refresh_outcomes'] and
                Counter(place for _, place in normal) == meta['normal_refresh_outcomes'],
                f'{name}: Mac refresh opportunities differ from the route ledger')
    gpu = run['gpu_receipts']
    ids = {row[0] for row in gpu}
    require(len(ids) == len(gpu) == meta['detailed_records'] and ids <= {row[1] for row in active},
            f'{name}: detailed samples differ from submitted IDs')
    timed = [row for row in gpu if row[1] is not None]
    require(all(span > 0 and horizon is not None and horizon >= 0 and air is not None and air >= 0
                for _, span, horizon, air, _ in timed),
            f'{name}: missing shipping redraw in a timed batch')
    require(all(horizon is None and air is None and fault
                for _, span, horizon, air, fault in gpu if span is None)
            and len(gpu) - len(timed) <= meta['batch_refusals'],
            f'{name}: missing timing without a reported refusal')
    require(distribution(row[1] / 1e6 for row in timed) == run['gpu_span_ms'] and
            all(gpu_receipt(sample) in gpu for sample in run['samples']),
            f'{name}: GPU distribution or example samples differ from submitted timings')


def account(session, fixture, output):
    identity = read(session / 'session.json')
    build = identity['measured_build']
    compact = {'stage': 'residual', 'session': session.name,
               'builds': build, 'evaluator': identity['source']['commit'],
               'shader_inputs': {
                   'shader_sha256': {key: identity['input_sha256'][key] for key in build['shader_sha256']},
                   'shader_constants_sha256': showcase.sha256(
                       ROOT / 'crates/thrum-render/src/shader_constants.rs'),
               },
               'rows': {}}
    full = {'identity': identity, 'rows': {}}
    for recipe, scene in ROWS:
        row = f'{recipe}/{scene}'
        compact['rows'][row], full['rows'][row] = {}, {}
        for number, arm in ARMS:
            key = f'{number}-{arm}'
            folder = session / f'{number}-{recipe}-{scene}-{arm}'
            compact['rows'][row][key], full['rows'][row][key] = build_take(folder, recipe, scene, arm)
    verify_residual(compact)
    fixture.write_bytes(gzip.compress(json.dumps(compact, separators=(',', ':')).encode(), mtime=0))
    showcase.write_json(output, full)


def read_residual():
    with gzip.open(FIXTURE, 'rt') as stream:
        return json.load(stream)


def check_residual(target):
    data = read_residual()
    verify_residual(data)
    for recipe, scene in ROWS:
        if (recipe == 'chrome') != (target == 'chrome-webgpu'):
            continue
        row = data['rows'][f'{recipe}/{scene}']
        spans = [row[f'{n}-detailed']['gpu_span_ms'] for n in (1, 2)]
        cadence = [row[f'{n}-control']['present_intervals']['ms'] for n in (1, 2)]
        refused = [len(row[f'{n}-detailed']['gpu_receipts']) - span['n']
                   for n, span in enumerate(spans, 1)]
        print(f'{recipe}/{scene}: GPU span p50/p95 {[(v["p50"], v["p95"]) for v in spans]} ms, '
              f'control cadence p50/p95 {[(v["p50"], v["p95"]) for v in cadence]} ms')
        print(f'  timed redraw and air reader executions {[v["n"] for v in spans]}, '
              f'zero observed skips, untimed receipts {refused}')
        if recipe == 'mac-apple':
            print(f'  GPU median headroom at {BUDGET_MS} ms: '
                  f'{[round(BUDGET_MS - v["p50"], 3) for v in spans]} ms')
    print(f'PASS: {target} governed shipping-redraw receipt checks')
    from showcase_cost_headroom import check_paired_cost
    check_paired_cost(target)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('session', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--fixture', type=Path, default=FIXTURE)
    args = parser.parse_args()
    account(args.session, args.fixture, args.output)
