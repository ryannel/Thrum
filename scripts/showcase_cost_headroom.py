"""Check the combined WP7 release against the reviewed redraw control."""

import argparse
from bisect import bisect_left
from collections import Counter
from copy import deepcopy
import gzip
import hashlib
import json
from pathlib import Path
import re

from showcase_cost import (
    BUILDS, PAIR_ARMS, check_arm, csv_dict, distribution, normal_refreshes, read, require,
)
from showcase_cost_capture import ROOT, ROWS
from showcase_cost_repair import (
    BUDGET_MS, FIXED_ARMS, arm_key, compact_miss_links, tail_account, verify_order, workload_distance,
)
from showcase_cost_residual import build_take, verify_run

FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/frame-headroom.json.gz'
FRAME_SIDE = ('frame_slot', 'encode_submit')
REQUEST_PLACES = frozenset((*FRAME_SIDE, 'drawable', 'late_request', 'display_link'))
APPLE_ROWS = ('mac-apple/valley', 'mac-apple/exit')
REVIEWED_REDRAW_SOURCE = 'a0330190654d54bb00548b021302d2b3e6852e75e0811084c12475d3cd6a2f6d'


def refresh_sources(folder, recorded):
    ledger = csv_dict(folder / 'refresh-account.tsv')
    by_target = {float(row['target_media_seconds']): row for row in ledger}
    calls = sorted([float(row['present_call_media_seconds']), int(row['submission_id']),
                    float(row['target_media_seconds'])]
                   for row in ledger if row['submission_id'])
    opportunities = [[target, by_target[target]['request_place'], by_target[target]['interval_submission_id']]
                     for target, _ in recorded]
    return calls, opportunities


def verify_refresh_sources(run):
    """Reconstruct the outcome from actual present calls and the independent request outcome."""
    previous = {target: prior for (prior, _), (target, _) in zip(run['refreshes'], run['refreshes'][1:])}
    expected = dict(normal_refreshes(run['refreshes']))
    calls = run['present_calls']
    call_times = [row[0] for row in calls]
    presented = {row[1]: row[0] / 1000 for row in run['presents']}
    require(all(left[0] < right[0] and left[1] < right[1] for left, right in zip(calls, calls[1:])) and
            all(submission in presented and when <= presented[submission] + .5e-9
                for when, submission, _ in calls),
            'The present-call clock differs from the submitted frames')
    first_target, last_target = run['refreshes'][0][0], run['refreshes'][-1][0]
    require({submission for submission, observed in presented.items() if first_target <= observed <= last_target}
            <= {submission for _, submission, _ in calls}, 'An observed route present has no present-call timestamp')
    require([row[0] for row in run['refresh_sources']] == [row[0] for row in run['refreshes']],
            'Refresh source targets differ from the interval ledger')
    for target, request, submission in run['refresh_sources']:
        require(request in REQUEST_PLACES, f'{target:.9f}: unrecognized request outcome')
        if target not in expected:
            continue
        # The requested-call and interval timestamps share the ledger clock.
        first, end = (bisect_left(call_times, bound) for bound in (previous[target], target))
        present_id = str(calls[end - 1][1]) if first < end else ''
        place = request if first == end else 'served' if first + 1 == end else 'encode_submit'
        require(submission == present_id and place == expected[target],
                f'{target:.9f}: present calls or request outcome contradict the reported interval')


def verify_builds(builds):
    require(set(builds) == set(BUILDS), 'The reviewed redraw control and combined release are required')
    for build in builds.values():
        require(build['dirty'] is False and build['built_by_this_run'] is True and
                re.fullmatch('[0-9a-f]{40}', build['commit']) and all(
                    re.fullmatch('[0-9a-f]{64}', build[key]) for key in (
                        'wasm_sha256', 'v1_game_sha256', 'shader_constants_sha256')) and
                build['shader_sha256'] and all(re.fullmatch('[0-9a-f]{64}', digest)
                                               for digest in build['shader_sha256'].values()),
                'Missing release or shader inputs')
    parent, candidate = (builds[label] for label in BUILDS)
    source = {key: parent[key] for key in ('commit', 'shader_sha256', 'shader_constants_sha256')}
    source_bytes = json.dumps(source, sort_keys=True, separators=(',', ':')).encode()
    require(hashlib.sha256(source_bytes).hexdigest() == REVIEWED_REDRAW_SOURCE,
            'The paired control must come from the reviewed redraw source')
    require(parent['commit'] != candidate['commit'] and parent['v1_game_sha256'] != candidate['v1_game_sha256'],
            'The candidate must be a different native release')


def verify_pairs(data, rows):
    require(data['stage'] == 'frame-headroom', 'The combined release pairs are required')
    verify_builds(data['builds'])
    from run_v1_showcase import exit_rows
    configs = exit_rows()
    for recipe, scene in rows:
        name = f'{recipe}/{scene}'
        require(name in data['rows'], f'Missing route {name}')
        row = data['rows'][name]
        governed = {arm_key(*entry) for entry in PAIR_ARMS}
        require(governed <= row.keys(), f'{name}: missing comparison order or arm')
        fixed = {arm_key(*entry) for entry in FIXED_ARMS}
        arms = PAIR_ARMS
        if row.keys() & fixed or any(
                workload_distance(row[arm_key(number, 'parent', arm)], row[arm_key(number, 'candidate', arm)])
                for number in (1, 2) for arm in ('control', 'detailed')):
            arms = PAIR_ARMS + FIXED_ARMS
        require(set(row) == {arm_key(*entry) for entry in arms}, f'{name}: missing matching fixed-workload arms')
        for number, label, arm in arms:
            key = arm_key(number, label, arm)
            run, build = row[key], data['builds'][label]
            entry = f'{name}/{key}'
            check_arm(run, recipe, scene, arm, build, configs[recipe]['expect'])
            artifact = build['wasm_sha256' if recipe == 'chrome' else 'v1_game_sha256']
            verify_run(run, entry, recipe, arm, artifact, label)
            if recipe != 'chrome':
                verify_refresh_sources(run)
            if label == 'parent':
                paired = row[arm_key(number, 'candidate', arm)]
                attempt = run['pair_attempt']
                require(re.fullmatch('[0-9a-f]{32}', attempt or '') and attempt == paired['pair_attempt'],
                        f'{entry}: separate pair attempts')
                require(run['meta'].get('thermal') == paired['meta'].get('thermal'),
                        f'{entry}: unmatched thermal states')
        verify_order(row, (('detailed', 'control'), ('control', 'detailed')))
        if fixed <= row.keys():
            verify_order(row, (('fixed',), ('fixed',)))


def present_call_account(run):
    first, last = run['refreshes'][0][0], run['refreshes'][-1][0]
    calls = [(when, submission, target) for when, submission, target in run['present_calls']
             if first <= when <= last]
    gaps = [(later[0] - earlier[0], earlier[1], later[1]) for earlier, later in zip(calls, calls[1:])]
    require(gaps, 'The route has fewer than two actual present calls')
    worst, previous, following = max(gaps)
    return {'cadence_ms': distribution(gap * 1000 for gap, _, _ in gaps),
            'callback_target_to_call_ms': distribution((when - target) * 1000 for when, _, target in calls),
            'worst_call_gap': {'ms': worst * 1000, 'submissions': [previous, following]}}


def report_route(row, name):
    frame_misses = Counter()
    headroom = []
    quantiles = ('p50', 'p95')
    detailed = {label: [row[arm_key(number, label, 'detailed')]['gpu_span_ms'] for number in (1, 2)]
                for label in BUILDS}
    for number in (1, 2):
        counts = {label: dict(Counter(place for _, place in
                                      normal_refreshes(row[arm_key(number, label, 'control')]['refreshes'])))
                  for label in BUILDS}
        before, after = (detailed[label][number - 1] for label in BUILDS)
        headroom.append([round(BUDGET_MS - after[q], 6) for q in quantiles])
        savings = [round(before[q] - after[q], 6) for q in quantiles]
        frame_misses.update(cause for cause in FRAME_SIDE if counts['candidate'].get(cause, 0))
        print(f'{name} order {number}: headroom p50/p95 {headroom[-1]} ms, '
              f'pair savings {savings} ms, ordinary intervals {counts}')
        for label in BUILDS:
            calls = present_call_account(row[arm_key(number, label, 'control')])
            print(f'  {label} present-call account: {calls}')
    spread = {label: [round(abs(takes[0][q] - takes[1][q]), 6) for q in quantiles]
              for label, takes in detailed.items()}
    print(f'{name} repeat spread p50/p95: {spread} ms')
    return headroom, sorted(cause for cause, orders in frame_misses.items() if orders == 2)


def verify_headroom(data):
    verify_pairs(data, [row for row in ROWS if row[0] == 'mac-apple'])
    deficits = []
    for name in APPLE_ROWS:
        headroom, causes = report_route(data['rows'][name], name)
        if any(value <= 0 for repeat in headroom for value in repeat) or causes:
            deficits.append(f'{name}: headroom {headroom} ms, reproduced frame-side causes {causes}')
    require(not deficits, '8.33 ms combined repair gate remains open. ' + ' | '.join(deficits))


def negative_controls(data):
    """Reject an old residual, an incomplete order and a cause contradicted by the raw ledger."""
    old_residual = {**data, 'stage': 'residual'}
    omitted = deepcopy(data)
    del omitted['rows'][APPLE_ROWS[1]]['2-candidate-detailed']
    relabelled = deepcopy(data)
    runs = [relabelled['rows'][row][f'{n}-candidate-control'] for row in APPLE_ROWS for n in (1, 2)]
    # Turn a slot miss into a claimed host miss and update the derived counts
    # and joins. The independent request witness must reject the relabel.
    for run in runs:
        slot = next((target for target, place in normal_refreshes(run['refreshes'])
                     if place == 'frame_slot'), None)
        if slot is not None:
            claim = 'late_request'
            break
    else:
        run = runs[0]
        slot = normal_refreshes(run['refreshes'])[0][0]
        claim = 'frame_slot'
    run['refreshes'] = [[target, claim if target == slot else place] for target, place in run['refreshes']]
    run['meta']['refresh_outcomes'] = dict(Counter(place for _, place in run['refreshes']))
    run['meta']['normal_refresh_outcomes'] = dict(Counter(place for _, place in normal_refreshes(run['refreshes'])))
    first, last = run['meta']['route_ticks']
    active = [row for row in run['presents'] if first <= row[2] <= last]
    run['miss_links'] = compact_miss_links(tail_account(active, run['presents'], run['refreshes'], run['samples']))
    for invalid in (old_residual, omitted, relabelled):
        try:
            verify_pairs(invalid, [row for row in ROWS if row[0] == 'mac-apple'])
        except ValueError:
            continue
        raise ValueError('Headroom verifier accepted a negative control')


def account(session, fixture):
    builds = read(session / 'session.json')['builds']
    compact = {'stage': 'frame-headroom', 'builds': builds, 'rows': {}}
    for recipe, scene in ROWS:
        row = {}
        for number, label, arm in PAIR_ARMS + FIXED_ARMS:
            folder = session / f'{number}-{recipe}-{scene}-{label}-{arm}'
            if not (folder / 'host-load.json').is_file():
                continue
            receipt, _ = build_take(folder, recipe, scene, arm)
            if recipe != 'chrome':
                receipt['present_calls'], receipt['refresh_sources'] = refresh_sources(folder, receipt['refreshes'])
            row[arm_key(number, label, arm)] = receipt
        if row:
            compact['rows'][f'{recipe}/{scene}'] = row
    fixture.write_bytes(gzip.compress(json.dumps(compact, separators=(',', ':')).encode(), mtime=0))


def read_pairs():
    require(FIXTURE.is_file(), 'No paired shipping release receipts are staged')
    with gzip.open(FIXTURE, 'rt') as stream:
        return json.load(stream)


def check_paired_cost(target):
    data = read_pairs()
    rows = [(recipe, route) for recipe, route in ROWS
            if (recipe == 'chrome') == (target == 'chrome-webgpu')]
    verify_pairs(data, rows)
    for recipe, route in rows:
        takes = data['rows'][f'{recipe}/{route}']
        for arm in ('control', 'detailed', 'fixed'):
            spans = [(key, take['gpu_span_ms']['p50'], take['gpu_span_ms']['p95'])
                     for key, take in takes.items() if key.endswith(arm) and take['gpu_span_ms']['n']]
            if spans:
                print(f'{recipe}/{route} {arm} paired GPU span p50/p95 in ms {spans}')
    print(f'PASS: {target} combined release and redraw control in both orders')


def check_headroom(target):
    require(target == 'mac-metal', 'The combined frame headroom gate requires the Mac Metal target')
    data = read_pairs()
    verify_headroom(data)
    negative_controls(data)
    print('PASS: both governed Apple tile routes have headroom and resolve ordinary frame-side misses; three rejection controls')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('session', type=Path)
    parser.add_argument('fixture', type=Path)
    args = parser.parse_args()
    account(args.session, args.fixture)
