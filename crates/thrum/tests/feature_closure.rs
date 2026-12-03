use std::process::Command;

fn closure(features: &[&str]) -> String {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let resolved = Command::new(cargo)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "tree",
            "--locked",
            "--offline",
            "-p",
            "thrum",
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
