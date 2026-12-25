use std::path::Path;

use serde_json::{Value, json};

use super::{Assets, chosen, launch_options, scenes};

fn package(root: &Path, folder: &str, dependencies: &[&str], programs: &[&str]) -> Value {
    crate::fs::create_dir_all(root.join(folder)).unwrap();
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
    let mut window = package(&root, "window", &["thrum-app"], &["window"]);
    window["metadata"] = json!({"thrum": {"window-only": true}});
    let packages = [
        window,
        package(&root, "sea", &["thrum-app"], &["sea"]),
        package(&root, "game", &["thrum-app", sdk], &["game"]),
        package(&root, "bare", &["thrum-app"], &["bare"]),
        package(&root, "two", &["thrum-app"], &["one", "two"]),
        package(&root, "other", &["serde"], &["other"]),
    ];
    for folder in ["sea", "game", "two", "other", "window"] {
        crate::fs::create_dir_all(root.join(folder).join("assets")).unwrap();
    }
    let metadata = json!({
        "workspace_root": root, "target_directory": root.join("target"), "packages": packages,
    });
    let found = scenes(&metadata).unwrap();
    crate::fs::remove_dir_all(&root).unwrap();
    let names: Vec<_> = found.iter().map(|scene| scene.name.as_str()).collect();
    assert_eq!(names, ["sea", "window"]);
    assert_eq!(found[0].path(), "sea");
    assert_eq!(found[0].listed()["window_only"], false);
    assert_eq!(found[1].listed()["window_only"], true);
    let environment = crate::ProcessEnvironment::from_vars(std::iter::empty());
    let refused = found[1].start(None, &environment).err().unwrap();
    assert!(
        refused.to_string().contains("./dev scene window"),
        "{refused}"
    );
}

#[test]
fn a_workspace_opens_the_scene_of_a_folder_and_names_the_nearest() {
    let root = std::env::temp_dir().join(format!("thrum-scene-choice-{}", std::process::id()));
    crate::fs::create_dir_all(&root).unwrap();
    crate::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = [\"*\"]\n").unwrap();
    for (folder, dependency) in [
        ("tide", "thrum-app"),
        ("hills", "thrum-app"),
        ("duel", "thrum-engine"),
    ] {
        let folder_path = root.join(folder);
        crate::fs::create_dir_all(folder_path.join("src")).unwrap();
        crate::fs::create_dir_all(folder_path.join("assets")).unwrap();
        crate::fs::write(folder_path.join("src/main.rs"), "fn main() {}\n").unwrap();
        let manifest =
            format!("[package]\nname = \"{folder}-scene\"\n[dependencies]\n{dependency} = \"1\"\n");
        crate::fs::write(folder_path.join("Cargo.toml"), manifest).unwrap();
    }
    let named = chosen(&root, Some("tide")).unwrap().unwrap();
    let here = chosen(&root.join("hills"), None).unwrap().unwrap();
    let game = chosen(&root.join("duel"), None).unwrap();
    let wrong = chosen(&root, Some("tied")).unwrap_err();
    crate::fs::remove_dir_all(&root).unwrap();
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
        (json!({"THRUM_WATER_WALK": "a\0b"}), "cannot"),
        (json!({"THRUM_A=B": "a"}), "cannot"),
    ] {
        let refused = launch_options(Some(&options)).unwrap_err().to_string();
        assert!(refused.contains(reason), "{refused}");
    }
}

#[test]
fn saves_are_cooked_when_asked_for_and_two_tools_share_a_store() {
    let root = std::env::temp_dir().join(format!("thrum-scene-store-{}", std::process::id()));
    let (scene, output) = (root.join("scene"), root.join("output"));
    crate::fs::create_dir_all(scene.join("assets")).unwrap();
    let mesh = scene.join("assets/pot.gltf");
    let starter =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/starter/assets/meshes");
    for buffer in ["rock.bin", "lamp-glass.bin"] {
        crate::fs::copy(starter.join(buffer), scene.join("assets").join(buffer)).unwrap();
    }
    let good = crate::fs::read(starter.join("rock.gltf")).unwrap();
    crate::fs::write(&mesh, &good).unwrap();

    let mut one = Assets::cook(&scene, &output).unwrap();
    let mut two = Assets::cook(&scene, &output).unwrap();
    let first = one.generation().unwrap();
    assert_eq!(two.generation(), Some(first), "the same sources");

    crate::fs::copy(starter.join("lamp-glass.gltf"), &mesh).unwrap();
    assert_eq!(one.take_saves().unwrap(), [""; 0]);
    let second = one.generation().unwrap();
    assert!(second > first, "cooked before the picture is asked for");
    assert_eq!(two.take_saves().unwrap(), [""; 0]);
    assert_eq!(two.generation(), Some(second));

    crate::fs::write(&mesh, "{").unwrap();
    let refused = one.take_saves().unwrap();
    assert!(refused[0].contains("pot"), "{refused:?}");
    assert_eq!(one.take_saves().unwrap(), refused, "it stands");
    assert_eq!(one.generation(), Some(second), "the last good mesh stays");
    crate::fs::write(&mesh, &good).unwrap();
    assert_eq!(one.take_saves().unwrap(), [""; 0]);
    crate::fs::remove_dir_all(&root).unwrap();
}
