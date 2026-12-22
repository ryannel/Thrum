#!/usr/bin/env python3
"""Check the retained VEGETATION cost record against its actual target samples."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess

ROOT = Path(__file__).resolve().parents[1]
ASSETS = 'examples/v1-game/assets'
PIN = f'{ASSETS}/forest-crowns-source/walking-crown-v2-pins.json'
FAMILY_PIN = f'{ASSETS}/forest-family-source/family-pins.json'
PLANTINGS = f'{ASSETS}/vegetation/plantings.json'
EVIDENCE = Path('.orchestrate/evidence/VEGETATION/WP1/production-stand/stand.json')
RIDGE_EVIDENCE = Path('.orchestrate/evidence/VEGETATION/WP2/ridge.json')
STAGING_EVIDENCE = Path('.orchestrate/evidence/VEGETATION/WP5/staging.json')
RIDGE_WORKLOADS = ('inside-stand', 'crossover', 'grazing-ridge', 'reflected-basin')
STAGING_RIDGE_TAKES = (*RIDGE_WORKLOADS, 'ridge-walk')
STAGING_FOREST_ARMS = ('forest-reduced', 'forest-full')
STAGING_PHASES = ('held', 'travelling', 'off-trail', 'return')
STAGING_REQUIRED_KEYS = (
    'plants_tested', 'placements_derived', 'instance_buffer_writes', 'instance_bytes_written',
    'staging_cpu_ns', 'groups_visited', 'distinct_entries_visited', 'main_entry_visits',
    'secondary_entry_visits', 'sun_entry_visits', 'history_entry_visits',
    'comparison_entry_visits', 'bind_cpu_ns', 'prepared_bytes', 'index_bytes',
    'peak_scratch_bytes', 'gpu_instance_buffer_bytes',
)
BASIN_LEVEL_M = 1.44
# The walking fixture records the full ten-cascade Sun graph, with three extra
# outline samples on each of the first three cascades and both height passes.
# Keep this inventory independent of the measurements it validates.
SUN_PASSES = (
    'synthetic Sun shadow near', 'synthetic Sun shadow far',
    *(f'synthetic Sun cascade {index}' for index in range(2, 10)),
    *(f'synthetic Sun cascade {index} outline {sample}'
      for index in range(3) for sample in range(1, 4)),
    'synthetic Sun air shadow heights', 'synthetic Sun horizon heights',
)
PASSES = ('synthetic forward opaque', *SUN_PASSES)
ARMS = ('geometry', 'cutout', 'off')
TARGETS = ('mac-metal', 'chrome-webgpu')
TAKES = {
    'fixed-still': ('fixed', 'still'), 'fixed-crosswind': ('fixed', 'crosswind'),
    'walk-still': ('realtime', 'still'), 'walk-crosswind': ('realtime', 'crosswind'),
}
MEASUREMENT_TAKES = ('cover-geometry', 'cover-cutout', 'cost-off', 'cost-cutout', 'cost-geometry')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def digest(value, size):
    return isinstance(value, str) and len(value) == size and all(c in '0123456789abcdef' for c in value)


def identity(receipt, record, row):
    return (receipt['source_revision'] == record['revision']
            and receipt['binary_sha256'] == row['binary_sha256']
            and receipt['cooked_root'] == row['cooked_root']
            and receipt['plantings_blake3'] == record['plantings_blake3'])


def visual(folder, target, row, record):
    if set(row['takes']) != set(TAKES):
        raise ValueError(f'{target} is missing accepted visual receipts')
    seen = set()
    for take, (mode, wind) in TAKES.items():
        path = folder / target / f'{take}-receipt.json'
        data = path.read_bytes()
        visual = json.loads(data)
        diag = visual['diagnostics']
        if (row['takes'][take] != sha(data) or visual['target'] != target
                or visual['mode'] != mode or visual['wind'] != wind
                or visual['complete'] is not True
                or not visual['records']
                or visual['cooked_root'] != row['cooked_root']
                or diag['drawn'] != 1 or diag['draw_path'] != 'Some(Direct)' or diag['errors']
                or not identity(visual | {
                    'cooked_root': diag['cooked_root'], 'plantings_blake3': diag['plantings_blake3'],
                }, record, row)
                or diag['crown_representation'] != row['selected']):
            raise ValueError(f'{target}/{take} does not match the selected stand')
        frames = tuple(frame['rgba_sha256'] for frame in visual['records'])
        if not all(digest(frame, 64) for frame in frames) or frames in seen:
            raise ValueError(f'{target}/{take} has invalid or reused captured frames')
        seen.add(frames)
        hardware(visual['adapter'], target)


def hardware(adapter, target):
    adapter = json.dumps(adapter)
    if 'Apple M3 Max' not in adapter or 'Metal' not in adapter or any(
            bad in adapter.lower() for bad in ('swiftshader', 'llvmpipe')):
        raise ValueError(f'{target} is not the hardware target')


def pinned_publications():
    pins = json.loads((ROOT / PIN).read_bytes())
    if pins['version'] != 2 or set(pins['targets']) != set(TARGETS):
        raise ValueError('missing accepted WP5 walking pins for both targets')
    return {target: pins['targets'][target]['audition_generation_1'] for target in TARGETS}


def check_reservation(reservation, *, targets=None, target=None):
    claim = reservation['claim']
    target_ok = (reservation.get('targets') == list(targets) if targets is not None
                 else reservation.get('target') == target)
    if (claim['work_package'] != 'VEGETATION WP1' or claim['lease'] is not True
            or not digest(claim['id'], 32) or not target_ok
            or reservation['takes'] != list(MEASUREMENT_TAKES)
            or not 0 < reservation['finished_unix'] - reservation['started_unix'] <= 1800):
        raise ValueError('missing completed quiet reservation')


def source(record):
    if 'reservation' in record:
        check_reservation(record['reservation'], targets=TARGETS)
    elif 'reservations' in record:
        reservations = record['reservations']
        if not isinstance(reservations, dict) or set(reservations) != set(TARGETS):
            raise ValueError('missing completed quiet reservation')
        for target in TARGETS:
            check_reservation(reservations[target], target=target)
    else:
        raise ValueError('missing completed quiet reservation')
    for path, key in ((PIN, 'delivery_pin_sha256'), (PLANTINGS, 'plantings_sha256')):
        built = subprocess.check_output(['git', 'show', f'{record["revision"]}:{path}'], cwd=ROOT)
        if sha(built) != record[key] or sha((ROOT / path).read_bytes()) != record[key]:
            raise ValueError(f'{path} does not match the capture revision and this checkout')
    return pinned_publications()


def receipt(arm, target):
    frames = arm['samples']
    if len(frames) < 24 or len({frame['submission'] for frame in frames}) != len(frames):
        raise ValueError('missing or repeated steady submissions')
    for frame in frames:
        span = frame['frame_ns']
        if type(span) not in (int, float) or not math.isfinite(span) or span <= 0:
            raise ValueError('nonpositive or invalid whole-frame timestamp')
        # Chrome quantizes hardware timestamps. Equal endpoints report a
        # measured zero for that sample, distinct from an absent query.
        for name in PASSES:
            value = frame['passes_ns'].get(name)
            if (type(value) not in (int, float) or not math.isfinite(value)
                    or value < 0 or value == 0 and target != 'chrome-webgpu'):
                raise ValueError(f'{target} missing or invalid pass timestamp: {name}')
    for name in PASSES:
        if statistics.median(frame['passes_ns'][name] for frame in frames) <= 0:
            raise ValueError(f'{target} browser quantization obscured a whole pass measurement: {name}')
    return {
        'whole_ms': statistics.median(row['frame_ns'] for row in frames) / 1e6,
        'opaque_ms': statistics.median(row['passes_ns'][PASSES[0]] for row in frames) / 1e6,
        # Sum the measured Sun work per submission before taking the median.
        'shadow_ms': statistics.median(
            sum(frame['passes_ns'][name] for name in SUN_PASSES) for frame in frames) / 1e6,
        'frames': len(frames),
    }


def validate(record, folder):
    if (record['viewport'] != [1280, 720] or not isinstance(record['solar_hours'], (float, int))
            or not 16.0 < record['solar_hours'] < 18.0 or record['wind'] != 'still'
            or set(record['targets']) != set(TARGETS)):
        raise ValueError('not the matched, backlit walking-height stand on both targets')
    if not all(digest(record[key], length) for key, length in
               [('revision', 40), ('plantings_sha256', 64), ('plantings_blake3', 64)]):
        raise ValueError('missing source, cooked product or placement identity')
    if len(record['camera']['eye']) != 3 or len(record['camera']['orientation']) != 2:
        raise ValueError('missing matched camera')
    pins = source(record)
    for target, row in record['targets'].items():
        hardware(row['adapter'], target)
        if row['cooked_root'] != pins[target]:
            raise ValueError(f'{target} did not render the accepted WP5 publication with the retained WP4 spruce')
        if row['selected'] not in ARMS[:2] or row['path'] != 'portable-indexed-instancing':
            raise ValueError('missing selected crown representation or pipeline')
        if set(row['arms']) != set(ARMS) or not digest(row['binary_sha256'], 64):
            raise ValueError('missing arm or artifact digest')
        visual(folder, target, row, record)
        summary = {}
        for name, arm in row['arms'].items():
            hardware(arm['adapter'], target)
            if (arm['viewport'] != record['viewport'] or not identity(arm, record, row)
                    or arm['crown_representation'] != (None if name == 'off' else name)
                    or any(len(values) != len(record['camera'][key])
                           or any(not math.isclose(a, b, abs_tol=1e-5)
                                  for a, b in zip(values, record['camera'][key]))
                           for key, values in arm['camera'].items())
                    or arm['camera'].keys() != record['camera'].keys()
                    or arm['capture_enabled'] is not False or len(arm['load_1m']) != 2
                    or any(not math.isfinite(value) or value < 0 for value in arm['load_1m'])):
                raise ValueError(f'{target}/{name} is not a matched, reported capture-off arm')
            summary[name] = receipt(arm, target)
            summary[name]['load_1m'] = arm['load_1m']
            summary[name]['draws'] = arm['draws']
            if name == 'off':
                if arm['draws'] is not None or arm['coverage'] is not None:
                    raise ValueError('vegetation-disabled arm submitted foliage')
                continue
            draws, coverage = arm['draws'], arm['coverage']
            if (not all(draws[key] > 0 for key in ('forward', 'caster', 'instances', 'triangles'))
                    or coverage['extent'] != record['viewport']
                    or not 0 < coverage['unique_pixels'] <= math.prod(record['viewport'])
                    or not coverage['unique_pixels'] <= coverage['shaded_fragments'] <= coverage['raster_fragments']):
                raise ValueError(f'{target}/{name} is missing draws or coverage')
            if name == 'geometry' and coverage['shaded_fragments'] != coverage['raster_fragments']:
                raise ValueError('opaque arm discarded fragments')
            if name == 'cutout' and coverage['shaded_fragments'] == coverage['raster_fragments']:
                raise ValueError('cutout arm failed to discard card fragments')
            summary[name]['coverage_percent'] = 100 * coverage['unique_pixels'] / math.prod(record['viewport'])
            summary[name]['raster_overdraw'] = coverage['raster_fragments'] / coverage['unique_pixels']
            summary[name]['shaded_overdraw'] = coverage['shaded_fragments'] / coverage['unique_pixels']
        g, c = (row['arms'][name] for name in ARMS[:2])
        if g['draws']['instances'] != c['draws']['instances']:
            raise ValueError('geometry and cutout did not submit the same planting workload')
        if not 0.80 <= c['coverage']['unique_pixels'] / g['coverage']['unique_pixels'] <= 1.25:
            raise ValueError('projected coverage differed by more than the stand comparison admits')
        for name in ARMS[:2]:
            summary[name]['foliage_forward_delta_ms'] = summary[name]['opaque_ms'] - summary['off']['opaque_ms']
            summary[name]['foliage_shadow_delta_ms'] = summary[name]['shadow_ms'] - summary['off']['shadow_ms']
        selected, off = summary[row['selected']]['whole_ms'], summary['off']['whole_ms']
        # A construction tripwire on shared hardware, not SHOWCASE cadence qualification.
        if selected > max(1000 / 30, off * 3):
            raise ValueError(f'{target} selected path collapsed ({selected:.2f} ms against {off:.2f} ms off)')
        print(json.dumps({'target': target, 'selected': row['selected'], 'stand': summary}))


def pinned_family_publications():
    pins = json.loads((ROOT / FAMILY_PIN).read_bytes())
    if set(pins['targets']) != set(TARGETS):
        raise ValueError('missing accepted WP2 plant family pins for both targets')
    roots = {target: pins['targets'][target]['root'] for target in TARGETS}
    if not all(digest(root, 64) for root in roots.values()):
        raise ValueError('invalid WP2 plant family root digest')
    return roots


def steady(arm, label):
    """Refuse a timing arm whose frames are not one settled workload, such as loading frames."""
    frames = arm['samples']
    start = arm.get('measure_from_submission')
    if start is not None and any(frame['submission'] <= start for frame in frames):
        raise ValueError(f'{label} includes submissions before its measurement window')
    third = len(frames) // 3
    early = statistics.median(frame['frame_ns'] for frame in frames[:third]) / 1e6
    late = statistics.median(frame['frame_ns'] for frame in frames[-third:]) / 1e6
    if abs(early - late) > max(0.15 * max(early, late), 1.0):
        raise ValueError(f'{label} is not a settled workload: first third {early:.2f} ms, '
                         f'last third {late:.2f} ms')


def _mirror_slot_at_basin(run, label):
    mirrors = run.get('submitted_mirrors')
    if not isinstance(mirrors, list):
        raise ValueError(f'{label} is missing submitted_mirrors')
    for entry in mirrors:
        if (isinstance(entry, dict)
                and isinstance(entry.get('slot'), int)
                and isinstance(entry.get('level'), (int, float))
                and math.isclose(entry['level'], BASIN_LEVEL_M, abs_tol=1e-3)):
            return entry['slot']
    raise ValueError(f'{label} has no submitted mirror slot at basin level {BASIN_LEVEL_M} m')


def validate_ridge(record):
    if record.get('viewport') != [1280, 720] or set(record.get('targets', {})) != set(TARGETS):
        raise ValueError('ridge record must cover 1280x720 on both mac-metal and chrome-webgpu')
    if not digest(record.get('revision'), 40):
        raise ValueError('missing 40-hex source revision')
    family_pins = pinned_family_publications()
    for target, row in record['targets'].items():
        hardware(row['adapter'], target)
        if row.get('cooked_root') != family_pins[target]:
            raise ValueError(f'{target} did not render the pinned WP2 plant family')
        if not digest(row.get('binary_sha256'), 64):
            raise ValueError(f'{target} missing binary/wasm digest')
        workloads = row.get('workloads')
        if not isinstance(workloads, dict) or set(workloads) != set(RIDGE_WORKLOADS):
            raise ValueError(f'{target} must record all four ridge workloads: {RIDGE_WORKLOADS}')
        summary = {}
        for name in RIDGE_WORKLOADS:
            pair = workloads[name]
            if not isinstance(pair, dict) or set(pair) != {'enabled', 'off'}:
                raise ValueError(f'{target}/{name} must pair enabled and off runs')
            arm_summary = {}
            for arm_name in ('enabled', 'off'):
                arm = pair[arm_name]
                hardware(arm['adapter'], target)
                if (arm.get('viewport') != record['viewport']
                        or arm.get('source_revision') != record['revision']
                        or arm.get('binary_sha256') != row['binary_sha256']
                        or arm.get('cooked_root') != row['cooked_root']
                        or arm.get('capture_enabled') is not False
                        or not isinstance(arm.get('load_1m'), list)
                        or len(arm['load_1m']) != 2
                        or any(not isinstance(v, (int, float)) or not math.isfinite(v) or v < 0
                               for v in arm['load_1m'])):
                    raise ValueError(f'{target}/{name}/{arm_name} is missing matched capture-off metadata or host load')
                arm_summary[arm_name] = receipt(arm, target)
                steady(arm, f'{target}/{name}/{arm_name}')
                arm_summary[arm_name]['load_1m'] = arm['load_1m']
                if arm_name == 'off':
                    draws = arm.get('draws')
                    if draws is not None and (draws.get('forward', 0) > 0 or draws.get('impostor_draws', 0) > 0):
                        raise ValueError(f'{target}/{name}/off submitted foliage draws')
                    continue
                draws = arm.get('draws')
                if not isinstance(draws, dict):
                    raise ValueError(f'{target}/{name}/enabled is missing draws')
                for key in ('cells_visible', 'instances', 'forward', 'impostor_draws',
                            'impostor_instances', 'caster', 'transition_overlap',
                            'resident_atlas_bytes'):
                    val = draws.get(key)
                    if not isinstance(val, int) or val < 0:
                        raise ValueError(f'{target}/{name}/enabled missing count {key}')
                if draws['resident_atlas_bytes'] <= 0:
                    raise ValueError(f'{target}/{name}/enabled must report resident_atlas_bytes > 0')
                if not isinstance(draws.get('secondary_views'), list):
                    raise ValueError(f'{target}/{name}/enabled missing secondary_views list')
                cov = arm.get('coverage')
                if not isinstance(cov, dict) or cov.get('extent') != record['viewport']:
                    raise ValueError(f'{target}/{name}/enabled missing coverage observation')
                unique_px = cov.get('unique_pixels', -1)
                shaded = cov.get('shaded_fragments', -1)
                raster = cov.get('raster_fragments', -1)
                if not (0 <= unique_px <= shaded <= raster):
                    raise ValueError(f'{target}/{name}/enabled invalid coverage counters')
                if name == 'inside-stand' and (draws['forward'] <= 0 or draws['instances'] <= 0 or unique_px <= 0):
                    raise ValueError(f'{target}/inside-stand must draw near foliage with positive coverage')
                if name == 'crossover' and (draws['transition_overlap'] <= 0 or draws['impostor_draws'] <= 0):
                    raise ValueError(f'{target}/crossover must record transition_overlap and impostor draws')
                if name == 'grazing-ridge' and (draws['impostor_draws'] <= 0 or draws['impostor_instances'] <= 0):
                    raise ValueError(f'{target}/grazing-ridge must record far impostor crowns')
                arm_summary[arm_name]['draws'] = draws
                arm_summary[arm_name]['masked_overdraw'] = (
                    (raster - shaded) / unique_px if unique_px > 0 else 0.0
                )
            if name == 'reflected-basin':
                slot_en = _mirror_slot_at_basin(pair['enabled'], f'{target}/reflected-basin/enabled')
                slot_off = _mirror_slot_at_basin(pair['off'], f'{target}/reflected-basin/off')
                sec = pair['enabled']['draws']['secondary_views']
                matched = [v for v in sec if v.get('slot') == slot_en]
                if not matched or (matched[0].get('geometry_draws', 0) + matched[0].get('impostor_draws', 0)) <= 0 or matched[0].get('instances', 0) <= 0:
                    raise ValueError(f'{target}/reflected-basin/enabled recorded zero reflected foliage draws in mirror slot {slot_en}')
                arm_summary['mirror_slots'] = {'enabled': slot_en, 'off': slot_off}
            en_ms = arm_summary['enabled']['whole_ms']
            off_ms = arm_summary['off']['whole_ms']
            arm_summary['foliage_forward_delta_ms'] = arm_summary['enabled']['opaque_ms'] - arm_summary['off']['opaque_ms']
            arm_summary['foliage_shadow_delta_ms'] = arm_summary['enabled']['shadow_ms'] - arm_summary['off']['shadow_ms']
            # The project's timing policy, shared with the walking stand.
            if en_ms > max(1000 / 30, off_ms * 3.0):
                raise ValueError(f'{target}/{name} collapsed ({en_ms:.2f} ms enabled vs {off_ms:.2f} ms off)')
            summary[name] = arm_summary
        print(json.dumps({'target': target, 'ridge': summary}))


def _check_staging_arm(arm, target, expected_root, label):
    if not isinstance(arm, dict):
        raise ValueError(f'{label}: missing arm record')
    hardware(arm['adapter'], target)
    if (arm.get('viewport') != [1280, 720]
            or not digest(arm.get('source_revision'), 40)
            or not digest(arm.get('binary_sha256'), 64)
            or arm.get('cooked_root') != expected_root
            or arm.get('capture_enabled') is not False
            or not isinstance(arm.get('load_1m'), list)
            or len(arm['load_1m']) != 2
            or any(not isinstance(v, (int, float)) or not math.isfinite(v) or v < 0
                   for v in arm['load_1m'])
            or not isinstance(arm.get('frames'), int) or arm['frames'] < 20
            or not isinstance(arm.get('whole_ms'), (int, float))
            or not math.isfinite(arm['whole_ms']) or arm['whole_ms'] <= 0):
        raise ValueError(f'{label}: invalid capture-off metadata, load or timing')
    draws = arm.get('draws')
    if not isinstance(draws, dict):
        raise ValueError(f'{label}: missing draws')
    staging = draws.get('staging')
    if not isinstance(staging, dict):
        raise ValueError(f'{label}: missing draws.staging')
    for k in STAGING_REQUIRED_KEYS:
        val = staging.get(k)
        if not isinstance(val, int) or val < 0:
            raise ValueError(f'{label}: missing or invalid staging field {k}')
    if not isinstance(draws.get('secondary_views'), list):
        raise ValueError(f'{label}: missing secondary_views')
    return staging


def _sec_instances(draws):
    return sum(v.get('instances', 0) for v in draws.get('secondary_views', []))


def validate_staging(record):
    if record.get('viewport') != [1280, 720]:
        raise ValueError('staging record must be 1280x720')
    sides = record.get('sides')
    off_all = record.get('off')
    if not isinstance(sides, dict) or set(sides) != {'before', 'after'}:
        raise ValueError('staging record must contain both before and after sides')
    if not isinstance(off_all, dict) or set(off_all) != set(TARGETS):
        raise ValueError('staging record must contain off controls for both targets')
    family_pins = pinned_family_publications()

    forest_meta = record.get('forest_meta')
    if (not isinstance(forest_meta, dict)
            or not isinstance(forest_meta.get('full_distinct_sites'), int)
            or forest_meta['full_distinct_sites'] < 126_041
            or not isinstance(forest_meta.get('full_tier_entries'), int)
            or forest_meta['full_tier_entries'] < 355_630):
        raise ValueError('forest_meta must record >= 126,041 distinct sites and >= 355,630 tier entries')

    for side in ('before', 'after'):
        if not isinstance(sides[side], dict) or set(sides[side]) != set(TARGETS):
            raise ValueError(f'side {side} must cover both targets')

    for target in TARGETS:
        expected_root = family_pins[target]
        off_target = off_all[target]
        required_off = set(STAGING_RIDGE_TAKES) | {'forest'}
        if not isinstance(off_target, dict) or not required_off.issubset(off_target):
            raise ValueError(f'{target}: missing off timing controls')
        for k in required_off:
            off_arm = off_target[k]
            if not isinstance(off_arm.get('whole_ms'), (int, float)) or off_arm['whole_ms'] <= 0:
                raise ValueError(f'{target}/off/{k}: invalid whole_ms')

        before_t = sides['before'][target]
        after_t = sides['after'][target]
        if before_t.get('revision') == after_t.get('revision'):
            raise ValueError(f'{target}: before and after must name distinct revisions')

        # WP5.2: five ridge takes (four held + moving ridge-walk)
        ridge_summary = {}
        for take in STAGING_RIDGE_TAKES:
            b_arm = before_t.get('ridge', {}).get(take)
            a_arm = after_t.get('ridge', {}).get(take)
            b_st = _check_staging_arm(b_arm, target, expected_root, f'before/{target}/ridge/{take}')
            a_st = _check_staging_arm(a_arm, target, expected_root, f'after/{target}/ridge/{take}')

            if a_st['placements_derived'] != 0:
                raise ValueError(f'after/{target}/ridge/{take}: derived {a_st["placements_derived"]} placements')

            if take == 'ridge-walk':
                b_mv = b_arm.get('moving_summary')
                a_mv = a_arm.get('moving_summary')
                if not isinstance(b_mv, dict) or not isinstance(a_mv, dict):
                    raise ValueError(f'{target}/ridge-walk: missing moving_summary')
                if a_mv['placements_derived']['max'] != 0:
                    raise ValueError(f'after/{target}/ridge-walk: derived placements in moving take')
                if a_mv['instance_bytes_written']['mean'] > b_mv['instance_bytes_written']['mean']:
                    raise ValueError(
                        f'after/{target}/ridge-walk wrote more bytes/frame than before '
                        f'({a_mv["instance_bytes_written"]["mean"]:.1f} > {b_mv["instance_bytes_written"]["mean"]:.1f})'
                    )
            else:
                if a_st['instance_bytes_written'] > b_st['instance_bytes_written']:
                    raise ValueError(
                        f'after/{target}/ridge/{take} wrote more bytes than before '
                        f'({a_st["instance_bytes_written"]} > {b_st["instance_bytes_written"]})'
                    )
                if a_st['instance_bytes_written'] != 0 or a_st['plants_tested'] != 0 or a_st['distinct_entries_visited'] != 0:
                    raise ValueError(
                        f'after/{target}/ridge/{take} settled held view must do 0 writes and 0 visits '
                        f'(writes={a_st["instance_buffer_writes"]}, visits={a_st["plants_tested"]}, '
                        f'distinct={a_st["distinct_entries_visited"]})'
                    )
                hs = a_arm.get('held_settled')
                if not isinstance(hs, dict) or hs.get('frames', 0) < 20:
                    raise ValueError(
                        f'after/{target}/ridge/{take}: missing per-frame held_settled window (>= 20 frames)'
                    )
                for zero_key in (
                    'plants_tested', 'distinct_entries_visited', 'main_entry_visits',
                    'secondary_entry_visits', 'sun_entry_visits',
                    'instance_buffer_writes', 'instance_bytes_written', 'placements_derived',
                ):
                    if hs.get(zero_key, {}).get('max', 1) != 0:
                        raise ValueError(
                            f'after/{target}/ridge/{take}/held_settled: {zero_key} max='
                            f'{hs.get(zero_key, {}).get("max")} != 0 across {hs["frames"]} settled frames'
                        )
                if a_arm.get('cpu_render_ms') is None:
                    raise ValueError(f'after/{target}/ridge/{take}: missing cpu_render_ms')
                for field in ('instances', 'impostor_instances', 'sun_casters'):
                    if a_arm['draws'].get(field) != b_arm['draws'].get(field):
                        raise ValueError(
                            f'{target}/ridge/{take}: held {field} changed '
                            f'({b_arm["draws"].get(field)} -> {a_arm["draws"].get(field)})'
                        )
                if _sec_instances(a_arm['draws']) != _sec_instances(b_arm['draws']):
                    raise ValueError(
                        f'{target}/ridge/{take}: held secondary instances changed '
                        f'({_sec_instances(b_arm["draws"])} -> {_sec_instances(a_arm["draws"])})'
                    )

            off_ms = off_target[take]['whole_ms']
            # Canopy collapse tripwire on the matched before -> after comparison under shared load.
            if a_arm['whole_ms'] > max(1000 / 30, b_arm['whole_ms'] * 3.0):
                raise ValueError(
                    f'after/{target}/ridge/{take} collapsed '
                    f'({a_arm["whole_ms"]:.2f} ms vs {b_arm["whole_ms"]:.2f} ms before)'
                )
            ridge_summary[take] = {
                'before_whole_ms': round(b_arm['whole_ms'], 2),
                'after_whole_ms': round(a_arm['whole_ms'], 2),
                'off_whole_ms': round(off_ms, 2),
                'before_bytes': b_st['instance_bytes_written'],
                'after_bytes': a_st['instance_bytes_written'],
                'before_visits': b_st['plants_tested'],
                'after_visits': a_st['plants_tested'],
            }

        # WP5.3: generated forest (reduced vs full)
        forest_summary = {}
        off_forest_ms = off_target['forest']['whole_ms']
        for arm_name in STAGING_FOREST_ARMS:
            b_arm = before_t.get('forest', {}).get(arm_name)
            a_arm = after_t.get('forest', {}).get(arm_name)
            _check_staging_arm(b_arm, target, expected_root, f'before/{target}/forest/{arm_name}')
            _check_staging_arm(a_arm, target, expected_root, f'after/{target}/forest/{arm_name}')
            b_ph = b_arm.get('phases')
            a_ph = a_arm.get('phases')
            if not isinstance(b_ph, dict) or not isinstance(a_ph, dict):
                raise ValueError(f'{target}/forest/{arm_name}: missing phases')
            for ph in STAGING_PHASES:
                if ph not in b_ph or ph not in a_ph:
                    raise ValueError(f'{target}/forest/{arm_name}: missing phase {ph}')
            if a_arm['moving_summary']['placements_derived']['max'] != 0:
                raise ValueError(f'after/{target}/forest/{arm_name}: derived placements')
            if a_arm['moving_summary']['instance_bytes_written']['mean'] > b_arm['moving_summary']['instance_bytes_written']['mean']:
                raise ValueError(f'after/{target}/forest/{arm_name}: extra uploads over baseline')
            for settled_key in ('held_settled', 'return_settled'):
                st_phase = a_ph.get(settled_key)
                if not isinstance(st_phase, dict) or st_phase.get('frames', 0) < 20:
                    raise ValueError(
                        f'after/{target}/forest/{arm_name}: missing {settled_key} (>= 20 frames)'
                    )
                for zero_key in (
                    'plants_tested', 'distinct_entries_visited', 'main_entry_visits',
                    'secondary_entry_visits', 'sun_entry_visits',
                    'instance_buffer_writes', 'instance_bytes_written', 'placements_derived',
                ):
                    if st_phase.get(zero_key, {}).get('max', 1) != 0:
                        raise ValueError(
                            f'after/{target}/forest/{arm_name}/{settled_key}: settled frame '
                            f'had {zero_key} max={st_phase.get(zero_key, {}).get("max")} != 0'
                        )
            if a_ph['off-trail']['instances']['max'] <= 0:
                raise ValueError(f'after/{target}/forest/{arm_name}: off-trail phase drew no near detail')
            if a_arm['whole_ms'] > max(1000 / 30, b_arm['whole_ms'] * 3.0):
                raise ValueError(
                    f'after/{target}/forest/{arm_name} collapsed '
                    f'({a_arm["whole_ms"]:.2f} ms vs {b_arm["whole_ms"]:.2f} ms before)'
                )
            forest_summary[arm_name] = {
                'before_whole_ms': round(b_arm['whole_ms'], 2),
                'after_whole_ms': round(a_arm['whole_ms'], 2),
                'off_whole_ms': round(off_forest_ms, 2),
                'before_travelling_visits': round(b_ph['travelling']['distinct_entries_visited']['median'], 1),
                'after_travelling_visits': round(a_ph['travelling']['distinct_entries_visited']['median'], 1),
                'after_held_settled_max_visits': a_ph['held_settled']['plants_tested']['max'],
                'after_return_settled_max_visits': a_ph['return_settled']['plants_tested']['max'],
            }

        # Pinned-pose parity & exact 0 added visits across all 240 pinned frames (held, travelling,
        # off-trail, return): adding 126,000 remote sites adds ZERO entry visits and changes zero
        # draw/impostor/caster/mirror counts.
        red_pinned = after_t['forest']['forest-reduced'].get('pinned_steps')
        full_pinned = after_t['forest']['forest-full'].get('pinned_steps')
        if not isinstance(red_pinned, list) or not isinstance(full_pinned, list) or len(red_pinned) != 240 or len(full_pinned) != 240:
            raise ValueError(
                f'after/{target}/forest: expected 240 pinned_steps in both reduced and full '
                f'(got {len(red_pinned) if isinstance(red_pinned, list) else None} vs '
                f'{len(full_pinned) if isinstance(full_pinned, list) else None})'
            )
        for idx, (rp, fp) in enumerate(zip(red_pinned, full_pinned)):
            if rp[0] != idx or fp[0] != idx:
                raise ValueError(f'after/{target}/forest: pinned step index mismatch at {idx}')
            if fp[1] != rp[1] or fp[2] != rp[2]:
                raise ValueError(
                    f'after/{target}/forest step {idx}: remote cells added entry visits '
                    f'(full distinct={fp[1]} tested={fp[2]} vs reduced distinct={rp[1]} tested={rp[2]})'
                )
            if fp[3:] != rp[3:]:
                raise ValueError(
                    f'after/{target}/forest step {idx}: full vs reduced draw parity mismatch '
                    f'(full={fp[3:]} vs reduced={rp[3:]})'
                )

        a_full_trav = after_t['forest']['forest-full']['phases']['travelling']['distinct_entries_visited']['median']
        if a_full_trav >= forest_meta['full_tier_entries']:
            raise ValueError(f'after/{target}/forest-full visited all stand entries ({a_full_trav})')

        oracle = data.get('oracle_verification')
        if (
            not isinstance(oracle, dict)
            or oracle.get('passed') is not True
            or oracle.get('test') != 'foliage_staging_forest_remote_cells_add_zero_visits_and_match_exhaustive_oracle'
            or oracle.get('revision') != after_t['revision']
        ):
            raise ValueError(f'after/{target}: missing or mismatched exhaustive-oracle verification')

        print(json.dumps({'target': target, 'ridge': ridge_summary, 'forest': forest_summary}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=['stand', 'ridge', 'staging'])
    parser.add_argument('--record', type=Path, default=None)
    args = parser.parse_args()
    default_map = {'stand': EVIDENCE, 'ridge': RIDGE_EVIDENCE, 'staging': STAGING_EVIDENCE}
    record_path = args.record or default_map[args.case]
    try:
        data = json.loads(record_path.read_text())
        if args.case == 'stand':
            validate(data, record_path.parent)
        elif args.case == 'ridge':
            validate_ridge(data)
        else:
            validate_staging(data)
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'{args.case} comparison refused: {error}\n')
