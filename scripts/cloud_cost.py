#!/usr/bin/env python3
"""Paired capture-off cloud costs. Timings are investigated tripwires."""
import argparse
import json
import math
import os
import platform
import re
from statistics import median
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# check and refuse compare with the committed records; record writes to the working folder unless --output
# names a fixture to promote.
FIXTURES = {scene: ROOT / f'tests/fixtures/clouds/{scene}-cost.json' for scene in ('shade', 'first-frame', 'low-sun', 'placed', 'decks', 'overcast-lit', 'range', 'library')}
WORKING = ROOT / '.orchestrate/evidence/CLOUDS'
SCRATCH = ROOT / 'tmp/clouds-m2/cost'
SKY_PASSES = (
    'cloud weather map', 'cloud Sun path near', 'cloud Sun path middle',
    'cloud Sun path far', 'cloud ground field', 'cloud far transmittance',
    'cloud hemisphere light', 'cloud trace', 'cloud resolve', 'cloud compose',
)
# The 1440p portable Sky recipe's cloud_resource_bytes inventory. Keep this
# independent of the measured rows so either input can fail on its own.
SKY_RESOURCES = {
    *(f'cloud buffer {index}' for index in range(13)),
    *(f'cloud layer texture {index}' for index in range(6)),
    'cloud texture 0 Rgba32Float',
    'cloud texture 1 Rgba32Float',
    'cloud texture 2 Rgba32Uint',
    *(f'cloud texture {index} Rgba16Float' for index in range(3, 7)),
    'cloud shape noise', 'cloud detail noise', 'cloud hemisphere light',
    'cloud layer parameters', 'cloud phase tables',
}
PUFF_RESOURCES = {
    *(f'cloud buffer {index}' for index in range(13, 17)),
    'cloud weather volume', 'cloud weather volume fill inputs', 'cloud weather volume view',
}
FIRST_FRAME_ESTIMATES = (
    'Estimates from November 2026: weather <0.1 ms, Sun 0.1–0.2 ms, ground <0.05 ms, '
    'resolve 0.1–0.2 ms, compose 0.2–0.4 ms, total 47 MiB. Trace is measured.'
)
DECK_PRESETS = ('fair', 'broken', 'overcast')
RANGE_PRESETS = ('clear', *DECK_PRESETS)
WORLD_LIGHT_PASSES = ('cloud sky overlay', 'atmosphere diffuse irradiance',
                      *(f'atmosphere reflection mip {mip}' for mip in range(7)))
DISPOSITION_ORIGIN_BUILDER = 'builder'
DISPOSITION_ORIGIN_SCRIPT_LEGACY = 'script'
FOLLOW_UP_PATTERN = re.compile(r'\bWP\d+(?:\.\d+)?\b|docs/plans/|\b(?:PLAN|DESIGN|DONE)\.(?:md|json)\b')


def disposition_path(record_path):
    path = Path(record_path)
    return path.with_name(f'{path.stem}-dispositions.json')


def relative_source(path):
    resolved = Path(path).resolve()
    try:
        return str(resolved.relative_to(ROOT.resolve()))
    except ValueError:
        return str(path)


def is_legacy_script_record(record):
    return record.get('disposition_origin') == DISPOSITION_ORIGIN_SCRIPT_LEGACY


def open_tripwire_dispositions(scene, flags):
    return {
        key: {
            'status': 'open',
            'scene': scene,
            'row': info['row'],
            'measurement': info['measurement'],
            'source': None,
            'found': None,
            'follow_up': None,
        }
        for key, info in flags.items()
    }


def load_builder_dispositions(record_path):
    path = disposition_path(record_path)
    if not path.exists():
        return None, None
    data = json.loads(path.read_text())
    if not isinstance(data, dict):
        raise ValueError(f'{relative_source(path)}: dispositions file must be a JSON object')
    return data, relative_source(path)


def resolve_tripwire_dispositions(scene, flags, record_path=None):
    supplied, source = load_builder_dispositions(record_path) if record_path is not None else (None, None)
    if supplied is None:
        supplied = {}
    stale = sorted(set(supplied) - set(flags))
    if stale:
        raise ValueError(
            f'{scene}: stale tripwire disposition(s) in {source} for flags that did not trip: '
            + ', '.join(stale)
        )
    if not flags:
        return {}
    open_flags = []
    invalid_flags = []
    resolved = {}
    for key in sorted(flags):
        info = flags[key]
        if key not in supplied:
            open_flags.append(f'{scene} [{info["row"]}] {key}')
            continue
        entry = supplied[key]
        found = entry.get('found') if isinstance(entry, dict) else None
        follow_up = entry.get('follow_up') if isinstance(entry, dict) else None
        if (not isinstance(found, str) or not found.strip()
                or not isinstance(follow_up, str) or not follow_up.strip()
                or not FOLLOW_UP_PATTERN.search(follow_up)):
            invalid_flags.append(f'{scene} [{info["row"]}] {key}')
            continue
        resolved[key] = {
            'status': 'closed',
            'scene': scene,
            'row': info['row'],
            'measurement': info['measurement'],
            'source': source,
            'found': found.strip(),
            'follow_up': follow_up.strip(),
        }
    if invalid_flags:
        raise ValueError(
            f'{scene}: empty or incomplete tripwire disposition(s) in {source} '
            '(each requires non-empty found and follow_up naming a work package or plan item): '
            + ', '.join(invalid_flags)
        )
    if open_flags:
        expected = (relative_source(disposition_path(record_path))
                    if record_path is not None else 'a companion *-dispositions.json file')
        raise ValueError(
            f'{scene}: open tripwire flag(s) without builder disposition in {expected}: '
            + ', '.join(open_flags)
        )
    return resolved


def apply_builder_dispositions(record, scene, flags, record_path=None, require_dispositions=True):
    record['disposition_origin'] = DISPOSITION_ORIGIN_BUILDER
    if require_dispositions:
        record['tripwire_dispositions'] = resolve_tripwire_dispositions(
            scene, flags, record_path=record_path)
    else:
        record['tripwire_dispositions'] = open_tripwire_dispositions(scene, flags)


def persist_closed_record(record, record_path):
    if record_path is None or is_legacy_script_record(record):
        return
    path = Path(record_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(record, indent=2) + '\n')


def attach_checked_dispositions(target, checked):
    target['disposition_origin'] = checked['disposition_origin']
    if is_legacy_script_record(checked):
        for field in ('investigation', 'investigations'):
            if field in checked:
                target[field] = checked[field]
    else:
        target['tripwire_dispositions'] = checked.get('tripwire_dispositions', {})


def run(command, **kwargs):
    try:
        return subprocess.run(command, cwd=ROOT, check=True, text=True,
                              capture_output=True, **kwargs).stdout.strip()
    except subprocess.CalledProcessError as error:
        details = '\n'.join(part.strip() for part in (error.stdout, error.stderr) if part)
        raise RuntimeError(f'{error}:\n{details}') from error


def cook_valley(store):
    # A failed cook can leave a partial store. Recheck it through the action cache each time.
    run(['target/release/thrum-cook', 'cook', 'examples/v1-game/assets/showcase', str(store)], timeout=180)


def measure(scene='shade', alternatives=True):
    if scene == 'range':
        return measure_range()
    scratch = {
        'low-sun': ROOT / 'tmp/clouds-m5/cost',
        'placed': ROOT / 'tmp/clouds-m6/cost',
        'decks': ROOT / 'tmp/clouds-m7/cost',
        'overcast-lit': ROOT / 'tmp/clouds-wp8/cost',
    }.get(scene, SCRATCH)
    scratch.mkdir(parents=True, exist_ok=True)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'v1-game',
         '--example', 'cloud_cost'], timeout=1200)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'thrum-cook'], timeout=1200)
    store = scratch / 'valley'
    cook_valley(store)
    placed_store = scratch / 'placed'
    if scene == 'placed':
        run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'v1-game',
             '--example', 'cook_cloud_library', '--', str(scratch / 'tvol'), str(placed_store)], timeout=1200)
    rows = []
    arms=[('off',1,None,None),('shade',1,None,None),('shade',8,None,None),('shade',60,None,None)]
    if scene in ('first-frame', 'low-sun', 'placed'):
        arms=[('off',1,None,None),('sky',1,None,None)]
        if alternatives and scene != 'placed':
            arms += [('sky',1,2,3),('sky',1,4,3),('sky',1,1,1),('sky',1,1,0)]
    if scene == 'decks':
        arms = [('off', 1, None, None)] + [('sky', 1, None, None) for _ in DECK_PRESETS]
    if scene == 'overcast-lit':
        arms = [('off', 1, None, None), ('sky', 1, None, None), ('world-light', 1, None, None)]
    recipes = ('portable', 'native') if scene == 'placed' else ('portable',)
    for recipe, (index, (selection, scale, stride, samples)) in (
        (recipe, arm) for recipe in recipes for arm in enumerate(arms)
    ):
        environment = dict(os.environ, THRUM_SCENE='valley', THRUM_ASSET_STORE=str(store),
                           THRUM_CLOUDS=selection, THRUM_CLOUD_TIME_SCALE=str(scale),
                           THRUM_CLOUD_WIND='40', THRUM_RECIPE='portable')
        environment.pop('THRUM_CLOUD_PRESET', None)
        environment.pop('THRUM_CLOUD_SEQUENCE', None)
        if scene in ('first-frame', 'low-sun', 'placed', 'decks', 'overcast-lit'):
            environment.pop('THRUM_CLOUD_REFRESH_STRIDE', None)
            environment.pop('THRUM_CLOUD_LIGHT_SAMPLES', None)
            environment.update(THRUM_CAMERA_HEIGHT='260.4846459239257',THRUM_CAMERA_Z='80')
        if stride is not None:
            environment.update(THRUM_CLOUD_REFRESH_STRIDE=str(stride),THRUM_CLOUD_LIGHT_SAMPLES=str(samples))
        command = ['target/release/examples/cloud_cost']
        if scene == 'decks':
            command += ['--device-profile', 'portable', '--noon']
            if selection == 'sky':
                environment['THRUM_CLOUD_PRESET'] = DECK_PRESETS[index - 1]
        if scene == 'overcast-lit':
            command += ['--device-profile', 'portable', '--noon']
            environment['THRUM_CLOUD_PRESET'] = 'overcast'
        if scene in ('low-sun', 'placed'):
            command.append('--low-sun')
        if scene == 'placed':
            command += ['--device-profile', recipe]
            if selection == 'sky':
                command += ['--placed-store', str(placed_store)]
        row = json.loads(run(command, env=environment, timeout=180))
        row.update(selection=selection, weather_speed=scale)
        if scene in ('decks', 'overcast-lit'):
            row.update(preset=environment.get('THRUM_CLOUD_PRESET'))
        if scene == 'placed':
            row.update(recipe=recipe)
        if selection in ('sky', 'world-light'):
            knobs = {knob['name'].rsplit('/', 1)[-1]: knob['value'] for knob in row['quality']}
            row.update(refresh_stride=1 << knobs['cloud refresh exponent'],
                       local_light_samples=knobs['cloud local light samples'])
        rows.append(row)
    return rows


def cost_stores(scratch):
    scratch.mkdir(parents=True, exist_ok=True)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'v1-game',
         '--example', 'cloud_cost', '--example', 'cook_cloud_library'], timeout=1200)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'thrum-cook'], timeout=1200)
    valley = scratch / 'valley'
    cook_valley(valley)
    library = scratch / 'placed'
    if not library.exists():
        run(['target/release/examples/cook_cloud_library', str(scratch / 'volumes'), str(library)], timeout=1200)
    return valley, library


def measure_range():
    valley, library = cost_stores(ROOT / 'tmp/clouds-wp9/cost')
    rows = []
    for view, flag in [('noon', '--noon'), ('low-sun', '--low-sun')]:
        for preset in (None, *RANGE_PRESETS):
            selection = 'world-light' if preset is not None else 'off'
            env = {key: value for key, value in os.environ.items()
                   if not key.startswith(('THRUM_CLOUD_', 'THRUM_CAMERA_'))}
            env.update(THRUM_SCENE='valley', THRUM_ASSET_STORE=str(valley), THRUM_CLOUDS=selection,
                       THRUM_CLOUD_WIND='40', THRUM_RECIPE='portable')
            env.update(THRUM_CAMERA_HEIGHT='260.4846459239257', THRUM_CAMERA_Z='80')
            command = ['target/release/examples/cloud_cost', '--device-profile', 'portable', flag]
            if preset is not None:
                env['THRUM_CLOUD_PRESET'] = preset
                command += ['--placed-store', str(library)]
            row = json.loads(run(command, env=env, timeout=180))
            row.update(selection=selection, preset=preset, view_id=view)
            rows.append(row)
    return rows


def range_references():
    sources = {
        'noon': ('decks', 'overcast-lit'),
        'low-sun': ('low-sun', 'placed'),
    }
    records = {}
    for view, scenes in sources.items():
        records[view] = []
        for scene in scenes:
            ref = json.loads(FIXTURES[scene].read_text())
            rows = [row for row in ref['runs'] if row.get('recipe', 'portable') == 'portable'
                    and row.get('refresh_stride', 1) == 1 and row.get('local_light_samples', 3) == 3]
            records[view].append({'file': str(FIXTURES[scene].relative_to(ROOT)),
                                  'commit': ref['commit'], 'rows': rows})
    return records


def range_tripwires(rows, references):
    wakes = {}
    for row in rows:
        preset = row['preset']
        if preset is None:
            continue
        view = row['view_id']
        label = f'{view}/{preset}'
        off = next(arm for arm in rows if arm['view_id'] == view and arm['preset'] is None)
        measured = named_passes(row)
        if max(row['whole_frame_gpu_ns'], row['first_submission']['whole_frame_gpu_ns']) > 1e9 / 120:
            largest = sorted(measured.items(), key=lambda item: -item[1])[:3]
            wakes[f'{label}/refresh interval'] = {
                'absent_ns': off['whole_frame_gpu_ns'], 'visible_ns': row['whole_frame_gpu_ns'],
                'first_ns': row['first_submission']['whole_frame_gpu_ns'], 'largest': dict(largest),
            }
        for ref in references[view]:
            for arm in ref['rows']:
                if arm['selection'] == 'off' or arm.get('preset') not in (None, preset):
                    continue
                baseline = named_passes(arm)
                suffix = f"{ref['file']}/{arm['selection']}"
                for name, spent in measured.items():
                    if positive(baseline.get(name)) and spent >= 1.25 * baseline[name]:
                        wakes[f'{label}/{suffix}/{name}'] = {
                            'reference_ns': baseline[name], 'visible_ns': spent,
                            'absent_ns': named_passes(off).get(name),
                        }
                ray = row['ray_statistics']
                earlier = arm['ray_statistics']
                work_ratio = (ray['rays_traced'] * ray['mean_samples']
                              / (earlier['rays_traced'] * earlier['mean_samples']))
                time_ratio = measured['cloud trace'] / baseline['cloud trace']
                if time_ratio >= 1.25 * work_ratio:
                    wakes[f'{label}/{suffix}/trace scales faster than counted samples'] = {
                        'sample_ratio': work_ratio, 'trace_ratio': time_ratio,
                    }
    return wakes


def range_tripwire_flags(triggers):
    return {
        name: {'row': '/'.join(name.split('/')[:2]), 'measurement': values}
        for name, values in triggers.items()
    }


def validate_range(record, refs, record_path=None, require_dispositions=True):
    if record['references'] != refs:
        raise ValueError('range record must carry the retained earlier pairs')
    rows = record['runs']
    if [(row['view_id'], row['preset']) for row in rows] != [
        (view, preset) for view in ('noon', 'low-sun') for preset in (None, *RANGE_PRESETS)
    ]:
        raise ValueError('need all four presets and an absent arm at both solar elevations')
    for row in rows:
        view = row['view_id']
        prior = refs[view][0]['rows'][0]
        if (row['extent'] != [2560, 1440] or row['capture'] is not False
                or 'Apple M3 Max' not in row['adapter'] or 'backend: Metal' not in row['adapter']
                or row['view'] != prior['view'] or row['view_angles'] != prior['view_angles']
                or row['frames'] < 30 or not positive(row['whole_frame_gpu_ns'])):
            raise ValueError(f'{view} does not match the earlier 1440p Metal view')
        passes = named_passes(row)
        if row['preset'] is None:
            if row['selection'] != 'off' or row['resources'] or any(name.startswith('cloud ') for name in passes):
                raise ValueError('the paired control must omit clouds')
            continue
        names = {name for name, size in row['resources'] if positive(size)}
        required = (set(SKY_PASSES) - {'cloud hemisphere light'}) | set(WORLD_LIGHT_PASSES) | {'cloud placed weather map'}
        if (row['selection'] != 'world-light' or not required.issubset(passes)
                or any(not positive(passes[name]) for name in required)
                or not {'cloud sky overlay', 'cloud-library R8Unorm', 'cloud-growth R8Unorm'}.issubset(names)
                or not positive(row['ray_statistics']['rays_traced'])
                or not positive(row['ray_statistics']['mean_samples'])
                or not positive(row['first_submission']['whole_frame_gpu_ns'])):
            raise ValueError(f"{view}/{row['preset']} is missing cloud work, lighting or library residency")
    triggered = range_tripwires(rows, refs)
    if record['tripwires'] != triggered:
        raise ValueError('range tripwires disagree with measured runs')
    if is_legacy_script_record(record):
        notes = record.get('investigation')
        if (not isinstance(notes, dict) or set(notes) != set(triggered)
                or any(not isinstance(text, str) or not text.strip() for text in notes.values())):
            raise ValueError('legacy range record is missing script-written investigation text')
    else:
        apply_builder_dispositions(
            record, 'range', range_tripwire_flags(triggered),
            record_path=record_path, require_dispositions=require_dispositions,
        )


def range_cost(check, output=None):
    refs = range_references()
    retained = None
    if check:
        retained_path = output or FIXTURES['range']
        retained = json.loads(retained_path.read_text())
        validate_range(retained, refs, record_path=retained_path)
        persist_closed_record(retained, retained_path)
    revision = run(['git', 'rev-parse', 'HEAD'])
    before = os.getloadavg()
    rows = measure('range')
    if revision != run(['git', 'rev-parse', 'HEAD']):
        raise ValueError('revision changed during the range measurement')
    triggers = range_tripwires(rows, refs)
    record = {'commit': revision, 'machine': platform.platform(),
              'load': {'before': before, 'after': os.getloadavg()},
              'build': 'release, capture off, portable Metal, World light with library',
              'references': refs, 'runs': rows, 'tripwires': triggers,
              'disposition_origin': DISPOSITION_ORIGIN_BUILDER}
    validate_range(record, refs, require_dispositions=False)
    if check:
        attach_checked_dispositions(record, retained)
    return record


def library_references():
    refs = {}
    for recipe, scene in [('portable', 'range'), ('native', 'placed')]:
        source = json.loads(FIXTURES[scene].read_text())
        reference = next(row for row in source['runs'] if (
            row.get('view_id') == 'low-sun' and row.get('preset') == 'fair'
            if recipe == 'portable' else row.get('recipe') == recipe and row['selection'] == 'sky'
        ))
        refs[recipe] = [{'file': str(FIXTURES[scene].relative_to(ROOT)),
                         'commit': source['commit'], 'rows': [reference]}]
    return refs


def measure_library():
    valley, library = cost_stores(ROOT / 'tmp/clouds-wp10/cost')
    env = {key: value for key, value in os.environ.items()
           if not key.startswith(('THRUM_CLOUD_', 'THRUM_CAMERA_'))}
    env.update(THRUM_SCENE='valley', THRUM_ASSET_STORE=str(valley),
               THRUM_CAMERA_HEIGHT='260.4846459239257', THRUM_CAMERA_Z='80',
               THRUM_CLOUD_PRESET='fair', THRUM_CLOUD_WIND='0')
    rows = []
    for recipe in ('portable', 'native'):
        for selection in ('off', 'world-light'):
            command = ['target/release/examples/cloud_cost', '--low-sun', '--device-profile', recipe]
            if selection != 'off':
                command += ['--placed-store', str(library), '--library']
            row = json.loads(run(command, env=dict(env, THRUM_CLOUDS=selection), timeout=180))
            row.update(view_id=recipe, preset='fair' if selection != 'off' else None, selection=selection)
            rows.append(row)
    return rows


def validate_library(record, refs, record_path=None, require_dispositions=True):
    if record['references'] != refs:
        raise ValueError('library record must retain the last comparators at the same view')
    rows = record['runs']
    if [(row['view_id'], row['selection']) for row in rows] != [
        (recipe, selection) for recipe in ('portable', 'native') for selection in ('off', 'world-light')
    ]:
        raise ValueError('library cost needs one absent/visible pair per recipe')
    inventory = {}
    for row in rows:
        recipe = row['view_id']
        prior = refs[recipe][0]['rows'][0]
        if (row['extent'] != [2560, 1440] or row['capture'] is not False or row['frames'] < 30
                or 'Apple M3 Max' not in row['adapter'] or 'backend: Metal' not in row['adapter']
                or row['view'] != prior['view'] or row['view_angles'] != prior['view_angles']
                or not positive(row['whole_frame_gpu_ns']) or not row['first_submission']):
            raise ValueError(f'{recipe} needs the matched 1440p 10° Metal view')
        passes = named_passes(row)
        if row['selection'] == 'off':
            if row['preset'] is not None or row['resources'] or row['ray_statistics'] is not None:
                raise ValueError('the absent arm must omit clouds')
            continue
        required = (set(SKY_PASSES) - {'cloud hemisphere light'}) | set(WORLD_LIGHT_PASSES) | {'cloud placed weather map'}
        first_passes = named_passes(row['first_submission'])
        setup_passes = named_passes({'pass_gpu_ns': row['setup_pass_peaks_ns']})
        missing = {name for name in required
                   if not any(positive(times.get(name)) for times in (passes, first_passes, setup_passes))}
        if missing:
            raise ValueError(f'{recipe} lacks timed library passes: {sorted(missing)}')
        stats = row['ray_statistics'] or {}
        if (row['preset'] != 'fair' or row['minimum_volume_instances'] != 13
                or any(not positive(stats.get(name)) for name in ('rays_traced', 'mean_samples', 'p95_samples'))):
            raise ValueError(f'{recipe} needs all thirteen volume forms and their timed cloud work')
        fmt = 'R8Unorm' if recipe == 'portable' else 'Bc4RUnorm'
        resources = dict(row['resources'])
        inventory[fmt] = {name: resources.get(f'{name} {fmt}') for name in ('cloud-library', 'cloud-growth')}
        if not all(positive(size) for size in inventory[fmt].values()):
            raise ValueError(f'{recipe} lacks measured bytes for both {fmt} stacks')
    if record['stack_bytes'] != inventory:
        raise ValueError('stack byte summary disagrees with the two device inventories')
    triggers = range_tripwires(rows, refs)
    if record['tripwires'] != triggers:
        raise ValueError('library tripwires disagree with measured runs')
    if is_legacy_script_record(record):
        notes = record.get('investigation')
        if (not isinstance(notes, dict) or set(notes) != set(triggers)
                or any(not isinstance(text, str) or not text.strip() for text in notes.values())):
            raise ValueError('legacy library record is missing script-written investigation text')
    else:
        apply_builder_dispositions(
            record, 'library', range_tripwire_flags(triggers),
            record_path=record_path, require_dispositions=require_dispositions,
        )


def library_cost(check, output=None):
    refs = library_references()
    retained = None
    if check:
        retained_path = output or FIXTURES['library']
        retained = json.loads(retained_path.read_text())
        validate_library(retained, refs, record_path=retained_path)
        persist_closed_record(retained, retained_path)
    commit = run(['git', 'rev-parse', 'HEAD'])
    before = os.getloadavg()
    rows = measure_library()
    triggers = range_tripwires(rows, refs)
    stack_bytes = {
        fmt: {name: dict(row['resources']).get(f'{name} {fmt}') for name in ('cloud-library', 'cloud-growth')}
        for fmt, row in [('R8Unorm', rows[1]), ('Bc4RUnorm', rows[3])]
    }
    record = dict(commit=commit, machine=platform.platform(), load={'before': before, 'after': os.getloadavg()},
                  build='release, capture off, Metal, World light with twelve shapes and the growth track',
                  references=refs, runs=rows, stack_bytes=stack_bytes, tripwires=triggers,
                  disposition_origin=DISPOSITION_ORIGIN_BUILDER)
    validate_library(record, refs, require_dispositions=False)
    if check:
        attach_checked_dispositions(record, retained)
    return record


def validate(record, scene='shade', record_path=None, require_dispositions=True):
    for key in ['commit', 'load', 'machine', 'build', 'runs']:
        if key not in record:
            raise ValueError(f'cost record lacks {key}')
    if is_legacy_script_record(record) and 'investigation' not in record:
        raise ValueError('cost record lacks investigation')
    if scene == 'placed':
        validate_placed(record, record_path=record_path, require_dispositions=require_dispositions)
        return
    if scene == 'decks':
        validate_first_frame(record, scene='decks', record_path=record_path, require_dispositions=False)
        if [row.get('preset') for row in record['runs']] != [None, *DECK_PRESETS]:
            raise ValueError('expected absent, fair, broken and overcast paired arms')
        if any(row.get('view_angles') != record['runs'][0].get('view_angles')
               or (row.get('view_angles') or {}).get('start_solar_hours') != 12
               for row in record['runs']):
            raise ValueError('expected the same noon view in every arm')
        if record.get('deck_tripwires') != deck_tripwires(record['runs']):
            raise ValueError('deck tripwires disagree with measured runs')
        flags = deck_tripwire_flags(record['runs'], record['deck_tripwires'])
        if is_legacy_script_record(record):
            if flags and (not isinstance(record.get('investigation'), str) or not record['investigation'].strip()):
                raise ValueError('legacy deck record lacks investigation text')
        else:
            apply_builder_dispositions(
                record, 'decks', flags,
                record_path=record_path, require_dispositions=require_dispositions,
            )
        return
    if scene in ('first-frame', 'low-sun'):
        validate_first_frame(
            record, scene=scene, record_path=record_path, require_dispositions=require_dispositions)
        if scene == 'low-sun':
            validate_low_sun(record)
        return
    off, *shade = record['runs']
    if (off.get('selection') != 'off' or off.get('resources')
            or len(shade) != 3 or sorted(row.get('weather_speed', 0) for row in shade) != [1, 8, 60]
            or any(row.get('selection') != 'shade' for row in shade)):
        raise ValueError('expected an absent arm and Shade at 1x, 8x and 60x')
    for row in record['runs']:
        if row['capture'] or row['extent'] != [2560, 1440] or not positive(row['whole_frame_gpu_ns']):
            raise ValueError('invalid measurement')
        if row['selection'] == 'shade':
            passes = named_passes(row)
            inventory = dict(row['resources'])
            required = {'cloud weather map', 'cloud weather volume', 'cloud Sun path near',
                        'cloud Sun path middle', 'cloud Sun path far', 'cloud ground field',
                        'cloud far transmittance'}
            if (any(not positive(passes.get(name)) for name in required)
                    or not positive(inventory.get('cloud weather volume'))
                    or not positive(row.get('maximum_weather_volume_fill_ns'))
                    or not positive(row.get('maximum_sun_refill_ns'))):
                raise ValueError('missing cloud pass timing, volume bytes or largest fill')
            if any(not positive(row.get(field, {}).get(name))
                   for field in ('pass_work', 'pass_total_gpu_ns') for name in required):
                raise ValueError('missing Shade pass workload or accumulated GPU timing')
    if record.get('references') != shade_references():
        raise ValueError('missing the comparable Shade measurements')
    flags = shade_tripwires(record)
    if is_legacy_script_record(record):
        notes = record.get('investigation')
        if (not isinstance(notes, dict) or set(notes) != set(flags)
                or any(not isinstance(text, str) or not text.strip() for text in notes.values())):
            raise ValueError('legacy Shade record is missing script-written investigation text')
    else:
        apply_builder_dispositions(
            record, 'shade', flags,
            record_path=record_path, require_dispositions=require_dispositions,
        )


def shade_references():
    return json.loads((ROOT / 'tests/fixtures/clouds/shade-cost-references.json').read_text())


def shade_tripwires(record):
    rows = record['runs']
    flags = {}
    refresh = 1e9 / 120
    off = rows[0]
    for row in rows:
        frame = row['whole_frame_gpu_ns']
        speed = row['weather_speed']
        row_label = f'{row["selection"]} {speed}x'
        if frame > refresh:
            passes = sorted(named_passes(row).items(), key=lambda item: -item[1])[:3]
            flags[f'{row["selection"]} {speed}x frame'] = {
                'row': row_label,
                'measurement': {
                    'whole_frame_gpu_ns': frame,
                    'absent_whole_frame_gpu_ns': off['whole_frame_gpu_ns'],
                    'refresh_ns': refresh,
                    'largest_passes_ns': dict(passes),
                },
            }
        for name, field in [('weather volume', 'maximum_weather_volume_fill_ns'),
                            ('Sun path', 'maximum_sun_refill_ns')]:
            value = row.get(field, 0)
            if row['selection'] == 'shade' and value > refresh:
                passes = named_passes(row)
                mean = passes['cloud weather volume'] if name == 'weather volume' else sum(
                    interval for label, interval in passes.items() if label.startswith('cloud Sun path '))
                flags[f'{speed}x {name} fill'] = {
                    'row': row_label,
                    'measurement': {
                        'maximum_fill_ns': value,
                        'mean_pass_ns': mean,
                        'refresh_ns': refresh,
                    },
                }
    compared = ('adapter', 'capture', 'extent', 'selection', 'weather_speed', 'view', 'view_angles')
    shade = sorted((row for row in rows if row['selection'] == 'shade'), key=lambda row: row['weather_speed'])
    for row in shade:
        speed = row['weather_speed']
        row_label = f'shade {speed}x'
        passes = named_passes(row)
        for reference in record['references']:
            prior = next((arm for arm in reference['runs']
                          if all(arm[field] == row[field] for field in compared)), None)
            if prior is None:
                raise ValueError(f'no comparable {speed}x Shade arm in {reference["label"]}')
            for name, earlier in named_passes(prior).items():
                if name not in row['pass_work'] or not positive(earlier) or passes.get(name, 0) < 1.25 * earlier:
                    continue
                hit = passes[name]
                work = row['pass_work'][name]
                total = row['pass_total_gpu_ns'][name]
                flags[f'{speed}x {name} vs {reference["label"]}'] = {
                    'row': row_label,
                    'measurement': {
                        'reference_ns': earlier,
                        'current_ns': hit,
                        'ratio': hit / earlier,
                        'work': work,
                        'frames': row['frames'],
                        'ns_per_work': total / work,
                    },
                }
    for slower, faster in zip(shade, shade[1:]):
        row_label = f'shade {slower["weather_speed"]}x → {faster["weather_speed"]}x'
        for name, work in faster['pass_work'].items():
            earlier_work = slower['pass_work'][name]
            if work <= earlier_work:
                continue
            before = slower['pass_total_gpu_ns'][name]
            after = faster['pass_total_gpu_ns'][name]
            if after / before <= work / earlier_work:
                continue
            flags[f'{slower["weather_speed"]}x → {faster["weather_speed"]}x {name} scaling'] = {
                'row': row_label,
                'measurement': {
                    'earlier_work': earlier_work,
                    'work': work,
                    'work_ratio': work / earlier_work,
                    'earlier_gpu_ns': before,
                    'gpu_ns': after,
                    'time_ratio': after / before,
                },
            }
    return flags


def positive(value):
    return type(value) in (int, float) and math.isfinite(value) and value > 0


def validate_sky_resources(resources, puff_form=False, inventory_version=1):
    if not isinstance(resources, list):
        raise ValueError('missing Sky resource inventory')
    names = set()
    for entry in resources:
        if not isinstance(entry, list) or len(entry) != 2:
            raise ValueError('expected a [name, bytes] Sky resource entry')
        name, size = entry
        if not isinstance(name, str) or not name or type(size) is not int or size <= 0:
            raise ValueError(f'invalid Sky resource byte count for {name!r}')
        if name in names:
            raise ValueError(f'duplicate Sky resource measurement: {name}')
        names.add(name)
    expected = SKY_RESOURCES | PUFF_RESOURCES if puff_form else SKY_RESOURCES
    # Pre-cache receipts keep their original inventory. Version two records
    # the complete inventory of the benchmark's admitted 1440p Metal recipe.
    if inventory_version == 2:
        expected = expected | {'cloud Sun clear columns', 'weather map column cache'}
    elif inventory_version != 1:
        raise ValueError(f'unknown Sky inventory version: {inventory_version}')
    if names != expected:
        missing = ', '.join(sorted(expected - names)) or 'none'
        unexpected = ', '.join(sorted(names - expected)) or 'none'
        raise ValueError(f'incomplete Sky resource inventory (missing: {missing}; unexpected: {unexpected})')


def first_frame_row_label(row, index):
    if row['selection'] == 'off':
        return 'off'
    if row.get('refresh_stride') is not None and row.get('local_light_samples') is not None:
        return f'sky stride={row["refresh_stride"]} samples={row["local_light_samples"]}'
    return f'{row["selection"]} #{index}'


def first_frame_tripwires(record):
    refresh = 1e9 / 120
    flags = {}
    for index, row in enumerate(record['runs']):
        first = row['first_submission']
        if max(first['whole_frame_gpu_ns'], row['whole_frame_gpu_ns']) > refresh:
            row_label = first_frame_row_label(row, index)
            flags[f'{row_label}/refresh interval'] = {
                'row': row_label,
                'measurement': {
                    'whole_frame_gpu_ns': row['whole_frame_gpu_ns'],
                    'first_submission_gpu_ns': first['whole_frame_gpu_ns'],
                    'refresh_ns': refresh,
                },
            }
    return flags


def validate_first_frame(record, scene='first-frame', record_path=None, require_dispositions=True):
    if not record.get('estimates', '').strip():
        raise ValueError('missing design estimates')
    rows = record['runs']
    absent = [row for row in rows if row['selection'] == 'off']
    visible = [row for row in rows if row['selection'] == 'sky']
    if len(absent) != 1 or not visible or len(absent) + len(visible) != len(rows):
        raise ValueError('expected a clouds-absent and a clouds-visible measurement')
    reference = absent[0]
    for row in rows:
        first = row['first_submission']
        if (row['capture'] is not False or row['extent'] != [2560, 1440]
                or 'Apple M3 Max' not in row['adapter'] or 'backend: Metal' not in row['adapter']
                or row['adapter'] != reference['adapter'] or row['view'] != reference['view']
                or row['weather_speed'] != 1
                or not positive(first['whole_frame_gpu_ns'])
                or not positive(row['whole_frame_gpu_ns'])):
            raise ValueError('expected paired 1440p capture-off measurements on M3 Max Metal')

        puff_form = 'maximum_weather_volume_fill_ns' in row
        expected_passes = (*SKY_PASSES, 'cloud weather volume') if puff_form else SKY_PASSES
        for passes in [first['pass_gpu_ns'], row['pass_gpu_ns']]:
            cloud_times = {name.rsplit(': ', 1)[-1]: duration for name, duration in passes.items()
                           if name.rsplit(': ', 1)[-1].startswith('cloud ')}
            if row['selection'] == 'sky':
                if any(not positive(cloud_times.get(name)) for name in expected_passes):
                    raise ValueError('missing named Sky GPU pass')
            elif cloud_times or row['resources'] or row['ray_statistics'] is not None:
                raise ValueError('cloud work or allocations found in the absent arm')
        if row['selection'] == 'sky':
            stats = row['ray_statistics'] or {}
            if any(not positive(stats.get(key)) for key in
                   ('rays_traced', 'mean_samples', 'p95_samples')):
                raise ValueError('missing traced rays, mean or p95 samples')
            validate_sky_resources(row.get('resources'), puff_form, row.get('sky_inventory_version', 1))
            if puff_form and not positive(row['maximum_weather_volume_fill_ns']):
                raise ValueError('missing largest weather-volume fill')
    if scene in ('first-frame', 'low-sun'):
        flags = first_frame_tripwires(record)
        if is_legacy_script_record(record):
            if flags and (not isinstance(record.get('investigation'), str) or not record['investigation'].strip()):
                raise ValueError('refresh tripwire lacks investigation')
        else:
            apply_builder_dispositions(
                record, scene, flags,
                record_path=record_path, require_dispositions=require_dispositions,
            )


def require_refusal(record, rows, description):
    try:
        validate(dict(record, runs=rows), 'first-frame')
    except ValueError as error:
        return error
    raise ValueError(f'accepted {description}')


def validate_low_sun(record):
    previous = record['previous']
    validate_first_frame(previous, scene='first-frame', require_dispositions=False)
    for measured in (record, previous):
        rows = measured['runs']
        if len(rows) < 2 or [row['selection'] for row in rows[:2]] != ['off', 'sky']:
            raise ValueError('missing default paired low-Sun arms')
        view = previous['runs'][0]
        for row in rows:
            angles = row.get('view_angles') or {}
            if (row['view'] != view['view'] or angles != view['view_angles']
                    or not math.isclose(angles.get('start_sun_elevation_degrees', -1), 10, abs_tol=0.001)):
                raise ValueError('expected matched 10-degree Sun views')


def placed_tripwires(record):
    refresh = 1e9 / 120
    flags = {}
    for row in record['runs']:
        if max(row['whole_frame_gpu_ns'], row['first_submission']['whole_frame_gpu_ns']) > refresh:
            row_label = f'{row["recipe"]}/{row["selection"]}'
            flags[f'{row_label}/refresh interval'] = {
                'row': row_label,
                'measurement': {
                    'whole_frame_gpu_ns': row['whole_frame_gpu_ns'],
                    'first_submission_gpu_ns': row['first_submission']['whole_frame_gpu_ns'],
                    'refresh_ns': refresh,
                },
            }
    return flags


def validate_placed(record, record_path=None, require_dispositions=True):
    previous = record['previous']
    validate_first_frame(previous, scene='first-frame', require_dispositions=False)
    reference = previous['runs'][0]
    for recipe in ('portable', 'native'):
        rows = [row for row in record['runs'] if row.get('recipe') == recipe]
        strips = {'cloud footprints', 'cloud placed weather map', 'cloud placed weather windows', 'placed cloud instances'}
        if {row.get('selection') for row in rows} != {'off', 'sky'}:
            raise ValueError(f'{recipe} is missing a paired placed-cloud cost')
        for row in rows:
            if (row['capture'] or row['extent'] != [2560, 1440] or row['view'] != reference['view']
                    or row['view_angles'] != reference['view_angles'] or 'backend: Metal' not in row['adapter']
                    or not positive(row['whole_frame_gpu_ns']) or not row['first_submission']):
                raise ValueError(f'{recipe} needs the matched 1440p 10° Metal view')
            if row['selection'] == 'off':
                if row['resources']:
                    raise ValueError('absent arm retains cloud storage')
                continue
            names = {name for name, size in row['resources'] if positive(size)}
            if not (strips | SKY_RESOURCES) <= names:
                raise ValueError(f'{recipe} lacks a complete footprint and frame resource inventory')
            forms = ('R8Unorm',) if recipe == 'portable' else ('R8Unorm', 'Bc4RUnorm')
            for product in ('cloud-library', 'cloud-growth'):
                if not any(f'{product} {fmt}' in names for fmt in forms):
                    raise ValueError(f'{recipe} lacks the {product} stack')
            if not any(name.endswith('cloud placed weather map') and positive(time)
                       for name, time in row['pass_gpu_ns'].items()):
                raise ValueError(f'{recipe} lacks the placed map timing')
    flags = placed_tripwires(record)
    if is_legacy_script_record(record):
        if flags and (not isinstance(record.get('investigation'), str) or not record['investigation'].strip()):
            raise ValueError('placed cloud exceeded refresh without an investigation')
    else:
        apply_builder_dispositions(
            record, 'placed', flags,
            record_path=record_path, require_dispositions=require_dispositions,
        )


def deck_tripwires(rows):
    fair = rows[1]
    findings = {}
    for row in rows[1:]:
        passes = row['pass_gpu_ns']
        previous = fair['pass_gpu_ns']
        cloud = {name: value for name, value in passes.items() if name.rsplit(': ', 1)[-1].startswith('cloud ')}
        work = row['ray_statistics']['mean_samples'] * row['ray_statistics']['rays_traced']
        fair_work = fair['ray_statistics']['mean_samples'] * fair['ray_statistics']['rays_traced']
        trace = next((value for name, value in cloud.items() if name.endswith('cloud trace')), 0)
        fair_trace = next((value for name, value in previous.items() if name.endswith('cloud trace')), 0)
        findings[row['preset']] = {
            'refresh_excess': max(row['whole_frame_gpu_ns'], row['first_submission']['whole_frame_gpu_ns']) > 1e9 / 120,
            'largest_cloud_passes': sorted(cloud.items(), key=lambda item: -item[1])[:3],
            'passes_at_least_25_percent_over_fair': {
                name: [previous[name], value] for name, value in cloud.items()
                if name in previous and value >= 1.25 * previous[name]
            },
            'trace_work_ratio_to_fair': work / fair_work,
            'trace_time_ratio_to_fair': trace / fair_trace,
            'trace_cost_outgrows_work': trace / fair_trace >= 1.25 * work / fair_work,
            'resource_bytes': sum(size for _, size in row['resources']),
        }
    return json.loads(json.dumps(findings))


def deck_tripwire_flags(rows, tripwires):
    refresh = 1e9 / 120
    flags = {}
    absent = rows[0]
    if max(absent['whole_frame_gpu_ns'], absent['first_submission']['whole_frame_gpu_ns']) > refresh:
        flags['off/refresh interval'] = {
            'row': 'off',
            'measurement': {
                'whole_frame_gpu_ns': absent['whole_frame_gpu_ns'],
                'first_submission_gpu_ns': absent['first_submission']['whole_frame_gpu_ns'],
                'refresh_ns': refresh,
            },
        }
    for row in rows[1:]:
        preset = row['preset']
        findings = tripwires[preset]
        if findings['refresh_excess']:
            flags[f'{preset}/refresh interval'] = {
                'row': preset,
                'measurement': {
                    'whole_frame_gpu_ns': row['whole_frame_gpu_ns'],
                    'first_submission_gpu_ns': row['first_submission']['whole_frame_gpu_ns'],
                    'refresh_ns': refresh,
                    'largest_cloud_passes': findings['largest_cloud_passes'],
                },
            }
        for name, (fair, measured) in findings['passes_at_least_25_percent_over_fair'].items():
            flags[f'{preset}/pass over fair/{name}'] = {
                'row': preset,
                'measurement': {
                    'fair_ns': fair,
                    'measured_ns': measured,
                    'ratio': measured / fair,
                    'resource_bytes': findings['resource_bytes'],
                },
            }
        if findings['trace_cost_outgrows_work']:
            flags[f'{preset}/trace cost outgrows work'] = {
                'row': preset,
                'measurement': {
                    'trace_time_ratio_to_fair': findings['trace_time_ratio_to_fair'],
                    'trace_work_ratio_to_fair': findings['trace_work_ratio_to_fair'],
                },
            }
    return flags


def named_passes(row):
    return {name.rsplit(': ', 1)[-1]: value for name, value in row['pass_gpu_ns'].items()}


def overcast_tripwires(record):
    off, sky, lit = record['runs']
    previous = record['wp7_overcast']['arm']
    triggers = {}
    if max(lit['whole_frame_gpu_ns'], lit['first_submission']['whole_frame_gpu_ns']) > 1e9 / 120:
        triggers['refresh_interval'] = [off['whole_frame_gpu_ns'], sky['whole_frame_gpu_ns'],
                                        lit['whole_frame_gpu_ns'], lit['first_submission']['whole_frame_gpu_ns']]
    measured = named_passes(lit)
    if measured['cloud sky overlay'] > 50_000:
        triggers['overlay_budget'] = [50_000, measured['cloud sky overlay']]
    for label, reference in [('WP7', previous), ('Sky', sky)]:
        baseline = named_passes(reference)
        if lit['whole_frame_gpu_ns'] >= 1.25 * reference['whole_frame_gpu_ns']:
            triggers[f'{label}/whole frame'] = [reference['whole_frame_gpu_ns'], lit['whole_frame_gpu_ns']]
        for name, actual in measured.items():
            if positive(baseline.get(name)) and actual >= 1.25 * baseline[name]:
                triggers[f'{label}/{name}'] = [baseline[name], actual]
        def samples(row):
            work = row['ray_statistics']
            return work['mean_samples'] * work['rays_traced']
        if (samples(reference) > 0 and positive(baseline.get('cloud trace'))
                and measured['cloud trace'] / baseline['cloud trace'] >= 1.25 * samples(lit) / samples(reference)):
            triggers[f'{label}/trace outgrows samples'] = [
                samples(lit) / samples(reference), measured['cloud trace'] / baseline['cloud trace']]
    return triggers


def overcast_tripwire_flags(triggered):
    flags = {}
    for key, values in triggered.items():
        if key in ('refresh_interval', 'overlay_budget'):
            row = 'world-light/overcast'
        else:
            label, _ = key.split('/', 1)
            row = f'world-light/overcast vs {label}'
        flags[key] = {'row': row, 'measurement': values}
    return flags


def validate_overcast(record, prior, record_path=None, require_dispositions=True):
    if record['wp7_overcast']['arm'] != prior:
        raise ValueError('cost record needs the committed WP7 overcast reference')
    off, sky, lit = record['runs']
    if [row['selection'] for row in (off, sky, lit)] != ['off', 'sky', 'world-light']:
        raise ValueError('cost record needs matched Off, Sky and World light arms')
    for row in (off, sky, lit):
        if (row['extent'] != [2560, 1440] or row['capture'] or row['preset'] != 'overcast'
                or row['view'] != prior['view'] or row['view_angles'] != prior['view_angles']
                or row['frames'] < 30 or not positive(row['whole_frame_gpu_ns'])):
            raise ValueError('overcast measurement must match the WP7 view and output extent')
    for row in (sky, lit):
        names = named_passes(row)
        expected = set(SKY_PASSES)
        if row is lit:
            expected.remove('cloud hemisphere light')
            expected.update(WORLD_LIGHT_PASSES)
        if any(not positive(names.get(name)) for name in expected):
            raise ValueError(f'{row["selection"]} lacks named cloud or atmosphere pass measurements')
        if (not positive(row['ray_statistics']['rays_traced']) or
                not positive(row['ray_statistics']['mean_samples']) or
                not row['resources'] or any(not positive(size) for _, size in row['resources'])):
            raise ValueError('visible cloud arm lacks ray work or resource bytes')
    if (off['resources'] or any(name.startswith('cloud ') for name in named_passes(off))
            or 'cloud sky overlay' in named_passes(sky)):
        raise ValueError('a control ran a cloud capability it omits')
    named = {name: value for name, value in lit['pass_gpu_ns'].items()
             if name.rsplit(': ', 1)[-1] in WORLD_LIGHT_PASSES}
    if record['world_light_pass_gpu_ns'] != named:
        raise ValueError('named overlay timings must agree with the visible arm')
    triggered = overcast_tripwires(record)
    if record['tripwires'] != triggered:
        raise ValueError('overcast tripwires disagree with measured runs')
    if is_legacy_script_record(record):
        notes = record.get('investigation')
        if (not isinstance(notes, dict) or set(notes) != set(triggered)
                or any(not isinstance(note, str) or not note.strip() for note in notes.values())):
            raise ValueError('legacy overcast record is missing script-written investigation text')
    else:
        apply_builder_dispositions(
            record, 'overcast-lit', overcast_tripwire_flags(triggered),
            record_path=record_path, require_dispositions=require_dispositions,
        )


def overcast_lit(check, output=None):
    revision = run(['git', 'rev-parse', 'HEAD'])
    status = run(['git', 'status', '--porcelain'])
    changes = run(['git', 'diff', '--binary', 'HEAD'])
    load = os.getloadavg()
    prior = json.loads(FIXTURES['decks'].read_text())
    prior_arm = next(row for row in prior['runs'] if row['preset'] == 'overcast')
    retained = None
    if check:
        retained_path = output or FIXTURES['overcast-lit']
        retained = json.loads(retained_path.read_text())
        validate_overcast(retained, prior_arm, record_path=retained_path)
        persist_closed_record(retained, retained_path)
    rows = measure('overcast-lit', False)
    if (revision, status, changes) != (run(['git', 'rev-parse', 'HEAD']),
                                      run(['git', 'status', '--porcelain']),
                                      run(['git', 'diff', '--binary', 'HEAD'])):
        raise ValueError('checkout changed during World light measurement')
    record = {'commit': revision, 'dirty': bool(status), 'machine': platform.platform(),
              'build': 'release, capture off, portable Metal', 'load': {'before': load, 'after': os.getloadavg()},
              'wp7_overcast': {'commit': prior['commit'], 'record': str(FIXTURES['decks'].relative_to(ROOT)),
                               'arm': prior_arm}, 'runs': rows,
              'world_light_pass_gpu_ns': {name: value for name, value in rows[-1]['pass_gpu_ns'].items()
                                          if name.rsplit(': ', 1)[-1] in WORLD_LIGHT_PASSES},
              'disposition_origin': DISPOSITION_ORIGIN_BUILDER}
    record['tripwires'] = overcast_tripwires(record)
    validate_overcast(record, prior_arm, require_dispositions=False)
    if check:
        attach_checked_dispositions(record, retained)
    return record


MIST_NEAR_FIXTURE = ROOT / 'tests/fixtures/clouds/mist-near-cost.json'
GROUND_RESOURCES = {
    'cloud surface field', 'cloud ground frame', 'cloud fog table', 'cloud fog phase tables',
    'cloud ground band', 'cloud ground band mapping', 'cloud medium hemisphere light',
    'cloud medium droplet phase tables',
}
VOLUME_COEFFICIENTS = 'view volume medium coefficients'
VOLUME_AUXILIARY = {'view volume history camera', 'atmosphere aerosol'}


def mist_near_resources(row):
    resources = dict(row['resources'])
    if len(resources) != len(row['resources']) or any(size <= 0 for size in resources.values()):
        raise ValueError('mist-near allocation names must be unique with positive sizes')
    if 'cloud medium coefficient texture' in resources:
        raise ValueError('mist-near coefficients must be counted once under the view volume')
    if row['selection'] == 'off':
        if resources or row.get('view_volume_grid') is not None:
            raise ValueError('mist-near off arm declares cloud or view-volume allocations')
        return resources
    grid = row.get('view_volume_grid')
    if not isinstance(grid, list) or len(grid) != 3 or any(
            not isinstance(dimension, int) or dimension <= 0 for dimension in grid
    ) or grid[2] % 2:
        raise ValueError('mist-near has no valid view-volume grid')
    width, height, intervals = grid
    plane_bytes = width * height * 8
    near = intervals // 2
    expected = {
        'view volume in-scatter and terminal pair': (intervals + 2) * plane_bytes,
        'view volume transmittance and night in-scatter': (intervals + 2) * plane_bytes,
        VOLUME_COEFFICIENTS: near * plane_bytes,
        **{f'view volume low bands history {side}': (intervals + near) * plane_bytes for side in 'AB'},
        **{f'view volume high bands history {side}': intervals * plane_bytes for side in 'AB'},
    }
    missing = (SKY_RESOURCES | GROUND_RESOURCES | VOLUME_AUXILIARY | expected.keys()) - resources.keys()
    if missing:
        raise ValueError(f'missing Ground allocation bytes in {row["selection"]}: {sorted(missing)}')
    for name, size in expected.items():
        if resources[name] != size:
            raise ValueError(f'incorrect bytes for {name}: {resources[name]} != {size}')
    if resources['cloud medium droplet phase tables'] != resources.get('cloud phase tables'):
        raise ValueError('mist-near must count both separate upper-droplet phase buffers')
    return resources


def mist_near_tripwires(record):
    off, clear, mist = record['runs']
    refresh = 1e9 / 120
    flags = {}
    if mist['whole_frame_gpu_ns'] > refresh:
        flags['whole frame'] = {
            'row': 'ground-mist-bank',
            'measurement': {
                'off_ns': off['whole_frame_gpu_ns'],
                'clear_ns': clear['whole_frame_gpu_ns'],
                'mist_ns': mist['whole_frame_gpu_ns'],
                'refresh_ns': refresh,
            },
        }
    for name, value in mist['pass_gpu_ns'].items():
        clear_ns = clear['pass_gpu_ns'].get(name, 0)
        if clear_ns > 0 and value >= 1.25 * clear_ns:
            flags[name] = {
                'row': 'ground-mist-bank',
                'measurement': {
                    'clear_ns': clear_ns,
                    'mist_ns': value,
                    'ratio': value / clear_ns,
                },
            }
    return flags


def mist_near_cost():
    scratch = ROOT / 'tmp/clouds-wp14/cost'
    scratch.mkdir(parents=True, exist_ok=True)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'v1-game',
         '--example', 'cloud_cost'], timeout=1200)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'thrum-cook',
         '--bin', 'thrum-cook'], timeout=1200)
    valley = scratch / 'valley'
    cook_valley(valley)
    before = os.getloadavg()
    rows = []
    for selection in ('off', 'ground-clear', 'ground-mist-bank'):
        environment = dict(os.environ, THRUM_SCENE='valley', THRUM_ASSET_STORE=str(valley),
                           THRUM_CLOUDS=selection, THRUM_CLOUD_PRESET='clear', THRUM_CLOUD_WIND='0',
                           THRUM_CLOUD_TIME_SCALE='1', THRUM_CAMERA_X='35', THRUM_CAMERA_Z='16',
                           THRUM_CAMERA_HEIGHT='246')
        row = json.loads(run(['target/release/examples/cloud_cost', '--device-profile', 'portable',
                              '--dawn'], env=environment, timeout=240))
        rows.append(dict(row, selection=selection))
    record = {'commit': run(['git', 'rev-parse', 'HEAD']), 'machine': platform.platform(),
              'load': {'before': before, 'after': os.getloadavg()}, 'runs': rows,
              'disposition_origin': DISPOSITION_ORIGIN_BUILDER}
    record['tripwire_dispositions'] = open_tripwire_dispositions('mist-near', mist_near_tripwires(record))
    return record


def validate_mist_near(record, record_path=None, require_dispositions=True):
    off, clear, mist = record['runs']
    if [row['selection'] for row in (off, clear, mist)] != ['off', 'ground-clear', 'ground-mist-bank']:
        raise ValueError('missing a mist-near measurement arm')
    for row in (off, clear, mist):
        if (row['extent'] != [2560, 1440] or row['capture'] or row['frames'] < 30
                or not row['view'] or row['view'] != mist['view']
                or row['view_angles'] != mist['view_angles'] or 'Metal' not in row['adapter']
                or not math.isfinite(row['whole_frame_gpu_ns']) or row['whole_frame_gpu_ns'] <= 0):
            raise ValueError('all mist-near arms need the same capped-resolution Metal dawn view')
    for fragment in ('cloud ground band', 'cloud medium coefficients', 'atmosphere aerial perspective'):
        if not any(fragment in name and math.isfinite(ns) and ns > 0
                   for name, ns in mist['pass_gpu_ns'].items()):
            raise ValueError(f'missing mist-near timing: {fragment}')
    inventories = [mist_near_resources(row) for row in (off, clear, mist)]
    if inventories[1] != inventories[2]:
        raise ValueError('declared-clear and occupied mist-near allocations must match')
    if not mist['ray_statistics']:
        raise ValueError('mist-near has no trace work record')
    flags = mist_near_tripwires(record)
    if is_legacy_script_record(record):
        notes = record.get('investigations', {})
        if any(not isinstance(notes.get(name), str) or not notes[name].strip() for name in flags):
            raise ValueError('mist-near tripwire investigation missing')
    else:
        apply_builder_dispositions(
            record, 'mist-near', flags,
            record_path=record_path, require_dispositions=require_dispositions,
        )


MIST_FAR_FIXTURE = ROOT / 'tests/fixtures/clouds/mist-far-cost.json'
MIST_FAR_ARMS = (('off', 'clear'), ('ground-mist-far', 'clear'),
                 ('ground-low-deck', 'overcast'))


def mist_far_tripwires(row, off, earlier):
    passed = row['pass_gpu_ns']
    result = {
        name for name, ns in passed.items()
        if any(baseline['pass_gpu_ns'].get(name, 0) > 0
               and ns >= 1.25 * baseline['pass_gpu_ns'][name]
               for baseline in (off, earlier))
    }
    if row['whole_frame_gpu_ns'] > 1e9 / 120:
        result.add('whole frame')
    return result


def mist_far_record_tripwires(record, earlier):
    rows = record['runs']
    off = rows[0]
    refresh = 1e9 / 120
    flags = {}
    for row in rows:
        selection = row['selection']
        for name in sorted(mist_far_tripwires(row, off, earlier)):
            key = f'{selection}/{name}'
            if name == 'whole frame':
                measurement = {
                    'whole_frame_gpu_ns': row['whole_frame_gpu_ns'],
                    'off_whole_frame_gpu_ns': off['whole_frame_gpu_ns'],
                    'wp14_whole_frame_gpu_ns': earlier['whole_frame_gpu_ns'],
                    'refresh_ns': refresh,
                }
            else:
                measurement = {
                    'pass_gpu_ns': row['pass_gpu_ns'][name],
                    'off_pass_gpu_ns': off['pass_gpu_ns'].get(name, 0),
                    'wp14_pass_gpu_ns': earlier['pass_gpu_ns'].get(name, 0),
                }
            flags[key] = {'row': selection, 'measurement': measurement}
    return flags


def validate_mist_far(record, record_path=None, require_dispositions=True):
    baseline = json.loads(MIST_NEAR_FIXTURE.read_text())
    earlier = baseline['runs'][-1]
    if record.get('paired_wp14', {}).get('run') != earlier:
        raise ValueError('mist-far requires the occupied WP14 dawn reference')
    rows = record.get('runs', [])
    if [row.get('selection') for row in rows] != [selection for selection, _ in MIST_FAR_ARMS]:
        raise ValueError('mist-far requires off, far mist and low deck measurements')
    off = rows[0]
    for row in rows:
        if (row['extent'] != [2560, 1440] or row['capture'] or row['frames'] < 30
                or row['view'] != earlier['view'] or row['view_angles'] != earlier['view_angles']
                or 'Metal' not in row['adapter'] or not positive(row['whole_frame_gpu_ns'])):
            raise ValueError('mist-far requires the retained WP14 dawn pose and capture-off Metal timings')
        passes = row['pass_gpu_ns']
        if not passes or any(not positive(ns) for ns in passes.values()):
            raise ValueError('mist-far requires positive named pass timings')
        stats = row['ray_statistics']
        if row is off:
            if stats or any('cloud trace' in name for name in passes):
                raise ValueError('mist-far off arm contains cloud work')
        else:
            if not stats or any(not positive(stats.get(key))
                                for key in ('rays_traced', 'mean_samples', 'p95_samples')):
                raise ValueError(f"{row['selection']} is missing the trace work record")
            for name in ('cloud trace', 'cloud resolve', 'cloud compose', 'cloud ground band',
                         'cloud medium coefficients', 'atmosphere aerial perspective'):
                if not any(name in key for key in passes):
                    raise ValueError(f"{row['selection']} is missing the positive timing for {name}")
    if is_legacy_script_record(record):
        for row in rows:
            if any(not isinstance(row.get('investigations', {}).get(name), str)
                   or not row['investigations'][name].strip()
                   for name in mist_far_tripwires(row, off, earlier)):
                raise ValueError(f"{row['selection']} is missing a tripwire investigation")
    else:
        apply_builder_dispositions(
            record, 'mist-far', mist_far_record_tripwires(record, earlier),
            record_path=record_path, require_dispositions=require_dispositions,
        )


def refuse_incomplete_mist_far(record, record_path=MIST_FAR_FIXTURE):
    validate_mist_far(record, record_path=record_path)
    off, mist, deck = record['runs']
    for rows in ([off], [off, off, off], [mist, deck],
                 [off, dict(mist, ray_statistics=None), deck]):
        try:
            validate_mist_far(dict(record, runs=rows), record_path=record_path)
        except ValueError:
            continue
        raise ValueError('mist-far validator accepted an incomplete record')
    if is_legacy_script_record(record):
        for index, row in enumerate(record['runs']):
            for name in mist_far_tripwires(row, off, record['paired_wp14']['run']):
                rows = record['runs'].copy()
                plan = dict(row['investigations'])
                del plan[name]
                rows[index] = dict(row, investigations=plan)
                try:
                    validate_mist_far(dict(record, runs=rows), record_path=record_path)
                except ValueError:
                    continue
                raise ValueError(f'mist-far validator accepted a missing investigation: {name}')
    elif mist_far_record_tripwires(record, record['paired_wp14']['run']):
        try:
            validate_mist_far(dict(record), record_path=None)
        except ValueError:
            return
        raise ValueError('mist-far validator accepted an open tripwire without builder dispositions')



def mist_far_cost():
    """Replay WP14's 1440p Metal dawn camera with far mist and the low deck."""
    baseline = json.loads(MIST_NEAR_FIXTURE.read_text())
    validate_mist_near(baseline, record_path=MIST_NEAR_FIXTURE)
    earlier = baseline['runs'][-1]
    scratch = ROOT / 'tmp/clouds-wp15/cost'
    scratch.mkdir(parents=True, exist_ok=True)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'v1-game',
         '--example', 'cloud_cost'], timeout=1200)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'thrum-cook',
         '--bin', 'thrum-cook'], timeout=1200)
    valley = scratch / 'valley'
    cook_valley(valley)
    before = os.getloadavg()
    rows = []
    for selection, preset in MIST_FAR_ARMS:
        environment = dict(os.environ, THRUM_SCENE='valley', THRUM_ASSET_STORE=str(valley),
                           THRUM_CLOUDS=selection, THRUM_CLOUD_PRESET=preset, THRUM_CLOUD_WIND='0',
                           THRUM_CLOUD_TIME_SCALE='1', THRUM_CAMERA_X='35', THRUM_CAMERA_Z='16',
                           THRUM_CAMERA_HEIGHT='246')
        row = json.loads(run(['target/release/examples/cloud_cost', '--device-profile', 'portable',
                              '--dawn'], env=environment, timeout=360))
        rows.append(dict(row, selection=selection))
    record = {
        'commit': run(['git', 'rev-parse', 'HEAD']), 'machine': platform.platform(),
        'paired_wp14': {'commit': baseline['commit'], 'load': baseline['load'], 'run': earlier},
        'load': {'before': before, 'after': os.getloadavg()}, 'runs': rows,
        'disposition_origin': DISPOSITION_ORIGIN_BUILDER,
    }
    record['tripwire_dispositions'] = open_tripwire_dispositions(
        'mist-far', mist_far_record_tripwires(record, earlier))
    return record


MIST_DAY_FIXTURE = ROOT / 'tests/fixtures/clouds/mist-day-cost.json'
MIST_DAY_RATES = (1, 8, 60)


def mist_day_tripwires(row, same_scene, wp15, off):
    references = (same_scene, wp15, off)
    names = {
        name for name, value in row['pass_gpu_ns'].items()
        if any(prior['pass_gpu_ns'].get(name, 0) > 0
               and value >= 1.25 * prior['pass_gpu_ns'][name] for prior in references)
    }
    if row['whole_frame_gpu_ns'] > 1e9 / 120:
        names.add('whole frame')
    return names


def day_pair(row, off):
    # The hosts can omit different submissions under load. Pair only actual
    # solar phases in the same timing window, each used once.
    pairs = []
    right = iter(off['day_samples'])
    clear = next(right, None)
    for sample in row['day_samples']:
        phase = (sample['solar_hours'] - 16.0) % 24.0
        while clear is not None and (clear['solar_hours'] - 16.0) % 24.0 < phase - 0.01:
            clear = next(right, None)
        if clear is not None and abs((clear['solar_hours'] - 16.0) % 24.0 - phase) <= 0.01:
            pairs.append((sample, clear))
            clear = next(right, None)
    return pairs


def mist_day_measurements(row, off, same_scene, wp15):
    paired = day_pair(row, off)
    windows = {
        'dry': [(a, b) for a, b in paired if a['mist_amount'] == 0],
        'occupied': [(a, b) for a, b in paired if a['mist_amount'] > 0.5],
    }
    has_passes = all('passes' in sample for sample in row['day_samples'] + off['day_samples'])
    result = {}
    for name in sorted(mist_day_tripwires(row, same_scene, wp15, off)):
        if name == 'whole frame':
            timings = {title: arm['whole_frame_gpu_ns'] for title, arm in
                       [('clouds_on', row), ('clouds_off', off), ('one_x', same_scene), ('wp15', wp15)]}
            timings['refresh_120_hz'] = 1e9 / 120
        else:
            timings = {title: arm['pass_gpu_ns'].get(name) for title, arm in
                       [('clouds_on', row), ('clouds_off', off), ('one_x', same_scene), ('wp15', wp15)]}
        entry = {'comparison_ns': timings}
        if has_passes or name == 'whole frame':
            entry['paired_windows'] = {
                label: {key: day_window([pair[index] for pair in window], name)
                        for index, key in enumerate(['clouds_on', 'clouds_off'])}
                for label, window in windows.items()
            }
        result[name] = entry
    return result


def mist_day_record_tripwires(record, far_mist):
    rows = record['runs']
    controls = record['clouds_absent']
    flags = {}
    for row, off in zip(rows, controls):
        rate_label = f'{row["weather_rate"]}x'
        stored = row.get('tripwire_measurements') or {}
        computed = mist_day_measurements(row, off, rows[0], far_mist)
        for name in sorted(mist_day_tripwires(row, rows[0], far_mist, off)):
            flags[f'{rate_label}/{name}'] = {
                'row': rate_label,
                'measurement': stored.get(name, computed[name]),
            }
    return flags


def validate_mist_day(record, record_path=None, require_dispositions=True):
    baseline = json.loads(MIST_FAR_FIXTURE.read_text())
    far_mist = baseline['runs'][1]
    if record.get('paired_wp15') != {'commit': baseline['commit'], 'run': far_mist}:
        raise ValueError('mist-day requires the retained WP15 far-mist reference')
    rows = record.get('runs', [])
    controls = record.get('clouds_absent', [])
    for arms in [rows, controls]:
        if [row.get('weather_rate') for row in arms] != list(MIST_DAY_RATES):
            raise ValueError('mist-day needs clouds present and absent at 1×, 8× and 60×')
    required = ('cloud ground band', 'cloud medium coefficients', 'cloud trace',
                'atmosphere aerial perspective')
    windows = [(16, 18), (19, 21), (23, 24), (0, 2), (3, 5), (5, 7), (9, 11)]
    for row, off in zip(rows, controls):
        for arm, clouds in [(row, True), (off, False)]:
            if (arm['day_clouds'] is not clouds or arm['extent'] != [2560, 1440]
                    or arm['capture'] or arm['view'] != far_mist['view']
                    or 'Metal' not in arm['adapter'] or arm['adapter'] != rows[0]['adapter']
                    or not positive(arm['whole_frame_gpu_ns']) or arm['visual_range_km'] != 60):
                raise ValueError('mist-day arms must use the matched capture-off 1440p Metal camera and haze')
            for angle in ('yaw_degrees', 'pitch_degrees'):
                if abs(arm['view_angles'][angle] - far_mist['view_angles'][angle]) > 0.001:
                    raise ValueError(f'mist-day camera differs from WP15 at {angle}')
            samples = arm['day_samples']
            if (len(samples) < 36 or len(samples) != arm['frames']
                    or len({sample['sample_tick'] for sample in samples}) != len(samples)
                    or any(not positive(sample['whole_frame_gpu_ns']) for sample in samples)
                    or any(not 0 <= sample['mist_amount'] <= 1 for sample in samples)):
                raise ValueError('mist-day has an incomplete timing or amount record')
            if any(not positive(size) for _, size in arm['resources']):
                raise ValueError('mist-day resources must have measured sizes')
        pairs = day_pair(row, off)
        if len(pairs) < 36:
            raise ValueError('mist-day has fewer than 36 matching clouds-on and clouds-off solar phases')
        for low, high in windows:
            if sum(low <= sample['solar_hours'] < high for sample, _ in pairs) < 2:
                raise ValueError(f'mist-day lacks paired timings at solar hours {low} to {high}')
        samples = row['day_samples']
        if not (samples[0]['mist_amount'] == samples[-1]['mist_amount'] == 0
                and max(sample['mist_amount'] for sample in samples) > 0.5):
            raise ValueError('mist-day missed the dry and occupied portions of the cycle')
        if (any(sample['mist_amount'] for sample in off['day_samples'])
                or any('cloud ' in name for name in off['pass_gpu_ns'])
                or any(name.startswith('cloud ') for name, _ in off['resources'])):
            raise ValueError('mist-day clouds-off arm retains clouds or Ground allocations')
        for name in required:
            if not any(name in key and positive(value) for key, value in row['pass_gpu_ns'].items()):
                raise ValueError(f'mist-day lacks timing for {name}')
        if not row['resources'] or row['resources'] != rows[0]['resources']:
            raise ValueError('mist-day needs complete equal resource inventories at each rate')
    if is_legacy_script_record(record):
        for row, off in zip(rows, controls):
            investigations = row.get('investigations', {})
            triggered = mist_day_tripwires(row, rows[0], far_mist, off)
            if set(investigations) != triggered or any(
                    not isinstance(investigations[name].get('disposition'), str)
                    or not investigations[name]['disposition'].strip()
                    or not investigations[name].get('paired_windows') for name in triggered):
                raise ValueError('mist-day is missing a pass-specific tripwire investigation')
    else:
        apply_builder_dispositions(
            record, 'mist-day', mist_day_record_tripwires(record, far_mist),
            record_path=record_path, require_dispositions=require_dispositions,
        )


def day_window(samples, name):
    values = [value for sample in samples
              if (value := (sample['whole_frame_gpu_ns'] if name == 'whole frame'
                            else sample['passes'].get(name))) is not None]
    return {'occurred': len(values), 'submissions': len(samples),
            'mean_ns': sum(values) / len(values) if values else None}


def mist_day_cost():
    baseline = json.loads(MIST_FAR_FIXTURE.read_text())
    far_mist = baseline['runs'][1]
    scratch = ROOT / 'tmp/clouds-wp16/cost'
    scratch.mkdir(parents=True, exist_ok=True)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'v1-game',
         '--example', 'cloud_cost'], timeout=1200)
    run(['cargo', 'build', '--release', '--locked', '--offline', '-p', 'thrum-cook',
         '--bin', 'thrum-cook'], timeout=1200)
    valley = scratch / 'valley'
    cook_valley(valley)
    before = os.getloadavg()
    rows, controls = [], []
    for rate in MIST_DAY_RATES:
        for selection, arms in [('off', controls), ('dawn-mist', rows)]:
            environment = dict(os.environ, THRUM_SCENE='valley', THRUM_ASSET_STORE=str(valley),
                               THRUM_CLOUDS=selection, THRUM_HAZE='60,0', THRUM_CLOUD_PRESET='clear',
                               THRUM_CLOUD_WIND='0', THRUM_CLOUD_TIME_SCALE=str(rate), THRUM_CAMERA_X='35',
                               THRUM_CAMERA_Z='16', THRUM_CAMERA_HEIGHT='246')
            arm = json.loads(run(['target/release/examples/cloud_cost', '--device-profile', 'portable',
                                 '--mist-day', '--clouds-off-solar-rate', str(rate)],
                                 env=environment, timeout=360))
            arms.append(dict(arm, weather_rate=rate, visual_range_km=60))
    for row, off in zip(rows, controls):
        row['tripwire_measurements'] = mist_day_measurements(row, off, rows[0], far_mist)
        for arm in (row, off):
            for sample in arm['day_samples']:
                del sample['passes']
    record = {
        'commit': run(['git', 'rev-parse', 'HEAD']), 'machine': platform.platform(),
        'paired_wp15': {'commit': baseline['commit'], 'run': far_mist},
        'load': {'before': before, 'after': os.getloadavg()}, 'runs': rows, 'clouds_absent': controls,
        'disposition_origin': DISPOSITION_ORIGIN_BUILDER,
    }
    record['tripwire_dispositions'] = open_tripwire_dispositions(
        'mist-day', mist_day_record_tripwires(record, far_mist))
    return record


def refuse_incomplete_mist_day(record, record_path=MIST_DAY_FIXTURE):
    row = record['runs'][0]
    off = record['clouds_absent'][0]
    alterations = [
        dict(record, clouds_absent=[]),
        dict(record, clouds_absent=[row, *record['clouds_absent'][1:]]),
        dict(record, runs=[off, *record['runs'][1:]]),
        dict(record, clouds_absent=[
            dict(off, day_samples=[dict(sample, solar_hours=(sample['solar_hours'] + 2) % 24)
                                   for sample in off['day_samples']]),
            *record['clouds_absent'][1:],
        ]),
    ]
    if is_legacy_script_record(record):
        alterations.append(dict(record, runs=[dict(row, investigations={}), *record['runs'][1:]]))
    for alteration in alterations:
        try:
            validate_mist_day(alteration, record_path=record_path)
        except ValueError:
            continue
        raise ValueError('mist-day validator accepted an incomplete pair or investigation')
    if not is_legacy_script_record(record) and mist_day_record_tripwires(record, record['paired_wp15']['run']):
        try:
            validate_mist_day(dict(record), record_path=None)
        except ValueError:
            return
        raise ValueError('mist-day validator accepted an open tripwire without builder dispositions')


SEA_FIXTURE = ROOT / 'tests/fixtures/clouds/sea-cost.json'
SEA_COMPARABLE_FIELDS = ('target', 'extent', 'selection', 'adapter')


def sea_reference(record):
    visible = record['arms'][1]
    return {
        **{field: record[field] for field in (*SEA_COMPARABLE_FIELDS, 'commit', 'load')},
        'capture': visible['capture'],
        'trace': visible['trace'],
        'frames': visible['frames'],
    }


def sea_pass_medians(arm):
    samples = {}
    for frame in arm['frames']:
        for name, value in frame['passes_ms']:
            samples.setdefault(name.rsplit(': ', 1)[-1], []).append(value)
    return {name: median(values) for name, values in samples.items()}


def sea_crossings(record):
    absent, visible = record['arms']
    baseline, overlaid = map(sea_pass_medians, (absent, visible))
    comparisons = [
        ('clouds absent', baseline),
        ('previous clouds visible', sea_pass_medians(record['previous_visible'])),
    ]
    crossings = {}
    if median(frame['gpu_ms'] for frame in visible['frames']) > 1000 / 120:
        crossings['display interval'] = []
    for label, prior in comparisons:
        for name, earlier in prior.items():
            current = overlaid.get(name)
            if current is not None and earlier > 0 and current >= 1.25 * earlier:
                crossings.setdefault(name, []).append((label, earlier, current))
    return crossings


def sea_comparison_text(name, comparisons):
    timings = '; '.join(
        f'{label} {before:.6f} ms vs {after:.6f} ms ({100 * (after / before - 1):.1f}%)'
        for label, before, after in comparisons)
    return f'{name}: {timings}. '


def sea_tripwire_flags(record):
    crossings = sea_crossings(record)
    _, overlaid = map(sea_pass_medians, record['arms'])
    sums = [median(frame['gpu_ms'] for frame in arm['frames']) for arm in record['arms']]
    largest = sorted(overlaid, key=overlaid.get, reverse=True)[:5]
    flags = {}
    for name, comparisons in crossings.items():
        if name == 'display interval':
            measurement = {
                'absent_ms': sums[0],
                'visible_ms': sums[1],
                'refresh_ms': 1000 / 120,
                'largest_passes_ms': {entry: overlaid[entry] for entry in largest},
            }
        else:
            measurement = {
                'comparisons': [
                    {'reference': label, 'before_ms': before, 'after_ms': after, 'ratio': after / before}
                    for label, before, after in comparisons
                ],
            }
        flags[name] = {'row': 'visible', 'measurement': measurement}
    return flags


def summarize_sea(record):
    crossings = sea_crossings(record)
    baseline, overlaid = map(sea_pass_medians, record['arms'])
    sums = [median(frame['gpu_ms'] for frame in arm['frames']) for arm in record['arms']]
    record['median_scene_and_present_pass_sum_ms'] = sums
    record['median_named_passes_ms'] = [baseline, overlaid]
    record['tripwires'] = list(crossings)
    record['disposition_origin'] = DISPOSITION_ORIGIN_BUILDER
    record['tripwire_dispositions'] = open_tripwire_dispositions('sea', sea_tripwire_flags(record))


def validate_sea_frames(arm):
    if arm['capture'] or len(arm['frames']) < 16:
        raise ValueError('expected at least 16 capture-off frames per arm')
    for frame in arm['frames']:
        for value in [frame['gpu_ms'], *(value for _, value in frame['passes_ms'])]:
            if not math.isfinite(value) or value < 0:
                raise ValueError('invalid Metal timestamp')


def validate_sea(record, record_path=None, require_dispositions=True):
    if (record.get('target'), record.get('extent')) != ('mac-metal', [2560, 1440]):
        raise ValueError('expected a paired 2560×1440 Metal record')
    absent, visible = record['arms']
    if [arm['enabled'] for arm in (absent, visible)] != [False, True]:
        raise ValueError('expected a clouds-absent and a clouds-visible arm')
    for arm in absent, visible:
        validate_sea_frames(arm)
        if not arm['storage']:
            raise ValueError('expected a storage report per arm')
    previous = record.get('previous_visible')
    if (not previous or not previous.get('commit') or not previous.get('load') or not previous.get('trace')
            or any(previous.get(field) != record[field] for field in SEA_COMPARABLE_FIELDS)):
        raise ValueError('expected the preceding comparable clouds-visible measurements')
    validate_sea_frames(previous)
    baseline, overlaid = map(sea_pass_medians, (absent, visible))
    sums = [median(frame['gpu_ms'] for frame in arm['frames']) for arm in record['arms']]
    if (record.get('median_named_passes_ms') != [baseline, overlaid]
            or record.get('median_scene_and_present_pass_sum_ms') != sums):
        raise ValueError('sea timing summaries must agree with the individual frames')
    water = {name for name in baseline if name.startswith(('sea ', 'water '))}
    if not {'water gather', 'water surface'} <= water or not water <= overlaid.keys():
        raise ValueError('missing named sea or water timings')
    if any(name.startswith('cloud ') for name in baseline) or absent['cloud_resources'] or absent['trace']:
        raise ValueError('the absent arm carries clouds')
    required = (set(SKY_PASSES) - {'cloud hemisphere light'}) | set(WORLD_LIGHT_PASSES)
    trace = visible['trace']
    if not trace or trace['rays'] != 1280 * 720 or not 0 < trace['sampled_rays'] <= trace['rays'] or trace['samples_total'] <= 0:
        raise ValueError('missing submitted 1440p Sky trace work')
    if not required <= overlaid.keys() or not visible['cloud_resources']:
        raise ValueError(f'missing visible cloud timings or allocations: {required - overlaid.keys()}')
    prior_passes = sea_pass_medians(previous)
    if not required <= prior_passes.keys() or not water <= prior_passes.keys():
        raise ValueError('previous visible measurements are missing named cloud, sea or water timings')
    crossings = sea_crossings(record)
    required_wires = set(crossings)
    if len(record['tripwires']) != len(required_wires) or set(record['tripwires']) != required_wires:
        raise ValueError(f'sea tripwires disagree with measured crossings: {sorted(required_wires)}')
    if is_legacy_script_record(record):
        if (set(record.get('investigations', {})) != required_wires
                or not all(isinstance(note, str) and note.strip() for note in record['investigations'].values())):
            raise ValueError(f'every measured sea tripwire needs its investigation: {sorted(required_wires)}')
        for name, comparisons in crossings.items():
            if comparisons:
                prefix = sea_comparison_text(name, comparisons)
                note = record['investigations'][name]
                if not note.startswith(prefix) or not note[len(prefix):].strip():
                    raise ValueError(f'sea investigation must report every crossed comparison: {name}')
    else:
        apply_builder_dispositions(
            record, 'sea', sea_tripwire_flags(record),
            record_path=record_path, require_dispositions=require_dispositions,
        )


def sea_cost(command, output):
    retained_path = output or SEA_FIXTURE if command != 'record' else SEA_FIXTURE
    reference = json.loads(retained_path.read_text())
    validate_sea(reference, record_path=retained_path)
    if command == 'check':
        persist_closed_record(reference, retained_path)
    if command == 'refuse':
        substitutions = [
            dict(reference, arms=[reference['arms'][0], reference['arms'][0]]),
            dict(reference, previous_visible=None),
        ]
        if is_legacy_script_record(reference):
            notes = reference['investigations']
            comparison_omissions = (
                dict(reference, investigations={
                    **notes, name: sea_comparison_text(name, [pair for pair in pairs if pair[0] == 'clouds absent'])
                    + 'An investigation of the paired run only.',
                })
                for name, pairs in sea_crossings(reference).items()
                if any(label == 'previous clouds visible' for label, _, _ in pairs)
            )
            substitutions.extend([
                dict(reference, tripwires=[], investigations={}),
                *(dict(reference, tripwires=[other for other in reference['tripwires'] if other != name],
                       investigations={key: note for key, note in reference['investigations'].items() if key != name})
                  for name in reference['tripwires']),
                *comparison_omissions,
            ])
        elif reference['tripwires']:
            substitutions.append(dict(reference, tripwires=[]))
        for substitution in substitutions:
            try:
                validate_sea(substitution, record_path=retained_path)
            except ValueError:
                continue
            raise ValueError('sea validator accepted a missing arm or investigation')
        if not is_legacy_script_record(reference) and reference['tripwires']:
            try:
                validate_sea(dict(reference), record_path=None)
            except ValueError:
                pass
            else:
                raise ValueError('sea validator accepted an open tripwire without builder dispositions')
        print('Refused the missing visible arm, missing predecessor and omitted tripwire investigations')
        return
    scratch = ROOT / 'tmp/clouds-wp11/cost'
    scratch.mkdir(parents=True, exist_ok=True)
    revision = run(['git', 'rev-parse', 'HEAD'])
    store = scratch / 'store'
    run(['cargo', 'run', '--release', '--locked', '--offline', '-p', 'thrum-cook',
         '--', 'cook', 'examples/water/assets', str(store)])
    load = os.getloadavg()
    run(['cargo', 'test', '--release', '--locked', '--offline', '-p', 'water-scene',
         '--test', 'it', 'clouds_sea_gpu::capture_selected_water_weather', '--', '--exact'],
        env=dict(os.environ, THRUM_REQUIRE_GPU='1', THRUM_WATER_CLOUDS='fair',
                 THRUM_WATER_CLOUD_CAPTURE='cost', THRUM_WATER_OUTPUT=str(scratch),
                 THRUM_WATER_COMMIT=revision, THRUM_ASSET_STORE=str(store)))
    record = json.loads((scratch / 'cost.json').read_text())
    record['load'] = {'before': load, 'after': os.getloadavg()}
    record['adapter'] = run(['sysctl', '-n', 'machdep.cpu.brand_string'])
    record['previous_visible'] = sea_reference(reference)
    summarize_sea(record)
    validate_sea(record, require_dispositions=False)
    if command == 'check':
        attach_checked_dispositions(record, reference)
    encoded = json.dumps(record, indent=2) + '\n'
    if command == 'record' and output:
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(encoded)
    print(encoded, end='')


def check_record_file(scene, record_path):
    path = Path(record_path)
    record = json.loads(path.read_text())
    if scene == 'range':
        validate_range(record, range_references(), record_path=path)
    elif scene == 'library':
        validate_library(record, library_references(), record_path=path)
    elif scene == 'overcast-lit':
        prior = json.loads(FIXTURES['decks'].read_text())
        prior_arm = next(row for row in prior['runs'] if row['preset'] == 'overcast')
        validate_overcast(record, prior_arm, record_path=path)
    elif scene == 'mist-near':
        validate_mist_near(record, record_path=path)
    elif scene == 'mist-far':
        validate_mist_far(record, record_path=path)
    elif scene == 'mist-day':
        validate_mist_day(record, record_path=path)
    elif scene == 'sea':
        validate_sea(record, record_path=path)
    else:
        validate(record, scene, record_path=path)
    return record


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=['record', 'check', 'refuse', 'cadence', 'hold'])
    parser.add_argument('--scene', choices=[*FIXTURES, 'sea', 'wind', 'scripted', 'mist-near', 'mist-far', 'mist-day'], required=True)
    parser.add_argument('--previous', type=Path, help='previous renderer cost record at the same low-Sun view')
    parser.add_argument('--output', type=Path, help='write a cost record to an alternate destination')
    parser.add_argument('--resume', action='store_true',
                        help='continue a wind series from its retained recordings and the same binary')
    args = parser.parse_args(argv)
    if args.resume and (args.scene != 'wind' or args.output is None):
        parser.error('--resume requires --scene wind and an existing --output')
    if args.command == 'hold' and args.scene == 'scripted':
        from cloud_cadence import scripted_hold
        return scripted_hold()
    if args.command in ('cadence', 'hold') and args.scene == 'wind':
        from cloud_cadence_capture import run_wind
        return run_wind(args.command, args.output, resume=args.resume)
    if args.scene == 'sea' and args.command in ('check', 'record', 'refuse'):
        return sea_cost(args.command, args.output)
    if args.scene == 'mist-day' and args.command in ('check', 'record', 'refuse'):
        retained = None
        if args.command != 'record':
            retained_path = args.output or MIST_DAY_FIXTURE
            retained = json.loads(retained_path.read_text())
            validate_mist_day(retained, record_path=retained_path)
            refuse_incomplete_mist_day(retained, record_path=retained_path)
            if args.command == 'check':
                persist_closed_record(retained, retained_path)
        if args.command == 'refuse':
            print('Refused missing, substituted, misphased and unexplained mist-day arms')
            return
        record = mist_day_cost()
        validate_mist_day(record, require_dispositions=False)
        if args.command == 'check':
            attach_checked_dispositions(record, retained)
        encoded = json.dumps(record, indent=2) + '\n'
        if args.command == 'record' and args.output:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(encoded)
        print(encoded, end='')
        return
    if args.scene == 'mist-far' and args.command in ('check', 'record', 'refuse'):
        retained = None
        if args.command != 'record':
            retained_path = args.output or MIST_FAR_FIXTURE
            retained = json.loads(retained_path.read_text())
            validate_mist_far(retained, record_path=retained_path)
            refuse_incomplete_mist_far(retained, record_path=retained_path)
            if args.command == 'check':
                persist_closed_record(retained, retained_path)
        if args.command == 'refuse':
            print('Refused clouds-absent, missing-arm and missing-investigation records')
            return
        record = mist_far_cost()
        validate_mist_far(record, require_dispositions=False)
        if args.command == 'check':
            attach_checked_dispositions(record, retained)
        encoded = json.dumps(record, indent=2) + '\n'
        if args.command == 'record' and args.output:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(encoded)
        print(encoded, end='')
        return
    if args.scene == 'mist-near' and args.command in ('check', 'record'):
        retained = None
        if args.command == 'check':
            retained_path = args.output or MIST_NEAR_FIXTURE
            retained = json.loads(retained_path.read_text())
            validate_mist_near(retained, record_path=retained_path)
            persist_closed_record(retained, retained_path)
        record = mist_near_cost()
        validate_mist_near(record, require_dispositions=False)
        if args.command == 'check':
            attach_checked_dispositions(record, retained)
        encoded = json.dumps(record, indent=2) + '\n'
        if args.command == 'record' and args.output:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(encoded)
        print(encoded, end='')
        return
    if args.scene in ('overcast-lit', 'range', 'library') and args.command in ('check', 'record'):
        measure_record = {'overcast-lit': overcast_lit, 'range': range_cost, 'library': library_cost}[args.scene]
        report = json.dumps(measure_record(args.command == 'check', output=args.output), indent=2)
        if args.command == 'record' and args.output:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(report + '\n')
        print(report)
        return
    if args.scene not in FIXTURES or args.command in ('cadence', 'hold'):
        parser.error('cadence requires wind; hold requires wind or scripted')
    destination = args.output or FIXTURES[args.scene]
    if args.command == 'refuse':
        if args.scene != 'first-frame':
            parser.error('refuse is defined for first-frame')
        record = json.loads(destination.read_text())
        validate(record, args.scene, record_path=destination)
        rows = record['runs']
        absent = next(row for row in rows if row['selection'] == 'off')
        substituted = [absent if row['selection'] == 'sky' else row for row in rows]
        error = require_refusal(record, substituted, 'an all-clouds-absent record')
        print(f'Refused clouds-absent substitution: {error}')
        visible_index = next(index for index, row in enumerate(rows) if row['selection'] == 'sky')
        resources = rows[visible_index]['resources']
        for index, (name, _) in enumerate(resources):
            incomplete = rows.copy()
            incomplete[visible_index] = dict(
                rows[visible_index], resources=resources[:index] + resources[index + 1:],
            )
            require_refusal(record, incomplete, f'a Sky inventory without {name}')
        print(f'Refused {len(resources)} single-resource omissions')
        return

    if args.command == 'check':
        record = json.loads(destination.read_text())
        validate(record, args.scene, record_path=destination)
        persist_closed_record(record, destination)

    before = os.getloadavg()
    if args.scene == 'decks':
        deck_revision = run(['git', 'rev-parse', 'HEAD'])
        deck_changes = run(['git', 'diff', '--binary', 'HEAD'])
        deck_status = run(['git', 'status', '--porcelain'])
    rows = measure(args.scene, alternatives=True)
    if args.scene == 'decks' and (
            deck_revision != run(['git', 'rev-parse', 'HEAD'])
            or deck_changes != run(['git', 'diff', '--binary', 'HEAD'])
            or deck_status != run(['git', 'status', '--porcelain'])):
        raise ValueError('checkout changed during the paired deck measurement')
    if args.command == 'record':
        record = {'commit': run(['git', 'rev-parse', 'HEAD']),
                  'dirty': bool(run(['git', 'status', '--porcelain'])),
                  'load': {'before': before, 'after': os.getloadavg()},
                  'machine': platform.platform(), 'build': 'release, capture off, named GPU passes',
                  'runs': rows, 'disposition_origin': DISPOSITION_ORIGIN_BUILDER,
                  'estimates': 'Estimates from November 2026: weather <0.1 ms, Sun 0.1–0.2 ms, ground <0.05 ms; profiles and resource bytes recorded separately.'}
        if args.scene in ('first-frame', 'low-sun', 'placed'):
            record['estimates'] = FIRST_FRAME_ESTIMATES
        if args.scene == 'shade':
            record['references'] = shade_references()
        if args.scene == 'decks':
            record['deck_tripwires'] = deck_tripwires(rows)
        previous = args.previous or (FIXTURES['low-sun'] if args.scene == 'placed' else None)
        if previous:
            record['previous'] = json.loads(previous.read_text())
        validate(record, args.scene, require_dispositions=False)
        destination = args.output or WORKING / f'{args.scene}-cost.json'
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(json.dumps(record, indent=2) + '\n')
        print(destination)
    else:
        if args.scene == 'decks':
            tripwires = deck_tripwires(rows)
            fresh = {
                'commit': deck_revision,
                'dirty': bool(deck_status),
                'load': {'before': before, 'after': os.getloadavg()},
                'machine': platform.platform(),
                'build': 'release, capture off, named GPU passes',
                'estimates': record['estimates'],
                'runs': rows,
                'deck_tripwires': tripwires,
                'disposition_origin': DISPOSITION_ORIGIN_BUILDER,
            }
            validate(fresh, args.scene, require_dispositions=False)
            attach_checked_dispositions(fresh, record)
            print(json.dumps(fresh))
            return
        if args.scene in ('first-frame', 'low-sun', 'placed'):
            fresh = {key: value for key, value in record.items()
                     if key not in ('investigation', 'disposition_origin', 'tripwire_dispositions')}
            fresh['runs'] = rows
            fresh['disposition_origin'] = DISPOSITION_ORIGIN_BUILDER
            validate(fresh, args.scene, require_dispositions=False)
            out = {'commit': run(['git', 'rev-parse', 'HEAD']),
                   'load': {'before': before, 'after': os.getloadavg()}, 'runs': rows}
            if args.scene == 'first-frame':
                out['measured_whole_frame_ns'] = [r['whole_frame_gpu_ns'] for r in rows]
                if 'far_form' in record:
                    out['far_form'] = record['far_form']
            attach_checked_dispositions(out, record)
            print(json.dumps(out))
            return
        if args.scene == 'shade':
            fresh = {key: value for key, value in record.items()
                     if key not in ('investigation', 'disposition_origin', 'tripwire_dispositions')}
            fresh.update(runs=rows, commit=run(['git', 'rev-parse', 'HEAD']),
                         load={'before': before, 'after': os.getloadavg()},
                         disposition_origin=DISPOSITION_ORIGIN_BUILDER)
            validate(fresh, 'shade', require_dispositions=False)
            attach_checked_dispositions(fresh, record)
            print(json.dumps(fresh))
            return


if __name__ == '__main__':
    raise SystemExit(main())
