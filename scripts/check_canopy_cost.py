#!/usr/bin/env python3
"""Check the retained VEGETATION cost record against its actual target samples."""
import argparse
import json
import math
from pathlib import Path
import statistics

EVIDENCE = Path('.orchestrate/evidence/VEGETATION/WP1/stand.json')
PASSES = ('synthetic forward opaque', 'synthetic Sun shadow near', 'synthetic Sun shadow far')
ARMS = ('geometry', 'cutout', 'off')
TARGETS = ('mac-metal', 'chrome-webgpu')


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


def validate(record):
    if (record['viewport'] != [1280, 720] or not isinstance(record['solar_hours'], (float, int))
            or not 16.0 < record['solar_hours'] < 18.0 or record['wind'] != 'still'
            or set(record['targets']) != set(TARGETS)):
        raise ValueError('not the matched, backlit walking-height stand on both targets')
    if not all(len(record[key]) == length for key, length in
               [('revision', 40), ('cooked_root', 64), ('plantings_sha256', 64)]):
        raise ValueError('missing source, cooked product or placement identity')
    if len(record['camera']['eye']) != 3 or len(record['camera']['orientation']) != 2:
        raise ValueError('missing matched camera')
    for target, row in record['targets'].items():
        adapter = json.dumps(row['adapter'])
        if 'Apple M3 Max' not in adapter or 'Metal' not in adapter or any(
                bad in adapter.lower() for bad in ('swiftshader', 'llvmpipe')):
            raise ValueError(f'{target} is not the hardware target')
        if row['selected'] not in ARMS[:2] or row['path'] != 'portable-indexed-instancing':
            raise ValueError('missing selected crown representation or pipeline')
        if set(row['arms']) != set(ARMS) or len(row['binary_sha256']) != 64:
            raise ValueError('missing arm or artifact digest')
        summary = {}
        for name, arm in row['arms'].items():
            if (arm['viewport'] != record['viewport'] or arm['cooked_root'] != record['cooked_root']
                    or arm['capture_enabled'] is not False or len(arm['load_1m']) != 2
                    or any(not math.isfinite(value) or value < 0 for value in arm['load_1m'])):
                raise ValueError(f'{target}/{name} is not a matched, reported capture-off arm')
            summary[name] = receipt(arm, target)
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
    validate(json.loads(args.record.read_text()))
