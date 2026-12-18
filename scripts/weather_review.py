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


def transitions(samples, key, step):
    """First and last edge of each crossing, at survey ticks, for the chosen sight line."""
    markers = []
    for label, enters, leaves, present in [
            ('Liquid', 'overhead', 'clears', lambda p: bool(p['ranges_m'][0])),
            ('Ice', 'overhead', 'clears', lambda p: bool(p['ranges_m'][1])),
            ('Rain', 'in column', 'column clears', lambda p: bool(p['ranges_m'][2])),
            ('Rain', 'at station', 'ends here', lambda p: p['local'][2] > 0),
            ('Sun', 'below 50%', 'above 50%', lambda p: p['direct_fraction'] < 0.5),
            ('View', 'below 50%', 'above 50%', lambda p: p['cloud_tau_to_eye'] > math.log(2))]:
        changes = []
        previous = None
        for line in samples:
            if label == 'Sun' and line['sun']['elevation_deg'] <= 0:
                previous = None
                continue
            current = present(line[key])
            if previous is not None and current != previous:
                changes.append([line['tick'] // step, label + ' ' + (enters if current else leaves)])
            previous = current
        markers.extend(changes[:1])
        if len(changes) > 1:
            markers.append(changes[-1])
    return sorted(markers)


def storm_profile(samples, step):
    """Convective maxima in 100 m layers across the whole front, independent of observer."""
    levels = samples[0].get('storm_100m')
    if levels is None:
        return None
    profiles, cues = [], []
    previous = None
    for sample in samples:
        column = sample['storm_100m']
        if len(column) != len(levels) or any(len(row) != 3 or not all(0 <= v <= 1 for v in row)
                                             for row in column):
            raise ValueError('inconsistent convective profile')
        profile = [[round(value * 1000) if value > .001 else 0 for value in layer]
                   for layer in column]
        profiles.append(profile)
        active = [any(row[i] for row in profile) for i in range(3)]
        if previous is not None:
            for i, phase in enumerate(('Liquid', 'Ice', 'Rain')):
                if active[i] != previous[i]:
                    cues.append([sample['tick'] // step, phase + (' forms' if active[i] else ' clears')])
        previous = active
    return dict(columns=profiles, cues=cues)


def lake_line(samples, step, markers):
    """Measure the first local clearing at each fixed X on the same inlet."""
    rows = [line['mist'].get('transect') for line in samples]
    if not any(rows):
        return None
    if not all(rows):
        raise ValueError('incomplete lake transect')
    first = rows[0]
    stations = first['station_x_m']
    size = len(first['liquid_mg_m3'])
    if size < 2 or first['step_m'] <= 0 or not stations:
        raise ValueError('empty lake transect')
    last = first['peak_m_inv']
    cleared = set()
    for line, row in zip(samples, rows):
        if (row['station_x_m'] != stations or row['step_m'] != first['step_m']
                or row['z_m'] != first['z_m'] or len(row['liquid_mg_m3']) != size
                or len(row['peak_m_inv']) != len(stations)
                or not all(math.isfinite(v) and v >= 0
                           for v in row['liquid_mg_m3'] + row['peak_m_inv'])):
            raise ValueError('inconsistent lake transect')
        for x, before, now in zip(stations, last, row['peak_m_inv']):
            if before > 0 and now == 0 and x not in cleared:
                markers.append([line['tick'] // step, f'{x:g} m clears'])
                cleared.add(x)
        last = row['peak_m_inv']
    return dict(span=(size - 1) * first['step_m'], z=first['z_m'],
                maximum=max(max(row['liquid_mg_m3']) for row in rows),
                rows=[row['liquid_mg_m3'] for row in rows])


def mist_profile(samples, forcing, step):
    """Report the lower atmosphere separately from the upper cloud columns."""
    if not any('mist' in line for line in samples):
        return None
    if not all('mist' in line for line in samples):
        raise ValueError('incomplete surface survey')
    readings = []
    markers = []
    if change := forcing.get('change'):
        tick = change['tick']
        if tick <= samples[-1]['tick']:
            markers.append([tick // step, 'Wind turns'])
    thermal = any(line['mist'].get('radiation') is not None for line in samples)
    sun = 0. if thermal else None
    last = None
    for line in samples:
        air = line['mist']
        gain = None
        if thermal:
            flux = air.get('radiation')
            if not isinstance(flux, dict) or not all(
                isinstance(flux.get(k), (int, float)) and math.isfinite(flux[k])
                for k in ('reference_w_m2', 'longwave_w_m2', 'absorbed_w_m2')
            ) or flux['reference_w_m2'] <= 0 or flux['absorbed_w_m2'] < 0:
                raise ValueError('incomplete or invalid surface radiation')
            sun = max(sun, flux['absorbed_w_m2'])
            gain = flux['absorbed_w_m2'] > flux['longwave_w_m2']
        wet = air['liquid_g_m3'] > 0
        stirred = air['uploaded_wakes'] > 0
        if last is not None:
            if wet != last[0]:
                markers.append([line['tick'] // step, 'Mist forms' if wet else 'Evaporates'])
            if gain != last[2]:
                markers.append([line['tick'] // step, 'Net gain' if gain else 'Net loss'])
            if stirred != last[1]:
                markers.append([line['tick'] // step, 'Wake enters' if stirred else 'Wake clears'])
        readings.append(dict(air, wind_m_s=line['wind_m_s'],
                             through=math.exp(-air['tau_50m'])))
        last = wet, stirred, gain
    section = lake_line(samples, step, markers)
    if section:
        # Keep the instrument readings compact while scrubbing the full line.
        for reading in readings:
            reading['transect'] = {k: v for k, v in reading['transect'].items()
                                   if k != 'liquid_mg_m3'}
    return dict(data=readings, cues=sorted(markers), section=section, sun=sun,
                water=max(v['liquid_g_m3'] for v in readings),
                wakes=max(v['uploaded_wakes'] for v in readings))


def submitted_fronts(pair):
    """Match the two submitted contributions between the sparser independent survey ticks."""
    for i, (a, b) in enumerate(zip(pair['metal']['fronts'], pair['chrome']['fronts'], strict=True)):
        if a['extent'] != b['extent'] or a['quality'] != b['quality']:
            raise ValueError(f'cloud trace quality or extent differs at frame {i}')
        if not math.isclose(a['eye_rain'], b['eye_rain'], abs_tol=1e-5):
            raise ValueError(f'submitted airborne rain differs at frame {i}')
        if (a.get('air_wakes') != b.get('air_wakes')
                or not math.isclose(a.get('ground_peak', -1), b.get('ground_peak', -1),
                                    rel_tol=1e-5, abs_tol=1e-7)):
            raise ValueError(f'submitted mist differs at frame {i}')
    return {target: [[*f['extent'], f['quality'], f['parcels'], f['uploaded'],
                      round(f['eye_rain'], 7), f['streaks'],
                      *([f['ground_peak'], f['air_wakes']] if 'ground_peak' in f else [])]
                     for f in detail['fronts']]
            for target, detail in pair.items()}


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
    fronts = submitted_fronts(pair)
    cues = [transitions(survey['samples'], key, meta['step']) for key in ('eye', 'near', 'shoulder', 'far')]
    images = [light_changes(detail['path'] / 'weather.mp4', meta['frames']) for detail in (native, web)]
    differences = [abs(a - b) for a, b in zip(images[0][0], images[1][0], strict=True)]
    readings = {target: [[round(ev, 3), round(lux, 6)] for ev, lux in detail['meters']]
                for target, detail in pair.items()}
    jumps = [max(range(1, len(delta)), key=delta.__getitem__) for _, delta in images]
    return dict(case, **{k: meta[k] for k in ('fps', 'quality', 'frames', 'extent')},
                metal=case['passage'] + '/metal', chrome=case['passage'] + '/chrome',
                commit=meta['commit'][:9], meters=readings, fronts=fronts, cues=cues,
                storm=storm_profile(survey['samples'], meta['step']),
                mist=mist_profile(survey['samples'], survey['forcing'], meta['step']),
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
