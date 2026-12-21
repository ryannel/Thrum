#!/usr/bin/env python3
"""Run the weather passages and check submitted pictures against the storm at the same tick."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import subprocess

from capture_weather import ROOT, record
from weather_review import compare, write_review

SURVEY = ['cargo', 'run', '--quiet', '--release', '--locked', '--offline',
          '-p', 'water-scene', '--example', 'weather_survey', '--']


def survey(*args):
    return json.loads(subprocess.check_output([*SURVEY, *map(str, args)], cwd=ROOT))


def read(path):
    return json.loads(path.read_text())


def select(catalogue, events, views):
    for names, field in [(events, 'event'), (views, 'view')]:
        unknown = set(names or ()) - {item[field] for item in catalogue}
        if unknown:
            raise ValueError(f'unknown {field} {sorted(unknown)}')
    chosen = [item for item in catalogue if (not events or item['event'] in events)
              and (not views or item['view'] in views)]
    if not chosen:
        raise ValueError('no selected weather comparison')
    return chosen


def meter(frame):
    """Decode the renderer's exposure sample, including the low-light key and display gain."""
    words = frame.get('exposure_words')
    if not isinstance(words, list) or len(words) != 8 or any(
            type(w) is not int or not 0 <= w <= 0xffffffff for w in words):
        raise ValueError('missing or malformed exposure words')
    storage, inverse, ev, lux = struct.unpack('<4f', struct.pack('<4I', *words[:4]))
    if (not all(map(math.isfinite, (storage, inverse, ev, lux))) or storage <= 0 or inverse <= 0
            or lux < 0 or words[4] & (4 | 8)):
        raise ValueError(f"unmetered or invalid weather exposure at tick {frame['tick']}")
    return ev, lux


def check_front(frame):
    """Use the cloud contribution's receipt, independent of the survey and presentation."""
    data = frame.get('clouds')
    if not isinstance(data, dict):
        raise ValueError(f"missing submitted front at tick {frame['tick']}")
    extent, rain = data.get('extent'), data.get('eye_rain')
    if 'ground_peak' in data or 'air_wakes' in data:
        peak, wakes = data.get('ground_peak'), data.get('air_wakes')
        if (type(peak) not in (int, float) or not math.isfinite(peak) or peak < 0
                or type(wakes) is not int or wakes < 0):
            raise ValueError(f"invalid submitted mist at tick {frame['tick']}")
    if (not isinstance(extent, list) or len(extent) != 2 or any(type(x) is not int or x <= 0 for x in extent)
            or any(type(data.get(k)) is not int or data[k] < 0
                   for k in ('quality', 'parcels', 'streaks', 'uploaded'))
            or not data['uploaded'] or type(rain) not in (int, float) or not 0 <= rain <= 1
            or (rain > 0) != (data['streaks'] > 0)):
        raise ValueError(f"invalid submitted front at tick {frame['tick']}")


def check_submissions(take, submitted, *, front=True):
    """Check every submitted sample, including ticks between survey rows."""
    frames = submitted['frames']
    if (submitted.get('omissions', 0) or not submitted.get('passed', True)
            or len(frames) != take['frames'] or not frames):
        raise ValueError('incomplete submitted-image sequence')
    step = take['step']
    if any(f['tick'] != i * step or f['submission'] != frames[0]['submission'] + i
           for i, f in enumerate(frames)):
        raise ValueError('non-consecutive clock or submission')
    previous = None
    for frame in frames:
        meter(frame)
        if front:
            check_front(frame)
        elif frame.get('clouds') is not None:
            raise ValueError('unexpected weather on a shore walk')
        lo, hi = frame['exposure_words'][5:7]
        serial = lo + (hi << 32)
        if previous is not None and serial != previous + 1:
            raise ValueError(f"non-consecutive exposure serial at tick {frame['tick']}")
        previous = serial
    if take['target'] == 'chrome':
        if not submitted.get('instantiated_wasm') or any('presented=true' not in f['identity']
                                                        for f in frames):
            raise ValueError('expected page instance and presentation receipts')


def check_ticks(take, submitted, log):
    """Match the independent CPU replay, using only views actually submitted."""
    check_submissions(take, submitted)
    frames, samples, step = submitted['frames'], log['samples'], take['step']
    expected = list(range(0, frames[-1]['tick'], log['stride'])) + [frames[-1]['tick']]
    if (log['passage'] != take['passage'] or [r['tick'] for r in samples] != expected
            or any(t % step for t in expected)):
        raise ValueError('survey and submitted ticks differ')
    for row in samples:
        observed = frames[row['tick'] // step]['clouds']
        mist = row.get('mist')
        if mist is not None:
            if (not math.isclose(observed.get('ground_peak', -1), mist['peak_m_inv'], rel_tol=1e-5,
                                 abs_tol=1e-7)
                    or observed.get('air_wakes') != mist['uploaded_wakes']):
                raise ValueError(f"mist upload differs at tick {row['tick']}")
        elif 'ground_peak' in observed:
            raise ValueError(f"unexpected ground layer at tick {row['tick']}")
        expected_rain = row['eye']['local'][2]
        if not math.isclose(observed['eye_rain'], expected_rain, abs_tol=1e-5):
            raise ValueError(f"airborne precipitation mismatch at tick {row['tick']}")
    return sum(f.get('deferrals', 0) for f in frames)


def checked_take(directory, job, commit, *, front=True):
    take = read(directory / 'take.json')
    required = dict(target=job.target, passage=job.passage, quality=job.quality, clouds=front,
                    extent=[2560, 1440] if job.full else [960, 540], step=60 // job.fps,
                    fps=job.fps, frames=job.seconds*job.fps+1, commit=commit, dirty=False)
    if any(take.get(key) != value for key, value in required.items()):
        raise ValueError(f'wrong take or revision in {directory}, use a fresh output directory')
    with (directory / 'weather.mp4').open('rb') as movie:
        if hashlib.file_digest(movie, 'sha256').hexdigest() != take['sha256']:
            raise ValueError(f'movie hash differs in {directory}')
    submitted = read(directory / ('fixed.json' if job.target == 'metal' else 'run.json'))
    return take, submitted


def verify(directory, job, commit, pair=None):
    take, submitted = checked_take(directory, job, commit)
    # Two observations per second at fixed and walking speed. Strides always
    # land on a submitted image, even on a 15 fps time lapse.
    sample_step = max(1, job.fps//2) * take['step']
    log = survey(job.passage, job.seconds * 60, sample_step)
    deferrals = check_ticks(take, submitted, log)
    path = directory / 'survey.json'
    if path.exists():
        if read(path) != log:
            raise ValueError(f'survey did not reproduce in {directory}')
    else:
        path.write_text(json.dumps(log, separators=(',', ':'), allow_nan=False) + '\n')
    if pair is not None:
        pair[job.target] = dict(take=take, path=directory, survey=log,
                                fronts=[f['clouds'] for f in submitted['frames']],
                                meters=[meter(f) for f in submitted['frames']])
    return {'path': str(directory), 'samples': len(log['samples']), 'frames': take['frames'],
            'sha256': take['sha256'], 'deferrals': deferrals}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--event', action='append', help='repeat to select several events')
    parser.add_argument('--view', action='append', help='repeat to select several variants')
    parser.add_argument('--target', choices=['metal', 'chrome', 'both'], default='both')
    parser.add_argument('--fps', type=int, choices=[10, 12, 15, 20, 30, 60], default=20,
                        help='time-lapse frequency, moving cameras use 30')
    parser.add_argument('--quality', choices=['low', 'medium', 'high', 'ultra'], default='high')
    parser.add_argument('--full', action='store_true', help='2560 by 1440')
    parser.add_argument('--output', type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--list', action='store_true', help='print the selected schedule without recording')
    mode.add_argument('--verify', action='store_true', help='require all selected takes and repeat the survey')
    parser.add_argument('--review', action='store_true',
                        help='verify both targets and write watch.html for the selected recordings')
    args = parser.parse_args()
    if args.review:
        if args.list or args.target != 'both':
            parser.error('review needs recordings from both targets')
        args.verify = True
    if not args.output and not args.list:
        parser.error('specify --output or --list')
    try:
        cases = select(survey('--list'), args.event, args.view)
    except ValueError as error:
        parser.error(str(error))
    targets = ['metal', 'chrome'] if args.target == 'both' else [args.target]
    if args.list:
        print(json.dumps(cases, indent=2))
        return
    if subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT):
        parser.error('the paired battery records a clean revision, use capture_weather.py for local edits')
    commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    shots = []
    for case in cases:
        pair = {} if args.review else None
        for target in targets:
            moving = any(part in ('walk', 'follow', 'pair') for part in case['passage'].split('.'))
            job = argparse.Namespace(**case, target=target, fps=30 if moving else args.fps,
                                     full=args.full, off=False, quality=args.quality)
            job.output = args.output.resolve() / job.passage / target
            if not args.verify and not job.output.exists():
                record(job)
            receipt = verify(job.output, job, commit, pair)
            print(json.dumps(receipt), flush=True)
        if args.review:
            shots.append(compare(case, pair))
    if args.review:
        write_review(args.output, shots)


if __name__ == '__main__':
    main()
