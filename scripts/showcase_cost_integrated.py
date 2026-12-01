"""Account for the post-WP7 shipping release and rebuilt WP1 baseline."""

import argparse
from collections import Counter
from datetime import datetime
import gzip
import hashlib
import json
from pathlib import Path
import re
import shutil
from statistics import median
import tarfile
import tempfile

import run_v1_showcase as showcase
from showcase_cost import BUILDS, PAIR_ARMS, UNMEASURED_VALLEY, check_arm, distribution, read, require
from showcase_cost_capture import ROOT, ROWS, paired_host_samples, verify_observer_host, verify_paired_host
from showcase_cost_headroom import present_call_account, refresh_sources, verify_refresh_sources
from showcase_cost_repair import BUDGET_MS, FIXED_ARMS, arm_key, verify_order, workload_distance
from showcase_cost_residual import build_take, verify_run

FIXTURE = ROOT / 'tests/fixtures/v1-frame-cost/integrated.json.gz'
BASELINE = 'ca763a6d1be3ba26ae6f56a6c81c92acc8144a1b'
SHIPPING = '358b7d42c6e1217ad0699251a3e2f2469b9a6aaf'
# Digests of the canonicalized rebuild manifests retained with the target receipts.
RELEASE_MANIFESTS = {
    'parent': '40298073ba6c6ffa1bf7ede523e16c16316980c0854bb3b653b481d3adbc9453',
    'candidate': 'f1b3708d30df2e556b025ab995e369e167fe2ab3ee21eddd3c903f872539d868',
}
ORIGINAL_DEFICIT_MS = {'valley': 2.08, 'exit': 4.30}
QUANTILES = ('p50', 'p95')
ENCODE_PHASES = {'encoding the scene', 'submitting the scene and presenting the drawable'}


def delta(left, right):
    return [round(left[q] - right[q], 6) for q in QUANTILES]


def ordinary_misses(run):
    """Attribute the observed deadline outcome and leave unknown root causes open."""
    counts = Counter()
    for (target, outcome, _, _), (joined_target, phase) in zip(
            run['miss_links'], run['deadline_phases'], strict=True):
        require(target == joined_target, 'Worker and interval deadline clocks differ')
        if outcome == 'frame_slot' or (outcome == 'encode_submit' and phase in ENCODE_PHASES):
            scope = 'frame'
        elif outcome in ('late_request', 'display_link'):
            scope = 'host'
        else:
            scope = 'unresolved'
        counts[scope, outcome, phase or 'no joined phase'] += 1
    return [[*key, count] for key, count in sorted(counts.items())]


def compare(row, recipe, scene):
    result = {}
    for arm in ('control', 'detailed', 'fixed'):
        if arm_key(1, 'parent', arm) not in row:
            continue
        pairs = [[row[arm_key(n, label, arm)] for label in BUILDS] for n in (1, 2)]
        metrics = [[take['present_intervals']['ms'] if arm == 'control' else take['gpu_span_ms']
                    for take in pair] for pair in pairs]
        arm_result = {
            'workload_distance': [workload_distance(*pair) for pair in pairs],
            'baseline_minus_shipping_ms': [delta(*pair) for pair in metrics],
            'repeat_spread_ms': {label: [abs(value) for value in delta(metrics[0][i], metrics[1][i])]
                                 for i, label in enumerate(BUILDS)},
        }
        if recipe == 'mac-apple' and arm == 'detailed':
            budget = dict.fromkeys(QUANTILES, BUDGET_MS)
            arm_result['shipping_headroom_ms'] = [delta(budget, after) for _, after in metrics]
            original = ORIGINAL_DEFICIT_MS[scene]
            arm_result['historical_median_deficit_ms'] = original
            arm_result['historical_minus_rebuilt_baseline_p50_ms'] = [
                round(BUDGET_MS + original - before['p50'], 6) for before, _ in metrics]
        if recipe != 'chrome' and arm == 'control':
            arm_result['actual_present_calls'] = [
                {label: present_call_account(take) for label, take in zip(BUILDS, pair, strict=True)}
                for pair in pairs]
            arm_result['ordinary_outcomes'] = [
                {label: take['meta']['normal_refresh_outcomes'] for label, take in zip(BUILDS, pair, strict=True)}
                for pair in pairs]
            arm_result['ordinary_miss_attribution'] = [
                {label: ordinary_misses(take) for label, take in zip(BUILDS, pair, strict=True)}
                for pair in pairs]
        result[arm] = arm_result
    return result


def verify_release_manifest(label, build):
    manifest = json.dumps(build, sort_keys=True, separators=(',', ':')).encode()
    require(hashlib.sha256(manifest).hexdigest() == RELEASE_MANIFESTS[label],
            f'{label}: the release or shader manifest differs from the measured build')


def stage_release_cooker(label, stage, measured_manifest, release_archive):
    """Stage the measured cooker after validating all other rebuilt release inputs."""
    manifest_path = stage / 'artifacts.json'
    rebuilt = read(manifest_path)
    digest = read(measured_manifest)['thrum_cook_sha256']
    normalized = {**rebuilt, 'thrum_cook_sha256': digest}
    verify_release_manifest(label, normalized)
    cooker = stage / 'thrum-cook'
    require(showcase.sha256(cooker) == rebuilt['thrum_cook_sha256'],
            f'{label}: rebuilt cooker differs from its manifest')
    with tempfile.TemporaryDirectory(dir=stage) as scratch:
        retained = Path(scratch) / 'thrum-cook'
        with tarfile.open(release_archive, 'r:gz') as archive:
            with archive.extractfile('thrum-cook') as source, retained.open('wb') as output:
                shutil.copyfileobj(source, output)
        require(showcase.sha256(retained) == digest, f'{label}: retained cooker differs from measured identity')
        retained.chmod(cooker.stat().st_mode & 0o777)
        retained.replace(cooker)
    showcase.write_json(manifest_path, normalized)
    return rebuilt['thrum_cook_sha256'], digest


def verify_identity(data):
    require(data['stage'] == 'integrated', 'Expected the integrated comparison')
    require(set(data['rows']) == {'/'.join(row) for row in ROWS}, 'Missing a complete route or recipe')
    builds = data['identity']['builds']
    require(set(builds) == set(BUILDS), 'Expected two rebuilt release artifacts')
    baseline, shipping = (builds[label] for label in BUILDS)
    require(baseline['commit'] == BASELINE and shipping['commit'] == SHIPPING,
            'Unexpected WP1 source or post-WP7 shipping release')
    for label, build in builds.items():
        verify_release_manifest(label, build)
    identity = data['identity']
    before, after = (identity[key] for key in ('host_before', 'host_after'))
    matched = ('os', 'machine', 'gpu_displays', 'chrome')
    # pmset also reports transient sleep assertions and battery charge in these fields.
    modes = [re.findall(r'^\s*powermode\s+(\d+)', host['power_settings'], re.M)
             for host in (before, after)]
    require(all(before[key] == after[key] for key in matched) and
            before['power'].splitlines()[0] == after['power'].splitlines()[0] and
            modes[0] and modes[0] == modes[1],
            'Host configuration changed during the comparison')
    expected_power = [before['power'].splitlines()[0], modes[0][0]]
    require(all(run['host_samples']['power_profiles'] == [expected_power, expected_power]
                for row in data['rows'].values() for name, run in row.items() if name != 'comparison'),
            'A take used a different power profile from the comparison')


def verify_row(row, builds, recipe, scene):
    governed = {arm_key(*entry) for entry in PAIR_ARMS}
    require(governed <= row.keys(), 'Missing a shipping control or detailed arm')
    needs_fixed = any(workload_distance(row[arm_key(number, 'parent', arm)],
                                       row[arm_key(number, 'candidate', arm)])
                      for number in (1, 2) for arm in ('control', 'detailed'))
    arms = PAIR_ARMS + (FIXED_ARMS if needs_fixed else [])
    require(set(row) == {arm_key(*entry) for entry in arms} | {'comparison'},
            'Missing equal-work diagnostics or unexpected fixed takes')
    selection = showcase.exit_rows()[recipe]['expect']
    for number, label, arm in arms:
        key = arm_key(number, label, arm)
        run, build = row[key], builds[label]
        check_arm(run, recipe, scene, arm, build, selection)
        if scene == 'valley' and arm != 'control':
            states = [sample['source_passes_ns'] for sample in run['samples']]
            require(any(UNMEASURED_VALLEY <= source.keys() for source in states) and
                    all(source[name] is None for source in states for name in UNMEASURED_VALLEY & source.keys()),
                    'The valley has no source sample with the executed unmeasured work')
        artifact = build['wasm_sha256' if recipe == 'chrome' else 'v1_game_sha256']
        verify_run(run, key, recipe, arm, artifact, label)
        require(len(run['host_samples']['jobs']) <= run['host_samples']['process_samples'] == run['process_samples'],
                f'{key}: process sample count differs from the host trace')
        if recipe != 'chrome':
            verify_refresh_sources(run)
        else:
            require(run['callbacks']['ms'] == distribution(
                right - left for left, right in zip(run['raf'], run['raf'][1:])),
                'Browser callback spacing differs from its source clock')
        if label == 'parent':
            paired = row[arm_key(number, 'candidate', arm)]
            attempt = run['pair_attempt']
            require(re.fullmatch('[0-9a-f]{32}', attempt or '') and attempt == paired['pair_attempt'] and
                    run['meta'].get('thermal') == paired['meta'].get('thermal'),
                    'Separate or thermally unmatched pair attempts')
            verify_paired_host(run['host_samples'], paired['host_samples'])
    for number in (1, 2):
        for label in BUILDS:
            control, detailed = (row[arm_key(number, label, arm)] for arm in ('control', 'detailed'))
            try:
                verify_observer_host(control, detailed)
            except ValueError as error:
                raise ValueError(f'{recipe}/{scene} order {number} {label} observer comparison: {error}') from error
    verify_order(row, (('detailed', 'control'), ('control', 'detailed')))
    if needs_fixed:
        verify_order(row, (('fixed',), ('fixed',)))
    require(row['comparison'] == compare(row, recipe, scene), 'Recomputed recovery, spread or headroom differs')


def observed_range(run):
    return [run['meta'][key] for key in ('observed_start', 'observed_end')]


def verify_matrix_order(rows, replacements):
    ordered = []
    completed_replacements = {}
    for number, recipes, arms in ((1, ROWS, ('detailed', 'control')),
                                  (2, ROWS[::-1], ('control', 'detailed'))):
        labels = BUILDS if number == 1 else BUILDS[::-1]
        for recipe, scene in recipes:
            name = f'{recipe}/{scene}'
            keys = [arm_key(number, label, arm) for arm in arms for label in labels]
            row = rows[name]
            if replacement := replacements.get(f'{number}/{name}'):
                require(set(replacement['original_ranges']) == set(keys) and replacement['reason'],
                        'A drift retake must replace the whole row order')
                original = [replacement['original_ranges'][key] for key in keys]
                retake = [observed_range(row[key]) for key in keys]
                completed_replacements[f'{number}/{name}'] = retake[0][0]
                ordered.extend(original)
            else:
                ordered.extend(observed_range(row[key]) for key in keys)
    require(all(datetime.fromisoformat(start) < datetime.fromisoformat(end) for start, end in ordered) and
            all(datetime.fromisoformat(left[1]) <= datetime.fromisoformat(right[0])
                for left, right in zip(ordered, ordered[1:])), 'The six-row sweeps overlap or change order')
    require(completed_replacements.keys() == replacements.keys() and
            all(datetime.fromisoformat(ordered[-1][1]) < datetime.fromisoformat(start)
                for start in completed_replacements.values()), 'Invalid drift retake location or clock')


def account(session, fixture, output):
    identity = read(session / 'session.json')
    compact = {'stage': 'integrated', 'identity': identity, 'rows': {}}
    full = {'identity': identity, 'rows': {}}
    for recipe, scene in ROWS:
        name = f'{recipe}/{scene}'
        row, report = {}, {}
        compact['rows'][name], full['rows'][name] = row, report
        for number, label, arm in PAIR_ARMS + FIXED_ARMS:
            key = arm_key(number, label, arm)
            folder = session / f'{number}-{recipe}-{scene}-{label}-{arm}'
            if not (folder / 'host-load.json').is_file():
                continue
            receipt, evidence = build_take(folder, recipe, scene, arm, legacy_atmosphere=label == 'parent')
            receipt['host_samples'] = evidence['host_samples'] = paired_host_samples(folder)
            if recipe == 'chrome':
                first, last = receipt['meta']['route_ticks']
                runtime = read(folder / 'browser/runtime.json')
                receipt['raf'] = [event['raf_ms'] for event in runtime['opportunities']
                                  if first <= event['tick'] <= last]
            else:
                receipt['present_calls'], receipt['refresh_sources'] = refresh_sources(folder, receipt['refreshes'])
                receipt['deadline_phases'] = [
                    [miss['target_media_seconds'], miss.get('worker_at_deadline', {}).get('phase_at_deadline')]
                    for miss in evidence['tails']['ordinary_missed_refreshes']]
            row[key], report[key] = receipt, evidence
        row['comparison'] = report['comparison'] = compare(row, recipe, scene)
    verify_identity(compact)
    for recipe, scene in ROWS:
        verify_row(compact['rows'][f'{recipe}/{scene}'], identity['builds'], recipe, scene)
    verify_matrix_order(compact['rows'], identity.get('retakes', {}))
    for path, data in ((fixture, compact), (output, full)):
        path.write_bytes(gzip.compress(json.dumps(data, separators=(',', ':')).encode(), mtime=0))


def check_integrated(target):
    with gzip.open(FIXTURE, 'rt') as stream:
        data = json.load(stream)
    verify_identity(data)
    verify_matrix_order(data['rows'], data['identity'].get('retakes', {}))
    for recipe, scene in ROWS:
        if (recipe == 'chrome') != (target == 'chrome-webgpu'):
            continue
        row = data['rows'][f'{recipe}/{scene}']
        verify_row(row, data['identity']['builds'], recipe, scene)
        for arm, comparison in row['comparison'].items():
            print(f'{recipe}/{scene} {arm}: {json.dumps(comparison, sort_keys=True)}')
    negative_controls(data, target)
    print(f'PASS: {target} integrated shipping and rebuilt WP1 routes in both orders, five rejection controls')


def rejected(verify):
    try:
        verify()
    except ValueError:
        return
    raise ValueError('Integrated verifier accepted a negative control')


def negative_controls(data, target):
    builds = data['identity']['builds']
    identity = {**data['identity'], 'builds': {**builds, 'candidate': {**builds['candidate'], 'commit': BASELINE}}}
    rejected(lambda: verify_identity({**data, 'identity': identity}))
    recipe = 'chrome' if target == 'chrome-webgpu' else 'mac-apple'
    row = data['rows'][f'{recipe}/valley']
    key = arm_key(2, 'candidate', 'detailed')
    run = row[key]
    falsely_matched = {**row, key: {**run, 'pair_attempt': '0' * 32}}
    rejected(lambda: verify_row(falsely_matched, builds, recipe, 'valley'))
    drift = row.copy()
    for label, idle in (('parent', 50), ('candidate', 0)):
        arm = arm_key(2, label, 'detailed')
        take = row[arm]
        drift[arm] = {**take, 'host_samples': {**take['host_samples'], 'idle': [idle] * 8}}
    rejected(lambda: verify_row(drift, builds, recipe, 'valley'))
    observer_drift = row.copy()
    control_idle = row[arm_key(2, 'candidate', 'control')]['host_samples']['idle']
    idle = 100 if median(control_idle) < 50 else 0
    for label in BUILDS:
        arm = arm_key(2, label, 'detailed')
        take = row[arm]
        observer_drift[arm] = {**take, 'host_samples': {**take['host_samples'], 'idle': [idle] * 8}}
    rejected(lambda: verify_row(observer_drift, builds, recipe, 'valley'))
    fabricated_span = {**row, key: {**run, 'gpu_span_ms': {**run['gpu_span_ms'], 'p50': 0}}}
    rejected(lambda: verify_row(fabricated_span, builds, recipe, 'valley'))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('session', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--fixture', type=Path, default=FIXTURE)
    args = parser.parse_args()
    account(args.session, args.fixture, args.output)
