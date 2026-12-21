#!/usr/bin/env python3
"""VEGETATION WP12: authored materials on solid and cutout plants.

Actions:
- `stage OUT --cooker BIN`: stage the generated vegetation stand + WP12 comparison cards and cook.
- `record OUT`: run the CPU reload guards, the cooked-view Metal case (fixed), and the original
  silent-failure mutation (verifying the Metal case refuses it), then write OUT/record.json.
- `capture OUT --target T --take NAME --store STORE`: record one T2 fixed, realtime or capture-off
  cost take on mac-metal or chrome-webgpu.
- `retain OUT --evidence DIR`: extract movies, landmark frames, fixed-pair RGB checks and
  matched default-vs-hooked cost records into DIR.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import struct
import subprocess
import sys
import time
import zlib

ROOT = Path(__file__).resolve().parents[1]
VIEWPORT = [1280, 720]
SOLAR_OBLIQUE = 16.6
SOLAR_SPECULAR = 12.2
CPU_FILTER = 'test(/foliage_material/)'
METAL_CASE = 'cooked_view_gpu::material_reload::a_hook_that_writes_non_finite_factors_draws_the_placement_material_on_each_path'
WP12_LINE = re.compile(
    r'^wp12 foliage_material: solid main=(\d+) mirror=(\d+); cutout main=(\d+) mirror=(\d+); '
    r'windy depth_matches=(\d+) colour_changed=(\d+) promo_invalid=(\d+)$'
)
TAKES = (
    'fixed-default',
    'fixed-dark',
    'fixed-rough',
    'fixed-height',
    'turn-default',
    'turn-tint',
    'cost-default',
    'cost-dark',
)


def write(path, value):
    path.write_text(json.dumps(value, indent=1) + '\n')


def read(path):
    return json.loads(path.read_text())


def store_root(store):
    head = (Path(store) / 'HEAD').read_bytes()
    if head[:8] != b'THRMHEAD':
        raise SystemExit(f'{store} is not a cooked store')
    return head[24:56].hex()


def write_rgba_png(path, width, height, rgba_bytes):
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba_bytes[y * stride:(y + 1) * stride])

    def chunk(tag, data):
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack('>I4s', len(data), tag) + data + struct.pack('>I', crc)

    ihdr = struct.pack('>IIBBBBB', width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw), 6)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', ihdr) + chunk(b'IDAT', idat) + chunk(b'IEND', b''))


def write_quad(meshes_dir, name, positions, normal, uvs):
    normals = [normal] * 4
    indices = [0, 1, 2, 0, 2, 3]
    blob = bytearray()

    def push(fmt, items):
        off = len(blob)
        for item in items:
            if isinstance(item, (list, tuple)):
                blob.extend(struct.pack(fmt, *item))
            else:
                blob.extend(struct.pack(fmt, item))
        return off, len(blob) - off

    p_off, p_len = push('<3f', positions)
    n_off, n_len = push('<3f', normals)
    u_off, u_len = push('<2f', uvs)
    i_off, i_len = push('<I', indices)
    mins = [min(p[c] for p in positions) for c in range(3)]
    maxs = [max(p[c] for p in positions) for c in range(3)]
    gltf = {
        'asset': {'version': '2.0'},
        'scene': 0,
        'scenes': [{'nodes': [0]}],
        'nodes': [{'mesh': 0}],
        'meshes': [{'primitives': [{'attributes': {'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2}, 'indices': 3}]}],
        'buffers': [{'uri': f'{name}.bin', 'byteLength': len(blob)}],
        'bufferViews': [
            {'buffer': 0, 'byteOffset': p_off, 'byteLength': p_len},
            {'buffer': 0, 'byteOffset': n_off, 'byteLength': n_len},
            {'buffer': 0, 'byteOffset': u_off, 'byteLength': u_len},
            {'buffer': 0, 'byteOffset': i_off, 'byteLength': i_len},
        ],
        'accessors': [
            {'bufferView': 0, 'componentType': 5126, 'count': 4, 'type': 'VEC3', 'min': mins, 'max': maxs},
            {'bufferView': 1, 'componentType': 5126, 'count': 4, 'type': 'VEC3'},
            {'bufferView': 2, 'componentType': 5126, 'count': 4, 'type': 'VEC2'},
            {'bufferView': 3, 'componentType': 5125, 'count': 6, 'type': 'SCALAR'},
        ],
    }
    (meshes_dir / f'{name}.bin').write_bytes(bytes(blob))
    write(meshes_dir / f'{name}.gltf', gltf)


def stage(args):
    out = args.output.resolve()
    source = out / 'source'
    if source.exists():
        shutil.rmtree(source)
    for kind in ('meshes', 'textures'):
        shutil.copytree(ROOT / 'examples/v1-game/assets/vegetation' / kind, source / kind)
    meshes = source / 'meshes'
    textures = source / 'textures'
    write_quad(
        meshes,
        'wp12_card',
        [[-0.5, 0.2, 0.0], [0.5, 0.2, 0.0], [0.5, 1.2, 0.0], [-0.5, 1.2, 0.0]],
        [0.0, 0.0, 1.0],
        [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    write_quad(
        meshes,
        'wp12_pad',
        [[-1.6, 0.0, 1.6], [1.6, 0.0, 1.6], [1.6, 0.0, -1.6], [-1.6, 0.0, -1.6]],
        [0.0, 1.0, 0.0],
        [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    write_rgba_png(textures / 'wp12_white.png', 8, 8, bytes([255] * (8 * 8 * 4)))
    write_rgba_png(textures / 'wp12_still.linear.png', 8, 8, bytes([0, 0, 0, 255] * 64))

    wind = bytearray()
    for y in range(16):
        t = 1.0 - y / 15.0
        r, g = round(t * 210), round(t * 235)
        for _ in range(16):
            wind.extend((r, g, 0, 255))
    write_rgba_png(textures / 'wp12_wind_grad.linear.png', 16, 16, bytes(wind))

    pattern = bytearray()
    for y in range(32):
        for x in range(32):
            hole = ((6 <= x < 14) or (18 <= x < 26)) and ((6 <= y < 14) or (18 <= y < 26))
            a = 0 if hole else 255
            pattern.extend((245, 245, 245, a))
    write_rgba_png(textures / 'wp12_pattern.cutout.png', 32, 32, bytes(pattern))

    store = out / 'store'
    if store.exists():
        shutil.rmtree(store)
    subprocess.run([str(args.cooker.resolve()), 'cook', str(source), str(store)], check=True)
    print(store)


def run_nextest(args_list, env=None):
    environment = dict(os.environ, **(env or {}))
    began = time.monotonic()
    done = subprocess.run(args_list, cwd=ROOT, env=environment, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr, time.monotonic() - began


def parse_metal(log):
    for line in log.splitlines():
        if m := WP12_LINE.match(line.strip()):
            return {
                'solid_main': int(m[1]),
                'solid_mirror': int(m[2]),
                'cutout_main': int(m[3]),
                'cutout_mirror': int(m[4]),
                'windy_depth_matches': int(m[5]),
                'windy_colour_changed': int(m[6]),
                'windy_promo_invalid': int(m[7]),
            }
    return None


def record(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()

    # 1. Fast CPU reload tests.
    cpu_cmd = [
        'rustup', 'run', 'stable', 'cargo', 'nextest', 'run', '--locked', '--offline',
        '-p', 'thrum-asset-gpu', '--lib', '-E', CPU_FILTER,
    ]
    code, log, secs = run_nextest(cpu_cmd)
    (out / 'cpu.log').write_text(log)
    passed = re.findall(r'PASS \[[^\]]+\]\s+(?:\(\d+/\d+\)\s+)?thrum-asset-gpu (\S+)', log)
    result = {
        'revision': revision,
        'metal_case': METAL_CASE,
        'cpu_filter': CPU_FILTER,
        'runs': {
            'cpu': {'exit': code, 'passed': passed, 'seconds': round(secs, 2)},
        },
    }

    # 2. Fixed Metal test (warm), run via cargo test like WP9 so shared-machine load doesn't trip nextest's 10s default.
    metal_cmd = [
        'rustup', 'run', 'stable', 'cargo', 'test', '--locked', '--offline',
        '-p', 'thrum-asset-gpu', '--test', 'it',
        METAL_CASE, '--', '--nocapture',
    ]
    run_nextest(metal_cmd, {'THRUM_REQUIRE_GPU': '1'})
    code, log, secs = run_nextest(metal_cmd, {'THRUM_REQUIRE_GPU': '1'})
    (out / 'metal-fixed.log').write_text(log)
    case_s = re.search(r'finished in ([\d.]+)s', log)
    result['runs']['fixed'] = {
        'exit': code,
        'summary': parse_metal(log),
        'case_seconds': float(case_s[1]) if case_s else round(secs, 2),
    }

    # 3. Original silent failure mutation: foliage ignores mesh.foliage override & install.
    draw_rs = ROOT / 'crates/thrum-asset-gpu/src/draw.rs'
    sec_rs = ROOT / 'crates/thrum-asset-gpu/src/draw/secondary.rs'
    orig_draw = draw_rs.read_text()
    orig_sec = sec_rs.read_text()
    old_install = '        if let (Some(foliage), Some(replacement)) = (&mut self.foliage, mesh.foliage.clone()) {\n            foliage.install_forward(replacement);\n        }'
    old_main = '            let foliage_override = mesh.and_then(|m| m.foliage.as_ref());'
    old_sec = '            let foliage_override = meshes.and_then(|m| m.foliage.as_ref());'
    if old_install not in orig_draw or old_main not in orig_draw or old_sec not in orig_sec:
        raise SystemExit('expected WP12 foliage material hooks not found in draw.rs / secondary.rs')
    try:
        mut_draw = orig_draw.replace(old_install, '        let _ = &mesh.foliage;').replace(
            old_main, '            let foliage_override = None;'
        )
        mut_sec = orig_sec.replace(old_sec, '            let foliage_override = None;')
        draw_rs.write_text(mut_draw)
        sec_rs.write_text(mut_sec)
        code, log, secs = run_nextest(metal_cmd, {'THRUM_REQUIRE_GPU': '1'})
        (out / 'metal-silent-failure.log').write_text(log)
        refused = 'dark hook did not darken' in log or 'mismatch vs rigid' in log
        result['runs']['silent_failure'] = {
            'exit': code,
            'refused': refused,
            'seconds': round(secs, 2),
        }
    finally:
        draw_rs.write_text(orig_draw)
        sec_rs.write_text(orig_sec)
        # Rebuild clean test binary so target matches HEAD.
        subprocess.run(
            ['rustup', 'run', 'stable', 'cargo', 'test', '--locked', '--offline', '--no-run',
             '-p', 'thrum-asset-gpu', '--test', 'it'],
            cwd=ROOT, check=False, capture_output=True,
        )

    write(out / 'record.json', result)
    print(json.dumps(result, indent=1))


def take_spec(name):
    if name == 'fixed-default':
        return 'batch-material-default', 'fixed', None, 'still', SOLAR_OBLIQUE
    if name == 'fixed-dark':
        return 'batch-material-dark', 'fixed', None, 'still', SOLAR_OBLIQUE
    if name == 'fixed-rough':
        return 'batch-material-rough', 'fixed', None, 'still', SOLAR_SPECULAR
    if name == 'fixed-height':
        return 'batch-material-height', 'fixed', None, 'still', SOLAR_OBLIQUE
    if name == 'turn-default':
        return 'batch-material-default', 'realtime', 'batch-material-turn', 'crosswind', SOLAR_OBLIQUE
    if name == 'turn-tint':
        return 'batch-material-tint', 'realtime', 'batch-material-turn', 'crosswind', SOLAR_OBLIQUE
    if name == 'cost-default':
        return 'batch-material-default', 'observer', None, 'crosswind', SOLAR_OBLIQUE
    if name == 'cost-dark':
        return 'batch-material-dark', 'observer', None, 'crosswind', SOLAR_OBLIQUE
    raise SystemExit(f'unknown take {name}')


def capture(args):
    foliage, mode, route, wind, solar = take_spec(args.take)
    folder = args.output.resolve() / args.target
    folder.mkdir(parents=True, exist_ok=True)
    output = folder / args.take
    if output.exists():
        shutil.rmtree(output)
    observer = mode == 'observer'
    env = os.environ.copy()
    params = folder / f'params-{args.take}.json'
    write(params, {'world.paused': True, 'sky.solar_time': solar})
    if args.target == 'mac-metal':
        env.update(
            THRUM_VEGETATION_PATH=foliage,
            THRUM_VEGETATION_WIND=wind,
            THRUM_CAPTURE_PASS_TIMINGS='on',
        )
        cmd = [
            sys.executable, 'scripts/capture_v1_runtime.py',
            '--binary', str(args.binary.resolve()),
            '--store', str(args.store.resolve()),
            '--scene', 'vegetation',
            '--output', str(output),
            '--extent', *map(str, VIEWPORT),
            '--recipe', 'portable',
            '--params', str(params),
            '--reconstruction', 'off' if mode == 'fixed' else 'taau',
            '--mode', 'realtime' if observer else mode,
        ]
        if mode == 'fixed':
            cmd += ['--case', 'checkpoint']
        else:
            take = folder / f'take-{args.take}.json'
            write(take, {'kind': 'vegetation_two_sided', 'route': route} if route else {'kind': 'vegetation_hold'})
            cmd += ['--case', 'clouds-inspect', '--cloud-take', str(take), '--admission', 'wait']
        cmd.append('--observer-only' if observer else '--defer')
    else:
        attach = read(ROOT / 'examples/v1-game/routes/moving-v1.json')
        attach['cooked_root'] = store_root(args.store)
        attach['overlay'] = 'off'
        route_path = folder / 'attach.json'
        write(route_path, attach)
        view = {'extent': VIEWPORT, 'duration_seconds': 9 if route else 8, 'params': {'sky.solar_time': solar}}
        if route:
            view['motion'] = {'kind': 'vegetation_two_sided', 'route': route}
        view_path = folder / f'view-{args.take}.json'
        write(view_path, view)
        cmd = [
            'node', 'scripts/capture_v1_browser.mjs',
            '--scene', 'vegetation',
            '--vegetation-store', str(args.store.resolve()),
            '--web-root', str(args.web_root.resolve()),
            '--route-file', str(route_path),
            '--cloud-view', str(view_path),
            '--mode', 'realtime' if observer else mode,
            '--reconstruction', 'off' if mode == 'fixed' else 'taau',
            '--foliage', foliage,
            '--wind', wind,
            '--output', str(output),
            '--control', 'off' if observer else 'ordinary',
            '--wasm-receipt', 'on',
        ]
    print(' '.join(cmd), flush=True)
    subprocess.run(cmd, cwd=ROOT, check=True, env=env)
    if args.target == 'mac-metal' and not observer:
        subprocess.run(
            [sys.executable, 'scripts/capture_v1_runtime.py', '--output', str(output), '--finalize'],
            cwd=ROOT, check=True,
        )


def load_png_rgb(path):
    raw = subprocess.run(
        ['ffmpeg', '-v', 'error', '-i', str(path), '-f', 'rawvideo', '-pix_fmt', 'rgb24', 'pipe:1'],
        capture_output=True, check=True,
    ).stdout
    return raw


def rect_mean_rgb(rgb_bytes, width, x0, y0, x1, y1):
    totals = [0, 0, 0]
    n = 0
    for y in range(y0, y1):
        row = y * width * 3
        for x in range(x0, x1):
            i = row + x * 3
            totals[0] += rgb_bytes[i]
            totals[1] += rgb_bytes[i + 1]
            totals[2] += rgb_bytes[i + 2]
            n += 1
    return [round(t / max(n, 1), 2) for t in totals]


def retain(args):
    sys.path.insert(0, str(ROOT / 'scripts'))
    from prove_vegetation_stand import to_png, web_movie
    import prove_vegetation_stand
    prove_vegetation_stand.landmarks = lambda records, key, units: {}

    src_root = args.output.resolve()
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()

    fixed_summary = {'revision': revision, 'targets': {}}
    cost_summary = {'revision': revision, 'targets': {}, 'failures': []}

    for target in ('mac-metal', 'chrome-webgpu'):
        dst = evidence / target
        dst.mkdir(parents=True, exist_ok=True)
        t_src = src_root / target

        # 1. Fixed takes: copy last settled PNG.
        fixed_pngs = {}
        for take in ('fixed-default', 'fixed-dark', 'fixed-rough', 'fixed-height'):
            d = t_src / take
            if not (d / 'manifest.json').exists():
                continue
            manifest = read(d / 'manifest.json')
            records = manifest['records']
            if not manifest.get('complete') or not records:
                raise SystemExit(f'{d}: incomplete take')
            rec = records[-1]
            png = dst / f'{take}.png'
            if target == 'mac-metal':
                shutil.copyfile(d / 'png' / f"{rec['submission_id']:06}.png", png)
            else:
                with gzip.open(d / rec['file']) as image:
                    to_png(image.read(), png)
            fixed_pngs[take] = png
            preload = d / 'material-preload.json'
            write(dst / f'{take}-receipt.json', {
                'take': take,
                'target': target,
                'source_revision': manifest.get('source_revision'),
                'mode': manifest.get('mode'),
                'records': len(records),
                'complete': manifest['complete'],
                'material_preload': read(preload) if preload.exists() else None,
            })

        # Measure fixed pair differences across the whole card region (upper main + lower mirror).
        target_fixed = {}
        if 'fixed-default' in fixed_pngs:
            def_rgb = load_png_rgb(fixed_pngs['fixed-default'])
            for take in ('fixed-dark', 'fixed-rough', 'fixed-height'):
                if take not in fixed_pngs:
                    continue
                cur_rgb = load_png_rgb(fixed_pngs[take])
                # Upper band (cards in main view) & lower band (cards in water mirror).
                main_def = rect_mean_rgb(def_rgb, VIEWPORT[0], 260, 180, 1020, 360)
                main_cur = rect_mean_rgb(cur_rgb, VIEWPORT[0], 260, 180, 1020, 360)
                mir_def = rect_mean_rgb(def_rgb, VIEWPORT[0], 260, 410, 1020, 620)
                mir_cur = rect_mean_rgb(cur_rgb, VIEWPORT[0], 260, 410, 1020, 620)
                target_fixed[take] = {
                    'main_default_rgb': main_def,
                    'main_hooked_rgb': main_cur,
                    'mirror_default_rgb': mir_def,
                    'mirror_hooked_rgb': mir_cur,
                }
        fixed_summary['targets'][target] = target_fixed

        # 2. Realtime turns: copy movies & 3 landmark PNGs.
        for take in ('turn-default', 'turn-tint'):
            d = t_src / take
            if not (d / 'manifest.json').exists():
                continue
            manifest = read(d / 'manifest.json')
            records = manifest['records']
            if not manifest.get('complete') or not records:
                raise SystemExit(f'{d}: incomplete take')
            key, scale = ('submit_ns', 1e9) if target == 'mac-metal' else ('submit_ms', 1e3)
            origin = records[0][key]
            for at in (1.5, 4.5, 7.5):
                idx = min(range(len(records)), key=lambda i: abs(records[i][key] - origin - at * scale))
                png = dst / f'{take}-{at:04.1f}s.png'
                if target == 'mac-metal':
                    shutil.copyfile(d / 'png' / f"{records[idx]['submission_id']:06}.png", png)
                else:
                    with gzip.open(d / records[idx]['file']) as image:
                        to_png(image.read(), png)
            if target == 'mac-metal':
                shutil.copyfile(d / 'preview-1x.mp4', dst / f'{take}.mp4')
            elif not (dst / f'{take}.mp4').exists():
                web_movie(dst, take, d, records)
            write(dst / f'{take}-receipt.json', {
                'take': take,
                'target': target,
                'source_revision': manifest.get('source_revision'),
                'mode': manifest.get('mode'),
                'records': len(records),
                'complete': manifest['complete'],
            })

        # 3. Capture-off cost comparison: cost-default vs cost-dark.
        target_cost = {}
        for arm, take in (('default', 'cost-default'), ('hooked', 'cost-dark')):
            d = t_src / take
            rt_path = d / 'runtime.json'
            if not rt_path.exists():
                continue
            rep = read(rt_path)
            preload = d / 'material-preload.json'
            frame_ms = None
            forward_ms = None
            mirror_ms = None
            frames = 0
            if target == 'mac-metal':
                gpu_rows = rep.get('gpu') or []
                frames = len(gpu_rows)
                walls = [r['wall_ns'] / 1e6 for r in gpu_rows if isinstance(r.get('wall_ns'), (int, float))]
                if walls:
                    frame_ms = round(statistics.median(walls), 3)
                fwds = [
                    r['gpu_pass_ns']['synthetic forward opaque'] / 1e6
                    for r in gpu_rows
                    if isinstance(r.get('gpu_pass_ns'), dict)
                    and isinstance(r['gpu_pass_ns'].get('synthetic forward opaque'), (int, float))
                ]
                if fwds:
                    forward_ms = round(statistics.median(fwds), 3)
                mirs = [
                    r['gpu_pass_ns']['secondary view opaque 0'] / 1e6
                    for r in gpu_rows
                    if isinstance(r.get('gpu_pass_ns'), dict)
                    and isinstance(r['gpu_pass_ns'].get('secondary view opaque 0'), (int, float))
                ]
                if mirs:
                    mirror_ms = round(statistics.median(mirs), 3)
            else:
                cost_frames = (rep.get('cost') or {}).get('frames') or []
                frames = len(cost_frames)
                gpus = [
                    f['frame_gpu_ns'] / 1e6
                    for f in cost_frames
                    if isinstance(f.get('frame_gpu_ns'), (int, float))
                ]
                if gpus:
                    frame_ms = round(statistics.median(gpus), 3)
                fwds = [
                    f['pass_gpu_ns']['synthetic forward opaque'] / 1e6
                    for f in cost_frames
                    if isinstance(f.get('pass_gpu_ns'), dict)
                    and isinstance(f['pass_gpu_ns'].get('synthetic forward opaque'), (int, float))
                ]
                if fwds:
                    forward_ms = round(statistics.median(fwds), 3)
                mirs = [
                    f['pass_gpu_ns']['secondary view opaque 0'] / 1e6
                    for f in cost_frames
                    if isinstance(f.get('pass_gpu_ns'), dict)
                    and isinstance(f['pass_gpu_ns'].get('secondary view opaque 0'), (int, float))
                ]
                if mirs:
                    mirror_ms = round(statistics.median(mirs), 3)
            target_cost[arm] = {
                'frames': frames,
                'frame_p50_ms': frame_ms,
                'forward_p50_ms': forward_ms,
                'mirror_p50_ms': mirror_ms,
                'load_avg': [round(x, 2) for x in os.getloadavg()],
                'material_preload': read(preload) if preload.exists() else None,
            }
        cost_summary['targets'][target] = target_cost
        if 'default' in target_cost and 'hooked' in target_cost:
            d_ms = target_cost['default'].get('frame_p50_ms')
            h_ms = target_cost['hooked'].get('frame_p50_ms')
            if d_ms is None or h_ms is None:
                cost_summary['failures'].append(f'{target}: missing frame_p50_ms ({d_ms} vs {h_ms})')
            elif h_ms > max(d_ms * 2.5, d_ms + 8.0):
                cost_summary['failures'].append(f'{target}: hooked frame p50 {h_ms} ms collapsed vs default {d_ms} ms')

    write(evidence / 'fixed-pairs.json', fixed_summary)
    write(evidence / 'cost.json', cost_summary)
    print(json.dumps({'fixed': fixed_summary, 'cost': cost_summary}, indent=1))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='action', required=True)

    p = sub.add_parser('stage')
    p.add_argument('output', type=Path)
    p.add_argument('--cooker', type=Path, default=Path('target/release/thrum-cook'))

    p = sub.add_parser('record')
    p.add_argument('output', type=Path)

    p = sub.add_parser('capture')
    p.add_argument('output', type=Path)
    p.add_argument('--target', choices=('mac-metal', 'chrome-webgpu'), required=True)
    p.add_argument('--take', choices=TAKES, required=True)
    p.add_argument('--store', type=Path, required=True)
    p.add_argument('--binary', type=Path, default=Path('target/release/v1-game'))
    p.add_argument('--web-root', type=Path, default=Path('target/v1-game-web-proving'))

    p = sub.add_parser('retain')
    p.add_argument('output', type=Path)
    p.add_argument('--evidence', type=Path, required=True)

    args = parser.parse_args()
    {'stage': stage, 'record': record, 'capture': capture, 'retain': retain}[args.action](args)


if __name__ == '__main__':
    main()
