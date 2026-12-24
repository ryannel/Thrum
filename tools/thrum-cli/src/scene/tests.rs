use std::path::Path;

use serde_json::{Value, json};

use super::{chosen, launch_options, scenes};

fn package(root: &Path, folder: &str, dependencies: &[&str], programs: &[&str]) -> Value {
    std::fs::create_dir_all(root.join(folder)).unwrap();
    json!({
        "name": folder.replace('/', "-"),
        "manifest_path": root.join(folder).join("Cargo.toml"),
        "dependencies": dependencies
            .iter()
            .map(|name| json!({"name": name, "kind": null}))
            .collect::<Vec<_>>(),
        "targets": programs
            .iter()
            .map(|name| json!({"name": name, "kind": ["bin"]}))
            .collect::<Vec<_>>(),
    })
}

#[test]
fn a_scene_uses_the_shell_without_the_sdk_and_has_one_program_and_assets() {
    let root = std::env::temp_dir().join(format!("thrum-scenes-{}", std::process::id()));
    let sdk = crate::source::SDK;
    let packages = [
        package(&root, "sea", &["thrum-app"], &["sea"]),
        package(&root, "game", &["thrum-app", sdk], &["game"]),
        package(&root, "bare", &["thrum-app"], &["bare"]),
        package(&root, "two", &["thrum-app"], &["one", "two"]),
        package(&root, "other", &["serde"], &["other"]),
    ];
    for folder in ["sea", "game", "two", "other"] {
        std::fs::create_dir_all(root.join(folder).join("assets")).unwrap();
    }
    let metadata = json!({
        "workspace_root": root, "target_directory": root.join("target"), "packages": packages,
    });
    let found = scenes(&metadata).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    let names: Vec<_> = found.iter().map(|scene| scene.name.as_str()).collect();
    assert_eq!(names, ["sea"]);
    assert_eq!(found[0].path(), "sea");
}

#[test]
fn a_workspace_opens_the_scene_of_a_folder_and_names_the_nearest() {
    let root = std::env::temp_dir().join(format!("thrum-scene-choice-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = [\"*\"]\n").unwrap();
    for (folder, dependency) in [
        ("tide", "thrum-app"),
        ("hills", "thrum-app"),
        ("duel", "thrum-engine"),
    ] {
        let folder_path = root.join(folder);
        std::fs::create_dir_all(folder_path.join("src")).unwrap();
        std::fs::create_dir_all(folder_path.join("assets")).unwrap();
        std::fs::write(folder_path.join("src/main.rs"), "fn main() {}\n").unwrap();
        let manifest =
            format!("[package]\nname = \"{folder}-scene\"\n[dependencies]\n{dependency} = \"1\"\n");
        std::fs::write(folder_path.join("Cargo.toml"), manifest).unwrap();
    }
    let named = chosen(&root, Some("tide")).unwrap().unwrap();
    let here = chosen(&root.join("hills"), None).unwrap().unwrap();
    let game = chosen(&root.join("duel"), None).unwrap();
    let wrong = chosen(&root, Some("tied")).unwrap_err();
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(named.name, "tide-scene");
    assert_eq!(here.path(), "hills");
    assert!(game.is_none(), "a game made with the SDK is not a scene");
    let told = crate::refusal::document(&*wrong);
    assert_eq!(told["error_code"], "unknown-name");
    assert_eq!(told["nearest"][0], "tide", "{told}");
}

#[test]
fn launch_options_are_the_scenes_own_variables() {
    let options = json!({"THRUM_WATER_WALK": "front", "THRUM_WATER_SEED": 7});
    let mut read = launch_options(Some(&options)).unwrap();
    read.sort();
    assert_eq!(
        read,
        [
            ("THRUM_WATER_SEED".to_owned(), "7".to_owned()),
            ("THRUM_WATER_WALK".to_owned(), "front".to_owned()),
        ]
    );
    for (options, reason) in [
        (json!({"PATH": "/tmp"}), "start with THRUM_"),
        (json!({"THRUM_DEV_LINK": "127.0.0.1:1"}), "set by this tool"),
        (json!({"THRUM_WATER_WALK": [1]}), "text or a number"),
    ] {
        let refused = launch_options(Some(&options)).unwrap_err().to_string();
        assert!(refused.contains(reason), "{refused}");
    }
}
