"""GAME-SDK 2D work-package probes, invoked by the retained evidence drivers."""
import background_launch

import hashlib
import json
import os
import plistlib
import re
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
import uuid

from game_ui_status import wake_window_display
from play_catalog import asset_cooker, cargo_environment
from repo_check import check_sdk_headless_closure


from sdk_release_name import sdk_package_name

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / ".orchestrate" / "evidence" / "GAME-SDK" / "WP3"


def command(output, arguments, directory, *expected, refused=False, env=None, transient=None):
    initial = background_launch.environment(cargo_environment())
    initial.update(CARGO_TARGET_DIR=str(ROOT / "target"), CARGO_INCREMENTAL="0")
    if env:
        initial.update(env)
    result = subprocess.run(arguments, cwd=directory, env=initial, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    with output.open("a") as log:
        log.write(f"\n$ {subprocess.list2cmdline(list(map(str, arguments)))}\n{result.stdout}\n")
    if (result.returncode != 0) != refused:
        if not refused and transient and transient in result.stdout:
            return None
        raise RuntimeError(f"{arguments} returned {result.returncode}, see {output}")
    for part in expected:
        if part not in result.stdout:
            raise RuntimeError(f"{arguments} did not report {part!r}, see {output}")
    return result.stdout


def start_log(name, target="mac-metal"):
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    log = EVIDENCE / name
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    log.write_text(f"revision {commit}\ntarget {target}\n")
    return log


def external_game(root, game):
    (root / ".cargo").mkdir()
    (root / "src").mkdir()
    (root / "Cargo.toml").write_text(
        f'[workspace]\n[package]\nname = "{game}"\nversion = "0.1.0"\nedition = "2024"\n'
        '[features]\nsecond = []\n[dependencies]\n'
        f'thrum = {{ package = {json.dumps(sdk_package_name())}, path = {json.dumps(str(ROOT / "crates/thrum"))} }}\n')
    engine = ROOT / "Cargo.toml"
    hal = json.dumps(str(ROOT / "vendor/wgpu-hal-30.0.1"))
    core = json.dumps(str(ROOT / "vendor/wgpu-core-30.0.1"))
    (root / ".cargo" / "config.toml").write_text(
        '[alias]\n'
        f'play = "run --locked --offline --manifest-path {engine} -p xtask -- play"\n'
        '[patch.crates-io]\n'
        f'wgpu-hal = {{ path = {hal} }}\nwgpu-core = {{ path = {core} }}\n')


def checked_play():
    log = start_log("checked-play.log")
    scratch = ROOT / "tmp" / "game-sdk-wp3"
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="checked-", dir=scratch) as path:
        fixture = Path(path)
        name = "sdk-checked-play-proof"
        external_game(fixture, name)
        rules = """use thrum::prelude::*;

#[derive(Resource)]
pub struct Score(pub u32);

pub fn first(mut score: ResMut<'_, Score>) {
    score.0 += 1;
}
"""
        # A new source digest makes the first build fresh without deleting shared receipts.
        rules += f"\n// Fixture instance {fixture.name}\n"
        library = """use thrum::prelude::*;
mod rules;

pub fn game() -> Game {
    Game::new("Checked play")
        .add(rules_module!(crate::rules))
        .resource(rules::Score(if cfg!(feature = "second") { 20 } else { 10 }))
        .scene(|scene: &mut Scene| {
            scene.rules(rules::first);
            scene.each_frame(picture);
        })
}

fn picture(tick: Tick, score: Res<'_, rules::Score>) {
    let mut screen = std::collections::HashMap::new();
    screen.insert("readback", score.0 as f32 * 1.0);
    if tick.number() == Tick::test(1).number() {
        println!("first tick score {}", screen["readback"]);
    }
}
"""
        (fixture / "src/main.rs").write_text(f"fn main() -> thrum::Result {{ {name.replace('-', '_')}::game().run() }}\n")
        (fixture / "src/lib.rs").write_text(library)
        source = fixture / "src/rules.rs"
        source.write_text(rules)
        binary = ROOT / "target" / "debug" / name
        shot = [binary, "--thrum-shot", fixture / "sample.png"]
        command(log, ["cargo", "build", "--offline"], fixture)
        command(log, shot, fixture, "T0211", "thrum check", refused=True)
        checked = command(log, ["cargo", "play", "--check"], fixture, "Checked rules")
        digest = checked.split("Checked rules ")[-1].splitlines()[0]
        receipt = ROOT / "target" / "checked-rules" / digest
        receipt_time = receipt.stat().st_mtime_ns
        command(log, shot, fixture, "first tick score 11")
        command(log, ["cargo", "build", "--locked", "--offline", "--features", "second"], fixture)
        command(log, shot, fixture, "first tick score 21")
        assert receipt.stat().st_mtime_ns == receipt_time
        alternate = rules.replace("score.0 += 1;", "score.0 += 5;")
        (fixture / "src/other.rs").write_text(alternate)
        (fixture / "src/lib.rs").write_text(library.replace("mod rules;", '#[path = "other.rs"]\nmod rules;'))
        command(log, ["cargo", "build", "--locked", "--offline"], fixture)
        command(log, shot, fixture, "T0211", "thrum check", refused=True)
        (fixture / "src/lib.rs").write_text(library)
        (fixture / "src/other.rs").unlink()
        bad = rules.replace("    score.0 += 1;", '    let _ = std::fs::read("outside");\n    score.0 += 1;')
        source.write_text(bad)
        command(log, ["cargo", "build", "--locked", "--offline"], fixture)
        command(log, shot, fixture, "T0211", refused=True)
        command(log, ["cargo", "play", "--check"], fixture, "rules.rs:7", "file access is outside the tick", refused=True)
        source.write_text(rules)
        command(log, shot, fixture, "T0211", refused=True)
        snapshot = EVIDENCE / "checked-sources"
        snapshot.mkdir(exist_ok=True)
        for file in ("Cargo.toml", ".cargo/config.toml", "src/lib.rs", "src/main.rs", "src/rules.rs"):
            (snapshot / Path(file).name).write_bytes((fixture / file).read_bytes())
        (snapshot / "rules-file-read.rs").write_text(bad)
        (snapshot / "lib-path-attribute.rs").write_text(
            library.replace("mod rules;", '#[path = "other.rs"]\nmod rules;'))
        (snapshot / "other.rs").write_text(alternate)
        sketch = library.replace("mod rules;", rules.replace("use thrum::prelude::*;", ""))
        sketch = sketch.replace("        .add(rules_module!(crate::rules))\n", "").replace("rules::", "")
        sketch += "#[test] fn sketch_steps() { game().test().unwrap().step().unwrap(); }\n"
        (fixture / "src/lib.rs").write_text(sketch)
        command(log, ["cargo", "test", "--locked", "--offline", "--lib"], fixture, "sketch_steps ... ok")
        command(log, ["cargo", "build", "--locked", "--offline"], fixture)
        command(log, shot, fixture, "T0209", "first", "mod rules { .. }", refused=True)
        command(log, ["cargo", "play", "--check"], fixture, "first", "mod rules { .. }", refused=True)
    game = ROOT / "examples" / "rockfall"
    command(log, ["cargo", "play", "--check"], game, "Checked rules")
    command(log, ["cargo", "run", "--locked", "--offline", "--", "--thrum-shot", EVIDENCE / "checked-rockfall.png"], game)
    with log.open("a") as output:
        output.write(f"checked-rockfall.png sha256 {hashlib.sha256((EVIDENCE / 'checked-rockfall.png').read_bytes()).hexdigest()}\n")
    print(log.relative_to(ROOT))



def check_catalog():
    log = start_log("check-catalog.log")
    scratch = ROOT / "tmp" / "game-sdk-wp3"
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="catalog-", dir=scratch) as path:
        fixture = Path(path)
        package = "sdk-catalog-proof"
        external_game(fixture, package)
        source = fixture / "src"
        (source / "main.rs").write_text("fn main() -> thrum::Result { sdk_catalog_proof::game().run() }")
        game = """use thrum::prelude::*;
mod art;
mod rules;

pub fn game() -> Game {
    Game::new("Catalog")
        .add(rules_module!(crate::rules))
        .content::<rules::Feel>("config")
        .prefab(rules::HERO, (Sprite::new(art::hero::IDLE), Transform2d::ORIGIN))
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::fit(8.0, 4.0));
            scene.on_enter(rules::place);
        })
}
"""
        library = source / "lib.rs"
        library.write_text(game)
        (source / "rules.rs").write_text("""use thrum::prelude::*;

#[derive(Content)]
pub struct Feel { speed: Num }
prefabs! { pub const HERO: Prefab = "hero"; }
pub fn place(mut things: Entities<'_>) { things.spawn(HERO.at(0, 0)); }
""")
        assets = fixture / "assets"
        for item in ["hero", "roofs"]:
            shutil.copytree(ROOT / "examples" / "skylark" / "assets" / item, assets / item)
        tiles = assets / "roofs" / "roofs.sheet.ron"
        tiles.write_text(tiles.read_text().replace('        "spikes": Tile(fill: 3),\n', ''))
        content = assets / "content" / "config" / "feel.ron"
        content.parent.mkdir(parents=True)
        content.write_text("Feel(speed: 4.0)\n")
        command(log, ["cargo", "generate-lockfile", "--offline"], fixture)
        shot = fixture / "catalog-game.png"
        command(log, ["cargo", "play", "--shot", shot], fixture)
        assert shot.is_file()
        command(log, ["cargo", "play", "--check"], fixture, "Checked rules")
        art = source / "art.rs"
        generated = art.read_text()
        assert "SpriteAsset" in generated and "ClipAsset" in generated
        assert generated.count("::thrum::TileAsset =") == 2
        art.write_text(generated + "// stale\n")
        command(log, ["cargo", "play", "--check"], fixture, "T0612", "stale", refused=True)
        art.write_text(generated)
        sheet = assets / "hero" / "hero.sheet.ron"
        valid = sheet.read_text()
        invalid = valid.replace('"stand": Clip', '"strides": Clip').replace(
            '"stride", "cross", "stretch", "cross"', '"strides", "cross", "stretch", "cross"')
        sheet.write_text(invalid)
        result = command(log, ["cargo", "play", "--check", "--message-format=json"], fixture,
                         "T0611", refused=True)
        row = next(json.loads(line) for line in result.splitlines() if line.startswith("{"))
        line = next(i for i, text in enumerate(invalid.splitlines(), 1) if '"run": Clip' in text)
        column = invalid.splitlines()[line - 1].index('"strides"') + 1
        assert row["suggested_fix"] == "stride" and row["file"].endswith("hero.sheet.ron")
        assert (row["line"], row["column"]) == (line, column), row
        sheet.write_text(valid)
        content.write_text('Feel(speed: "invalid")\n')
        command(log, ["cargo", "play", "--check"], fixture, "T0601", "speed", refused=True)
        content.write_text("Feel(speed: 4.0)\n")
        library.write_text(game.replace("Sprite::new(art::hero::IDLE)", 'Sprite::named("hero/missing")'))
        command(log, ["cargo", "play", "--check"], fixture, "T0614", "hero/missing", "prefab hero", refused=True)
        library.write_text(game.replace("Sprite::new(art::hero::IDLE)", "Sprite::new(art::hero::RUN)"))
        command(log, ["cargo", "check", "--locked", "--offline"], fixture, "expected `SpriteAsset`", "ClipAsset", refused=True)
        library.write_text(game)
        command(log, ["cargo", "build", "--locked", "--offline"], fixture)
        catalog_folder = ROOT / "target" / "sdk" / package
        shutil.move(catalog_folder / "store", catalog_folder / "saved-store")
        try:
            command(log, [ROOT / "target" / "debug" / package, "--thrum-shot", shot], fixture,
                    "T0613", "thrum run", refused=True)
        finally:
            shutil.move(catalog_folder / "saved-store", catalog_folder / "store")
        snapshot = EVIDENCE / "catalog-sources"
        shutil.copytree(fixture, snapshot, dirs_exist_ok=True)
        for name in ("hero", "roofs"):
            shutil.move(assets / name, fixture / name)
        command(log, ["cargo", "play", "--check"], fixture, "T0612", "stale", refused=True)
        library.write_text(game.replace("Sprite::new(art::hero::IDLE), Transform2d::ORIGIN", "Transform2d::ORIGIN,"))
        with log.open("a") as output:
            output.write("\nFinal sheet removed. Rebuild the generated empty catalog.\n")
        command(log, ["cargo", "play", "--shot", shot], fixture)
        assert art.read_text().strip() == "//! Generated by thrum run."
        assert json.loads((catalog_folder / "catalog.json").read_text()) == []
        command(log, ["cargo", "play", "--check"], fixture, "Checked rules")
    print(log.relative_to(ROOT))


def offscreen():
    log = start_log("offscreen.log")
    scratch = ROOT / "tmp" / "game-sdk-wp3"
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="attributed-", dir=scratch) as directory:
        bundle = Path(directory) / "ThrumSdkShot.app"
        contents = bundle / "Contents"
        identity = "org.thrum.sdk.offscreen." + uuid.uuid4().hex
        executable = contents / "MacOS" / "Launcher"
        executable.parent.mkdir(parents=True)
        (contents / "Info.plist").write_bytes(plistlib.dumps({
            "CFBundleName": "Thrum SDK shot proof",
            "CFBundleIdentifier": identity,
            "CFBundleExecutable": "Launcher",
            "CFBundlePackageType": "APPL",
            "LSUIElement": True,
        }))
        command(log, ["/usr/bin/swiftc", ROOT / "scripts/game_sdk_permission.swift", "-o", executable], ROOT)
        command(log, ["/usr/bin/codesign", "--force", "--sign", "-", bundle], ROOT)
        environment = cargo_environment()
        proof = EVIDENCE / "shot-permission.json"
        image = EVIDENCE / "rockfall-offscreen.png"
        witness = EVIDENCE / "rockfall-offscreen.json"
        cargo = shutil.which("cargo", path=environment["PATH"])
        command(log, background_launch.open_background(bundle, proof, cargo, ROOT / "examples" / "rockfall",
                      environment["PATH"], "play", "--shot", image, "--shot-witness", witness), ROOT)
        attribution = json.loads(proof.read_text())
        assert attribution["launcher"] == identity
        assert attribution["screen_recording_before"] is False and attribution["screen_recording_after"] is False
        assert attribution["driver_pid"] > 0 and attribution["exit"] == 0
        shot = json.loads(witness.read_text())
        assert shot["source"] == "Sdr" and shot["tick"] == 45 and "Apple M3 Max" in shot["device"]
        decoded = subprocess.check_output(["ffmpeg", "-v", "error", "-i", image, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        assert decoded == witness.with_suffix(".rgba").read_bytes()
        assert shot["passes"] == ["sprites", "display-referred tone encode", "V1 surface present"]
        with log.open("a") as output:
            output.write(f"Submission {shot['submission']} decoded PNG matches the T2 bytes. SHA-256 {hashlib.sha256(decoded).hexdigest()}\n")
    world = EVIDENCE / "skylark-scene.json"
    scene = EVIDENCE / "skylark-foundry.png"
    command(log, ["cargo", "play", "--scene", 'Level(def: "foundry")', "--shot", scene, "--shot-witness", world],
            ROOT / "examples" / "skylark")
    assert json.loads(world.read_text())["world"]["scene_references"] == ["foundry"]
    shape_shots(log)
    allocation_comparison(log)
    print(log.relative_to(ROOT))


def shape_shots(log=None):
    standalone = log is None
    if standalone:
        log = start_log("review-shape-shots.log")
    scratch = ROOT / "tmp" / "game-sdk-wp3"
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="shape-30hz-", dir=scratch) as directory:
        fixture = Path(directory)
        external_game(fixture, "sdk-shot-30hz-proof")
        main = fixture / "src/main.rs"
        starter = (ROOT / "examples/rockfall/src/main.rs").read_text()
        authored = starter.replace('Game::new("Rockfall")', 'Game::new("Quarter turn").tick_rate(30)')
        main.write_text(authored)
        command(log, ["cargo", "generate-lockfile", "--offline"], fixture)
        for label, turned in (("upright", False), ("turned", True)):
            main.write_text(authored.replace("Transform2d::at(0, -7)", "Transform2d::at(0, -7).turned(Angle::degrees(90))")
                            if turned else authored)
            image = EVIDENCE / f"shape-30hz-{label}.png"
            witness = EVIDENCE / f"shape-30hz-{label}.json"
            command(log, ["cargo", "play", "--shot", image, "--shot-witness", witness], fixture)
            shot = json.loads(witness.read_text())
            pixels = subprocess.check_output(["ffmpeg", "-v", "error", "-i", image,
                                              "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            assert pixels == witness.with_suffix(".rgba").read_bytes()
            assert shot["tick"] == 22 and shot["world"]["pose"] == [0.0, -7.0]
            width, height = shot["extent"]
            points = [(index % width, index // width)
                      for index, (r, g, b, _) in enumerate(zip(*[iter(pixels)] * 4))
                      if g > 150 and b > 150 and r < 160]
            centroid = [sum(p[axis] for p in points) / len(points) for axis in (0, 1)]
            pivot = [width / 2, height / 2 + 7 * height / 18]
            if turned:
                assert centroid[0] > pivot[0] + 2 and abs(centroid[1] - pivot[1]) < 2
            else:
                assert abs(centroid[0] - pivot[0]) < 2 and centroid[1] > pivot[1] + 2
            with log.open("a") as output:
                output.write(f"30 Hz {label} tick={shot['tick']} centroid={centroid}, pivot={pivot}; PNG matches T2\n")
    if standalone:
        print(log.relative_to(ROOT))


def allocation_comparison(log=None):
    standalone = log is None
    if standalone:
        log = start_log("review-allocations.log")
    scratch = ROOT / "tmp" / "game-sdk-wp3"
    scratch.mkdir(parents=True, exist_ok=True)
    command(log, ["uptime"], ROOT)
    with tempfile.TemporaryDirectory(prefix="allocations-", dir=scratch) as directory:
        fixture = Path(directory)
        external_game(fixture, "sdk-starter-cost-proof")
        manifest = fixture / "Cargo.toml"
        with manifest.open("a") as output:
            for name in ("thrum-app", "thrum-controls", "thrum-core", "thrum-render", "thrum-test-support"):
                output.write(f'{name} = {{ path = {json.dumps(str(ROOT / "crates" / name))} }}\n')
            output.write('wgpu = { version = "=30.0.1", default-features = false, features = ["std"] }\n'
                         'pollster = "=1.0.1"\n')
        starter = ROOT / "examples/rockfall/src/main.rs"
        fixture_source = ROOT / "tests/fixtures/game-sdk/allocations.rs"
        shutil.copyfile(starter, fixture / "src/main.rs")
        with (fixture / "src/main.rs").open("a") as source:
            source.write("\n#[cfg(test)] mod allocations;\n")
        (fixture / "src/allocations.rs").write_text("use super::*;\n" + fixture_source.read_text())
        with log.open("a") as output:
            output.write(f"Rockfall main source SHA-256 {hashlib.sha256(starter.read_bytes()).hexdigest()}\n")
        command(log, ["cargo", "generate-lockfile", "--offline"], fixture)
        command(log, ["cargo", "test", "--locked", "--offline", "actual_rockfall_and_direct_engine",
                      "--", "--nocapture"], fixture,
                "device=Apple M3 Max", "ticks=120 sdk=", "submitted_frames=120 sdk=")
    if standalone:
        print(log.relative_to(ROOT))


def sprite_appearance():
    log = start_log("sprite-appearance.log")
    fixture = ROOT / "crates/thrum/tests/fixtures/sprite_appearance"
    package = ROOT / "target/sdk/sprite-appearance-proof"
    package.mkdir(parents=True, exist_ok=True)
    with log.open("a") as stream:
        stream.write("\n$ cargo build --locked --offline -p thrum-cook\n")
    cooker = asset_cooker()
    inventory = command(log, [cooker, "sdk-catalog", fixture], ROOT)
    (package / "catalog.json").write_text(json.dumps(json.loads(inventory)))
    command(log, [cooker, "cook", fixture, package / "store"], ROOT)
    command(log, ["cargo", "test", "--locked", "--offline", "-p", sdk_package_name(), "--lib",
                  "retained_sprite_appearance", "--", "--ignored", "--nocapture"], ROOT,
            "device=Apple M3 Max", "discarded at screen_seconds=", "flash-at-0.10.png",
            "flash-at-0.31.png", "replacement camera: tick=6", "replacement camera: tick=7",
            env={"THRUM_SPRITE_PROOF_OUTPUT": str(EVIDENCE)})
    print(log.relative_to(ROOT))


def frame_guards():
    log = start_log("frame-compiler.log")
    game = ROOT / "examples/skylark"
    command(log, ["cargo", "check", "--locked", "--offline", "--no-default-features"], game)
    channel = tomllib.loads((ROOT / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    errors = check_sdk_headless_closure(ROOT, channel)
    with log.open("a") as stream:
        stream.write("\n".join(errors or ["Skylark headless dependency guard passed on all targets."]) + "\n")
    if errors:
        raise RuntimeError(f"Skylark headless dependency guard failed, see {log}")
    scratch = ROOT / "tmp" / "game-sdk-wp3"
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="frame-compiler-", dir=scratch) as directory:
        fixture = Path(directory)
        external_game(fixture, "sdk-frame-compiler-proof")
        manifest = fixture / "Cargo.toml"
        manifest.write_text(manifest.read_text().replace(" }", ", default-features = false }"))
        probes = [
            ("players-mut", "each_frame", "PlayersMut<'_>", "parameter unavailable to a frame function"),
            ("world-transform", "each_frame", "Single<&Transform2d>", "ask for `&Pose2d`"),
            ("optional-transform-in-tuple", "each_frame",
             "Query<(Entity, Option<&Transform2d>)>", "ask for `&Pose2d`"),
            ("screen-pose-in-rule", "rules", "Query<(Entity, &Pose2d)>", "Rules<"),
        ]
        for index, (label, registration, argument, diagnostic) in enumerate(probes):
            probe = f"""use thrum::prelude::*;
fn main() {{
    let _ = Game::new("Frame access").scene(|scene: &mut Scene| {{
        scene.{registration}(|_: {argument}| {{}});
    }});
}}
"""
            (fixture / "src/main.rs").write_text(probe)
            (EVIDENCE / f"frame-{label}.rs").write_text(probe)
            if index == 0:
                command(log, ["cargo", "generate-lockfile", "--offline"], fixture)
            command(log, ["cargo", "check", "--locked", "--offline"], fixture,
                    "E0277", diagnostic, refused=True)
    print(log.relative_to(ROOT))


def edited_sheet(log, game, scratch):
    assets = scratch / "proof-assets"
    shutil.copytree(game / "assets", assets)
    original = assets / "roofs" / "roofs.png"
    edited = scratch / "edited.png"
    command(log, ["ffmpeg", "-y", "-v", "error", "-i", original,
                  "-vf", "lutrgb=r=255:g=0:b=255", "-frames:v", "1", edited], ROOT)
    return assets, original, edited


def require_attended_pointer():
    if os.environ.get("THRUM_BACKGROUND") != "0":
        raise RuntimeError("The native Skylark cursor-lock proof needs an attended foreground window. "
                           "Rerun with THRUM_BACKGROUND=0 on the built-in panel.")


def window(log, name, game, scratch):
    activator = scratch / "window-input"
    if name == "skylark":
        require_attended_pointer()
        command(log, ["/usr/bin/swiftc", ROOT / "scripts/game_sdk_window.swift", "-o", activator], ROOT)
    else:
        activator = None
    with background_launch.native_entry(existing=bool(activator)):
        run_window_attempts(log, name, game, activator)


def run_window_attempts(log, name, game, activator):
    for attempt in range(3):
        if window_take(log, name, game, activator):
            return
        for suffix in ("log", "txt"):
            output = EVIDENCE / f"window-{name}.{suffix}"
            if output.exists():
                output.replace(EVIDENCE / f"window-{name}-attempt-{attempt + 1}.{suffix}")
    raise RuntimeError(f"{name} window proof failed three attempts, see {log}")


def window_take(log, name, game, activator):
    witness = EVIDENCE / f"window-{name}.txt"
    witness.unlink(missing_ok=True)
    frame_budget = 480 if name == "skylark" else 120
    base = cargo_environment()
    environment = background_launch.attended(base) if activator else background_launch.environment(base)
    environment.update(CARGO_INCREMENTAL="0", THRUM_FRAMES=str(frame_budget), THRUM_REPORT="1")
    output = EVIDENCE / f"window-{name}.log"
    owned = bool(background_launch.display_metadata(environment))
    witness_flag = "--window-pointer-proof" if name == "skylark" else "--window-witness"
    before, at_launch = wake_window_display()
    with log.open("a") as stream:
        stream.write(f"{name} console before wake: {before}; at launch: {at_launch}\n")
    with output.open("w") as sink:
        player = subprocess.Popen(["caffeinate", "-d", "-i", "cargo", "play", witness_flag, witness],
                                  cwd=game, env=environment, stdout=sink, stderr=subprocess.STDOUT,
                                  start_new_session=not owned)
        try:
            deadline = time.monotonic() + 180
            while (not witness.is_file() or not witness.stat().st_size) and player.poll() is None:
                if time.monotonic() >= deadline:
                    raise TimeoutError("Mac game did not enter its window launch path")
                time.sleep(0.05)
            if activator and player.poll() is None:
                pid = int(witness.read_text().splitlines()[0].split()[1])
                arguments = [activator, str(pid)]
                helper = subprocess.run(arguments, cwd=ROOT, capture_output=True, text=True, timeout=35)
                with log.open("a") as stream:
                    stream.write(f"\n$ {subprocess.list2cmdline(list(map(str, arguments)))}\n"
                                 f"{helper.stdout}{helper.stderr}window helper exit {helper.returncode}\n")
                # The game can finish before the helper finds it. The renderer report
                # and the pointer witness below decide whether the take is complete.
                if helper.returncode not in (0, 4):
                    raise RuntimeError(f"{name} window activation helper failed, see {log}")
            code = player.wait(timeout=45)
            report_text = output.read_text()
            if code == 0:
                report = re.search(r"^adapter=[^\n]*?; presented=(\d+);", report_text, re.MULTILINE)
                if report is None or int(report[1]) < frame_budget:
                    raise RuntimeError(f"{name} window did not give a presentation witness, see {output}")
            else:
                # The window proof needs a real presentation and the input witness.
                # Other windows may cover this one before its diagnostic frame budget.
                report = re.search(
                    r"^thrum: (\d+) presented frames unavailable: presented=(\d+),[^\n]*"
                    r"occluded=(\d+),[^\n]*device_losses=0, configuration_error=false",
                    report_text, re.MULTILINE,
                )
                if report is None:
                    raise RuntimeError(f"{name} window failed, see {output}")
                wanted, presented, occluded = map(int, report.groups())
                if presented == 0 and occluded >= wanted:
                    with log.open("a") as stream:
                        stream.write(f"{name} presented no frames ({occluded} occluded callbacks).\n")
                    return False
                if not 0 < presented < wanted or occluded < wanted - presented:
                    raise RuntimeError(f"{name} window did not give a presentation witness, see {output}")
                with log.open("a") as stream:
                    stream.write(f"{name} presented {presented} frames before occlusion ({occluded} callbacks).\n")
        finally:
            if player.poll() is None:
                (os.kill if owned else os.killpg)(player.pid, signal.SIGTERM)
                player.wait(timeout=10)
    if name == "skylark":
        pointer = [line for line in witness.read_text().splitlines()
                   if line.startswith(("pointer ", "input "))]
        expected = ["pointer true", "input Tab", "pointer false", "input Tab", "pointer true"]
        if pointer[:len(expected)] != expected:
            with log.open("a") as stream:
                stream.write(f"skylark pointer sequence incomplete: {pointer}\n")
            return False
    return True


def browser(log, name, game, output, profile):
    environment = dict(cargo_environment(), CARGO_INCREMENTAL="0")
    launch_log = output / "launch.log"
    browser_args = []
    launch = ["cargo", "play", "--web"]
    if name == "skylark":
        assets, sheet, edited = edited_sheet(log, game, Path(profile))
        environment["THRUM_PROOF_ASSETS"] = str(assets)
        browser_args.extend([sheet, edited])
    if name == "named-scene":
        launch.extend(["--scene", 'Level(def: "foundry")'])
    with launch_log.open("w") as server_output:
        server = subprocess.Popen(launch, cwd=game, env=environment,
                                  stdout=server_output, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            deadline = time.monotonic() + 480
            while time.monotonic() < deadline and server.poll() is None:
                urls = [line.split("=", 1)[1] for line in launch_log.read_text().splitlines()
                        if line.startswith("THRUM_GAME_URL=http://127.0.0.1:")]
                if urls:
                    break
                time.sleep(1)
            else:
                raise RuntimeError(f"cargo play --web did not serve {name}, see {launch_log}")
            command(log, ["caffeinate", "-u", "-t", "3"], ROOT)
            staging = Path(profile) / "submitted"
            staging.mkdir()
            command(log, ["caffeinate", "-d", "-i", "node", "--no-concurrent-sparkplug", ROOT / "scripts/game_sdk_chrome.mjs",
                          urls[-1], staging, name, profile, *browser_args], ROOT)
            shutil.copytree(staging, output, dirs_exist_ok=True)
        finally:
            if server.poll() is None:
                os.killpg(server.pid, signal.SIGINT)
                server.wait(timeout=15)


def metal_take(log, name, game, mode, scratch):
    output = EVIDENCE / f"metal-{name}-{mode}"
    minimum = 120 if mode == "fixed" else 36
    transient = "incomplete submitted-output capture:" if mode == "realtime" else None
    for attempt in range(1 if mode == "fixed" else 3):
        with tempfile.TemporaryDirectory(prefix=f"capture-{name}-", dir=scratch) as path:
            work = Path(path)
            staging = work / "submitted"
            plan = work / "capture.json"
            args = ["cargo", "play", f"--capture-{mode}", staging, "--capture-plan", plan]
            environment = {}
            def tap(key):
                return [{"key": [key, True]}, {"key": [key, False]}]

            if name == "skylark":
                cues = {4: [{"key": ["D", True]}], 16: tap("Space"), 33: tap("Escape"),
                        46: tap("Escape"), 53: tap("Tab"), 64: tap("Tab"), 71: tap("R"),
                        90: [{"rewind": 22}], 99: tap("T"), 112: tap("M")}
            else:
                cues = {8: [{"key": ["D", True]}], 38: [{"key": ["D", False]}, {"key": ["A", True]}],
                        72: [{"key": ["A", False]}]}
            if name == "skylark" and mode == "fixed":
                assets, sheet, edited = edited_sheet(log, game, work)
                environment["THRUM_PROOF_ASSETS"] = str(assets)
                cues[16].append("discard")
                cues[24] = [{"edit": {"original": str(sheet), "replacement": str(edited),
                                      "asset": "roofs/roofs.png"}}]
            capture = {"cues": cues}
            if name == "skylark" and mode == "fixed":
                cues[96] = [{"key": ["D", False]}]
                cues[100] = [{"key": ["D", True]}]
                capture["skipped_fixed_intervals"] = {99: 2}
            plan.write_text(json.dumps(capture))
            if command(log, args, game, env=environment, transient=transient) is None:
                continue
            data = json.loads((staging / "frames.json").read_text())
            assert "Apple M3 Max" in data["device"]
            pictures = data["pictures"]
            if len(pictures) < minimum:
                with log.open("a") as stream:
                    stream.write(f"{name} {mode} take {attempt + 1} submitted {len(pictures)} pictures.\n")
                continue
            assert pictures[-1]["tick"] > pictures[0]["tick"]
            if name == "skylark" and mode == "fixed":
                assert pictures[0]["edited_pixels"] == 0
                assert any(row["edited_pixels"] > 64 for row in pictures)
                assert {("dusk",), ("roofs",)} == {tuple(row["tile_sheets"]) for row in data["world"]}
                dropped = data["dropped"]
                assert dropped["bursts"] == data["world"][17]["bursts"] == 1
                assert dropped["commit_tick"] not in {row["tick"] for row in pictures}
                assert data["world"][34]["pose"] == data["world"][45]["pose"]
                assert data["world"][49]["game_tick"] > data["world"][45]["game_tick"]
                before, cut = data["world"][98:100]
                assert cut["commit_tick"] - before["commit_tick"] == 3 and not cut["cut"]
                assert abs(cut["pose"][0] - before["pose"][0]) > 0.25
                assert camera_target_error(cut, pictures) < 0.0001, cut
                moving = data["world"][103]
                assert camera_target_error(moving, pictures) > 0.01, moving
                with log.open("a") as stream:
                    stream.write(f"Camera cut across ticks {before['commit_tick']}–{cut['commit_tick']}: "
                                 f"hero {before['pose']} to {cut['pose']}; camera {cut['camera']}; "
                                 f"ordinary damping resumed at tick {moving['commit_tick']}.\n")
            shutil.copytree(staging, output, dirs_exist_ok=True)
            return
    raise RuntimeError(f"No {name} {mode} take submitted {minimum} pictures. See {log}")


def camera_target_error(world, pictures):
    picture = next(row for row in pictures
                   if row["tick"] == world["commit_tick"] and row["timeline"] == world["timeline"])
    return max(abs(centre - (start + picture["alpha"] * (end - start)))
               for start, end, centre in zip(world["previous_pose"], world["pose"], world["camera"]))


def metal_pause_rewind(log, game, scratch):
    with tempfile.TemporaryDirectory(prefix="rewind-pause-", dir=scratch) as path:
        work = Path(path)
        staging = work / "submitted"
        plan = work / "capture.json"
        pause = [{"key": ["Escape", True]}, {"key": ["Escape", False]}]
        plan.write_text(json.dumps({"cues": {
            2: [{"key": ["D", True]}], 20: pause, 30: [{"rewind": 5}],
            52: pause, 58: pause, 60: [{"rewind": 1}], 74: pause,
            90: [{"key": ["D", False]}],
        }}))
        command(log, ["cargo", "play", "--capture-fixed", staging, "--capture-plan", plan], game)
        take = json.loads((staging / "frames.json").read_text())
        assert "Apple M3 Max" in take["device"]
        world = take["world"]
        before, restored = world[29:31]
        assert before["paused"] and not restored["paused"]
        assert restored["commit_tick"] == before["commit_tick"] - 5
        moved = world[31:36]
        assert next(row for row in moved if row["commit_tick"] > restored["commit_tick"])[
            "commit_tick"] == restored["commit_tick"] + 1
        assert moved[-1]["pose"][0] > restored["pose"][0]
        pictures = take["pictures"]
        assert any(p["timeline"] == 1 and p["tick"] == restored["commit_tick"] for p in pictures)
        assert any(p["timeline"] == 1 and p["tick"] == moved[-1]["commit_tick"] for p in pictures)

        playing, paused = world[59:61]
        assert not playing["paused"] and paused["paused"]
        assert paused["commit_tick"] == playing["commit_tick"] - 1
        assert all(
            row["paused"] and row["commit_tick"] == paused["commit_tick"]
            and row["pose"] == paused["pose"]
            for row in world[61:75]
        )
        resumed = world[75]
        assert not resumed["paused"] and resumed["commit_tick"] == paused["commit_tick"] + 1
        assert any(p["timeline"] == 2 and p["tick"] == paused["commit_tick"] for p in pictures)
        assert any(p["timeline"] == 2 and p["tick"] == resumed["commit_tick"] for p in pictures)
        output = EVIDENCE / "metal-skylark-pause-rewind"
        shutil.copytree(staging, output, dirs_exist_ok=True)
        shutil.copy2(plan, output / "capture.json")
        with log.open("a") as stream:
            stream.write(
                f"Pause rewind: {before['commit_tick']} paused to {restored['commit_tick']} playing "
                f"to {moved[-1]['commit_tick']} with held steering. "
                f"Reverse: {playing['commit_tick']} playing to {paused['commit_tick']} paused "
                f"until Escape, then {resumed['commit_tick']} playing. "
                "Both timelines have submitted pictures.\n"
            )


def play_2d(target):
    # This command bundles both games. Refuse before opening even the first
    # window if the later, necessarily attended, cursor-lock arm cannot run.
    if target == "mac-metal":
        require_attended_pointer()
    log = start_log(f"play-{target}.log", target=target)
    scratch = ROOT / "tmp" / "game-sdk-wp3"
    scratch.mkdir(parents=True, exist_ok=True)
    for name in ("rockfall", "skylark"):
        game = ROOT / "examples" / name
        if target == "chrome-webgpu":
            output = EVIDENCE / f"chrome-{name}"
            output.mkdir(exist_ok=True)
            with tempfile.TemporaryDirectory(prefix=f"chrome-{name}-", dir=scratch) as profile:
                browser(log, name, game, output, profile)
            if name == "skylark":
                scene = EVIDENCE / "chrome-foundry"
                scene.mkdir(exist_ok=True)
                with tempfile.TemporaryDirectory(prefix="chrome-foundry-", dir=scratch) as profile:
                    browser(log, "named-scene", game, scene, profile)
        elif target == "mac-metal":
            with tempfile.TemporaryDirectory(prefix=f"window-{name}-", dir=scratch) as work:
                window(log, name, game, Path(work))
            for mode in ("fixed", "realtime"):
                metal_take(log, name, game, mode, scratch)
            if name == "skylark":
                metal_pause_rewind(log, game, scratch)
                for label, size in [("wide", "864x360"), ("tall", "400x560")]:
                    command(log, ["cargo", "play", "--shot", EVIDENCE / f"metal-skylark-{label}.png",
                                  "--shot-size", size], game)
        else:
            raise ValueError(f"unknown target {target}")
    print(log.relative_to(ROOT))


if __name__ == "__main__":
    {"checked": checked_play, "catalog": check_catalog, "offscreen": offscreen, "play": play_2d,
     "appearance": sprite_appearance, "frame-guards": frame_guards,
     "allocations": allocation_comparison, "shape-shots": shape_shots}[sys.argv[1]](*sys.argv[2:])
