"""Run the release walk with Valley Showcase's own controller and film hosts.

Only the scratch copy is adapted. Pin the installed runtime because its two
film commands currently start at different poses and simulation times.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from play_catalog import ROOT, cargo_environment


PASSAGE = 'grove.river-bend'
WORLD = 'river-bend'
CACHE = ROOT / 'tmp/river-bend'
INSTALL = '6e54a38afb71c40d742082c6f03d3621acef674d2e8f2ad405b12a0ba44e67f0'
HOLD = 75
SETTLE = 16
DURATION = 32


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    with path.open('rb') as src:
        return hashlib.file_digest(src, 'sha256').hexdigest()


def adapt(hosts):
    # The pinned scatter material predates transmission. Keep it opaque.
    # Start with Chrome's fixed view, then engage Grove's follow controller.
    # Both films include the endpoint, like the other battery journeys.
    textures = 'textures: [u32::from(i >= 12), 0, 0, 0],'
    edits = {
        'thrum-game/scatter_gpu.rs': [(textures, textures + '\n            transmission: [1.0, 1.0, 1.0, 0.0],')],
        'thrum-scene.mjs': [
            ('(flags.duration??20)*30', '(flags.duration??20)*30+1'),
            ('const hold=Math.min(120,Math.floor(frames*.25)),start=a.shots[0]',
             f'const hold={HOLD},start=a.shots[0]'),
            ('a.interval=1', f'a.settle={SETTLE}; a.interval=1'),
            ('i<hold?opening(start,i,hold,!!options.visit):{...start,follow:true}',
             'i<hold?start:{...start,follow:true}')],
        'browser-host.mjs': [
            ('(flags.duration||42)*30', '(flags.duration||42)*30+1'),
            ('hold=Math.min(75,Math.floor(frames*.22))', f'hold={HOLD}')]
    }
    for name, changes in edits.items():
        path = hosts / name
        code = path.read_text()
        for old, new in changes:
            if code.count(old) != 1:
                raise ValueError(f'check the River Bend host adapter for {name}')
            code = code.replace(old, new)
        path.write_text(code)


def stage(source, dest):
    """Copy the committed world and the installed runtime, never the game's build outputs."""
    inputs = ['world', 'grove.json', 'environments.lock.json', 'tools/grove.mjs', 'replay/sunset.json']
    git = ['git', '-C', source]
    if subprocess.check_output([*git, 'status', '--porcelain', '--', *inputs]):
        raise ValueError('use a clean Valley Showcase world and replay')
    revision = subprocess.check_output([*git, 'rev-parse', 'HEAD'], text=True).strip()
    for name in inputs + ['.grove/installed.json']:
        path = source / name
        if path.is_dir():
            shutil.copytree(path, dest / name)
        else:
            (dest / name).parent.mkdir(exist_ok=True, parents=True)
            shutil.copyfile(path, dest / name)
    manifest = dest / '.grove/installed.json'
    if digest(manifest) != INSTALL:
        raise ValueError('review the new Grove runtime and film clocks before updating the battery')
    install = read(manifest)
    if (install['revision'] != read(dest / 'environments.lock.json')['revision']
            or digest(dest / 'tools/grove.mjs') != install['game']['tools/grove.mjs']):
        raise ValueError('Valley Showcase and its installed Grove runtime differ')
    runtime = Path('.grove/runtime') / install['revision']
    shutil.copytree(source / runtime, dest / runtime)
    for name, expected in install['runtime'].items():
        if digest(dest / runtime / name) != expected:
            raise ValueError(f'changed installed Grove file {name}')
    adapt(dest / runtime / 'factory/scripts/grove')
    return dict(game=revision, runtime=install['revision'], sunset=digest(dest / 'replay/sunset.json'))


def environment():
    env = cargo_environment()
    target = Path(env.get('CARGO_TARGET_DIR', ROOT / 'target')).resolve()
    env.update(THRUM_ROOT=str(ROOT), THRUM_COOK=str(target / 'release/thrum-cook'),
               GROVE_CARGO_TARGET=str(target / 'valley'), CARGO_NET_OFFLINE='true')
    return env


def grove(project, *args):
    command = ['node', 'tools/grove.mjs', *args, '--out', 'probe']
    result = subprocess.run(command, cwd=project, env=environment(), check=True, text=True, stdout=subprocess.PIPE)
    return json.loads(result.stdout.splitlines()[-1])


def prepare(source):
    CACHE.mkdir(parents=True, exist_ok=True)
    env = environment()
    subprocess.run(['cargo', 'build', '--locked', '--offline', '--release', '-p', 'thrum-cook'],
                   cwd=ROOT, env=env, check=True)
    with tempfile.TemporaryDirectory(dir=CACHE) as scratch:
        path = Path(scratch) / 'project'
        project = stage(source.resolve(), path)
        key = '-'.join([project['game'][:12], digest(Path(__file__))[:12], digest(Path(env['THRUM_COOK']))[:12]])
        staged = CACHE / key
        if not staged.exists():
            path.rename(staged)
        delivery = grove(staged, 'deliver', WORLD)
        if delivery['descriptor']['id'] != WORLD or delivery['warnings']:
            raise ValueError('inspect the River Bend delivery')
        project.update(delivery=delivery['descriptor'])
        ready = Path(scratch) / 'prepared.json'
        ready.write_text(json.dumps(dict(key=key, project=project)))
        ready.replace(CACHE / 'prepared.json')
    print(json.dumps(project))


def replay(job):
    if (job.seconds, job.fps) != (DURATION, 30):
        raise ValueError('the River Bend route requires a 32 s walk at 30 fps')
    return dict(passage=PASSAGE, frames=DURATION * 30 + 1, step=2, hold=HOLD, settle=SETTLE,
                extent=[2560, 1440] if job.full else [960, 540], light='golden')


def submission_report(film, target, plan, project):
    native = target == 'metal'
    motion = read(film / 'motion.json')
    receipt = read(film / 'receipt.json')
    raw = film / ('thrum.json' if native else 'receipt.json')
    if (motion['world'] != WORLD or motion['source'] != digest(raw)
            or motion['mode'] != ('Metal offscreen' if native else 'Chrome WebGPU')
            or motion['engineRevision'] != plan['commit'] or motion['frames'] != plan['frames']
            or (motion['fps'], motion['fpsSimulation']) != (30, 60)
            or motion['walkFrames'] != plan['frames'] - HOLD or motion['flowFrames'] != plan['frames']):
        raise ValueError('incomplete River Bend motion receipt or wrong host')
    if native:
        data = read(raw)
        if (data['dropped'] or data['extent'] != plan['extent'] or receipt['consumer']['revision'] != plan['commit']
                or receipt['delivery'] != project['delivery'] or data['submitted'] != motion['pose'][-1]['submission']):
            raise ValueError('wrong Valley Showcase build or lost Metal submissions')
        images = data['shots']
        device = motion['mode']
    else:
        startup = read(film / 'startup.json')['startup']
        env = startup['environment']
        if (receipt['issues'] or read(film / 'events.json')['errors'] or receipt['engine'] != plan['commit']
                or startup['first']['extent'] != plan['extent'] or env['profile'] != 'RGBA8'
                or env['vendor'] != 'apple' or not env['architecture'].startswith('metal-')):
            raise ValueError('expected hardware Chrome WebGPU with a complete River Bend capture')
        device = env['architecture']
        images = receipt['images']
    frames = []
    for i, (pose, image) in enumerate(zip(motion['pose'], images, strict=True)):
        source = image if native else image['status']
        if (image['file'] != f'{i:05d}.png' or source['eye'] != pose['eye'] or source['at'] != pose['at']
                or source['submission' if native else 'presented'] != pose['submission']
                or not source['water']['flow'] or source['water']['foam']['dropped']):
            raise ValueError(f'wrong River Bend submission at frame {i}')
        if not native and (not source['ready'] or source['extent'] != plan['extent']
                           or any(source[k] for k in ('clamps', 'refused', 'overloads', 'unavailable'))):
            raise ValueError(f'Chrome missed River Bend frame {i}')
        frames.append(dict(pose, tick=i * 2, travelM=pose.get('travelM', 0),
                           player=source['player'] if i >= HOLD else None,
                           foam=source['water']['foam']['ticks'], history=source['water']['history']))
    return dict(target=target, device=device, commit=plan['commit'], extent=plan['extent'], project=project,
                source=motion['source'], replay=plan, frames=frames)


def check(data, job, commit):
    plan = replay(job) | {'commit': commit}
    hardware = data['device'] == 'Metal offscreen' if job.target == 'metal' else data['device'].startswith('metal-')
    if (not hardware or data['target'] != job.target or data['commit'] != commit or data['replay'] != plan
            or data['extent'] != plan['extent'] or len(data['frames']) != plan['frames']
            or data['project']['delivery']['id'] != WORLD or len(data['source']) != 64):
        raise ValueError('wrong River Bend source or controls')
    first = data['frames'][0]
    distance = 0
    for i, f in enumerate(data['frames']):
        p = f['player']
        if (f['tick'] != i * 2 or f['submission'] != first['submission'] + i
                or not abs(f['simulationUs'] - (SETTLE + i) * 1_000_000 / 30) < 1
                or not all(len(f[k]) == 3 and all(map(math.isfinite, f[k])) for k in ('eye', 'at'))
                or not math.isfinite(f['travelM']) or len(f['foam']) != 2):
            raise ValueError(f'invalid River Bend frame or clock at tick {i * 2}')
        if i < HOLD:
            if p is not None or f['travelM'] or f['eye'] != first['eye'] or f['at'] != first['at']:
                raise ValueError(f'River Bend opening moved at tick {i * 2}')
        elif (not p or p['ticks'] != 2 * (i + 1 - HOLD) or p['travelM'] != f['travelM']
              or p['travelM'] <= distance or not all(map(math.isfinite, p['foot']))):
            raise ValueError(f'wrong River Bend player progress at tick {i * 2}')
        distance = f['travelM']


def compare(metal, chrome):
    if metal['project'] != chrome['project'] or metal['replay'] != chrome['replay']:
        raise ValueError('different River Bend worlds or replays')
    for a, b in zip(metal['frames'], chrome['frames'], strict=True):
        if (a['tick'] != b['tick'] or abs(a['simulationUs'] - b['simulationUs']) > 1 or a['foam'] != b['foam']
                or any(math.dist(a[k], b[k]) > 1e-4 for k in ('eye', 'at'))):
            raise ValueError(f"River Bend camera, clock or flow drift at tick {a['tick']}")
        p, q = a['player'], b['player']
        if p and (any(p[k] != q[k] for k in ('ticks', 'blocked', 'grounded', 'leg'))
                  or any(abs(p[k] - q[k]) > 1e-4 for k in ('travelM', 'wadedM', 'maxDepthM'))
                  or math.dist(p['foot'], q['foot']) > 1e-4):
            raise ValueError(f"River Bend foot contact drift at tick {a['tick']}")


def capture(directory, target):
    plan = read(directory / 'replay.json')
    if not (CACHE / 'prepared.json').exists():
        raise ValueError('first run python3 scripts/river_bend.py prepare <valley-showcase>')
    ready = read(CACHE / 'prepared.json')
    project = CACHE / ready['key']
    settings = project / 'replay/sunset.json'
    if digest(settings) != ready['project']['sunset']:
        raise ValueError('changed sunset replay')
    host, option = ('native', '--no-timing') if target == 'metal' else ('browser', '--fallback')
    options = directory / 'sunset.json'
    options.write_text(json.dumps(read(settings) | {'extent': plan['extent']}))
    root = project / 'probe' / host
    existing = set(root.glob('**/film-*'))
    result = grove(project, host, WORLD, 'film', '--duration', str(DURATION),
                   '--settings', str(options), '--light', plan['light'], option)
    film = Path(result['out']).resolve()
    if film in existing or not film.is_relative_to(root) or not film.name.startswith('film-'):
        raise ValueError('expected a fresh River Bend film')
    report = submission_report(film, target, plan, ready['project'])
    (directory / ('fixed.json' if target == 'metal' else 'run.json')).write_text(json.dumps(report, allow_nan=False))
    subprocess.run(['ffmpeg', '-v', 'error', '-nostdin', '-y', '-threads', '2', '-start_number', '0',
                    '-i', film / '%05d.png', '-pix_fmt', 'rgba', '-threads', '2',
                    '-f', 'rawvideo', directory / 'passage.rgba'], check=True)
    for i in range(len(report['frames'])):
        (film / f'{i:05d}.png').unlink()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    tasks = parser.add_subparsers(dest='task', required=True)
    tasks.add_parser('prepare').add_argument('source', type=Path)
    record = tasks.add_parser('capture')
    record.add_argument('directory', type=Path)
    record.add_argument('target', choices=['metal', 'chrome'])
    args = parser.parse_args()
    if args.task == 'prepare':
        prepare(args.source)
    else:
        capture(args.directory, args.target)
