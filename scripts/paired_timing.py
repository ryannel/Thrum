#!/usr/bin/env python3
"""Which of two versions draws faster on a named walk, or that this run cannot tell.

  python3 scripts/paired_timing.py time --walk forest --first ../main --second .
  python3 scripts/paired_timing.py time --walk river --recipe apple-tile --first ../main --second .
  python3 scripts/paired_timing.py time --walk valley --sun-hour 7 --second-set THRUM_CULLING=direct

Each version is a checkout of this repository that holds this command. `time` builds both, launches
them as two programs, and has them draw the same frames in turns on Mac Metal, so the machine's load
falls on both. It also times the first version against a second copy of itself, which shows the
smallest gap the run can resolve. It then answers: faster, slower, or cannot tell. "Cannot tell"
means the gap, if any, is below what the run could resolve. It is not "no difference".

To compare your change with `main`, make a checkout of `main` once:

  git worktree add --detach tmp/paired-timing/main origin/main

Walks:
  forest   the 25 seconds along the bank of VEGETATION WP20
  valley   examples/v1-game/routes/moving-v1.json
  exit     examples/v1-game/routes/exit-flythrough.json
  river    the 191 poses of the bend that scripts/valley_cost.py records

It times drawing. It does not say how steadily frames reach a display, and it does not time Chrome.
docs/PAIRED-TIMING.md says what a report means and how another program can be timed.

`prove` and `walks` are the checks of BENCHMARKS WP9: the first shows on the GPU that a build against
itself cannot be told apart and that a known millisecond is found, the second runs each walk once.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / '.orchestrate/evidence/BENCHMARKS/WP9'
GAME, WATER = ('v1-game', 'paired_walks'), ('water-scene', 'paired_river')
ASSETS = 'examples/v1-game/assets'
FAMILY = f'{ASSETS}/forest-family-source'
# Each walk's program and the launch variables that select its scene.
WALKS = {
    'forest': (GAME, {'THRUM_SCENE': 'vegetation', 'THRUM_VEGETATION_PATH': 'walk',
                      'THRUM_VEGETATION_WIND': 'crosswind'}),
    'valley': (GAME, {'THRUM_SCENE': 'valley'}),
    'exit': (GAME, {'THRUM_SCENE': 'exit'}),
    'river': (WATER, {'THRUM_WATER_QUALITY': 'high'}),
}
RECIPES = {'portable': {'THRUM_RECIPE': 'portable', 'THRUM_RECONSTRUCTION': 'taau'},
           'apple-tile': {'THRUM_RECIPE': 'apple-tile', 'THRUM_RECONSTRUCTION': 'metalfx'}}


class Failure(Exception):
    pass


class GpuDropped(Failure):
    """The GPU gave up on a program's commands, as can happen when the Mac's memory runs short. The run says
    nothing about either version, so it may be repeated."""


def git(checkout, *args):
    return subprocess.run(['git', '-C', str(checkout), *args], check=True, text=True,
                          stdout=subprocess.PIPE).stdout.strip()


def cargo(checkout, *args, target=None, variables=None):
    """Run Cargo as `./dev` does, and return the programs it built by target name."""
    link = checkout / 'target'
    if link.is_symlink():
        # A builder's checkout links to a build cache that cleaning may have removed.
        Path(os.path.realpath(link)).mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, RUSTC_WRAPPER=os.environ.get('THRUM_RUSTC_WRAPPER', ''), **(variables or {}))
    command = ['rustup', 'run', 'stable', 'cargo', 'build', '--locked', '--offline', '--release',
               '--message-format=json-render-diagnostics', *args]
    if target:
        command += ['--target-dir', str(target)]
    done = subprocess.run(command, cwd=checkout, env=env, text=True, stdout=subprocess.PIPE)
    if done.returncode:
        raise Failure(f'{checkout} did not build: {" ".join(command)}')
    records = [json.loads(line) for line in done.stdout.splitlines() if line.startswith('{')]
    return {row['target']['name']: Path(row['executable']) for row in records
            if row.get('reason') == 'compiler-artifact' and row.get('executable')}


def sha(path):
    with open(path, 'rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def describe(checkout, program, note=''):
    dirty = ' with uncommitted changes' if git(checkout, 'status', '--porcelain') else ''
    return f'{git(checkout, "rev-parse", "HEAD")[:12]}{dirty}{note}, program {sha(program)[:12]}'


def build(checkout, programs, keep, note='', variables=None, target=None):
    """Build `programs` and the cooker, and keep copies that a later build cannot change."""
    keep.mkdir(parents=True, exist_ok=True)
    args = [arg for package, example in programs for arg in ('-p', package, '--example', example)]
    built = cargo(checkout, *args, '-p', 'thrum-cook', '--bin', 'thrum-cook', target=target, variables=variables)
    kept = {}
    for name in [*(example for _, example in programs), 'thrum-cook']:
        kept[name] = keep / name
        shutil.copy2(built[name], kept[name])
    return {'checkout': checkout, 'programs': kept, 'note': note}


def forest_source(checkout, cooker):
    """The forest's plants as Blender restores them, kept for every checkout of this repository."""
    recipe = hashlib.sha256()
    for folder in ('forest-family-source', 'forest-crowns-source', 'vegetation'):
        recipe.update(git(checkout, 'ls-files', '-s', f'{ASSETS}/{folder}').encode())
    common = Path(git(checkout, 'rev-parse', '--path-format=absolute', '--git-common-dir'))
    kept = common / 'paired-timing' / f'forest-{recipe.hexdigest()[:16]}'
    if not (kept / 'textures').is_dir():
        print('Restoring the forest plants with Blender, once, in about three minutes.', flush=True)
        kept.parent.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=kept.parent) as scratch:
            out = Path(scratch) / 'family'
            log = kept.parent / 'forest-restore.log'
            with log.open('w') as stream:
                done = subprocess.run(
                    [sys.executable, '-B', FAMILY + '/restore.py', '--checkpoint', str(checkout), '--cooker',
                     str(cooker), '--target', 'mac-metal', '--output', str(out)],
                    cwd=checkout, stdout=stream, stderr=subprocess.STDOUT)
            if done.returncode:
                raise Failure(f'the forest plants were not restored, see {log}')
            try:
                (out / 'source').rename(kept)
            except OSError:
                # Another run finished the same restore first.
                if not (kept / 'textures').is_dir():
                    raise
    return kept


def store(version, walk, folder):
    """Cook the walk's content with the version's own cooker."""
    checkout, cooker = version['checkout'], version['programs']['thrum-cook']
    if walk == 'river':
        return None
    out = folder / f'{walk}-store'
    if out.exists():
        return out
    source = checkout / ASSETS / 'showcase'
    if walk == 'forest':
        source = forest_source(checkout, cooker)
    elif walk == 'exit':
        # The exit is the showcase valley with its own terrain and props.
        merged = folder / 'exit-source'
        shutil.copytree(source, merged)
        for asset in (checkout / ASSETS / 'exit').iterdir():
            if asset.suffix in ('.bin', '.gltf', '.png') and asset.name.startswith(('terrain.', 'exit-')):
                shutil.copyfile(asset, merged / asset.name)
        source = merged
    with (folder / f'{walk}-cook.log').open('w') as log:
        if subprocess.run([cooker, 'cook', source, out], stdout=log, stderr=log).returncode:
            raise Failure(f'{checkout} did not cook the {walk} walk, see {log.name}')
    return out


def launcher(name, version, walk, recipe, settings, folder):
    (_, example), scene = WALKS[walk]
    program = version['programs'][example]
    variables = {**scene, **RECIPES[recipe], 'THRUM_REQUIRE_GPU': '1', **settings}
    content = store(version, walk, program.parent)
    if content:
        variables['THRUM_ASSET_STORE'] = str(content)
    # The river program takes the water's quality as its argument.
    quality = [variables['THRUM_WATER_QUALITY']] if walk == 'river' else []
    return {'name': name, 'build': describe(version['checkout'], program, version['note']),
            'command': [str(program), *quality], 'folder': str(version['checkout']), 'variables': variables}


def run_pairs(driver, plan, folder, locked=False):
    """Take the turns. Returns the report, or raises with the driver's own reason."""
    folder.mkdir(parents=True, exist_ok=True)
    (folder / 'plan.json').write_text(json.dumps(plan, indent=1) + '\n')
    # Launch settings come from the plan alone, so a variable in the shell cannot reach one run
    # and not the next.
    env = {name: value for name, value in os.environ.items() if not name.startswith('THRUM_')}
    command = [str(driver), 'pairs', str(folder / 'plan.json'), str(folder)]
    script = os.environ.get('ORCHESTRATE_SCRIPT')
    if locked and script:
        command = [sys.executable, script, 'lock', 'gpu', '--', *command]
    done = subprocess.run(command, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if done.returncode:
        dropped = 'command buffer failed' in done.stderr
        raise (GpuDropped if dropped else Failure)(f'{done.stderr.strip()} (programs\' own output is in {folder})')
    return json.loads((folder / 'report.json').read_text())


def make_plan(versions, walk, args, seconds, shares=1):
    """The first two versions, and any others that the first is also held against."""
    return {'versions': versions[:2], 'others': versions[2:],
            'walk': {'walk': walk, 'output': args.output, 'scale_percent': args.scale, 'sun_hour': args.sun_hour},
            'resolve_ms': args.resolve, 'seconds': seconds, 'shares': shares}


def driver_program(keep):
    keep.mkdir(parents=True, exist_ok=True)
    built = cargo(ROOT, '-p', 'thrum-bench', '--bin', 'thrum-bench')['thrum-bench']
    return shutil.copy2(built, keep / 'thrum-bench')


def pairs_of(settings):
    values = {}
    for setting in settings:
        name, equals, value = setting.partition('=')
        if not equals or not name.startswith('THRUM_'):
            raise Failure(f'a setting is a launch variable such as THRUM_CULLING=direct, not {setting}')
        values[name] = value
    return values


def time_versions(args):
    out = (args.out or ROOT / 'tmp/paired-timing/runs' / time.strftime('%Y%m%d-%H%M%S')).resolve()
    if (out / 'report.json').exists():
        raise Failure(f'{out} already holds a report')
    scratch = out / 'programs'
    driver = driver_program(scratch)
    program, _ = WALKS[args.walk]
    built = {}
    versions = []
    for side, checkout, settings in (('first', args.first, args.first_set),
                                     ('second', args.second, args.second_set)):
        checkout = Path(git(checkout, 'rev-parse', '--show-toplevel'))
        if not (checkout / 'docs/PAIRED-TIMING.md').is_file():
            raise Failure(f'{checkout} has no paired timing program: it is older than BENCHMARKS WP9')
        if checkout not in built:
            print(f'Building {checkout}', flush=True)
            built[checkout] = build(checkout, [program], scratch / side)
        settings = pairs_of(settings)
        name = getattr(args, f'{side}_name') or ' '.join(
            [side, checkout.name, *(f'{key}={value}' for key, value in settings.items())])
        versions.append(launcher(name, built[checkout], args.walk, args.recipe, settings, out))
    print(f'Taking turns on the {args.walk} walk, for up to {args.seconds:.0f} s.', flush=True)
    run_pairs(driver, make_plan(versions, args.walk, args, args.seconds), out, locked=True)
    shutil.rmtree(scratch)
    print((out / 'report.md').read_text() + f'\n{out / "report.md"}')


def summary(report):
    finding = report['finding']
    gap, copy = finding['gap'], finding['copy']
    span = gap['interval']
    return {'answer': finding['answer'], 'gap_ms': span['median'], 'interval_ms': [span['low'], span['high']],
            'resolves_ms': finding['resolves_ms'], 'pairs': gap['pairs'], 'copy_pairs': copy['pairs'],
            'launches': report['launches'], 'load': report['load'], 'seconds': report['seconds'],
            'stopped': report['stopped'], 'own': [version['own'] for version in report['versions']],
            'memory_bytes': [version['memory_bytes'] for version in report['versions']]}


def line(name, row):
    low, high = row['interval_ms']
    return (f'{name:42} {row["answer"]:11} {row["gap_ms"]:+6.2f} ms ({low:+.2f} to {high:+.2f}), resolves '
            f'{row["resolves_ms"]:.2f}, {row["pairs"]} pairs in {row["launches"][0]} launches, '
            f'load {row["load"][0]:.0f}-{row["load"][1]:.0f}, {row["seconds"]:.0f} s')


def save(folder, name, record):
    folder.mkdir(parents=True, exist_ok=True)
    (folder / name).write_text(json.dumps(record, indent=1) + '\n')


def fresh(folder):
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    return folder


def walks(args):
    """Run each named walk once, briefly, and check that its report holds what the design lists."""
    work = fresh(ROOT / 'tmp/paired-timing/walks')
    driver = driver_program(work)
    version = build(ROOT, [GAME, WATER], work / 'programs')
    record = {'revision': git(ROOT, 'rev-parse', 'HEAD'), 'walks': {}}
    # Both recipes, a chosen Sun hour, and one build with two settings, across the four walks.
    cases = {'forest': ('portable', None, {}), 'valley': ('apple-tile', 9.0, {'THRUM_CULLING': 'direct'}),
             'exit': ('portable', None, {}), 'river': ('apple-tile', 17.0, {})}
    for walk, (recipe, hour, second) in cases.items():
        folder = work / walk
        args.sun_hour = hour
        versions = [launcher(name, version, walk, recipe, settings, folder)
                    for name, settings in (('first', {}), ('second', second))]
        dropped = []
        while True:
            try:
                report = run_pairs(driver, make_plan(versions, walk, args, 0), folder)
                break
            except GpuDropped as error:
                dropped.append(str(error))
                print(f'{walk}: no answer, {error}', flush=True)
                if len(dropped) == 3:
                    raise
        check_report(report, walk, hour)
        row = summary(report) | {'dropped_by_the_gpu': dropped, 'recipe': recipe, 'sun_hour': hour, 'second_settings': second,
                                 'report': report}
        record['walks'][walk] = row
        print(line(f'{walk} {recipe}', row), flush=True)
        shutil.copy2(folder / 'report.md', EVIDENCE.joinpath('reports').resolve() / f'{walk}.md')
    save(EVIDENCE, 'walks.json', record)
    shutil.rmtree(work)


def check_report(report, walk, hour):
    finding = report['finding']
    wanted = {
        'the walk': report['walk'] == walk and report['walk_frames'] > 100,
        'an answer': finding['answer'] in ('faster', 'slower', 'cannot_tell'),
        'the interval': finding['gap']['interval']['low'] <= finding['gap']['interval']['median']
        <= finding['gap']['interval']['high'],
        'what it resolves': finding['resolves_ms'] > 0,
        'every frame': finding['gap']['pairs'] == report['walk_frames'] * report['launches'][0],
        'the load': report['load'][1] > 0,
        'its limits': 'how steadily frames reach a display' in report['limits'],
        'the Sun': report['sun_hour'] == hour,
    }
    if hour is not None and walk != 'river':
        drawn = [float(version['settings']['Sun hour']) for version in report['versions']]
        wanted['the asked hour in both programs'] = all(abs(value - hour) < 0.1 for value in drawn)
    for version in report['versions']:
        name = version['name']
        wanted |= {f"{name}'s build": bool(version['build']), f"{name}'s settings": bool(version['settings']),
                   f"{name}'s times": min(version['own'].values()) > 0,
                   f"{name}'s memory": (version['memory_bytes'] or 0) > 0,
                   f"{name}'s draw calls": walk == 'river' or sum(version['draw_calls'].values()) > 0}
    missing = [name for name, held in wanted.items() if not held]
    if missing:
        raise Failure(f'the {walk} report lacks {", ".join(missing)}')


# The added work must take this long when timed alone, and the gap it makes must lie between half
# and twice that.
ALONE_MS = (0.8, 1.2)


def alone(program, patience=180):
    """The added work timed by itself, in milliseconds.

    Each run of the program times 100 submissions one after another. Other work on the GPU can only
    lengthen them, so the stretch of 20 with the lowest median is the nearest to being alone. While
    even that is above the range the GPU is crowded, and it is timed again for up to `patience` seconds."""
    env = dict(os.environ, THRUM_REQUIRE_GPU='1')
    begun = time.monotonic()
    lowest = []
    while len(lowest) < 9 or (min(lowest) > ALONE_MS[1] and time.monotonic() - begun < patience):
        done = subprocess.run([program, 'added-work-alone'], env=env, text=True, check=True,
                              stdout=subprocess.PIPE)
        times = json.loads(done.stdout.splitlines()[-1])
        lowest.append(min(statistics.median(times[at:at + 20]) for at in range(0, len(times) - 19, 10)))
    return {'lowest_ms': lowest, 'ms': min(lowest)}


def judge(kind, row, cost):
    """`passed`, `failed`, or `unjudged` when the run could not have resolved the added work."""
    if row['resolves_ms'] > cost:
        # Whatever it answered. A run this disturbed can't find the added work by more than luck, and
        # can't show that two equal builds are equal.
        return 'unjudged'
    if kind == 'same':
        return 'passed' if row['answer'] == 'cannot_tell' else 'failed'
    sign, wanted = (1, 'slower') if kind == 'added' else (-1, 'faster')
    if row['answer'] == 'cannot_tell':
        return 'unjudged'
    right = row['answer'] == wanted and cost / 2 <= sign * row['gap_ms'] <= cost * 2
    return 'passed' if right else 'failed'


def prove(args):
    begun = time.monotonic()
    work = fresh(ROOT / 'tmp/paired-timing/prove')
    driver = driver_program(work)
    both = [GAME, WATER]
    cache = ROOT / 'target/paired-timing'
    with ThreadPoolExecutor() as pool:
        both_builds = [pool.submit(build, ROOT, both, work / 'parent'),
                       pool.submit(build, ROOT, both, work / 'again', ', built again apart', target=cache / 'again')]
        parent, again = [done.result() for done in both_builds]
    added = build(ROOT, both, work / 'added', ', with the added work',
                  variables={'THRUM_PAIRED_ADDED_WORK': '1'}, target=cache / 'again')
    cost = alone(added['programs'][WATER[1]])
    record = {'revision': git(ROOT, 'rev-parse', 'HEAD'), 'build_seconds': time.monotonic() - begun,
              'added_work_alone': cost, 'runs': []}
    print(f'Built in {record["build_seconds"]:.0f} s. The added work takes {cost["ms"]:.2f} ms alone.', flush=True)
    if not ALONE_MS[0] <= cost['ms'] <= ALONE_MS[1]:
        save(EVIDENCE, 'prove.json', record)
        raise Failure(f'the added work took {cost["ms"]:.2f} ms alone, not {ALONE_MS[0]} to {ALONE_MS[1]}')
    names = {id(parent): 'parent', id(again): 'parent built again', id(added): 'added work'}
    # The second build and the added work are both held against the parent, so one run times both
    # and the parent's own copy serves both. The swapped run starts from the build with added work.
    runs = {'parent first': (parent, {'same': again, 'added': added}),
            'added first': (added, {'swapped': parent})}
    waiting = [(walk, recipe, run) for walk in ('forest', 'river') for recipe in RECIPES for run in runs]
    outcomes, pace = {}, {}
    attempt = 0

    def needs(case):
        """Seconds for the shortest run of `case`: two rounds, each with the copy and every open kind."""
        walk, recipe, run = case
        still = [kind for kind in runs[run][1] if outcomes.get((walk, recipe, kind), 'unjudged') == 'unjudged']
        return 1.2 * 2 * (len(still) + 1) * pace.get(walk, 20)

    while waiting:
        attempt += 1
        unjudged = []
        for index, case in enumerate(waiting):
            walk, recipe, run = case
            left = args.limit - (time.monotonic() - begun)
            # A run can't be cut short, so none starts that would not finish in the time left.
            if left < needs(case):
                unjudged.append(case)
                continue
            first, seconds = runs[run]
            kinds = [kind for kind in seconds if outcomes.get((walk, recipe, kind), 'unjudged') == 'unjudged']
            folder = work / f'{walk}-{recipe}-{run.replace(" ", "-")}-{attempt}'
            versions = [launcher(names[id(version)], version, walk, recipe, {}, folder)
                        for version in (first, *(seconds[kind] for kind in kinds))]
            # The first attempt is as short as a run can be, because the load that spoils a run comes in
            # stretches. The time left over then goes to the runs that are still unjudged. Each stops
            # sooner once the first version's own copy shows that it can resolve half a millisecond.
            seconds_each = 0 if attempt == 1 else left / (len(waiting) - index)
            # The river's frame takes about 40 ms at the usual size, and other work on the GPU
            # disturbs a long frame more, so the proof draws it at half that size.
            sized = argparse.Namespace(**{**vars(args), 'output': args.output if walk == 'forest' else [1280, 720]})
            started = time.monotonic()
            # Two launches share out the frames, so a run can stop after two short ones.
            try:
                run_pairs(driver, make_plan(versions, walk, sized, seconds_each, 2), folder)
            except GpuDropped as error:
                record['runs'].append({'walk': walk, 'recipe': recipe, 'kind': kinds, 'attempt': attempt,
                                       'verdict': 'unjudged', 'reason': str(error)})
                save(EVIDENCE, 'prove.json', record)
                print(f'unjudged {folder.name}: {error}', flush=True)
                unjudged.append(case)
                continue
            took = time.monotonic() - started
            for index, kind in enumerate(kinds):
                own = folder if index == 0 else folder / str(index + 1)
                row = summary(json.loads((own / 'report.json').read_text()))
                pace[walk] = took / (row['launches'][0] * (len(kinds) + 1))
                verdict = judge(kind, row, cost['ms'])
                record['runs'].append({'walk': walk, 'recipe': recipe, 'kind': kind, 'attempt': attempt,
                                       'verdict': verdict, 'output': sized.output, **row})
                name = f'{walk}-{recipe}-{kind}-{attempt}'
                shutil.copy2(own / 'report.md', EVIDENCE.joinpath('reports').resolve() / f'{name}.md')
                print(f'{verdict:8} {line(name, row)}', flush=True)
                outcomes[walk, recipe, kind] = verdict
                if verdict == 'unjudged' and case not in unjudged:
                    unjudged.append(case)
            save(EVIDENCE, 'prove.json', record)
        if not any(args.limit - (time.monotonic() - begun) >= needs(case) for case in unjudged):
            break
        waiting = unjudged
    record['seconds'] = time.monotonic() - begun
    wanted = [(walk, recipe, kind) for walk in ('river', 'forest') for recipe in RECIPES
              for kind in ('same', 'added', 'swapped')]
    bad = [f'{" ".join(case)} ({outcomes.get(case, "not run")})' for case in wanted if outcomes.get(case) != 'passed']
    record['passed'] = not bad
    save(EVIDENCE, 'prove.json', record)
    if bad:
        raise Failure('not shown: ' + ', '.join(bad))
    shutil.rmtree(work)
    print(f'All twelve comparisons passed in {record["seconds"] / 60:.0f} minutes.')


def size(text):
    width, height = text.split('x')
    return [int(width), int(height)]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    actions = parser.add_subparsers(dest='action', required=True)
    timed = actions.add_parser('time', help='time two versions on a walk',
                               description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    timed.add_argument('--walk', choices=WALKS, required=True)
    timed.add_argument('--recipe', choices=RECIPES, default='portable')
    timed.add_argument('--sun-hour', type=float, help='the Sun\'s hour, 0 to 24 (the walk\'s own by default)')
    for side in ('first', 'second'):
        timed.add_argument(f'--{side}', type=Path, default=ROOT, metavar='CHECKOUT',
                           help='a checkout of this repository (this one by default)')
        timed.add_argument(f'--{side}-set', action='append', default=[], metavar='THRUM_NAME=VALUE',
                           help='launch this version with a setting; repeat for more')
        timed.add_argument(f'--{side}-name', help='its name in the report')
    timed.add_argument('--out', type=Path, help='folder for the report (under tmp/paired-timing/runs by default)')
    timed.add_argument('--seconds', type=float, default=300, help='longest time to take turns (300)')
    proof = actions.add_parser('prove', help='show on the GPU that a known millisecond is found')
    proof.add_argument('--limit', type=float, default=28 * 60, help='seconds for the whole proof, builds included')
    short = actions.add_parser('walks', help='run each named walk once')
    for action in (proof, short):
        action.add_argument('--target', choices=['mac-metal'], required=True)
        action.set_defaults(sun_hour=None)
    for action in (timed, proof, short):
        action.add_argument('--output', type=size, default=[2560, 1440], metavar='WxH',
                            help='output size (2560x1440)')
        action.add_argument('--scale', type=int, default=50,
                            help='drawn size as a percentage of the output on each axis (50)')
        action.add_argument('--resolve', type=float, default=0.5,
                            help='stop once a gap of this many milliseconds can be resolved (0.5)')
    args = parser.parse_args()
    if args.action != 'time':
        (EVIDENCE / 'reports').mkdir(parents=True, exist_ok=True)
    {'time': time_versions, 'prove': prove, 'walks': walks}[args.action](args)


if __name__ == '__main__':
    try:
        main()
    except (Failure, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f'paired timing: {error}') from error
