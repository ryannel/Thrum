//! The files behind the things a pixel or a person points at.
//!
//! The game knows an asset by its name. The file it was cooked from, and what that file calls each
//! part of a model, are known here, where the sources are.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde_json::{Value, json};
use thrum_cook::PartName;

/// A game's asset sources, and the parts of the models that were asked about.
pub(crate) struct Sources {
    game: PathBuf,
    models: HashMap<PathBuf, (Option<SystemTime>, Vec<PartName>)>,
}

impl Sources {
    pub(crate) fn new(game: &Path) -> Self {
        Self {
            game: game.to_path_buf(),
            models: HashMap::new(),
        }
    }

    /// Name the files in a message of the game, if it says what somebody pointed at.
    pub(crate) fn fill(&mut self, message: &mut Value) {
        for at in [
            "/result/identity",
            "/result/chosen",
            "/result/under_pointer",
            "/answer",
        ] {
            let Some(things) = message.pointer_mut(at) else {
                continue;
            };
            let Some(things) = things["things"].as_array_mut() else {
                continue;
            };
            for thing in things {
                self.name(thing);
            }
        }
    }

    fn name(&mut self, thing: &mut Value) {
        let Some(asset) = thing["asset"].as_str() else {
            return;
        };
        let Some(file) = self.file(asset) else {
            return;
        };
        thing["file"] = json!(file.to_string_lossy());
        let part = thing["part"]
            .as_u64()
            .and_then(|part| usize::try_from(part).ok());
        if let Some(part) = part.filter(|_| thing["kind"] == "model")
            && let Some(name) = self.parts(&file).get(part)
        {
            thing["mesh"] = json!(name.node.as_ref().or(name.mesh.as_ref()));
            thing["material"] = json!(name.material);
        }
    }

    /// The source of an asset, relative to the game: its own file, or the sheet it is a frame of.
    fn file(&self, asset: &str) -> Option<PathBuf> {
        let plain = |part: &str| !part.is_empty() && part != ".." && part != ".";
        if !asset.split('/').all(plain) {
            return None;
        }
        let mut name = Some(Path::new(asset));
        while let Some(at) = name.filter(|at| at.file_name().is_some()) {
            let within = Path::new("assets").join(at.parent()?);
            let mut found: Vec<PathBuf> = fs::read_dir(self.game.join(&within))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| within.join(entry.file_name()))
                .filter(|file| file.file_stem() == at.file_name())
                .collect();
            // A folder of frames gives way to a file, and a file to the one that sorts first.
            found.sort_unstable();
            found.sort_by_key(|file| self.game.join(file).is_dir());
            if let Some(file) = found.into_iter().next() {
                return Some(file);
            }
            name = at.parent();
        }
        None
    }

    fn parts(&mut self, file: &Path) -> &[PartName] {
        let path = self.game.join(file);
        let written = fs::metadata(&path).and_then(|file| file.modified()).ok();
        let known = self.models.entry(path.clone());
        let known = known.or_insert_with(|| (None, Vec::new()));
        if known.0.is_none() || known.0 != written {
            *known = (written, thrum_cook::sdk_parts(&path).unwrap_or_default());
        }
        &known.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thing_names_the_file_it_was_cooked_from_and_the_mesh_that_was_hit() {
        let root = thrum_test_support::Scratch::new("pointed");
        for folder in ["assets/animals", "assets/hero"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("assets/hero/idle.png"), "").unwrap();
        fs::write(root.join("assets/coins.png"), "").unwrap();
        fs::write(
            root.join("assets/animals/fox.gltf"),
            r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,1]}],
                "nodes":[{"name":"Body","mesh":0},{"name":"Tail","mesh":0}],
                "materials":[{"name":"Fur"},{"name":"Nose"}],
                "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0},
                                         {"attributes":{"POSITION":0},"material":1}]}],
                "buffers":[{"uri":"fox.bin","byteLength":36}],
                "bufferViews":[{"buffer":0,"byteLength":36}],
                "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                              "min":[0,0,0],"max":[1,1,1]}]}"#,
        )
        .unwrap();
        let mut sources = Sources::new(root.path());
        let mut message = json!({"result": {"identity": {"things": [
            {"kind": "model", "asset": "animals/fox", "part": 3},
            {"kind": "sprite", "asset": "hero/idle"},
            {"kind": "sprite", "asset": "coins/3"},
            {"kind": "sprite", "asset": "../secret"},
            {"kind": "sky"},
        ]}}});
        sources.fill(&mut message);
        let things = &message["result"]["identity"]["things"];
        assert_eq!(things[0]["file"], "assets/animals/fox.gltf");
        assert_eq!(things[0]["mesh"], "Tail");
        assert_eq!(things[0]["material"], "Nose");
        assert_eq!(things[1]["file"], "assets/hero/idle.png");
        assert_eq!(things[2]["file"], "assets/coins.png");
        assert!(things[3]["file"].is_null() && things[4]["file"].is_null());
    }
}
