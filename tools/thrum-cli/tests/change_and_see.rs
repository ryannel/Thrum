//! Exercise the installed command with the version guard's short-lived Cargo fixture.
//! The fixture records subprocesses and refuses at compile, so these assertions
//! include admission, locking, invalidation and errors without a nested game build.

mod split;
mod web;
use super::version_match::Scratch;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write as _},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};
struct Agent {
    game: Scratch,
    child: Child,
    stdout: BufReader<ChildStdout>,
}

impl Agent {
    fn new() -> Self {
        let game = Scratch::new(env!("CARGO_PKG_VERSION"), env!("THRUM_TOOL_REVISION"));
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bin");
        let mut child = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .arg("mcp")
            .current_dir(&game.0)
            .env("THRUM_FIXTURE", &game.0)
            .env("THRUM_COUNT_CARGO", "1")
            .env("THRUM_HOME", game.0.join("thrum-home"))
            .env("PATH", &bin)
            .env("RUSTC", bin.join("rustc"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("MCP process");
        let stdout = BufReader::new(child.stdout.take().expect("MCP stdout"));
        let mut agent = Self {
            game,
            child,
            stdout,
        };
        // Wait for the child to finish execve/startup before any test starts a
        // time-bounded peer thread against it.
        let ping = json!({"jsonrpc":"2.0","id":0,"method":"ping"});
        writeln!(agent.child.stdin.as_mut().expect("MCP stdin"), "{ping}").expect("write MCP ping");
        let mut line = String::new();
        agent.stdout.read_line(&mut line).expect("read MCP ping");
        let reply: Value = serde_json::from_str(&line).expect("JSON ping response");
        assert_eq!(reply["id"], 0, "unexpected ping reply: {reply}");
        agent
    }
    fn response(&mut self, tool: &str, args: &Value) -> Value {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":args}});
        writeln!(self.child.stdin.as_mut().expect("MCP stdin"), "{request}")
            .expect("write MCP request");
        let mut line = String::new();
        self.stdout.read_line(&mut line).expect("read MCP response");
        let mut reply: Value = serde_json::from_str(&line).expect("JSON response");
        reply["result"].take()
    }

    fn call(&mut self, tool: &str, args: &Value) -> Value {
        let reply = self.response(tool, args);
        let result = reply["structuredContent"].clone();
        assert!(
            !result.is_null() || tool == "check",
            "no structured response to {tool}: {reply}"
        );
        result
    }
    fn count(&self, subcommand: &str) -> usize {
        fs::read_to_string(self.game.0.join("commands"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.split_ascii_whitespace().next() == Some(subcommand))
            .count()
    }
}
impl Drop for Agent {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        drop(self.child.wait());
    }
}

#[test]
fn graph_is_reused_across_game_saves_and_revalidated_on_cargo_inputs() {
    if cfg!(windows) {
        return;
    }
    let mut agent = Agent::new();
    agent.call("check", &json!({}));
    assert_eq!(agent.count("metadata"), 1);
    for file in [
        "src/frame.rs",
        "assets/test.wgsl",
        "assets/content/port.ron",
        "assets/ship/icon.png",
    ] {
        fs::create_dir_all(agent.game.0.join(file).parent().expect("parent directory"))
            .expect("directory tree");
        fs::write(agent.game.0.join(file), b"an edit").expect("ordinary edit");
        agent.call("check", &json!({}));
        assert_eq!(agent.count("metadata"), 1, "{file}");
    }
    fs::create_dir_all(agent.game.0.join(".cargo")).expect("Cargo config");
    for (index, file) in [
        "Cargo.toml",
        "Cargo.lock",
        ".cargo/config.toml",
        ".cargo/config.toml",
    ]
    .iter()
    .enumerate()
    {
        fs::write(agent.game.0.join(file), format!("# edit {index}")).expect("graph edit");
        agent.call("check", &json!({}));
        assert_eq!(agent.count("metadata"), index + 2, "{file}");
    }
    fs::remove_file(agent.game.0.join(".cargo/config.toml")).expect("remove config");
    agent.call("check", &json!({}));
    assert_eq!(agent.count("metadata"), 6);
}

#[test]
fn shared_tokens_preserve_the_d1_bytes_and_ignore_only_layout_for_passes() {
    let profile = include_bytes!("../support/portable-profile.toml");
    let digest = |body: &str| {
        thrum_build_id::rules::fingerprint(
            profile,
            &std::collections::BTreeMap::from([("lib.rs".to_owned(), body)]),
        )
    };
    let game = thrum::Game::new("Bridge")
        .add(thrum::rules_module!(crate::rules))
        .scene(|_: &mut thrum::Scene| {});
    let current = include_str!("it.rs")
        .split_once("mod rules {")
        .expect("inline module")
        .1
        .split_once('}')
        .expect("module end")
        .0;
    let fingerprint = digest(current);
    assert_eq!(super::rules::PORT, 3);
    assert_eq!(game.__rules_digest(), Some(fingerprint.source.as_str()));
    assert_eq!(
        game.__rules_pass_digest(),
        Some(fingerprint.tokens.as_str())
    );
    let formatted = digest("/* harbour */ pub(crate) const PORT:u32=3;");
    assert_ne!(formatted.source, fingerprint.source);
    assert_eq!(formatted.tokens, fingerprint.tokens);
    assert_ne!(
        digest("pub(crate) const PORT:u32=4;").tokens,
        fingerprint.tokens
    );
    assert_ne!(
        digest("const NAME:&str=\"a b\";").tokens,
        digest("const NAME:&str=\"ab\";").tokens
    );
    assert_ne!(
        digest("fn speed(){a+=b}").tokens,
        digest("fn speed(){a+ =b}").tokens
    );
}

#[test]
fn a_receipt_covers_lifted_art_but_ordinary_frame_edits_and_rust_layout_skip_clippy() {
    if cfg!(windows) {
        return;
    }
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    fs::remove_file(dir.join("assets/ship/ship.sheet.ron")).expect("use a local art module");
    let save = |name: &str, text: &str| fs::write(dir.join(name), text).expect("save");
    save("src/art.rs", "pub const SEA:u32=3;");
    let ordinary = "#[derive(Clone, Debug, Default)] #[repr(C)] struct Ui; thrum::prefabs!{} ids!{} rules_module!{}";
    save(
        "src/lib.rs",
        &format!("mod rules {{ pub const X: u32=3; }} {ordinary}"),
    );
    agent.call("check", &json!({}));
    assert_eq!(agent.count("clippy"), 1);
    assert_eq!(agent.count("rustdoc"), 0);
    save(
        "src/lib.rs",
        &format!("{ordinary} fn draw() {{}} mod rules {{ /*layout*/pub const X:u32 = 3; }}"),
    );
    agent.call("check", &json!({}));
    assert_eq!(agent.count("clippy"), 1);
    assert_eq!(agent.count("rustdoc"), 0);
    save("src/art.rs", "pub const SEA:u32=4;");
    agent.call("check", &json!({}));
    assert_eq!(agent.count("clippy"), 2);
    save("src/lib.rs", "mod rules { pub const X: u32=4; }");
    agent.call("check", &json!({}));
    assert_eq!(agent.count("clippy"), 3);
    assert_eq!(
        agent.count("rustc"),
        4,
        "a full check always validates the game"
    );
    // A previous pass must not mask a syntax refusal.
    save("src/lib.rs", "mod rules { static mut SEA:u32=4; }");
    let refused = agent.call("check", &json!({}));
    assert_eq!(refused["success"], false);
    assert!(refused.to_string().contains("static"), "{refused}");
    assert_eq!(agent.count("clippy"), 3);
}

#[test]
fn arbitrary_root_expansion_is_checked_for_a_second_rules_module() {
    if cfg!(windows) {
        return;
    }
    let mut agent = Agent::new();
    let dir = &agent.game.0;
    fs::write(dir.join("src/lib.rs"), "mod rules {} make_more_rules!();").expect("macro");
    fs::create_dir(dir.join("target/doc")).expect("rustdoc output");
    fs::write(
        dir.join("target/doc/game.json"),
        json!({"root":0,"index":{
            "0":{"inner":{"module":{"items":[1,2]}}},
            "1":{"name":"rules","inner":{"module":{}}},
            "2":{"name":"rules","inner":{"module":{}}}
        }})
        .to_string(),
    )
    .expect("compiler expansion");
    let refused = agent.call("check", &json!({}));
    assert_eq!(agent.count("rustdoc"), 1, "{refused}");
    assert!(
        refused.to_string().contains("declare one rules module"),
        "{refused}"
    );
    assert_eq!(agent.count("rustc"), 0);
}

#[test]
fn shader_assets_use_the_sprite_sample_prelude_for_every_file_and_diagnose_source_locations() {
    let game = Scratch::new(env!("CARGO_PKG_VERSION"), env!("THRUM_TOOL_REVISION"));
    let assets = game.0.join("assets");
    let file = assets.join("effects/tint.wgsl");
    fs::create_dir_all(file.parent().expect("asset folder")).expect("effects");
    let valid = "fn shade_sprite(s: SpriteSample) -> vec4f { return vec4f(s.color.g,s.uv.y,s.world_xy.x,s.tint.a); }";
    fs::write(&file, valid).expect("save");
    let art = thrum_cli::asset_catalog(&assets).expect("catalog with a hook");
    assert!(
        art.contains(
            r#"pub const TINT: ::thrum::ShaderAsset = ::thrum::ShaderAsset::new("effects/tint");"#
        ),
        "{art}"
    );
    let other = assets.join("bad.wgsl");
    for (text, where_) in [
        (
            "fn shade_sprite(s: SpriteSample) -> vec4f {\n return s.;\n}",
            "bad.wgsl:2:11:",
        ),
        (
            "fn shade_sprite(s: SpriteSample) -> vec4f {\n return s.uv;\n}",
            "bad.wgsl:1:1:",
        ),
        (
            "fn shade_sprite(s: SpriteSample) -> vec2f { return s.uv; }",
            "bad.wgsl:1:1:",
        ),
        (
            "@group(0) @binding(0) var tex: texture_2d<f32>;\nfn shade_sprite(s:SpriteSample)->vec4f{return s.color;}",
            "bad.wgsl:",
        ),
        (
            "fn shade_sprite(s: SpriteSample) -> vec4f { return sprite_private(); }",
            "bad.wgsl:",
        ),
        (
            "fn paint(s: SpriteSample) -> vec4f {return s.color;}",
            "bad.wgsl:",
        ),
    ] {
        fs::write(&other, text).expect("save invalid hook");
        let refused = thrum_cli::asset_catalog(&assets).expect_err("invalid hook refused");
        assert!(
            refused.contains(where_) && refused.contains("T0617"),
            "{refused}"
        );
    }
    fs::write(&other, valid).expect("save valid hook");
    assert!(thrum_cli::asset_catalog(&assets).is_ok());
}

#[test]
fn check_refuses_invalid_shader_before_any_game_compile() {
    if cfg!(windows) {
        return;
    }
    let mut agent = Agent::new();
    fs::write(
        agent.game.0.join("assets/night.wgsl"),
        "fn shade_sprite(s: SpriteSample) -> vec4f {\n return s.;\n}",
    )
    .expect("save invalid hook");
    let refused = agent.call("check", &json!({}));
    assert_eq!(refused["error_code"], "T0617", "{refused}");
    assert_eq!(refused["line"], 2);
    assert_eq!(refused["column"], 11);
    assert!(
        refused.to_string().contains("T0617") && refused.to_string().contains("night.wgsl"),
        "{refused}"
    );
    assert_eq!(agent.count("rustc"), 0);
    assert_eq!(agent.count("clippy"), 0);
}

mod coast {
    use thrum::{__derive::IdDeclaration, prelude::*};

    #[derive(Content)]
    pub(super) struct Chart {
        pub(super) drift: i32,
        coast: Tilemap,
        other: Tilemap,
    }

    static SOUND: IdDeclaration = IdDeclaration::new::<Chart>("sound", "charts", "SOUND");
    pub(super) const CHART: Id<Chart> = Id::__declared(&SOUND);

    fn enter(charts: Content<'_, Chart>, mut level: LevelMut2d<'_>) {
        level.load(&charts.get(CHART).coast);
    }

    pub(super) fn packed(source: &'static str) -> Game {
        SOUND.register();
        Game::new("Starboard")
            .add(thrum::RulesModule::declared(
                module_path!(),
                module_path!(),
                Some("coast"),
                None,
                (None, Some(source), "starboard", None),
            ))
            .content::<Chart>("charts")
            .scene(|scene: &mut Scene| {
                scene.tiles(
                    Tileset::new("ship")
                        .tile_size(1)
                        .solid('#', Layer::new("shore")),
                );
                scene.on_enter(enter);
            })
    }

    pub(super) fn game(drift: i32, coast: &str, other: &str, size: i32) -> thrum::TestSetup {
        SOUND.register();
        Game::new("Starboard")
            .scene(move |scene: &mut Scene| {
                scene.tiles(
                    Tileset::new("ship")
                        .tile_size(size)
                        .solid('#', Layer::new("shore"))
                        .marks('@', Mark::new("bay")),
                );
                scene.on_enter(enter);
            })
            .test_setup()
            .with_content(
                "sound",
                Chart {
                    drift,
                    coast: Tilemap::from_rows([coast]),
                    other: Tilemap::from_rows([other]),
                },
            )
    }
}

#[test]
fn tuning_and_unloaded_maps_keep_the_image_but_a_loaded_solid_change_reenters() -> thrum::Result {
    use thrum::__library_load_scope as load;
    let (handoff, digest) = load(|| -> thrum::Result<_> {
        let mut current = coast::game(1, "#   ", "#   ", 1).start()?;
        current.step_ticks(18)?;
        Ok((current.__take_reload_handoff()?, current.digest()))
    })?;
    let (mut kept, installed, why, _, _) =
        load(|| coast::game(2, "# @ ", "##  ", 1).__start_for_reload(&handoff))?;
    assert!(installed, "{why:?}");
    assert_eq!(kept.committed_tick(), 18);
    assert_eq!(kept.digest(), digest);
    assert_eq!(kept.content(coast::CHART)?.drift, 2);
    kept.step()?;
    let handoff = kept.__take_reload_handoff()?;
    for (map, size) in [("# @#", 1), (" #@ ", 1), ("# @ ", 2)] {
        let (mut fresh, installed, why, _, _) =
            load(|| coast::game(2, map, "##  ", size).__start_for_reload(&handoff))?;
        assert!(!installed);
        let why = why.expect("map diagnostic");
        assert!(
            why.contains("coast") && why.contains("solid layout"),
            "{why}"
        );
        assert_eq!(fresh.committed_tick(), 0);
        fresh.step()?;
        assert_eq!(fresh.committed_tick(), 1);
    }
    Ok(())
}

#[test]
fn refused_chart_leaves_the_authority_available_for_a_corrected_record() -> thrum::Result {
    use thrum::__library_load_scope as load;
    const BASE: &str = r##"{"assets/content/charts/sound.ron":"Chart(drift: 1, coast: [\"#   \"], other: [\"    \"])"}"##;
    const BAD: &str = r##"{"assets/content/charts/sound.ron":"Chart(drift: \"broken\", coast: [\"#   \"], other: [\"    \"])"}"##;
    const EDIT: &str = r##"{"assets/content/charts/sound.ron":"Chart(drift: 2, coast: [\"#   \"], other: [\"    \"])"}"##;

    let mut live = load(|| coast::packed(BASE).test())?;
    live.step_ticks(18)?;
    let handoff = live.__take_reload_handoff()?;
    let digest = live.digest();
    let Err(why) = load(|| coast::packed(BAD).__start_for_reload(&handoff)) else {
        panic!("ill-typed tuning was installed")
    };
    assert_eq!(why.code(), "T0601");
    assert!(why.to_string().contains("charts/sound.ron"));
    assert_eq!(live.committed_tick(), 18);
    assert_eq!(live.digest(), digest);
    assert_eq!(live.content(coast::CHART)?.drift, 1);
    let (mut candidate, kept, reason, _, _) =
        load(|| coast::packed(EDIT).__start_for_reload(&handoff))?;
    assert!(kept, "{reason:?}");
    assert_eq!(candidate.committed_tick(), 18);
    assert_eq!(candidate.content(coast::CHART)?.drift, 2);
    candidate.start_recording()?;
    candidate.step()?;
    let recording = candidate.finish_recording().expect("new recording");
    let replay = load(|| coast::packed(EDIT).play_run(recording))?;
    assert_eq!(replay.committed_tick(), 19);
    assert_eq!(replay.digest(), candidate.digest());
    Ok(())
}

// The Cargo and rustc fixtures stand in for subprocesses. Run the actual
// admission, isolation, watcher and broker, with a CPU peer on the dev link.
// The device receipts exercise the real game host and submitted frames.
#[cfg(target_os = "macos")]
fn cpu_peer(base: &Path) -> std::thread::JoinHandle<()> {
    cpu_peer_with_limit(base, std::time::Duration::from_secs(8))
}

#[cfg(target_os = "macos")]
fn cpu_peer_with_limit(
    base: &Path,
    wait_limit: std::time::Duration,
) -> std::thread::JoinHandle<()> {
    use std::{
        net::TcpStream,
        thread,
        time::{Duration, Instant},
    };
    use thrum_asset::AssetStore;

    struct PeerGuard {
        base: std::path::PathBuf,
        connected: bool,
    }
    impl Drop for PeerGuard {
        fn drop(&mut self) {
            if !self.connected {
                drop(fs::write(self.base.join("peer-gone"), ""));
            }
        }
    }

    let base = base.to_owned();
    thread::spawn(move || {
        let mut guard = PeerGuard {
            base: base.clone(),
            connected: false,
        };
        let start = Instant::now();
        let address = loop {
            if let Ok(value) = fs::read_to_string(base.join("host-address"))
                && value.contains(':')
            {
                break value;
            }
            assert!(start.elapsed() < wait_limit, "the test host did not start");
            thread::sleep(Duration::from_millis(5));
        };
        let mut game =
            BufReader::new(TcpStream::connect(address.trim()).expect("connect CPU test host"));
        guard.connected = true;
        fs::write(base.join("peer-connected"), "").expect("mark CPU peer connected");
        let mut line = String::new();
        let mut visible = None;
        let mut recording = "start";
        let mut submission = 0;
        let mut tick = 19_u64;
        let mut shader_seen = false;
        let mut saves = 0;
        let store = AssetStore::new(base.join("target/sdk/game/store"));
        while game.read_line(&mut line).unwrap_or_default() > 0 {
            let message: Value = serde_json::from_str(&line).expect("dev request");
            let id = &message["id"];
            let result = match message["request"].as_str().expect("broker message") {
                "status" if base.join("refuse-status").is_file() => {
                    writeln!(
                        game.get_mut(),
                        "{}",
                        json!({"id":id,"error":"host unavailable"})
                    )
                    .expect("send status refusal");
                    line.clear();
                    continue;
                }
                "status" => {
                    let next = store
                        .read_head()
                        .expect("read published store")
                        .expect("published generation");
                    let head = visible.replace(next).unwrap_or(next);
                    json!({"digest":"00aa","paused":true,"assets":{"generation":head.generation,"manifest":head.manifest.to_string()},"recording":{"root":recording}})
                }
                "code_reload" => {
                    let proof = &message["pass"];
                    let path = base
                        .join("target/checked-rules/isolated")
                        .join(proof["proof"].as_str().expect("proof key"));
                    assert_eq!(
                        fs::read_to_string(path).expect("read isolated rules proof"),
                        proof["digest"]
                    );
                    let module = if base.join("logic/Cargo.toml").exists() {
                        "pilot_rules"
                    } else {
                        "crate::rules"
                    };
                    assert_eq!(proof["module"], module);
                    if base.join("bad-start").exists() {
                        writeln!(game.get_mut(),"{}",json!({"id":id,"tick":19,"error":"conflicting writes","error_code":"T0301"})).expect("send startup refusal");
                        line.clear();
                        continue;
                    }
                    recording = "image";
                    saves += 1;
                    json!({"kept_world":true})
                }
                // Each build of the game sails one knot faster than the last, once it has sailed.
                "world" => json!({"digest":((tick - 19) * (saves + 1)).to_string(),"entities":{},
                    "resources":{"game::Helm":{"at":19 + (tick - 19) * (saves + 1)}}}),
                "reload_content" => {
                    if fs::read_to_string(base.join("assets/content/tide.ron"))
                        .expect("read live tuning")
                        .contains("broken")
                    {
                        writeln!(
                            game.get_mut(),
                            "{}",
                            json!({"id":id,"tick":19,"error":"invalid tide","error_code":"T0601"})
                        )
                        .expect("send content refusal");
                        line.clear();
                        continue;
                    }
                    recording = "image";
                    json!({"kept_world":true})
                }
                "trace_recording" => json!({"fragment":"exported recording", "complete":true}),
                "trace_prepare" => {
                    tick = 18;
                    json!({"tick":tick})
                }
                "trace_commit" => {
                    tick = 19;
                    json!({"tick":tick,"shader_seen":shader_seen,"screen":{}})
                }
                "mark" => json!({"digest":"00aa","mark":"turn","limit":120}),
                "step" => {
                    tick += message["ticks"].as_u64().expect("step count");
                    Value::Null
                }
                "rewind" => {
                    assert_eq!(message["mark"], "turn");
                    tick = 19;
                    json!({"digest":"00aa"})
                }
                "resource" if message["name"] == "Helm" => json!({"at":tick}),
                "resource" => {
                    writeln!(
                        game.get_mut(),
                        "{}",
                        json!({"id":id,"tick":tick,"error":"unknown resource"})
                    )
                    .expect("send refused read");
                    line.clear();
                    continue;
                }
                "picture" => {
                    submission += 1;
                    let shade = if tick > 19 { saves * 60 } else { 0 };
                    fixture_picture(submission, tick, shade)
                }
                "reload_shader" => {
                    shader_seen = true;
                    assert!(
                        message["shaders"]["sea"]
                            .as_str()
                            .expect("WGSL source")
                            .contains(".bgra")
                    );
                    json!({"world":"kept"})
                }
                "reload_engine_shaders" => match fs::read_to_string(base.join("engine-shader")) {
                    Ok(file) => json!({"files":[file],"outcome":"1 pipelines made"}),
                    Err(_) => json!({}),
                },
                _ => panic!("{message}"),
            };
            writeln!(
                game.get_mut(),
                "{}",
                json!({"id":id,"tick":tick,"result":result})
            )
            .expect("send response");
            line.clear();
        }
    })
}

#[cfg(target_os = "macos")]
fn fixture_picture(submission: u64, tick: u64, shade: u64) -> Value {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let mut buffer = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(
        16,
        8,
        image::Rgba([u8::try_from(shade).expect("a shade"), 0, 0, 255]),
    )
    .write_to(&mut buffer, image::ImageFormat::Png)
    .expect("encode a small CPU fixture");
    json!({"submission":submission,"extent":[16,8],"newer_tick":tick,
        "fraction":1.0,"device_generation":1,"png":STANDARD.encode(buffer.into_inner())})
}

#[cfg(target_os = "macos")]
fn inspect_accepted(agent: &mut Agent, generation: u64, promoted_hook: bool) {
    let dir = agent.game.0.clone();
    let marker = dir.join("target/.thrum-tools");
    let tools = fs::read(&marker).expect("read live tools marker");
    let commands = fs::read(dir.join("commands")).expect("read launch commands");
    fs::remove_file(dir.join("host-address")).expect("retire the first address before the replay");
    drop(fs::remove_file(dir.join("peer-connected")));
    drop(fs::remove_file(dir.join("peer-gone")));
    let private = cpu_peer(&dir);
    let response = agent.call(
        "trace_input",
        &json!({"tick":19,"width":1,"height":1,"pictures":true}),
    );
    assert_eq!(
        response["result"]["screen"]["pixels"]["changed_pixels"], 0,
        "{response}"
    );
    assert_eq!(response["result"]["shader_seen"], promoted_hook);
    private.join().expect("join private replay peer");
    let accepted: Value =
        serde_json::from_slice(&fs::read(dir.join("host-content")).expect("private inputs"))
            .expect("private records");
    assert_eq!(accepted["assets/content/tide.ron"], "Tide(height:2)");
    let library = fs::read_to_string(dir.join("host-library")).expect("read selected library");
    assert!(
        library
            .trim()
            .ends_with(&format!("game-gen{generation}.dylib")),
        "{library}"
    );
    assert_eq!(fs::read(marker).expect("reread live tools marker"), tools);
    assert_eq!(
        fs::read(dir.join("commands")).expect("reread launch commands"),
        commands
    );
}

#[cfg(target_os = "macos")]
fn published_pixels(agent: &mut Agent) {
    // Reload immediately after the save, before the watcher necessarily saw
    // it. The CPU peer reports the old drawing for one more status request.
    let dir = agent.game.0.clone();
    let png = dir.join("assets/ship/ship.png");
    let store = thrum_asset::AssetStore::new(dir.join("target/sdk/game/store"));
    let before = store
        .read_head()
        .expect("read store")
        .expect("initial head");
    let original = fs::read(&png).expect("read original ship");
    let mut image = image::open(&png)
        .expect("decode original ship")
        .into_rgba8();
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let stage = dir.join("updated.png");
    image.save(&stage).expect("encode alternate ship");
    fs::rename(&stage, &png).expect("promote new source");
    let reload = |agent: &mut Agent| agent.call("reload", &json!({}));
    let shown = reload(agent);
    assert_eq!(shown["reloaded"], json!(["assets"]), "{shown}");
    assert_eq!(shown["compiled_units"], 0);
    // A saved shader of the engine joins what else was reloaded.
    let engine = dir.join("engine-shader");
    fs::write(&engine, "value.wgsl").expect("save an engine shader");
    let both = reload(agent);
    assert_eq!(
        both["engine_shaders"],
        json!({"files":["value.wgsl"],"outcome":"1 pipelines made"}),
        "{both}"
    );
    assert_eq!(both["reloaded"], json!(["engine_shaders"]), "{both}");
    fs::remove_file(engine).expect("forget the engine shader");
    let after = store.read_head().expect("read cook").expect("new head");
    assert!(after.generation > before.generation);
    assert_eq!(shown["assets"]["generation"], after.generation);
    assert_eq!(shown["assets"]["manifest"], after.manifest.to_string());
    fs::write(&png, b"broken").expect("save corrupt PNG");
    let failure = reload(agent);
    assert!(failure.get("error").is_some(), "{failure}");
    assert_eq!(
        store
            .read_head()
            .expect("read retained store")
            .expect("retained generation"),
        after
    );
    fs::write(&png, original).expect("restore ship");
    let restored = reload(agent);
    assert_eq!(restored["reloaded"], json!(["assets"]), "{restored}");
    assert!(
        restored["assets"]["generation"]
            .as_u64()
            .expect("drawn generation")
            > after.generation
    );
    assert_eq!(restored["compiled_units"], 0);
}

#[cfg(unix)]
pub(super) fn use_test_host(dir: &Path) {
    let save =
        |name: &str, text: &str| fs::write(dir.join(name), text).expect("write host fixture");
    save("use-test-host", "");
    let metadata = fs::read(dir.join("metadata.json")).expect("read Cargo fixture");
    let mut graph: Value = serde_json::from_slice(&metadata).expect("decode Cargo fixture");
    graph["packages"][0]["dependencies"] = json!([{"name":"thrum","kind":null}]);
    save("src/main.rs", "fn main() {}");
    graph["packages"][0]["targets"]
        .as_array_mut()
        .expect("targets in game fixture")
        .push(json!({"name":"game","kind":["bin"],"src_path":dir.join("src/main.rs")}));
    save("metadata.json", &format!("{graph}\n"));
}

#[cfg(target_os = "macos")]
#[test]
fn saved_trace_names_the_failed_build_even_without_cargo_output() {
    let mut agent = Agent::new();
    let dir = &agent.game.0;
    use_test_host(dir);
    fs::write(dir.join("silent-build"), "").unwrap();
    fs::write(dir.join("voyage.thrum-rec"), "").unwrap();
    let result = agent.call(
        "trace_input",
        &json!({"tick":1,"recording":"voyage.thrum-rec"}),
    );
    assert_eq!(agent.count("build"), 1, "{result}");
    assert_eq!(result["error_code"], "T0902", "{result}");
    let message = result["error"].as_str().expect("build diagnostic");
    assert!(
        message.contains("cargo build") && message.contains("51"),
        "{result}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn attach_waits_for_a_live_link_and_leaves_the_owner_running() {
    let mut observer = Agent::new();
    let timeout = observer.response("start", &json!({"target":"attach","wait_ms":1}));
    assert_eq!(timeout["isError"], true, "{timeout}");
    assert!(
        timeout["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("thrum run")
    );
    let invalid = observer.response("start", &json!({"target":"attach","wait_ms":120_001}));
    assert_eq!(invalid["isError"], true, "{invalid}");

    let mut owner = Agent::new();
    use_test_host(&owner.game.0);
    let peer = cpu_peer(&owner.game.0);
    let started = owner.call("start", &json!({"target":"offscreen"}));
    let marker = observer.game.0.join("target/.thrum-tools");
    let address = fs::read(owner.game.0.join("target/.thrum-tools")).unwrap();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(40));
        fs::write(marker, address).expect("publish the game address");
    });
    // A healthy endpoint is insufficient. A refused first status must
    // release the observer so one can attach to that same game again.
    let refuse = owner.game.0.join("refuse-status");
    fs::write(&refuse, "").unwrap();
    let failed = observer.response("start", &json!({"target":"attach","wait_ms":5000}));
    assert_eq!(failed["isError"], true, "{failed}");
    assert!(failed.to_string().contains("host unavailable"), "{failed}");
    fs::remove_file(refuse).unwrap();
    let attached = observer.call("start", &json!({"target":"attach","wait_ms":5000}));
    writer.join().unwrap();
    assert_eq!(attached["tools"], started["tools"]);
    assert_eq!(attached["status"]["tick"], 19);
    // This game belongs to another MCP client. There is no watcher and
    // attaching must not turn a wait into a build.
    let refused = observer.response("experiment", &json!({}));
    assert_eq!(refused["isError"], true);
    assert_eq!(owner.count("build"), 1);
    observer.call("stop", &json!({}));
    assert_eq!(owner.call("status", &json!({}))["tick"], 19);
    owner.call("stop", &json!({}));
    peer.join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn an_unconfirmed_load_cannot_make_a_revert_look_fresh() {
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    use_test_host(&dir);
    let peer = cpu_peer(&dir);
    let path = dir.join("src/lib.rs");
    let original = fs::read(&path).unwrap();
    agent.call("start", &json!({"target":"offscreen"}));
    // The part after the hyphen identifies a write, including a revert.
    // The first part identifies the source bytes.
    let compiled = || {
        let revision = fs::read_to_string(dir.join("compiled-source")).unwrap();
        revision.split_once('-').unwrap().0.to_owned()
    };
    let initial = compiled();

    // The host installs the new library, but the confirmation cannot
    // establish what is now drawn. Disk still has the new bytes.
    let refuse = dir.join("refuse-status");
    fs::write(&refuse, "").unwrap();
    fs::write(&path, "mod rules {}\nfn other_hud() {}").unwrap();
    let failed = agent.call("reload", &json!({}));
    assert_eq!(failed["error_code"], "reload-unconfirmed", "{failed}");
    assert_eq!(failed["unconfirmed"], true);
    assert_ne!(compiled(), initial);
    fs::remove_file(refuse).unwrap();

    // A new compiler error must not clear the need to check the load.
    fs::write(dir.join("broken-compile"), "").unwrap();
    let refused = agent.call("reload", &json!({}));
    assert_eq!(refused["unconfirmed"], true);
    assert!(
        refused.to_string().contains("unresolved value"),
        "{refused}"
    );
    fs::remove_file(dir.join("broken-compile")).unwrap();
    fs::write(&path, original).unwrap();
    let repair = agent.call("reload", &json!({}));
    assert_eq!(repair["compiled_units"], 1, "{repair}");
    assert_eq!(compiled(), initial);
    assert_eq!(agent.call("reload", &json!({}))["compiled_units"], 0);
    agent.call("stop", &json!({}));
    peer.join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn saved_code_uses_bytes_and_refuses_a_second_save_during_the_build() {
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    use_test_host(&dir);
    let path = dir.join("src/lib.rs");
    let compiled = || fs::read(dir.join("compiled-source")).expect("development input");
    fs::write(&path, "mod rules {}\nfn draw(){}").unwrap();
    let before = fs::metadata(&path).unwrap().modified().unwrap();
    let copy = |text| {
        fs::write(&path, text).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(before)
            .unwrap();
    };
    let peer = cpu_peer(&dir);
    agent.call("start", &json!({"target":"offscreen"}));
    let original = compiled();
    copy("mod rules {}\nfn view(){}");
    let saved = agent.call("reload", &json!({}));
    assert_eq!(saved["compiled_units"], 1, "{saved}");
    assert_ne!(original, compiled());
    assert_eq!(saved["rules_clippy_runs"], 0);
    fs::write(&path, "mod rules {}\nfn view(){}").unwrap();
    assert_eq!(agent.call("reload", &json!({}))["compiled_units"], 0);
    assert_eq!(agent.count("build"), 2);

    let paint = "mod rules {}\nfn paint(){}";
    copy(paint);
    let second = dir.join("second-save");
    fs::write(&second, "mod rules {}\nfn draw(){}").unwrap();
    let refusal = agent.call("reload", &json!({}));
    assert!(
        refusal["error"].as_str().unwrap().contains("files changed"),
        "{refusal}"
    );
    assert_eq!(agent.call("status", &json!({}))["tick"], 19);
    // Cargo could have read draw under the key for paint. Returning to
    // paint with the old timestamp must not reuse that artifact.
    let interrupted = compiled();
    fs::remove_file(&second).unwrap();
    copy(paint);
    assert_eq!(agent.call("reload", &json!({}))["compiled_units"], 1);
    assert_ne!(compiled(), interrupted);
    // Even identical bytes at both observations do not prove which
    // file the compiler read between two overlapping saves.
    let draw = "mod rules {}\nfn draw(){}";
    copy(draw);
    fs::write(&second, draw).unwrap();
    let refused = agent.call("reload", &json!({}));
    assert!(
        refused["error"].as_str().unwrap().contains("files changed"),
        "{refused}"
    );
    fs::remove_file(second).unwrap();
    assert_eq!(agent.call("reload", &json!({}))["compiled_units"], 1);
    assert_ne!(compiled(), original);
    copy(draw);
    assert_eq!(agent.call("reload", &json!({}))["compiled_units"], 0);
    agent.call("stop", &json!({}));
    peer.join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn native_start_checks_the_library_before_publishing_a_receipt_or_starting_the_game() {
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    use_test_host(&dir);
    fs::write(dir.join("bad-start"), "").unwrap();
    let reply = agent.response("start", &json!({"target":"offscreen"}));
    assert_eq!(reply["isError"], true, "{reply}");
    assert!(
        reply["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("startup conflict"),
        "{reply}"
    );
    let candidate: Value =
        serde_json::from_slice(&fs::read(dir.join("preflight")).unwrap()).unwrap();
    let receipts = dir.join("target/checked-rules");
    let key = candidate["proof"].as_str().unwrap();
    let digest = candidate["digest"].as_str().unwrap();
    assert_eq!(
        fs::read_to_string(receipts.join("isolated").join(key)).unwrap(),
        digest
    );
    assert!(!receipts.join(digest).exists());
    assert!(!dir.join("host-address").exists());
    assert_eq!(agent.count("build"), 1);
    assert_eq!(agent.count("rustc"), 0);

    // The same admission rule applies before the first library opens.
    // A copy and undo can leave the same bytes at both observations.
    fs::copy(dir.join("src/lib.rs"), dir.join("second-save")).unwrap();
    let racing = agent.response("start", &json!({"target":"offscreen"}));
    assert_eq!(racing["isError"], true, "{racing}");
    assert!(
        racing["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("files changed"),
        "{racing}"
    );
    assert!(!receipts.join(digest).exists());
    assert!(!dir.join("host-address").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn experiment_rewinds_after_a_refused_read_and_keeps_the_pinned_comparison() {
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    use_test_host(&dir);
    let peer = cpu_peer(&dir);
    agent.call("start", &json!({"target":"offscreen"}));
    let plan = json!({"frames":[0,3],"label":"stock","read":{"resource":"Helm"},"pin":true});
    let before = agent.call("experiment", &plan);
    assert_eq!(before["samples"][1]["state"]["at"], 22, "{before}");
    let failed = agent.call(
        "experiment",
        &json!({"frames":[2],"read":{"resource":"missing"}}),
    );
    assert_eq!(failed["error"], "unknown resource", "{failed}");
    assert_eq!(agent.call("status", &json!({}))["tick"], 19);
    fs::write(dir.join("broken-compile"), "").unwrap();
    fs::write(
        dir.join("src/lib.rs"),
        "mod rules {}\nfn draw(){unknown();}",
    )
    .unwrap();
    let bad = agent.response("experiment", &json!({}));
    assert_eq!(bad["isError"], true);
    assert_eq!(bad["structuredContent"]["running"]["tick"], 19, "{bad}");
    assert_eq!(bad["content"][1]["type"], "image");
    fs::remove_file(dir.join("broken-compile")).unwrap();
    fs::write(dir.join("src/lib.rs"), "mod rules {}\nfn draw(){}").unwrap();
    let fixed = agent.response("experiment", &json!({"pairs":true}));
    assert_eq!(fixed["isError"], false, "{fixed}");
    // `pairs` returns every picture whole, though the one at offset 0 is the same.
    assert_eq!(fixed["content"].as_array().unwrap().len(), 5);
    let report = &fixed["structuredContent"];
    assert_eq!(report["comparison"]["label"], "stock");
    assert_eq!(report["samples"][1]["state"]["at"], 22);
    assert_eq!(report["reload"]["compiled_units"], 1);
    assert_eq!(agent.call("status", &json!({}))["tick"], 19);
    agent.call("stop", &json!({}));
    peer.join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn one_experiment_after_a_save_shows_before_and_after_and_names_the_difference() {
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    use_test_host(&dir);
    let peer = cpu_peer(&dir);
    agent.call("start", &json!({"target":"offscreen"}));
    let save = |text: &str| fs::write(dir.join("src/lib.rs"), text).unwrap();
    save("mod rules {}\nfn draw(){faster();}");
    let turn = agent.response("experiment", &json!({"frames":[0,3]}));
    let told = &turn["structuredContent"];
    assert_eq!(told["comparison"]["label"], "before this save", "{told}");
    assert_eq!(told["reload"]["reloaded"], json!(["code"]));
    assert!(told["reload"].get("adapter").is_none());
    assert_eq!(told["samples"][0]["picture"]["changed"], 0);
    assert_eq!(told["samples"][0]["world"], json!([]));
    let sailed = &told["samples"][1];
    assert_eq!(sailed["picture"], json!({"changed":1.0,"box":[0,0,16,8]}));
    let faster = json!([{"what":"Helm.at","before":22,"after":25}]);
    assert_eq!(sailed["world"], faster);
    // The picture at 0, then how the changed part was at 3, then how all of it is.
    let images = turn["content"].as_array().unwrap();
    assert_eq!(
        (images.len(), &sailed["previous_image"], &sailed["image"]),
        (4, &json!(1), &json!(2))
    );

    // A second save is compared with the last result, whose first picture the client has.
    save("mod rules {}\nfn draw(){faster(2);}");
    let turn = agent.response("experiment", &json!({}));
    let told = &turn["structuredContent"];
    assert!(told["samples"][0].get("image").is_none(), "{told}");
    assert_eq!(told["samples"][1]["world"][0]["before"], 25);
    assert_eq!(turn["content"].as_array().unwrap().len(), 3);

    // Nothing saved: the answer says so, and costs no picture.
    let turn = agent.response("experiment", &json!({}));
    assert!(turn["structuredContent"]["next"].is_string(), "{turn}");
    assert_eq!(turn["content"].as_array().unwrap().len(), 1);
    agent.call("stop", &json!({}));
    peer.join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn warm_pipeline_compiles_only_code_and_refuses_without_disconnecting() {
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    let save = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    use_test_host(&dir);
    fs::create_dir(dir.join("assets/content")).unwrap();
    save("assets/content/tide.ron", "Tide(height:1)");
    save(
        "assets/sea.wgsl",
        "fn shade_sprite(s:SpriteSample)->vec4f{return s.color;}",
    );
    let peer = cpu_peer(&dir);
    let start = agent.call("start", &json!({"target":"offscreen"}));
    assert_eq!(start["status"]["tick"], 19, "{start}");
    let initial_checks = agent.count("clippy");
    let initial_builds = agent.count("build");
    let initial_probes = agent.count("rustc");
    assert_eq!((initial_checks, initial_builds, initial_probes), (1, 1, 0));
    let candidate: Value =
        serde_json::from_slice(&fs::read(dir.join("preflight")).unwrap()).unwrap();
    let digest = candidate["digest"].as_str().unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("target/checked-rules").join(digest))
            .unwrap()
            .trim(),
        digest
    );
    let reload = |agent: &mut Agent| agent.call("reload", &json!({}));
    let alive = |agent: &mut Agent| {
        let state = agent.call("status", &json!({}));
        assert_eq!(state["tick"], 19, "{state}");
        assert_eq!(state["result"]["digest"], "00aa");
    };
    published_pixels(&mut agent);
    alive(&mut agent);
    save("assets/content/tide.ron", "Tide(height:2)");
    let data = reload(&mut agent);
    assert_eq!(data["reloaded"], json!(["content"]), "{data}");
    assert_eq!(data["compiled_units"], 0);
    save("assets/content/tide.ron", "broken");
    assert_eq!(reload(&mut agent)["error_code"], "T0601");
    inspect_accepted(&mut agent, 1, false);
    alive(&mut agent);
    save("assets/content/tide.ron", "Tide(height:2)");
    save(
        "assets/sea.wgsl",
        "fn shade_sprite(s:SpriteSample)->vec4f{return s.color.bgra;}",
    );
    let hook = reload(&mut agent);
    assert_eq!(hook["reloaded"], json!(["shaders"]), "{hook}");
    assert_eq!(hook["compiled_units"], 0);
    save(
        "assets/sea.wgsl",
        "fn shade_sprite(s:SpriteSample)->vec4f{\nreturn ??;}",
    );
    let bad = reload(&mut agent);
    assert_eq!(bad["error_code"], "T0617", "{bad}");
    assert_eq!(bad["line"], 2);
    assert!(bad["column"].as_u64().unwrap() > 0);
    assert!(bad["file"].as_str().unwrap().ends_with("sea.wgsl"));
    inspect_accepted(&mut agent, 1, true);
    alive(&mut agent);
    save(
        "assets/sea.wgsl",
        "fn shade_sprite(s:SpriteSample)->vec4f{return s.color.bgra;}",
    );
    assert_eq!(agent.count("build"), initial_builds);
    save("src/lib.rs", "mod rules {}\nfn draw(){}");
    let frame = reload(&mut agent);
    assert_eq!(frame["world"], "kept", "{frame}");
    assert_eq!(frame["compiled_units"], 1);
    assert_eq!(frame["rules_clippy_runs"], 0);
    assert_eq!(agent.count("clippy"), initial_checks);
    save(
        "src/lib.rs",
        "mod rules {pub const SPEED:u32=4;}\nfn draw(){}",
    );
    let rule = reload(&mut agent);
    assert_eq!(rule["compiled_units"], 1, "{rule}");
    assert_eq!(rule["rules_clippy_runs"], 1);
    assert_eq!(agent.count("clippy"), initial_checks + 1);
    save("broken-compile", "");
    save(
        "src/lib.rs",
        "mod rules {pub const SPEED:u32=4;}\nfn draw(){unknown();}",
    );
    assert!(reload(&mut agent).get("error").is_some());
    alive(&mut agent);
    fs::remove_file(dir.join("broken-compile")).unwrap();
    save("bad-start", "");
    save(
        "src/lib.rs",
        "mod rules {pub const SPEED:u32=4;}\nfn draw(){duplicate();}",
    );
    assert_eq!(reload(&mut agent)["error_code"], "T0301");
    // gen2 was the frame function and gen3 was the rule. Neither
    // the compile error nor the rejected candidate replaced gen3.
    inspect_accepted(&mut agent, 3, false);
    alive(&mut agent);
    assert_eq!(agent.count("metadata"), 1);
    assert_eq!(agent.count("rustc"), initial_probes);
    assert_eq!(agent.count("build"), initial_builds + 4);
    agent.call("stop", &json!({}));
    peer.join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn start_fails_promptly_when_the_cpu_peer_exits_before_the_host_launches() {
    let mut agent = Agent::new();
    let dir = agent.game.0.clone();
    use_test_host(&dir);
    // Reproduce the logged order of events deterministically: the CPU peer's
    // host-address wait expires before `start` launches `test-host`. Without
    // notifying `test-host` that its peer is gone, `test-host` sleeps for
    // 120 s and `AgentGame::wait_for_link` blocks past the 10 s / 30 s limit.
    let peer = cpu_peer_with_limit(&dir, std::time::Duration::ZERO);
    let panic = peer
        .join()
        .expect_err("peer with zero wait must panic before host launch");
    let panic_text = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or_default();
    assert!(
        panic_text.contains("the test host did not start"),
        "unexpected peer panic: {panic_text}"
    );
    let reply = agent.response("start", &json!({"target":"offscreen"}));
    assert_eq!(reply["isError"], true, "{reply}");
    assert!(
        reply["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("game exited before attaching"),
        "{reply}"
    );
}
