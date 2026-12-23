//! `thrum-cook release-folder` as a scene's owner runs it: from a folder of their own, with no
//! checkout beside it. No browser is involved.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};

/// A project outside this repository: a bound scene, a small store and a description.
struct Project {
    root: PathBuf,
}

impl Project {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "thrum-release-folder-{name}-{}",
            std::process::id()
        ));
        drop(std::fs::remove_dir_all(&root));
        let project = Self { root };
        for (path, bytes) in [
            ("bound/scene.js", "export default 1;"),
            ("bound/scene_bg.wasm", "\0asm first"),
            ("bound/worker.js", "postMessage(1);"),
            ("bound/snippets/dep-1/inline0.js", "export const a = 1;"),
            ("bound/index.html", "the developer's page"),
            ("page/poster.jpg", "poster"),
            ("page/film.mp4", "film"),
            ("page/words.html", "<p>Words</p>"),
            ("page/words.js", "export default () => {};"),
            ("data/plants.bin", "plants"),
            ("data/cells/a.bin", "cell a"),
            ("data/unlisted.bin", "not in the description"),
        ] {
            project.write(path, bytes);
        }
        project.describe(&description());
        project.paint([200, 60, 40]);
        project
    }

    fn write(&self, path: &str, bytes: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().expect("a parent folder")).expect("a parent folder");
        std::fs::write(path, bytes).expect("the project's files");
    }

    fn describe(&self, description: &Value) {
        self.write("page/release.json", &description.to_string());
    }

    /// Cook the one texture in every profile, in `colour`.
    fn paint(&self, colour: [u8; 3]) {
        let source = self.root.join("source");
        std::fs::create_dir_all(source.join("textures")).expect("the project's files");
        demo::write_checker_png(&source.join("textures/checker.png"), 16, colour)
            .expect("the project's files");
        let mut cooker = Cooker::open(CookConfig {
            source,
            store: self.root.join("store"),
            profiles: Profile::ALL.to_vec(),
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("the cooker");
        assert_eq!(cooker.cook_all().expect("cooked").failed, Vec::new());
    }

    fn run(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_thrum-cook"))
            .args([
                "release-folder",
                "page/release.json",
                "bound",
                "out",
                "--store",
                "store",
            ])
            .current_dir(&self.root)
            .output()
            .expect("the command")
    }

    /// Every file of a release folder that was made, by path.
    fn release(&self) -> BTreeMap<String, Vec<u8>> {
        let output = self.run();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut files = BTreeMap::new();
        collect(&self.root.join("out"), "", &mut files);
        files
    }

    /// The reason the command gives for making nothing.
    fn refusal(&self) -> String {
        let output = self.run();
        assert!(!output.status.success(), "the command made a folder");
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.root));
    }
}

fn collect(root: &Path, inside: &str, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(root.join(inside)).expect("the project's files") {
        let entry = entry.expect("the project's files");
        let name = entry.file_name().into_string().expect("a file name");
        let path = if inside.is_empty() {
            name
        } else {
            format!("{inside}/{name}")
        };
        if entry.path().is_dir() {
            collect(root, &path, files);
        } else {
            files.insert(
                path,
                std::fs::read(entry.path()).expect("the project's files"),
            );
        }
    }
}

fn description() -> Value {
    json!({
        "title": "Stones </script> & \"sky\"",
        "poster": "poster.jpg",
        "film": "film.mp4",
        "launch": {"mirror": "calm"},
        "scripts": ["worker.js"],
        "data": {"folder": "../data", "start": ["plants.bin"], "later": ["cells/a.bin"]},
        "quality": {"control": "water.quality", "recommended": "high"},
        "words": {"html": "words.html", "script": "words.js"},
    })
}

/// What `index.html` carries for the page's script.
fn page(files: &BTreeMap<String, Vec<u8>>) -> Value {
    let index = std::str::from_utf8(&files["index.html"]).expect("the page's JSON");
    let (_, rest) = index
        .split_once(r#"<script id="release" type="application/json">"#)
        .expect("the page's JSON");
    serde_json::from_str(rest.split_once("</script>").expect("the page's JSON").0)
        .expect("the page's JSON")
}

fn sizes(files: &BTreeMap<String, Vec<u8>>, list: &str) -> BTreeMap<String, u64> {
    let named = page(files)["sizes"]
        .as_str()
        .expect("the page's JSON")
        .to_owned();
    let sizes: Value = serde_json::from_slice(&files[&named]).expect("the page's JSON");
    serde_json::from_value(sizes[list].clone()).expect("the page's JSON")
}

/// Names whose content differs between two folders under one address, and names only in the second.
fn changed(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> (Vec<String>, Vec<String>) {
    let same_name = after
        .iter()
        .filter(|(name, bytes)| before.get(*name).is_some_and(|old| old != *bytes));
    let new = after.keys().filter(|name| !before.contains_key(*name));
    (
        same_name.map(|(name, _)| name.clone()).collect(),
        new.cloned().collect(),
    )
}

#[test]
fn holds_the_products_the_client_asks_for_and_lists_every_file_the_scene_can_fetch() {
    let project = Project::new("holds");
    let files = project.release();

    let store = AssetStore::new(project.root.join("store"));
    let head = store.read_head().unwrap().unwrap();
    let manifest = store.load_manifest(&head).unwrap();
    let profiles: BTreeSet<_> = manifest
        .entries()
        .map(|entry| entry.profile.name())
        .collect();
    assert!(profiles.len() > 1, "the store holds only {profiles:?}");
    let portable = manifest
        .resolve("textures/checker", &[Profile::Portable])
        .unwrap()
        .product;
    let products: BTreeSet<_> = files
        .keys()
        .filter_map(|name| name.strip_prefix("store/cas/"))
        .collect();
    let (portable, manifest) = (portable.to_hex(), head.manifest.to_hex());
    assert_eq!(
        products,
        BTreeSet::from([portable.as_str(), manifest.as_str()])
    );

    let page = page(&files);
    assert_eq!(page["title"], "Stones </script> & \"sky\"");
    assert_eq!(page["launch"], json!({"mirror": "calm"}));
    assert_eq!(
        page["quality"],
        json!({"control": "water.quality", "recommended": "high"})
    );
    let (start, later) = (sizes(&files, "start"), sizes(&files, "later"));
    for (name, size) in start.iter().chain(&later) {
        assert_eq!(files[name].len() as u64, *size, "{name}");
    }
    let scene = page["entry"]
        .as_str()
        .unwrap()
        .strip_suffix("scene.js")
        .unwrap();
    let data = page["files"].as_str().unwrap();
    let expected = BTreeSet::from([
        format!("{scene}scene.js"),
        format!("{scene}scene_bg.wasm"),
        format!("{scene}worker.js"),
        format!("{scene}snippets/dep-1/inline0.js"),
        format!("{data}plants.bin"),
        page["store"].as_str().unwrap().to_owned(),
        format!("store/cas/{portable}"),
        format!("store/cas/{manifest}"),
    ]);
    assert_eq!(start.into_keys().collect::<BTreeSet<_>>(), expected);
    assert_eq!(
        later.into_keys().collect::<Vec<_>>(),
        [format!("{data}cells/a.bin")]
    );

    // Everything else in the folder is the page's own.
    let own: Vec<_> = files
        .keys()
        .filter(|name| {
            !expected.contains(*name)
                && !name.starts_with("page/")
                && !name.ends_with("cells/a.bin")
        })
        .map(|name| name.replace(scene, ""))
        .collect();
    assert_eq!(
        own,
        [
            "index.html",
            "host-page.js",
            "page.js",
            "release.js",
            "thrum-controls.js"
        ]
    );
    assert!(
        !files
            .values()
            .any(|bytes| bytes.starts_with(b"not in the description"))
    );
}

#[test]
fn a_changed_file_gets_a_new_address_and_only_the_index_changes_in_place() {
    let project = Project::new("changed");
    let first = project.release();
    assert_eq!(changed(&first, &project.release()), (vec![], vec![]));
    let index = vec!["index.html".to_owned()];

    project.paint([20, 90, 160]);
    let painted = project.release();
    let (in_place, new) = changed(&first, &painted);
    assert_eq!(in_place, index);
    // The product, the manifest and the record that name it, and the size list.
    assert_eq!(
        new.iter()
            .filter(|name| name.starts_with("store/cas/"))
            .count(),
        2,
        "{new:?}"
    );
    assert_eq!(
        new.iter()
            .filter(|name| name.starts_with("store/head-"))
            .count(),
        1,
        "{new:?}"
    );
    assert_eq!(
        new.iter().filter(|name| name.starts_with("page/")).count(),
        1,
        "{new:?}"
    );
    assert_eq!(new.len(), 4, "{new:?}");

    project.write("data/cells/a.bin", "cell b");
    let filled = project.release();
    let (in_place, new) = changed(&painted, &filled);
    assert_eq!(in_place, index);
    assert!(
        new.iter()
            .all(|name| name.starts_with("data/") || name.starts_with("page/")),
        "{new:?}"
    );
    assert_eq!(new.len(), 3, "{new:?}");

    project.write("bound/scene_bg.wasm", "\0asm other");
    let built = project.release();
    let (in_place, new) = changed(&filled, &built);
    assert_eq!(in_place, index);
    assert!(
        new.iter().any(|name| name.ends_with("/scene_bg.wasm")),
        "{new:?}"
    );
    assert!(
        new.iter()
            .all(|name| name.starts_with("scene/") || name.starts_with("page/")),
        "{new:?}"
    );
}

#[test]
fn a_missing_file_is_refused_by_name_and_the_earlier_folder_stays() {
    let project = Project::new("missing");
    let first = project.release();
    for (path, what) in [
        ("page/poster.jpg", "poster"),
        ("page/film.mp4", "film"),
        ("data/plants.bin", "data file"),
        ("data/cells/a.bin", "data file"),
        ("bound/scene_bg.wasm", "Wasm"),
    ] {
        let kept = std::fs::read(project.root.join(path)).unwrap();
        std::fs::remove_file(project.root.join(path)).unwrap();
        let reason = project.refusal();
        let name = path.rsplit('/').next().unwrap();
        assert!(reason.contains(what) && reason.contains(name), "{reason}");
        std::fs::write(project.root.join(path), kept).unwrap();
    }
    assert_eq!(changed(&first, &project.release()), (vec![], vec![]));
}

#[test]
fn a_name_outside_its_folder_and_a_folder_of_someone_elses_are_refused() {
    let project = Project::new("refused");
    let mut outside = description();
    outside["data"]["later"] = json!(["../page/poster.jpg"]);
    project.describe(&outside);
    assert!(project.refusal().contains("../page/poster.jpg"));

    let mut taken = description();
    taken["scripts"] = json!(["release.js"]);
    project.write("bound/release.js", "export {};");
    project.describe(&taken);
    assert!(project.refusal().contains("release.js"));

    project.describe(&description());
    project.write("out/notes.txt", "mine");
    assert!(project.refusal().contains("not a release folder"));
    assert!(project.root.join("out/notes.txt").exists());

    std::fs::remove_file(project.root.join("out/notes.txt")).expect("the project's files");
    project.release();
    project.release();
    project.write("out/CNAME", "stones.test");
    assert!(project.refusal().contains("out/CNAME"));
    assert!(project.root.join("out/CNAME").exists());
}
