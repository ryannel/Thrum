"""Short fixed-clock reviews using the same two image taps as the weather battery."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from capture_weather import ROOT, record, walk_controls
import player_routes
import player_sdk
import river_bend
from weather_battery import checked_take, check_submissions, read
from weather_review import light_changes

# Each additional scene should exercise something the others cannot reveal.
# The clock in the player is always playback seconds, including the time lapse.
CLASSIC = [
    ('crossing', 'Across the mist', 'crossing.pair.broken', 16, 1,
     'Follow both sterns through the turn. Watch the wake meet the second boat, the air and the reflection.'),
    ('strand', 'Along the beach', 'walk.sea', 9, 1,
     'Trace one crest from the swell through collapse. Follow the leading edge and the retreat around the rocks.'),
    ('reef', 'Inside the break', 'walk.reef.across', 9, 1,
     'Follow the lip overhead and the exit. Check visibility through spray, the face and the moving waterline.'),
    ('river', 'Wade the Alder', 'walk.river.across.low', 18, 1,
     'Wade from bank to bank through the flood. Look at foot contact, submerged stones, the waterline and the far bank.'),
    ('storm', 'The front arrives', 'squall.at780', 16, 60,
     'Watch distant rain, nearby water, moving shadows, vegetation and adaptation as the light changes.'),
    ('sunset', 'Last light', 'clear.solar.at1560', 22, 60,
     'Watch direct light leave the hillside at sunset. Follow the reflection, the exposure change and the tree silhouettes.'),
]
TARGETS = ('metal', 'chrome')
RELEASE = [('bend', 'River Bend', river_bend.PASSAGE, river_bend.DURATION, 1,
            'Follow the gravel bar between the channels and climb into the trees as the sun catches the shallows.')]
SUITES = {'player': RELEASE + player_routes.SHOTS, 'transition': RELEASE + player_routes.TRANSITION,
          'engine': player_routes.SHOTS,
          'original': player_routes.ORIGINAL, 'classic': CLASSIC}


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()


def schedule(suite='player'):
    return [dict(id=key, title=title, passage=route, seconds=seconds, rate=rate, look=look)
            for key, title, route, seconds, rate, look in SUITES[suite]]


def inspect(directory, job, commit):
    track = job.passage in player_routes.ROUTES
    sdk = job.passage in player_sdk.GAMES
    bend = job.passage == river_bend.PASSAGE
    front = not (bend or sdk or track or job.passage.startswith('walk.'))
    take, data = checked_take(directory, job, commit, front=front)
    if bend:
        river_bend.check(data, job, commit)
        return take
    if sdk:
        player_sdk.check(data, job, commit)
        return take
    check_submissions(take, data, front=front)
    if track:
        expected = player_routes.replay(job) | {'commit': commit}
        if data.get('replay') != expected or data['extent'] != expected['extent']:
            raise ValueError(f'wrong scene input track in {directory}')
        if job.target == 'metal':
            if data['target'] != 'mac-metal' or data['game'] != expected['game']:
                raise ValueError(f'wrong Metal scene in {directory}')
        elif (data['target'] != 'chrome-webgpu' or not data['passed'] or data['commit'] != commit
              or data['route'] != expected['route']
              or data['command'] != f"./dev scene examples/{expected['example']} --web"):
            raise ValueError(f'wrong browser scene in {directory}')
        return take
    if not front and data.get('walk_edits') != walk_controls(job.passage):
        raise ValueError(f'wrong shore controls in {directory}')
    if data['commit'] != commit or data['extent'] != take['extent']:
        raise ValueError(f'wrong submitted revision or extent in {directory}')
    if job.target == 'metal':
        if (data['passage'] != job.passage or data['target'] != 'mac-metal'
                or data['launch_quality'] != job.quality):
            raise ValueError(f'wrong Metal source in {directory}')
    else:
        query = ('?passage=' + job.passage + '&quality=' + job.quality + '&observe=weather' if front
                 else '?walk=' + job.passage.split('.')[1] + '&quality=' + job.quality)
        if data['route'] != query or data['target'] != 'chrome-webgpu' or not data['passed']:
            raise ValueError(f'wrong Chrome source in {directory}')
    if job.passage == 'squall.at780':
        rain = [f['clouds']['eye_rain'] for f in data['frames']]
        if not (rain[0] == rain[-1] == 0 and max(rain) > 0):
            raise ValueError('the front must bring rain to the observer and clear')
    if job.passage == 'crossing.pair.broken':
        if not any(f['clouds']['air_wakes'] for f in data['frames']):
            raise ValueError('the launches did not stir the mist')
    if job.passage == 'tower.pair.at1450':
        if not all(f['clouds']['eye_rain'] > 0 for f in data['frames']):
            raise ValueError('the shower must reach the launch throughout the crossing')
    if job.passage == 'hollow.broken.walk.at47736':
        if not any(f['clouds'].get('ground_peak', 0) > 0 for f in data['frames']):
            raise ValueError('no fog in the hollow')
    return take


def capture(args):
    commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    if subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT):
        raise ValueError('record from a clean commit so the round can be repeated')
    for shot in schedule(args.suite):
        output = args.output / shot['id'] / args.target
        job = argparse.Namespace(target=args.target, quality=args.quality, full=args.full,
                                 seconds=shot['seconds'], fps=30, passage=shot['passage'], off=False)
        if not output.exists():
            output.parent.mkdir(exist_ok=True, parents=True)
            # Publish only a complete take. A failed visit can restart at this scene.
            with tempfile.TemporaryDirectory(dir=output.parent) as temp:
                job.output = Path(temp) / 'recording'
                record(job)
                inspect(job.output, job, commit)
                job.output.rename(output)
        else:
            inspect(output, job, commit)
        print(f"Verified {shot['id']} on {args.target}", flush=True)


def sheet(movie, count):
    # A navigation aid only. Reviewers must see the actual motion.
    image = movie.with_name('strip.jpg')
    step = (count - 1) // 6
    subprocess.run(['ffmpeg', '-v', 'error', '-nostdin', '-y', '-i', str(movie),
                    '-vf', f"select='not(mod(n-{step//2},{step}))',scale=320:180,tile=3x2",
                    '-frames:v', '1', '-q:v', '3', str(image)], check=True)


def assemble(root, suite='player'):
    shots = schedule(suite)
    first = read(root / shots[0]['id'] / 'metal/take.json')
    commit = first['commit']
    for shot in shots:
        shot['views'] = {}
        pair = []
        for target in TARGETS:
            directory = root / shot['id'] / target
            job = argparse.Namespace(target=target, quality=first['quality'], full=first['extent']==[2560,1440],
                                     seconds=shot['seconds'], fps=30, passage=shot['passage'])
            take = inspect(directory, job, commit)
            if shot['passage'] in player_routes.ROUTES:
                shot['controls'] = digest(player_routes.replay(job))
            if shot['passage'] == river_bend.PASSAGE:
                data = read(directory / take['submissions'])
                shot['release'] = True
                shot['project'] = data['project']
                shot['controls'] = digest([river_bend.replay(job), data['project']])
                pair.append(data)
            if shot['passage'] in player_sdk.GAMES:
                replay = player_sdk.replay(job)
                shot['controls'] = digest(replay)
                shot['source_hz'] = replay['hz']
                pair.append(read(directory / take['submissions']))
            movie = directory / 'weather.mp4'
            luma, delta = light_changes(movie, take['frames'])
            if min(luma) <= 16 or max(luma) >= 235 or not max(delta):
                raise ValueError(f'check black, clipped or frozen sequence in {movie}')
            sheet(movie, take['frames'])
            shot['views'][target] = dict(movie=movie.relative_to(root).as_posix(), sha256=take['sha256'],
                                         largest_change_tick=delta.index(max(delta))*take['step'])
        if shot['passage'] == river_bend.PASSAGE:
            river_bend.compare(*pair)
        elif pair:
            player_sdk.compare(*pair)
    data = dict(commit=commit, quality=first['quality'], extent=first['extent'], fps=30, shots=shots)
    if suite != 'classic':
        data['suite'] = suite
    data['round'] = digest(data)
    return data


def comparison(data, previous, root):
    old = read(previous / 'round.json')
    def routes(run):
        return {s['id']: (s['passage'], s['rate'], s['seconds'], s.get('controls')) for s in run['shots']}
    # A wider round can reorder, retire or add journeys. A reused ID must
    # identify the same passage and control track, even for an optional control.
    before, after = routes(old), routes(data)
    common = before.keys() & after.keys()
    if (not common or len(before) != len(old['shots']) or len(after) != len(data['shots'])
            or old['round'] == data['round'] or any(old[k] != data[k] for k in ('quality', 'extent', 'fps'))
            or any(before[k] != after[k] for k in common)):
        raise ValueError('select a different round with matching passages, quality, clock and resolution')
    if old['round'] != digest({k: v for k, v in old.items() if k != 'round'}):
        raise ValueError('changed comparison manifest')
    old['shots'] = [shot for shot in old['shots'] if shot['id'] in common]
    for shot in old['shots']:
        for view in shot['views'].values():
            path = previous / view['movie']
            with path.open('rb') as f:
                if hashlib.file_digest(f, 'sha256').hexdigest() != view['sha256']:
                    raise ValueError(f'changed comparison movie {path}')
            view['movie'] = Path(os.path.relpath(path, root)).as_posix()
    return old


def player(root, data, prior):
    template = Path(__file__).with_name('visual_battery.html').read_text()
    content = json.dumps([data, prior]).replace('<', r'\u003c')
    (root / 'watch.html').write_text(template.replace('/*ROUNDS*/', content))
    (root / 'round.json').write_text(json.dumps(data, indent=2) + '\n')
    ballot = dict(round=data['round'], reviewer='', watched=[], issues=[])
    (root / 'blank.json').write_text(json.dumps(ballot, indent=2) + '\n')
    print(root / 'watch.html')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest='mode', required=True)
    listing = modes.add_parser('list')
    take = modes.add_parser('capture')
    take.add_argument('output', type=Path)
    take.add_argument('--target', required=True, choices=TARGETS)
    take.add_argument('--quality', choices=['low', 'medium', 'high', 'ultra'], default='high')
    take.add_argument('--full', action='store_true', help='2560 × 1440 in place of 960 × 540')
    build = modes.add_parser('build')
    build.add_argument('output', type=Path)
    build.add_argument('--previous', type=Path)
    for mode in (listing, take, build):
        mode.add_argument('--suite', choices=SUITES, default='player',
                          help='13 journeys, transition with two controls, engine examples only, original eight or classic six')
    rank = modes.add_parser('rank')
    rank.add_argument('output', type=Path)
    rank.add_argument('reviews', type=Path, nargs='*')
    rank.add_argument('--shared', action='store_true',
                      help='rank every review-*.json in this round and update the shared FINDINGS.md')
    rank.add_argument('--aliases', type=Path, help='JSON map of equivalent issue keys to one name')
    args = parser.parse_args()
    if args.mode == 'list':
        print(json.dumps(schedule(args.suite), indent=2))
    elif args.mode == 'capture':
        capture(args)
    elif args.mode == 'build':
        data = assemble(args.output, args.suite)
        old = comparison(data, args.previous, args.output) if args.previous else None
        player(args.output, data, old)
    else:
        from visual_findings import report, shared_report
        if args.shared:
            if args.reviews:
                parser.error('save review-*.json in the round directory before using --shared')
            shared_report(args.output.resolve(), args.aliases)
        elif args.reviews:
            report(args.output, [read(p) for p in args.reviews],
                   read(args.aliases) if args.aliases else {})
        else:
            parser.error('choose --shared or supply review files')


if __name__ == '__main__':
    main()
