use std::process::Command;

fn closure(features: &[&str]) -> String {
    // Nextest resolves shared queries before starting any case. Match
    // every flag, including the target, projection and feature set. Plain
    // cargo test and new queries still use Cargo directly.
    if let Some(path) = std::env::var_os("THRUM_SDK_FEATURE_TREES") {
        let data = std::fs::read(path).expect("read SDK dependency queries");
        let queries: Vec<(Vec<String>, String)> =
            serde_json::from_slice(&data).expect("parse SDK dependency queries");
        if let Some((_, tree)) = queries
            .into_iter()
            .find(|(args, _)| args.as_slice() == features)
        {
            return tree;
        }
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let resolved = Command::new(cargo)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "tree",
            "--locked",
            "--offline",
            "-p",
            env!("CARGO_PKG_NAME"),
            "--edges",
            "normal",
            "--prefix",
            "none",
        ])
        .args(features)
        .output()
        .expect("resolve the SDK feature closure");
    assert!(
        resolved.status.success(),
        "{}",
        String::from_utf8_lossy(&resolved.stderr)
    );
    String::from_utf8(resolved.stdout).expect("Cargo tree is UTF-8")
}

#[test]
fn the_three_feature_sets_admit_only_their_own_runtime_dependencies() {
    for (flags, renderer, interface) in [
        (&["--no-default-features"][..], false, false),
        (
            &["--no-default-features", "--features", "play"][..],
            cfg!(target_os = "macos"),
            false,
        ),
        (
            &[][..],
            cfg!(target_os = "macos"),
            cfg!(target_os = "macos"),
        ),
    ] {
        let tree = closure(flags);
        println!("{flags:?}\n{tree}");
        assert_eq!(
            tree.lines().any(|entry| entry.starts_with("thrum-render ")),
            renderer,
            "{tree}"
        );
        assert_eq!(
            tree.lines().any(|entry| entry.starts_with("thrum-ui ")),
            interface,
            "{tree}"
        );
    }
}

fn packages(tree: &str) -> std::collections::BTreeSet<&str> {
    tree.lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

#[test]
fn the_dev_feature_adds_only_what_the_tools_speak_and_a_shared_browser_clock() {
    // A page that draws sends its pictures to the tools as PNG. A Mac's game films itself, so it holds
    // these without the tools. Every game holds the PNG format itself, which a painted map is in.
    let drawing_page = [
        "byteorder-lite",
        "image",
        "moxcms",
        "num-traits",
        "pxfm",
        "thrum-link",
    ];
    // The link is shared with engine scenes. A page plays no trials, so only a native build talks
    // to `thrum playtest`. The link maps the file that says what a native program was at when it died,
    // as a game that draws maps its assets.
    let native = &["thrum-link", "thrum-playtest"][..];
    let headless = &["memmap2", "thrum-link", "thrum-playtest"][..];
    for (mode, native, page) in [
        (&[][..], native, &drawing_page[..]),
        (
            &["--no-default-features"][..],
            headless,
            &["thrum-link"][..],
        ),
    ] {
        for (target, added) in [
            ("aarch64-apple-darwin", native),
            ("wasm32-unknown-unknown", page),
        ] {
            let mut args = vec!["--target", target];
            args.extend_from_slice(mode);
            let plain = closure(&args);
            args.extend(["--features", "dev"]);
            let dev = closure(&args);
            println!("{args:?}\nwithout dev:\n{plain}\nwith dev:\n{dev}");
            let (plain, dev) = (packages(&plain), packages(&dev));
            let more: Vec<_> = dev.symmetric_difference(&plain).copied().collect();
            assert_eq!(more, added, "what dev adds on {target}");
        }
    }

    // The browser clock is already transitive through thrum-core. The headless
    // SDK itself only names it directly when profiling is compiled in.
    let mut args = vec![
        "--target",
        "wasm32-unknown-unknown",
        "--no-default-features",
        "--depth",
        "1",
    ];
    assert!(!packages(&closure(&args)).contains("web-time"));
    args.extend(["--features", "dev"]);
    assert!(packages(&closure(&args)).contains("web-time"));
}

#[test]
fn multiplayer_is_opt_in_and_does_not_require_a_renderer() {
    for target in ["aarch64-apple-darwin", "wasm32-unknown-unknown"] {
        let default = closure(&["--target", target]);
        for absent in ["thrum-network", "thrum-transport"] {
            assert!(!packages(&default).contains(absent), "{default}");
        }

        let host = closure(&[
            "--target",
            target,
            "--no-default-features",
            "--features",
            "multiplayer",
        ]);
        let packages = packages(&host);
        for present in ["thrum-network", "thrum-transport"] {
            assert!(packages.contains(present), "{host}");
        }
        for absent in ["thrum-app", "thrum-render", "wgpu", "winit"] {
            assert!(!packages.contains(absent), "{host}");
        }
    }
}

#[test]
fn a_game_without_default_features_has_no_pad_dependency() {
    for target in ["aarch64-apple-darwin", "wasm32-unknown-unknown"] {
        // Each line names a package and the features it is built with.
        let features = |mode: &[&str]| {
            let mut args = vec!["--target", target, "--format", "{p} features={f}"];
            args.extend_from_slice(mode);
            closure(&args)
        };
        let headless = features(&["--no-default-features"]);
        let packages = packages(&headless);
        for absent in ["thrum-app", "objc2", "gilrs"] {
            assert!(!packages.contains(absent), "{target}: {headless}");
        }
        assert!(!headless.contains("gamepad"), "{target}: {headless}");
        let played = features(&["--no-default-features", "--features", "play"]);
        let shell = played
            .lines()
            .find(|line| line.starts_with("thrum-app "))
            .unwrap_or_default();
        assert!(shell.contains("gamepad"), "{target}: {played}");
    }
}

#[test]
fn sound_is_on_by_default_and_a_game_without_it_links_no_audio_crate() {
    for target in [
        "aarch64-apple-darwin",
        "aarch64-apple-ios",
        "wasm32-unknown-unknown",
    ] {
        let default = closure(&["--target", target]);
        println!("{target} default:\n{default}");
        assert!(
            packages(&default).contains("thrum-audio"),
            "the default sound feature links AUDIO on {target}"
        );
        // Every other feature on, sound off: any smaller set without sound links no more.
        let args = [
            "--target",
            target,
            "--no-default-features",
            "--features",
            "play,ui,multiplayer,dev",
        ];
        let silent = closure(&args);
        let audio: Vec<&str> = packages(&silent)
            .into_iter()
            .filter(|name| name.contains("audio"))
            .collect();
        assert!(audio.is_empty(), "{args:?} links {audio:?}\n{silent}");
    }
}
