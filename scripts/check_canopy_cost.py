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
PIN = f'{ASSETS}/forest-crowns-source/walking-crown-pins.json'
PLANTINGS = f'{ASSETS}/vegetation/plantings.json'
EVIDENCE = Path('.orchestrate/evidence/VEGETATION/WP1/production-stand/stand.json')
PASSES = ('synthetic forward opaque', 'synthetic Sun shadow near', 'synthetic Sun shadow far')
ARMS = ('geometry', 'cutout', 'off')
TARGETS = ('mac-metal', 'chrome-webgpu')
TAKES = {
    'fixed-still': 'fixed', 'fixed-crosswind': 'fixed',
    'walk-still': 'realtime', 'walk-crosswind': 'realtime',
}
MEASUREMENT_TAKES = ('cover-geometry', 'cover-cutout', 'cost-off', 'cost-cutout', 'cost-geometry')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def digest(value, size):
    return isinstance(value, str) and len(value) == size and all(c in '0123456789abcdef' for c in value)


def identity(receipt, record, row):
    return (receipt['source_revision'] == record['revision']
            and receipt['binary_sha256'] == row['binary_sha256']
            and receipt['cooked_root'] == record['cooked_root']
            and receipt['plantings_blake3'] == record['plantings_blake3'])


def visual(folder, target, row, record):
    if set(row['takes']) != set(TAKES):
        raise ValueError(f'{target} is missing accepted visual receipts')
    for take, mode in TAKES.items():
        path = folder / target / f'{take}-receipt.json'
        data = path.read_bytes()
        visual = json.loads(data)
        diag = visual['diagnostics']
        if (row['takes'][take] != sha(data) or visual['target'] != target
                or visual['mode'] != mode or visual['complete'] is not True
                or not visual['records']
                or visual['cooked_root'] != record['cooked_root']
                or diag['drawn'] != 1 or diag['draw_path'] != 'Some(Direct)' or diag['errors']
                or not identity(visual | {
                    'cooked_root': diag['cooked_root'], 'plantings_blake3': diag['plantings_blake3'],
                }, record, row)
                or diag['crown_representation'] != row['selected']):
            raise ValueError(f'{target}/{take} does not match the selected stand')
        hardware(visual['adapter'], target)


def hardware(adapter, target):
    adapter = json.dumps(adapter)
    if 'Apple M3 Max' not in adapter or 'Metal' not in adapter or any(
            bad in adapter.lower() for bad in ('swiftshader', 'llvmpipe')):
        raise ValueError(f'{target} is not the hardware target')


def source(record):
    reservation = record['reservation']
    claim = reservation['claim']
    if (claim['work_package'] != 'VEGETATION WP1' or claim['lease'] is not True
            or not digest(claim['id'], 32) or reservation['targets'] != list(TARGETS)
            or reservation['takes'] != list(MEASUREMENT_TAKES)
            or not 0 < reservation['finished_unix'] - reservation['started_unix'] <= 1800):
        raise ValueError('missing completed quiet reservation')
    for path, key in ((PIN, 'delivery_pin_sha256'), (PLANTINGS, 'plantings_sha256')):
        built = subprocess.check_output(['git', 'show', f'{record["revision"]}:{path}'], cwd=ROOT)
        if sha(built) != record[key] or sha((ROOT / path).read_bytes()) != record[key]:
            raise ValueError(f'{path} does not match the capture revision and this checkout')
    return json.loads((ROOT / PIN).read_bytes())['targets']


def receipt(arm, target):
    frames = arm['samples']
    if len(frames) < 24 or len({frame['submission'] for frame in frames}) != len(frames):
        raise ValueError('missing or repeated steady submissions')
    for frame in frames:
        span = frame['frame_ns']
        if not isinstance(span, (int, float)) or not math.isfinite(span) or span <= 0:
            raise ValueError('nonpositive or invalid whole-frame timestamp')
        # Chrome quantizes hardware timestamps. Equal endpoints report a
        # measured zero for that sample, distinct from an absent query.
        for name in PASSES:
            value = frame['passes_ns'][name]
            if (not isinstance(value, (int, float)) or not math.isfinite(value)
                    or value < 0 or value == 0 and target != 'chrome-webgpu'):
                raise ValueError(f'invalid pass timestamp: {name}')
    if any(statistics.median(frame['passes_ns'][name] for frame in frames) <= 0 for name in PASSES):
        raise ValueError('browser quantization obscured a whole pass measurement')
    def sun_depth(frame):
        return sum(value for name, value in frame['passes_ns'].items()
                   if value is not None and (name.startswith('synthetic Sun shadow ')
                                             or name.startswith('synthetic Sun cascade ')
                                             or name in ('synthetic Sun air shadow heights', 'synthetic Sun horizon heights')))
    return {
        'whole_ms': statistics.median(row['frame_ns'] for row in frames) / 1e6,
        'opaque_ms': statistics.median(row['passes_ns'][PASSES[0]] for row in frames) / 1e6,
        'shadow_ms': statistics.median(sun_depth(frame) for frame in frames) / 1e6,
        'frames': len(frames),
    }


def validate(record, folder):
    if (record['viewport'] != [1280, 720] or not isinstance(record['solar_hours'], (float, int))
            or not 16.0 < record['solar_hours'] < 18.0 or record['wind'] != 'still'
            or set(record['targets']) != set(TARGETS)):
        raise ValueError('not the matched, backlit walking-height stand on both targets')
    if not all(digest(record[key], length) for key, length in
               [('revision', 40), ('cooked_root', 64), ('plantings_sha256', 64), ('plantings_blake3', 64)]):
        raise ValueError('missing source, cooked product or placement identity')
    if len(record['camera']['eye']) != 3 or len(record['camera']['orientation']) != 2:
        raise ValueError('missing matched camera')
    pins = source(record)
    for target, row in record['targets'].items():
        hardware(row['adapter'], target)
        if record['cooked_root'] != pins[target]['audition_generation_1']:
            raise ValueError(f'{target} did not render the accepted WP4 publication')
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
