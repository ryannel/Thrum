//! A game's models in the catalog: each glTF file with the box it fills at rest, its clips, and
//! how fast its gaits go.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::Diagnostic;
use crate::{CookError, document::guarded, material::Model};

pub(crate) fn has_model_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("glb") || extension.eq_ignore_ascii_case("gltf")
        })
}

pub(crate) fn is_model(path: &Path) -> bool {
    has_model_extension(path) && !crate::face::is_source(path)
}

/// The catalog records, or the first mistake found.
pub(super) fn records(
    root: &Path,
    mut paths: Vec<PathBuf>,
) -> Result<Result<Vec<Value>, Diagnostic>, Box<dyn std::error::Error>> {
    paths.sort_unstable();
    let mut models = BTreeMap::<String, PathBuf>::new();
    for path in paths {
        let name = crate::level::stem(&path)
            .strip_prefix(root)?
            .to_str()
            .ok_or("non-UTF-8 asset path")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        if let Some(other) = models.insert(name.clone(), path.clone()) {
            return Ok(Err(mistake(
                &path,
                format!(
                    "model {name:?} has two files, {} and {}",
                    other.display(),
                    path.display()
                ),
                "Delete or rename one of them",
            )));
        }
    }
    let mut records = Vec::with_capacity(models.len());
    for (name, path) in models {
        match record(root, &name, &path) {
            Ok((record, model)) => {
                records.push(record);
                records.extend(level_models(&model));
            }
            Err(CookError::Io(error)) => return Err(error.into()),
            Err(error) => {
                if let CookError::Figure {
                    file,
                    place: [line, column],
                    reason,
                    remedy,
                } = error
                {
                    return Ok(Err(Diagnostic {
                        code: "T0625",
                        file: file.display().to_string(),
                        line,
                        column,
                        message: reason,
                        suggested_fix: Some(remedy),
                    }));
                }
                let (told, fix) = match &error {
                    CookError::MeshImport { source, .. } => (source.to_string(), EXPORT),
                    CookError::Unreadable { reason, remedy } => (reason.clone(), *remedy),
                    error => (error.to_string(), EXPORT),
                };
                return Ok(Err(mistake(
                    &path,
                    format!("model {name:?} cannot be read: {told}"),
                    fix,
                )));
            }
        }
    }
    Ok(Ok(records))
}

const EXPORT: &str = "Export it again as a .glb with triangles and no mesh compression";

fn mistake(path: &Path, message: String, fix: &str) -> Diagnostic {
    Diagnostic {
        code: "T0619",
        file: path.display().to_string(),
        line: 1,
        column: 1,
        message,
        suggested_fix: Some(fix.into()),
    }
}

/// What a running game knows of one model or level.
#[derive(Debug)]
pub struct ListedModel {
    /// What its program names of it, for which it is compiled again.
    pub program: String,
    /// One number for what its rules read from `src/art.world`, which it takes as it runs.
    pub world: u64,
    /// The files beside its own that it is read from.
    pub files: Vec<PathBuf>,
}

/// What a running game knows of one model or level.
pub(crate) fn listed(
    root: &Path,
    path: &Path,
) -> Result<Option<ListedModel>, std::path::StripPrefixError> {
    let name = crate::level::stem(path);
    let name = name.strip_prefix(root)?.to_string_lossy().into_owned();
    let Ok((mut record, model)) = record(root, &name, path) else {
        return Ok(None);
    };
    if let Some(outline) = &model.level {
        // Which models it draws is part of the program. Where they stand, and what its marks are
        // called, a running game reads again.
        record = json!({
            "level": outline.level.name,
            "models": level_models(&model).collect::<Vec<_>>(),
        });
    }
    let Ok(world) = guarded(|| crate::scenery::world(root, path)) else {
        return Ok(None);
    };
    let mut files: Vec<_> = model.buffers.iter().map(|path| root.join(path)).collect();
    // A model may come to be told how it walks.
    let told = crate::figure::file::path(path);
    if !files.contains(&told) {
        files.push(told);
    }
    Ok(Some(ListedModel {
        program: record.to_string(),
        world,
        files,
    }))
}

/// The records of the models that a level draws. They have no constants, and a picture finds them
/// like any other model.
fn level_models(model: &Model) -> impl Iterator<Item = Value> + '_ {
    let level = model.level.iter().map(|outline| &outline.level);
    level.flat_map(|level| {
        let drawn = level.models.iter().filter(|model| model.drawn);
        drawn.map(|model| {
            json!({
                "model": model.name,
                "low": model.low.map(short),
                "high": model.high.map(short),
                "clips": [],
                "level": level.name,
            })
        })
    })
}

/// A level's record: what the program names of it.
fn level_record(level: &thrum_scenery::Level) -> Value {
    use thrum_scenery::Kind;
    let named = |wanted: fn(&Kind) -> bool| {
        let things = level.things.iter().filter(|thing| wanted(&thing.kind));
        let names = things.map(|thing| crate::solid::plain(&thing.name));
        names.collect::<std::collections::BTreeSet<_>>()
    };
    json!({
        "level": level.name,
        "marks": named(|kind| matches!(kind, Kind::Mark)),
        "cameras": named(|kind| matches!(kind, Kind::Camera { .. })),
    })
}

fn record(root: &Path, name: &str, path: &Path) -> Result<(Value, Model), CookError> {
    let bytes = crate::fs::read(path)?;
    if crate::level::is_level(path) {
        let own = path.strip_prefix(root).unwrap_or(path);
        let model = guarded(|| Model::read(root, own, &bytes))?;
        let level = model.level.as_ref().expect("a level");
        return Ok((level_record(&level.level), model));
    }
    let (model, size, gaits, cloths) = guarded(|| {
        let model = Model::read(root, path.strip_prefix(root).unwrap_or(path), &bytes)?;
        let size = crate::mesh::measure(path, &model)?;
        let gaits = crate::rig::gaits(path, &model)?;
        let cloths = crate::rig::found_cloths(path, &model)?;
        Ok((model, size, gaits, cloths))
    })?;
    let clips: Vec<Value> = model
        .clips
        .iter()
        .zip(size.seconds)
        .map(|(clip, seconds)| {
            let mut record = json!({"name": clip.name, "seconds": short(seconds)});
            if let Some(pace) = gaits.as_ref().and_then(|gaits| gaits.pace(&clip.name)) {
                record["pace"] = json!(short(pace));
            }
            record
        })
        .collect();
    let mut record = json!({
        "model": name,
        "low": size.low.map(short),
        "high": size.high.map(short),
        "clips": clips,
    });
    if let Some(gaits) = gaits {
        let set = &gaits.set;
        let socket = |own: &thrum_asset::animation::SocketRecord| {
            json!({
                "name": own.name(),
                "at": own.stands.map(short),
                "turn": own.stands_turn.map(short),
            })
        };
        if !set.sockets.is_empty() {
            record["sockets"] = set.sockets.iter().map(socket).collect();
        }
        if !set.stances.is_empty() {
            record["stances"] = set.stances.iter().map(|own| json!(own.name())).collect();
        }
        if !set.limbs.is_empty() {
            let limb = |own: &thrum_asset::animation::LimbRecord| {
                let (kind, above) = (f64::from(own.kind), f64::from(own.above));
                let ends = own.from.into_iter().chain(own.to);
                let sizes = ends.chain([own.radius]).map(short);
                json!([kind, above].into_iter().chain(sizes).collect::<Vec<_>>())
            };
            record["limbs"] = set.limbs.iter().map(limb).collect();
        }
        if let Some(reason) = gaits.missing {
            record["no_figure"] = json!(reason);
        }
    }
    if !cloths.is_empty() {
        let cloth = |cloth: &crate::ClothFound| {
            let mut record = json!({
                "name": cloth.name,
                "held_by": cloth.held_by,
                "points": cloth.points,
                "fabric": cloth.fabric,
            });
            if let Some(why) = &cloth.left {
                record["left"] = json!(why);
            }
            record
        };
        record["cloths"] = cloths.iter().map(cloth).collect();
    }
    Ok((record, model))
}

/// A length or time to a tenth of a millimetre or millisecond, as short as it can be written.
fn short(value: f32) -> f64 {
    let rounded = (f64::from(value) * 10_000.0).round() / 10_000.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::{Keys, ModelWriter, Node, Part};

    #[test]
    fn a_model_is_listed_with_its_box_and_clips_and_a_broken_one_is_named() {
        let root = thrum_test_support::Scratch::new("sdk-model");
        std::fs::create_dir(root.join("props")).expect("folder");
        let mut lift = ModelWriter::default();
        let deck = lift.node(Node::new("deck", None, [1.0, 0.5, 0.0]));
        lift.part(Part::cuboid([0.0; 3], [1.0, 0.1, 0.5]), None);
        let climb = Keys::Move(vec![[1.0, 0.5, 0.0], [1.0, 3.0, 0.0]]);
        lift.animate("Climb", deck, &[0.0, 1.25], climb);
        let path = root.join("props/lift.glb");
        lift.write_glb(&path).expect("write");
        let listed = records(root.path(), vec![path.clone()])
            .expect("readable")
            .expect("valid");
        assert_eq!(
            listed,
            [json!({
                "model": "props/lift", "low": [0.0, 0.4, -0.5], "high": [2.0, 0.6, 0.5],
                "clips": [{"name": "Climb", "seconds": 1.25}],
            })]
        );

        let twin = root.join("props/lift.gltf");
        let twice = records(root.path(), vec![path, twin]).expect("readable");
        assert!(twice.expect_err("two files").message.contains("two files"));
        let broken = root.join("broken.glb");
        std::fs::write(&broken, b"glTF").expect("write");
        let refused = records(root.path(), vec![broken]).expect("readable");
        let refused = refused.expect_err("broken").to_string();
        assert!(refused.contains("broken.glb:1:1: T0619"), "{refused}");
    }

    #[test]
    fn a_model_that_cannot_be_read_is_named_with_the_file_that_is_missing() {
        let root = thrum_test_support::Scratch::new("sdk-model-unread");
        let gone = root.join("gone.glb");
        let read = records(root.path(), vec![gone.clone()]).expect_err("no such file");
        let told = format!("could not read {}: ", gone.display());
        assert!(read.to_string().starts_with(&told), "{read}");
        let asked = crate::sdk_figure(root.path(), &gone).expect_err("no such file");
        assert!(asked.to_string().contains(&told), "{asked}");
        // The file beside it, and not the model that is there.
        let mut lift = ModelWriter::default();
        lift.node(Node::new("deck", None, [0.0; 3]));
        lift.part(Part::cuboid([0.0; 3], [1.0, 0.1, 0.5]), None);
        lift.write_gltf(root.path(), "lift").expect("write");
        std::fs::remove_file(root.join("lift.bin")).expect("its buffer");
        let refused = records(root.path(), vec![root.join("lift.gltf")]).expect("readable");
        let refused = refused.expect_err("no buffer").to_string();
        for part in ["lift.gltf:1:1: T0619", "could not read ", "lift.bin: "] {
            assert!(refused.contains(part), "{part:?} is not in: {refused}");
        }
    }

    /// Files that the `gltf` crate parses, and whose readers it would stop.
    #[test]
    fn a_file_that_breaks_its_format_is_refused_by_name_and_not_by_a_panic() {
        let root = thrum_test_support::Scratch::new("sdk-model-unsound");
        let mut lift = ModelWriter::default();
        let deck = lift.node(Node::new("deck", None, [0.0; 3]));
        lift.part(Part::cuboid([0.0; 3], [1.0, 0.1, 0.5]), None);
        let climb = Keys::Move(vec![[0.0; 3], [0.0, 3.0, 0.0]]);
        lift.animate("Climb", deck, &[0.0, 1.25], climb);
        lift.write_gltf(root.path(), "lift").expect("write");
        let path = root.join("lift.gltf");
        let whole: Value =
            serde_json::from_slice(&std::fs::read(&path).expect("read")).expect("JSON");
        let read = |edit: fn(&mut Value)| {
            let mut file = whole.clone();
            edit(&mut file);
            std::fs::write(&path, file.to_string()).expect("write");
            let listed = listed(root.path(), &path).expect("inside the root");
            let records = records(root.path(), vec![path.clone()]).expect("readable");
            assert_eq!(listed.is_some(), records.is_ok());
            records.map_err(|refused| refused.to_string())
        };
        let refused = read(|file| {
            file["animations"][0]["channels"][0]["target"]["node"] = json!(99);
        });
        let refused = refused.expect_err("no such node");
        assert!(refused.contains("lift.gltf:1:1: T0619"), "{refused}");
        assert!(refused.contains("clip 'Climb' moves node 99"), "{refused}");
        assert!(refused.contains("not of one export"), "{refused}");
        let refused = read(|file| file["accessors"][0]["count"] = json!(0));
        let refused = refused.expect_err("an empty accessor");
        assert!(refused.contains("T0619"), "{refused}");
        // A channel of an unknown kind leaves a model that stands still.
        let still = read(|file| {
            file["animations"][0]["channels"][0]["target"]["path"] = json!("pointer");
        });
        assert_eq!(still.expect("a model")[0]["clips"], json!([]));
    }
}
