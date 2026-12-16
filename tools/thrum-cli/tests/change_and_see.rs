//! Exercise the installed command with the version guard's short-lived Cargo fixture.
//! The fixture records subprocesses and refuses at compile, so these assertions
//! include admission, locking, invalidation and errors without a nested game build.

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
            .env("PATH", &bin)
            .env("RUSTC", bin.join("rustc"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("MCP process");
        let stdout = BufReader::new(child.stdout.take().expect("MCP stdout"));
        Self {
            game,
            child,
            stdout,
        }
    }
    fn call(&mut self, tool: &str, args: &Value) -> Value {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":args}});
        writeln!(self.child.stdin.as_mut().expect("MCP stdin"), "{request}")
            .expect("write MCP request");
        let mut line = String::new();
        self.stdout.read_line(&mut line).expect("read MCP response");
        let reply: Value = serde_json::from_str(&line).expect("JSON response");
        reply["result"]["structuredContent"].clone()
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
    assert_eq!(agent.count("tree"), 1);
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
    assert_eq!(refused["reason"], "startup-refused", "{refused}");
    assert_eq!(refused["line"], 2);
    assert_eq!(refused["column"], 11);
    assert!(
        refused.to_string().contains("T0617") && refused.to_string().contains("night.wgsl"),
        "{refused}"
    );
    assert_eq!(agent.count("rustc"), 0);
    assert_eq!(agent.count("clippy"), 0);
}
