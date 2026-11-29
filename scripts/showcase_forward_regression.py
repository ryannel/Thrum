"""Verify the retained Apple tile forward opaque comparisons."""

from copy import deepcopy
from datetime import datetime
from math import isfinite
from statistics import median
import re

from run_v1_showcase import sha256
from showcase_cost import read, require
from showcase_cost_capture import OUTPUT, ROOT, ROUTES

FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/regression.json'
ENDPOINTS = ('optimized', 'failed')
ORDERS = (ENDPOINTS, ENDPOINTS[::-1])
PHASE_ONE = 0x3f800000


def digest(value, width=64):
    return isinstance(value, str) and re.fullmatch(f'[0-9a-f]{{{width}}}', value) is not None


def timing(value, *, allow_zero=False):
    return type(value) in (int, float) and isfinite(value) and (value > 0 or allow_zero and value == 0)


def by_tick(samples, context):
    result = {}
    for sample in samples:
        tick = sample['tick']
        require(type(tick) is int and tick >= 0 and tick not in result,
                f'{context}: invalid or repeated tick {tick}')
        result[tick] = sample
    require(result, f'{context}: missing samples')
    return result


def check_workload(receipt, route_digest, cooked_root):
    require(receipt['target'] == 'mac-metal' and receipt['device'] == 'Apple M3 Max'
            and receipt['recipe'] == 'AppleTile' and receipt['reconstruction'] == 'MetalFx'
            and receipt['format'] == 'Rgba16Float' and receipt['output'] == OUTPUT
            and receipt['extent'] == [1158, 749] and receipt['tier'] == 2
            and receipt['culling'] == 'Frustum' and receipt['edr'] == 2
            and receipt['route_sha256'] == route_digest and receipt['cooked_root'] == cooked_root,
            'Apple tile comparison changes the drawn workload or its input identity')


def passes(run):
    require(run['observer'] == 'stage timestamps, capture off' and digest(run['host_sha256']),
            'Missing capture-off or host receipt')
    samples = by_tick(run['samples'], run['build'])
    for row in samples.values():
        require(row['alpha_bits'] == PHASE_ONE and digest(row['pose_sha256'])
                and timing(row['forward_ns']) and timing(row['span_ns'])
                and row['forward_ns'] <= row['span_ns'], 'Invalid submitted pose or GPU stage sample')
    return samples


def draw_account(profile):
    require(profile['observer'] == 'Xcode Medium, Overlapping' and digest(profile['host_sha256'])
            and digest(profile['profile_host_sha256']) and digest(profile['trace_sha256'])
            and digest(profile['profile_sha256']) and timing(profile['pass_ns'])
            and timing(profile['frame_ns']) and profile['pass_ns'] <= profile['frame_ns'],
            'Missing timed Metal replay or host receipt')
    counts = profile['pipelines']
    require(counts and all(timing(cost) for cost in counts.values()), 'Missing forward pipeline timings')
    draws = {}
    for identity, pipeline, value, kind in profile['draws']:
        require(digest(identity) and identity not in draws and pipeline in counts, 'Invalid or duplicate draw identity')
        require((kind in ('timed', 'upper bound') and timing(value, allow_zero=True))
                or (kind == 'unmeasured' and value is None), 'Missing or invalid draw timing record')
        draws[identity] = (pipeline, value, kind)
    require(len(draws) == profile['issued_draws'] and any(kind == 'timed' for _, _, kind in draws.values()),
            'Missing individual forward draw timing or issued draw count')
    pipeline_total = sum(counts.values())
    timed_draws = sum(value for _, value, kind in draws.values() if kind == 'timed')
    # The profiler attributes shares rounded to 0.01%. Preserve the signed
    # remainder, which includes work it did not attribute and rounding.
    return draws, profile['pass_ns'] - pipeline_total, pipeline_total - timed_draws


def ordered(reports, field):
    starts = [datetime.fromisoformat(report[field]) for report in reports]
    return all(start.tzinfo is not None for start in starts) and starts[0] < starts[1]


def verify_regression(data):
    identities = data['releases']
    require(set(identities) == {'earlier', 'optimized', 'failed', 'integration'}, 'Missing release identity')
    for release in identities.values():
        require(digest(release['source'], 40) and digest(release['executable_sha256'])
                and digest(release['shader_sha256']), 'Missing game, executable or shader identity')
    require(set(data['rows']) == set(ROUTES), 'Missing valley or exit comparison')
    results = {}
    for scene, route_path in ROUTES.items():
        row = data['rows'][scene]
        route = read(route_path)
        route_ticks = set(range(route['origin_tick'], route['origin_tick'] + route['keys'][-1]['tick'] + 1))
        route_digest = row['route_sha256']
        require(route_digest == sha256(route_path)
                and all(release['routes'][scene] == route_digest for release in identities.values())
                and row['cooked_root'] == route['cooked_root']
                and all(release['cooked_roots'][scene] == row['cooked_root'] for release in identities.values()),
                f'{scene}: route or cooked input identity mismatch')
        historical = by_tick(row['historical'], scene)
        for sample in historical.values():
            require(timing(sample['optimized_ns']) and timing(sample['failed_ns']), f'{scene}: missing WP17 timing')
        exact_ticks = {tick for tick, sample in historical.items() if sample['exact_alpha']}
        require(exact_ticks and row['trace_tick'] in exact_ticks and historical.keys() <= route_ticks,
                f'{scene}: missing historical exact-alpha cohort')
        require(all(timing(historical[tick]['exact_failed_ns']) and timing(historical[tick]['exact_optimized_ns'])
                    for tick in exact_ticks), f'{scene}: missing exact-alpha WP17 timing')
        historical_delta = median(sample['failed_ns'] - sample['optimized_ns'] for sample in historical.values())
        exact_delta = median(historical[tick]['exact_failed_ns'] - historical[tick]['exact_optimized_ns']
                             for tick in exact_ticks)
        require(len(row['blocks']) == len(ORDERS), f'{scene}: missing a capture-off repeat')
        results[scene] = []
        for order, block in zip(ORDERS, row['blocks'], strict=True):
            takes = block['capture_off']
            profiles = block['metal_profiles']
            require(len(takes) == len(profiles) == len(order),
                    f'{scene}: missing capture-off or timed Metal replay arm')
            require(tuple(take['build'] for take in takes) == order
                    and tuple(profile['build'] for profile in profiles) == order
                    and ordered(takes, 'started_at') and ordered(profiles, 'profiled_at'),
                    f'{scene}: controls or replay profiles are out of order')
            for take, profile in zip(takes, profiles, strict=True):
                check_workload(take, route_digest, row['cooked_root'])
                check_workload(profile, route_digest, row['cooked_root'])
                require(digest(take['executable_sha256']) and take['executable_sha256'] == profile['executable_sha256']
                        and digest(take['source'], 40) and take['source'] == identities[take['build']]['source'],
                        f'{scene}: capture/control build mismatch')
            samples = {take['build']: passes(take) for take in takes}
            old, new = (samples[arm] for arm in ENDPOINTS)
            require(old.keys() == new.keys() == route_ticks
                    and all(old[tick]['pose_sha256'] == new[tick]['pose_sha256'] for tick in old),
                    f'{scene}: capture-off comparison has unmatched poses')
            for profile in profiles:
                require(profile['tick'] == row['trace_tick'] and profile['pose_sha256'] ==
                        samples[profile['build']][row['trace_tick']]['pose_sha256'],
                        f'{scene}: trace is from a different submitted pose')
            accounts = {profile['build']: draw_account(profile) for profile in profiles}
            old_draws, old_pass, old_unmeasured = accounts['optimized']
            new_draws, new_pass, new_unmeasured = accounts['failed']
            paired_draws = old_draws.keys() & new_draws.keys()
            timed_pairs = {key for key in paired_draws if old_draws[key][2] == new_draws[key][2] == 'timed'}
            require(timed_pairs,
                    f'{scene}: no matched draw with timing on both endpoints')
            deltas = {tick: new[tick]['forward_ns'] - old[tick]['forward_ns'] for tick in exact_ticks}
            residuals = [historical[tick]['exact_failed_ns'] - historical[tick]['exact_optimized_ns'] - elapsed
                         for tick, elapsed in deltas.items()]
            results[scene].append({
                'historical_count': len(historical), 'historical_ns': historical_delta,
                'exact_count': len(exact_ticks), 'historical_exact_ns': exact_delta,
                'capture_off_count': len(old), 'capture_off_ns': median(deltas.values()),
                'gpu_span_ns': median(new[tick]['span_ns'] - old[tick]['span_ns'] for tick in exact_ticks),
                'source_residual_ns': median(residuals),
                'draws_matched': len(paired_draws),
                'draws_added': len(new_draws.keys() - old_draws.keys()),
                'draws_removed': len(old_draws.keys() - new_draws.keys()),
                'timed_draws_matched': len(timed_pairs),
                'matched_draw_delta_ns': sum(new_draws[key][1] - old_draws[key][1] for key in timed_pairs),
                'pass_wide_remainder_ns': new_pass - old_pass,
                'unattributed_pipeline_remainder_ns': new_unmeasured - old_unmeasured,
            })
    return results


def negative_controls(data):
    controls = (
        ('changed drawn extent', lambda row: row['capture_off'][0].update(extent=[2316, 1497])),
        ('unmatched pose', lambda row: row['capture_off'][0]['samples'][0].update(pose_sha256='f' * 64)),
        ('missing draw timings', lambda row: row['metal_profiles'][0].update(draws=[])),
    )
    for name, change in controls:
        altered = deepcopy(data)
        change(altered['rows']['valley']['blocks'][0])
        try:
            verify_regression(altered)
        except ValueError:
            continue
        raise ValueError(f'Negative control accepted: {name}')
    return len(controls)


def check_regression(target):
    require(target == 'mac-metal', 'Forward opaque regression proof is specific to mac-metal')
    data = read(FIXTURE)
    result = verify_regression(data)
    require(data['comparison'] == result, 'Forward comparison differs from its samples')
    controls = negative_controls(data)
    unresolved = []
    for scene, runs in result.items():
        first, second = runs
        spread = abs(first['capture_off_ns'] - second['capture_off_ns'])
        residuals = [round(run['source_residual_ns'] / 1e6, 3) for run in runs]
        print(f'{scene} historical exact-alpha residual by order {residuals} ms, repeat spread {spread/1e6:.3f} ms')
        if spread >= abs(first['historical_exact_ns']) or any(abs(run['source_residual_ns']) > spread for run in runs):
            unresolved.append(scene)
    require(not unresolved, f'Historical forward increase remains unresolved on {", ".join(unresolved)}')
    print(f'PASS: mac-metal forward opaque attribution on valley and exit, {controls} rejection controls')
