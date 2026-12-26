//! `thrum inspect <model> --clip <name> --time <seconds> --out <folder>`: a model at one moment,
//! written as numbers.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use thrum_cook::pose::{Moment, Pose, PoseError, pose};

use crate::{Result, fs, refusal::Refusal, view::words::count};

/// Which moment is asked for, and where it goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ask {
    pub(crate) clip: Option<String>,
    pub(crate) time: Option<f32>,
    pub(crate) out: Option<PathBuf>,
}

impl Ask {
    /// The moment, or why these don't go together.
    fn moment(&self) -> std::result::Result<Option<(&str, f32)>, &'static str> {
        match (&self.clip, self.time) {
            (None, Some(_)) => {
                Err("a time needs a clip. Leave both out for the model as its file rests")
            }
            (clip, time) => Ok(clip.as_deref().map(|clip| (clip, time.unwrap_or(0.0)))),
        }
    }

    /// Why a command line that asks for this cannot be meant.
    pub(crate) fn fault(&self, model: Option<&Path>) -> Option<String> {
        if self != &Self::default() && model.is_none() {
            return Some(
                "a pose needs a model, such as thrum inspect person.glb --clip Walk".into(),
            );
        }
        let why = self.moment().err().or_else(|| self.nowhere());
        why.map(str::to_owned)
    }

    /// Why its folder is none.
    fn nowhere(&self) -> Option<&'static str> {
        let empty = self.out.as_deref() == Some(Path::new(""));
        empty.then_some("the folder needs a name. For this one, write .")
    }

    /// What the arguments of an MCP call ask for, or `None` when they ask for no pose.
    pub(crate) fn told(input: &Value) -> std::result::Result<Option<Self>, Refusal> {
        let wrong = |field: &str, kind: &str| {
            Refusal::new("invalid-arguments", format!("{field} is {kind}")).with("field", field)
        };
        let text = |field: &str| match &input[field] {
            Value::Null => Ok(None),
            Value::String(text) => Ok(Some(text.clone())),
            _ => Err(wrong(field, "a text")),
        };
        #[expect(clippy::cast_possible_truncation, reason = "a time in seconds")]
        let time = match &input["time"] {
            Value::Null => None,
            time => Some(time.as_f64().ok_or_else(|| wrong("time", "a number"))? as f32),
        };
        let ask = Self {
            clip: text("clip")?,
            time,
            out: text("out")?.map(PathBuf::from),
        };
        if ask == Self::default() {
            return Ok(None);
        }
        if input["picture"] == true {
            let why = "a picture shows every clip and no one moment. Ask for the numbers without \
                       picture, and for the picture without clip, time and out";
            return Err(Refusal::new("invalid-arguments", why).with("field", "picture"));
        }
        if let Some(why) = ask.nowhere() {
            return Err(Refusal::new("invalid-arguments", why).with("field", "out"));
        }
        Ok(Some(ask))
    }
}

/// A pose that was written: the document and the words that tell of it.
pub(crate) struct Written {
    pub(crate) document: Value,
    pub(crate) text: String,
}

/// Write the pose of the model at `file` that `ask` is for.
pub(crate) fn write(directory: &Path, file: &Path, ask: &Ask) -> Result<Written> {
    let moment = ask
        .moment()
        .map_err(|why| Refusal::new("invalid-arguments", why).with("field", "time"))?;
    let path = super::resolve(directory, file);
    let pose = pose(&path, moment).map_err(|error| refusal(&error))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let shown = ask
        .out
        .clone()
        .unwrap_or_else(|| of_its_own(directory, &path));
    let folder = super::resolve(directory, &shown);
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("vertices.f32"), numbers(&pose.positions))?;
    fs::write(folder.join("normals.f32"), numbers(&pose.normals))?;
    fs::write(folder.join("pose.json"), lines(&header(&name, &pose)?))?;
    let mut document = told(&pose)?;
    document["joint_count"] = pose.joints.len().into();
    document["primitive_count"] = pose.meshes.len().into();
    if let Value::Object(fields) = &mut document {
        fields.retain(|field, _| !matches!(&**field, "joints" | "meshes"));
    }
    document["model"] = json!(name);
    document["files"] = json!({
        "pose": folder.join("pose.json"),
        "vertices": folder.join("vertices.f32"),
        "normals": folder.join("normals.f32"),
    });
    Ok(Written {
        document,
        text: words(&name, &shown, &pose),
    })
}

/// Where a pose goes that nobody named a folder for: with a game's other output, or else here.
fn of_its_own(directory: &Path, model: &Path) -> PathBuf {
    let mut name = model.file_stem().unwrap_or_default().to_owned();
    name.push(".pose");
    if directory.join("Cargo.toml").is_file() {
        Path::new("target/view").join(name)
    } else {
        name.into()
    }
}

/// The cook's words of a file that has no such pose.
fn cook(failed: &[String], notes: &[String]) -> Value {
    json!({"failed": failed, "refused": [], "notes": notes})
}

fn refusal(error: &PoseError) -> Refusal {
    let refusal = |code: &'static str| Refusal::new(code, error.to_string());
    match error {
        PoseError::File(file) => {
            let refusal = super::refusal(file);
            match file {
                thrum_cook::inspect::InspectError::InvalidSource { reason, .. } => {
                    refusal.with("cook", cook(std::slice::from_ref(reason), &[]))
                }
                _ => refusal,
            }
        }
        PoseError::NoModel {
            path, supported, ..
        } => refusal("unsupported-format")
            .with("path", path.display().to_string())
            .with("supported_formats", json!(supported)),
        PoseError::NoClip {
            asked,
            clips,
            left_out,
            why,
        } => {
            let known = clips.iter().map(String::as_str);
            refusal("unknown-name")
                .with("nearest", crate::refusal::nearest(asked, known, 3))
                .with("clips", clips.clone())
                .with("left_out", left_out.clone())
                .with("cook", cook(&[], why))
        }
        PoseError::NoMoment { length, .. } => refusal("invalid-arguments")
            .with("field", "time")
            .with("length", *length),
    }
}

/// A pose as a document without its vertices.
fn told(pose: &Pose) -> Result<Value> {
    // Read back from text, so that a short float stays as short as it was written.
    Ok(serde_json::from_str(&serde_json::to_string(pose)?)?)
}

/// `pose.json`: what the numbers mean, whose they are, and the joints. The short comes first.
fn header(name: &str, pose: &Pose) -> Result<Vec<(&'static str, Value)>> {
    let buffer = |file: &str, what: &str| {
        json!({
            "file": file,
            "holds": what,
            "format": "little-endian f32, three to a vertex, without a header",
        })
    };
    let mut told = told(pose)?;
    let mut header = vec![
        ("model", name.into()),
        ("unit", "metre".into()),
        (
            "axes",
            "+Y up, right-handed, in the space of the model, as glTF has it".into(),
        ),
        ("vertices", buffer("vertices.f32", "x y z")),
        ("normals", buffer("normals.f32", "x y z with a length of 1")),
    ];
    let own = [
        "moment",
        "bounds",
        "vertex_count",
        "cooked_vertices",
        "cook",
        "meshes",
        "joints",
    ];
    header.extend(own.map(|key| (key, told[key].take())));
    Ok(header)
}

/// A document with each joint and each mesh on a line of its own.
fn lines(document: &[(&str, Value)]) -> String {
    let fields = document.iter().map(|(key, value)| match value {
        Value::Array(rows) if !rows.is_empty() => {
            let rows: Vec<_> = rows.iter().map(|row| format!("    {row}")).collect();
            format!("  \"{key}\": [\n{}\n  ]", rows.join(",\n"))
        }
        _ => format!("  \"{key}\": {value}"),
    });
    let fields: Vec<_> = fields.collect();
    format!("{{\n{}\n}}\n", fields.join(",\n"))
}

fn numbers(vertices: &[[f32; 3]]) -> Vec<u8> {
    let numbers = vertices.as_flattened().iter();
    numbers.flat_map(|number| number.to_le_bytes()).collect()
}

fn words(name: &str, folder: &Path, pose: &Pose) -> String {
    let of = |file: &str| folder.join(file).display().to_string();
    let mut said = vec![
        format!(
            "{} has the joints, and which vertices are whose.",
            of("pose.json")
        ),
        format!(
            "{} and {} have three numbers for each vertex, in the order of the file.",
            of("vertices.f32"),
            of("normals.f32")
        ),
        String::new(),
    ];
    said.push(match &pose.moment {
        None => format!("{name} as its file rests."),
        Some(at) => format!(
            "{name} at {:.3} s of '{}', which lasts {:.3} s.",
            at.time, at.clip, at.length
        ),
    });
    let used = pose.vertex_count - pose.meshes.iter().map(|mesh| mesh.unused).sum::<usize>();
    said.push(format!(
        "{}, {} vertices in {}. The cook made {} of them.",
        count(pose.joints.len(), "joint"),
        pose.vertex_count,
        count(pose.meshes.len(), "primitive"),
        pose.cooked_vertices
    ));
    let corner = |at: [f32; 3]| at.map(|along| format!("{along:.3}")).join(" ");
    said.push(format!(
        "The box goes from {} to {} metres.",
        corner(pose.bounds.min),
        corner(pose.bounds.max)
    ));
    let mut look: Vec<String> = pose.moment.iter().flat_map(sampling).collect();
    if used < pose.vertex_count {
        look.push(format!(
            "{} vertices are used by no triangle, so no game has them.",
            pose.vertex_count - used
        ));
    }
    let cook = &pose.cook;
    look.extend(cook.failed.iter().map(|why| format!("Failed: {why}")));
    look.extend(cook.refused.iter().map(|why| format!("Left out: {why}")));
    look.extend(cook.notes.iter().map(|why| format!("Note: {why}")));
    if !look.is_empty() {
        said.extend([String::new(), "Look at".to_owned()]);
        said.extend(look.iter().map(|line| format!("  {line}")));
    }
    said.join("\n")
}

/// What sampling a clip did to the moment, and where the moment lies in the file.
fn sampling(at: &Moment) -> Vec<String> {
    let [before, after] = at.between;
    let last = at.samples - 1;
    let place = if at.along < 0.001 {
        format!("The moment is sample {before} of 0 to {last}.")
    } else if at.along > 0.999 {
        format!("The moment is sample {after} of 0 to {last}.")
    } else {
        format!(
            "The moment lies between the samples {before} and {after} of 0 to {last}, {:.2} of the way.",
            at.along
        )
    };
    let millimetres = |metres: f32| match metres * 1000.0 {
        nothing if nothing < 0.001 => "less than 0.001 mm".to_owned(),
        off => format!("{off:.3} mm"),
    };
    let mut said = vec![format!(
        "{place} By sampling, the farthest joint is {} and the farthest vertex {} from where the \
         file's own keys have them. What differs by more has another cause.",
        millimetres(at.joints_off),
        millimetres(at.vertices_off)
    )];
    let start = at.time_in_file - at.time;
    if start.abs() > 0.000_5 {
        said.push(format!(
            "The file's first key lies at {start:.3} s, and there the clip begins in a game. In \
             another program this moment is at {:.3} s.",
            at.time_in_file
        ));
    }
    said
}
