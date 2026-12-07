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
PLANTINGS = f'{ASSETS}/vegetation/plantings.json'
EVIDENCE = Path('.orchestrate/evidence/VEGETATION/WP1/production-stand/stand.json')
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


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=['stand'])
    parser.add_argument('--record', type=Path, default=EVIDENCE)
    args = parser.parse_args()
    try:
        validate(json.loads(args.record.read_text()), args.record.parent)
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'stand comparison refused: {error}\n')
