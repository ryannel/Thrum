"""Offline reporting for the paired weather recordings."""
import json
import math
from pathlib import Path
from statistics import mean
import subprocess


def light_changes(movie, expected):
    """Flag frames for review using mean absolute luma change at a common size."""
    command = ['ffmpeg', '-v', 'error', '-nostdin', '-xerror', '-i', str(movie), '-an',
               '-vf', 'scale=256:144,signalstats,metadata=print:file=-', '-f', 'null', '-']
    metadata = subprocess.check_output(command, text=True)
    records = [{s.split('=')[0].split('.')[-1]: float(s.partition('=')[2])
                for s in block.splitlines() if s.startswith('lavfi.signalstats.Y')}
               for block in metadata.split('frame:')[1:]]
    if len(records) != expected or not all('YAVG' in r and 'YDIF' in r for r in records):
        raise ValueError(f'incomplete video decode of {movie}')
    return [r['YAVG'] for r in records], [r['YDIF'] for r in records]


def vertical(sample):
    """Cloud transmission along each path, local rain, height and occupied intervals."""
    intervals = [[[round(lo), round(hi)] for lo, hi in phase] for phase in sample['ranges_m']]
    return [round(sample['direct_fraction'], 4), round(sample['local'][2], 4),
            round(sample['point_m'][1]), round(math.exp(-sample['cloud_tau_to_eye']), 4), intervals]


def compare(case, pair):
    """Combine the two verified runs at the same ticks, including all image readings."""
    native, web = pair['metal'], pair['chrome']
    survey = native['survey']
    if survey != web['survey']:
        raise ValueError('inconsistent survey for ' + case['passage'])
    rows = [[line['tick'], round(line['age_s'], 2), round(line['sun']['elevation_deg'], 3),
             *[vertical(line[key]) for key in ('eye', 'near', 'shoulder', 'far')]]
            for line in survey['samples']]
    meta = native['take']
    images = [light_changes(detail['path'] / 'weather.mp4', meta['frames']) for detail in (native, web)]
    differences = [abs(a - b) for a, b in zip(images[0][0], images[1][0], strict=True)]
    readings = {target: [[round(ev, 3), round(lux, 6)] for ev, lux in detail['meters']]
                for target, detail in pair.items()}
    jumps = [max(range(1, len(delta)), key=delta.__getitem__) for _, delta in images]
    return dict(case, **{k: meta[k] for k in ('fps', 'quality', 'frames', 'extent')},
                metal=case['passage'] + '/metal', chrome=case['passage'] + '/chrome',
                commit=meta['commit'][:9], meters=readings,
                forcing=survey['forcing'], stride=survey['stride'], rows=rows,
                diff=round(mean(differences), 3), max=round(max(differences), 2),
                jumps=jumps, disparity=differences.index(max(differences)))


def page(shots):
    # The catalogue is inside a script element and may include descriptive
    # strings. Always escape '<' even though the scene data is local.
    data = json.dumps(shots, separators=(',', ':'), allow_nan=False).replace('<', '\\u003c')
    template = Path(__file__).with_name('weather_review.html').read_text(encoding='utf-8')
    return template.replace('/*CATALOGUE*/', data)


def write_review(directory, shots):
    text = page(shots)
    output = directory / 'watch.html'
    output.write_text(text, encoding='utf-8')
    print(output.resolve())
