use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use serde::{Deserialize, Serialize};

use super::{
    Description, Frame, PreparedSheet, Sampling, default_page_size, frame_rect, invalid, pages,
};
use crate::CookError;

#[derive(Clone, Copy, Default, Deserialize)]
enum Origin {
    #[default]
    Center,
    BottomCenter,
    TopLeft,
}

#[derive(Deserialize, Serialize)]
#[serde(rename = "Clip", deny_unknown_fields)]
struct Clip {
    frames: Vec<String>,
    fps: f32,
}

#[derive(Deserialize, Serialize)]
#[serde(rename = "Tile", deny_unknown_fields)]
struct Tile {
    fill: u32,
    #[serde(default, deserialize_with = "read_top")]
    top: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename = "Sheet", deny_unknown_fields)]
struct Sheet {
    grid: (u32, u32),
    #[serde(default, deserialize_with = "read_unit")]
    unit: Option<f32>,
    #[serde(default)]
    origin: Origin,
    #[serde(default)]
    frames: Vec<String>,
    #[serde(default)]
    clips: BTreeMap<String, Clip>,
    #[serde(default)]
    tiles: BTreeMap<String, Tile>,
}

#[derive(Deserialize)]
#[serde(rename = "Sheet")]
struct SheetSpans<'a> {
    #[serde(borrow)]
    clips: BTreeMap<String, ClipSpans<'a>>,
}

#[derive(Deserialize)]
#[serde(rename = "Clip")]
struct ClipSpans<'a> {
    #[serde(borrow)]
    frames: Vec<&'a ron::value::RawValue>,
}

fn read_unit<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Option<f32>, D::Error> {
    f32::deserialize(decoder).map(Some)
}

fn read_top<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(decoder).map(Some)
}

impl Sheet {
    fn metrics(&self) -> ([f32; 2], [f32; 2], f32) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "PNG dimensions fit texture coordinates"
        )]
        let [width, height] = [self.grid.0, self.grid.1].map(|value| value as f32);
        let pivot = match self.origin {
            Origin::Center => [width / 2.0, height / 2.0],
            Origin::BottomCenter => [width / 2.0, height],
            Origin::TopLeft => [0.0, 0.0],
        };
        ([width, height], pivot, self.unit.unwrap_or(width))
    }

    fn image_name(description: &Path) -> Option<String> {
        Some(format!(
            "{}.png",
            description
                .file_name()?
                .to_str()?
                .strip_suffix(".sheet.ron")?
        ))
    }

    fn frame_names(&self) -> BTreeMap<u32, String> {
        let mut names: BTreeMap<_, _> = self
            .frames
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    u32::try_from(index).expect("finite sheet frame list"),
                    name.clone(),
                )
            })
            .collect();
        for tile in self.tiles.values() {
            for index in [Some(tile.fill), tile.top].into_iter().flatten() {
                names
                    .entry(index)
                    .or_insert_with(|| format!("tile.{index}"));
            }
        }
        names
    }
}

#[derive(Serialize)]
struct Record {
    metrics: ([f32; 2], [f32; 2], f32),
    sheet: String,
    frames: Vec<String>,
    clips: BTreeMap<String, Clip>,
    tiles: BTreeMap<String, Tile>,
    cells: BTreeMap<u32, String>,
}

#[derive(Debug, Serialize)]
struct Diagnostic {
    code: &'static str,
    file: String,
    line: usize,
    column: usize,
    message: String,
    suggested_fix: Option<String>,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "{}:{}:{}: {}: {}",
            self.file, self.line, self.column, self.code, self.message
        )?;
        if let Some(fix) = &self.suggested_fix {
            write!(out, ". Use {fix:?}.")?;
        }
        Ok(())
    }
}

fn load(path: &Path, text: &str) -> Result<Sheet, Diagnostic> {
    let sheet: Sheet =
        ron::from_str(text).map_err(|error: ron::error::SpannedError| Diagnostic {
            code: "T0610",
            file: path.display().to_string(),
            line: error.span.start.line,
            column: error.span.start.col,
            message: error.code.to_string(),
            suggested_fix: None,
        })?;
    let mut names = BTreeSet::new();
    for frame in sheet.frame_names().into_values() {
        if frame.is_empty() || !names.insert(frame) {
            return Err(at(
                path,
                text,
                "",
                "sheet frame names must be nonempty and unique".into(),
                None,
            ));
        }
    }
    if sheet.grid.0 == 0
        || sheet.grid.1 == 0
        || sheet
            .unit
            .is_some_and(|unit| !unit.is_finite() || unit <= 0.0)
    {
        return Err(at(
            path,
            text,
            "grid",
            "grid and unit must be positive".into(),
            None,
        ));
    }
    for (name, clip) in &sheet.clips {
        if clip.frames.is_empty() || !clip.fps.is_finite() || clip.fps <= 0.0 {
            return Err(at(
                path,
                text,
                name,
                format!("clip {name:?} needs frames and a positive frame rate"),
                None,
            ));
        }
        for (index, frame) in clip.frames.iter().enumerate() {
            if !names.contains(frame) {
                let fix = names
                    .iter()
                    .min_by_key(|name| distance(frame, name))
                    .cloned();
                return Err(at_offset(
                    path,
                    text,
                    clip_frame_offset(text, name, index).unwrap_or(0),
                    format!("clip {name:?} names missing frame {frame:?}"),
                    fix,
                ));
            }
        }
    }
    Ok(sheet)
}

fn at(
    path: &Path,
    text: &str,
    token: &str,
    message: String,
    suggested_fix: Option<String>,
) -> Diagnostic {
    let needle = format!("\"{token}\"");
    at_offset(
        path,
        text,
        text.find(&needle).unwrap_or(0),
        message,
        suggested_fix,
    )
}

fn clip_frame_offset(text: &str, clip: &str, index: usize) -> Option<usize> {
    // On the error path, keep the parser's exact borrowed spelling of the
    // entry. The decoded name may also occur in a comment, key or other list.
    let spans: SheetSpans<'_> = ron::from_str(text).ok()?;
    let entry = spans.clips.get(clip)?.frames.get(index)?.trim().get_ron();
    entry.as_ptr().addr().checked_sub(text.as_ptr().addr())
}

fn at_offset(
    path: &Path,
    text: &str,
    offset: usize,
    message: String,
    suggested_fix: Option<String>,
) -> Diagnostic {
    let prefix = &text[..offset];
    Diagnostic {
        code: "T0611",
        file: path.display().to_string(),
        line: prefix.lines().count() + usize::from(prefix.is_empty() || prefix.ends_with('\n')),
        column: prefix
            .rsplit('\n')
            .next()
            .map_or(1, |line| line.chars().count() + 1),
        message,
        suggested_fix,
    }
}

fn distance(from: &str, to: &str) -> usize {
    let target: Vec<_> = to.chars().collect();
    let mut row: Vec<_> = (0..=target.len()).collect();
    for (i, from) in from.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &to) in target.iter().enumerate() {
            let old = row[j + 1];
            row[j + 1] = (diagonal + usize::from(from != to)).min(old.min(row[j]) + 1);
            diagonal = old;
        }
    }
    row[target.len()]
}

pub(super) fn prepare<'a>(
    path: &Path,
    bytes: &[u8],
    images: impl Iterator<Item = Result<(&'a Path, Vec<u8>), CookError>>,
) -> Result<PreparedSheet, CookError> {
    let text = std::str::from_utf8(bytes).map_err(|error| invalid(error.to_string()))?;
    let sheet = load(path, text).map_err(|error| invalid(error.to_string()))?;
    let image_name = Sheet::image_name(path).expect("SDK description extension");
    let mut image = None;
    for input in images {
        let (path, bytes) = input?;
        if path.file_name().and_then(|name| name.to_str()) == Some(&image_name) {
            image = Some(
                image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                    .map_err(|error| invalid(format!("{image_name}: {error}")))?
                    .into_rgba8(),
            );
        }
    }
    let image =
        image.ok_or_else(|| invalid(format!("{}: missing image {image_name}", path.display())))?;
    let size = [sheet.grid.0, sheet.grid.1];
    if !image.width().is_multiple_of(size[0]) || !image.height().is_multiple_of(size[1]) {
        return Err(invalid(format!(
            "{image_name}: grid cells must divide the image"
        )));
    }
    let cols = image.width() / size[0];
    let cells = cols * (image.height() / size[1]);
    let names = sheet.frame_names();
    let (_, pivot, density) = sheet.metrics();
    let description = Description {
        kind: Sampling::Pixel,
        density,
        page_size: default_page_size(),
        grids: BTreeMap::new(),
        pivots: names.values().map(|name| (name.clone(), pivot)).collect(),
        tiles: sheet
            .tiles
            .values()
            .flat_map(|tile| [Some(tile.fill), tile.top])
            .flatten()
            .filter_map(|index| names.get(&index).cloned())
            .collect(),
    };
    let mut frames = Vec::with_capacity(names.len());
    for (index, name) in names {
        if index >= cells {
            return Err(invalid(format!(
                "{image_name}: frame {name:?} is outside the grid"
            )));
        }
        let cell = [(index % cols) * size[0], (index / cols) * size[1]];
        let rect = frame_rect(&description, &name, &image, cell, size)?;
        frames.push(Frame {
            name,
            image: 0,
            cell,
            rect,
        });
    }
    if frames.is_empty() {
        return Err(invalid(format!("{image_name}: no frames are named")));
    }
    frames.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    pages::pack(&description, frames, &[image])
}

pub(crate) fn catalog(root: &Path) -> Result<(String, bool), Box<dyn std::error::Error>> {
    let mut records = Vec::new();
    let mut directories = vec![root.to_path_buf()];
    let mut audio = Vec::new();
    while let Some(folder) = directories.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                directories.push(path);
            } else if sound::is_recording(&path) || sound::is_music(&path) {
                audio.push(path);
            } else if super::is_sdk_description(&path) {
                let text = fs::read_to_string(&path)?;
                let sheet = match load(&path, &text) {
                    Ok(sheet) => sheet,
                    Err(error) => return Ok((serde_json::to_string(&error)?, false)),
                };
                let folder = path.parent().expect("asset folder").strip_prefix(root)?;
                let cells = sheet.frame_names();
                records.push(Record {
                    metrics: sheet.metrics(),
                    sheet: folder
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                    cells,
                    frames: sheet.frames,
                    clips: sheet.clips,
                    tiles: sheet.tiles,
                });
            }
        }
    }
    records.sort_unstable_by(|a, b| a.sheet.cmp(&b.sheet));
    let sounds = match sound::records(root, audio)? {
        Ok(sounds) => sounds,
        Err(error) => return Ok((serde_json::to_string(&error)?, false)),
    };
    let mut document = serde_json::to_value(&records)?;
    if let Some(list) = document.as_array_mut() {
        list.extend(sounds);
    }
    Ok((serde_json::to_string(&document)?, true))
}

/// A game's sounds and music in the catalog: each recording that no `Music(..)` file claims is a
/// sound, and each `Music(..)` file is a track with its layers in their order.
mod sound {
    use std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
    };

    use serde_json::{Value, json};

    use super::{Diagnostic, at, distance};

    pub(super) fn is_recording(path: &Path) -> bool {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("wav") || extension.eq_ignore_ascii_case("ogg")
            })
    }

    pub(super) fn is_music(path: &Path) -> bool {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".music.ron"))
    }

    #[derive(serde::Deserialize)]
    #[serde(rename = "Music", deny_unknown_fields)]
    struct Music {
        #[serde(default, deserialize_with = "present")]
        loop_from: Option<f64>,
        #[serde(default, deserialize_with = "present")]
        layers: Option<Vec<String>>,
    }

    /// A field written without `Some(..)`, as a game maker writes it.
    fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
    where
        D: serde::Deserializer<'de>,
        T: serde::Deserialize<'de>,
    {
        T::deserialize(deserializer).map(Some)
    }

    fn logical(root: &Path, path: &Path) -> Option<String> {
        Some(
            path.strip_prefix(root)
                .ok()?
                .to_str()?
                .replace(std::path::MAIN_SEPARATOR, "/"),
        )
    }

    fn missing(
        path: &Path,
        text: &str,
        token: &str,
        message: String,
        folder: &BTreeSet<String>,
    ) -> Diagnostic {
        let nearest = folder
            .iter()
            .min_by_key(|name| distance(token, name))
            .cloned();
        let mut diagnostic = at(path, text, token, message, nearest);
        diagnostic.code = "T0616";
        diagnostic
    }

    /// The catalog records, or the first mistake found.
    pub(super) fn records(
        root: &Path,
        mut paths: Vec<PathBuf>,
    ) -> Result<Result<Vec<Value>, Diagnostic>, Box<dyn std::error::Error>> {
        paths.sort_unstable();
        // Recordings by folder, as file names.
        let mut folders = BTreeMap::<PathBuf, BTreeSet<String>>::new();
        for path in paths.iter().filter(|path| is_recording(path)) {
            if let (Some(folder), Some(name)) = (
                path.parent(),
                path.file_name().and_then(|name| name.to_str()),
            ) {
                folders
                    .entry(folder.to_path_buf())
                    .or_default()
                    .insert(name.to_owned());
            }
        }
        let mut claimed = BTreeSet::new();
        let mut records = Vec::new();
        for path in paths.iter().filter(|path| is_music(path)) {
            let text = std::fs::read_to_string(path)?;
            let music: Music = match ron::from_str(&text) {
                Ok(music) => music,
                Err(error) => {
                    let error: ron::error::SpannedError = error;
                    return Ok(Err(Diagnostic {
                        code: "T0610",
                        file: path.display().to_string(),
                        line: error.span.start.line,
                        column: error.span.start.col,
                        message: error.code.to_string(),
                        suggested_fix: None,
                    }));
                }
            };
            let folder = path.parent().unwrap_or(root);
            let recordings = folders.get(folder).cloned().unwrap_or_default();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".music.ron"))
                .unwrap_or_default();
            let track = logical(root, &folder.join(name)).ok_or("non-UTF-8 asset path")?;
            if music
                .loop_from
                .is_some_and(|seconds| !seconds.is_finite() || seconds < 0.0)
            {
                let mut diagnostic = at(
                    path,
                    &text,
                    "",
                    format!("music {track:?} must loop from a time at or after its start"),
                    None,
                );
                diagnostic.code = "T0611";
                return Ok(Err(diagnostic));
            }
            let mut layers = Vec::new();
            if let Some(list) = &music.layers {
                if !(1..=4).contains(&list.len()) {
                    let mut diagnostic = at(
                        path,
                        &text,
                        "",
                        format!(
                            "music {track:?} names {} layers; a track has one to four",
                            list.len()
                        ),
                        None,
                    );
                    diagnostic.code = "T0611";
                    return Ok(Err(diagnostic));
                }
                for layer in list {
                    if !recordings.contains(layer) {
                        return Ok(Err(missing(
                            path,
                            &text,
                            layer,
                            format!("music {track:?} names missing layer recording {layer:?}"),
                            &recordings,
                        )));
                    }
                    let stem = Path::new(layer)
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or_default()
                        .to_owned();
                    if layers.contains(&stem) {
                        let mut diagnostic = at(
                            path,
                            &text,
                            layer,
                            format!("music {track:?} names layer {stem:?} twice"),
                            None,
                        );
                        diagnostic.code = "T0611";
                        return Ok(Err(diagnostic));
                    }
                    claimed.insert(folder.join(layer));
                    layers.push(stem);
                }
            } else {
                let recording = recordings.iter().find(|recording| {
                    Path::new(recording)
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        == Some(name)
                });
                let Some(recording) = recording else {
                    let wanted = format!("{name}.ogg");
                    let nearest = recordings
                        .iter()
                        .min_by_key(|candidate| distance(&wanted, candidate))
                        .cloned();
                    return Ok(Err(Diagnostic {
                        code: "T0616",
                        file: path.display().to_string(),
                        line: 1,
                        column: 1,
                        message: format!(
                            "music {track:?} has no recording named {name}.wav or {name}.ogg beside it"
                        ),
                        suggested_fix: nearest,
                    }));
                };
                claimed.insert(folder.join(recording));
            }
            records.push(json!({
                "music": track,
                "layers": layers,
                "loop_from": music.loop_from.unwrap_or(0.0),
            }));
        }
        let mut sounds = BTreeMap::<String, PathBuf>::new();
        for path in paths
            .iter()
            .filter(|path| is_recording(path) && !claimed.contains(*path))
        {
            let name = logical(root, &path.with_extension("")).ok_or("non-UTF-8 asset path")?;
            if let Some(other) = sounds.insert(name.clone(), path.clone()) {
                return Ok(Err(Diagnostic {
                    code: "T0611",
                    file: path.display().to_string(),
                    line: 1,
                    column: 1,
                    message: format!(
                        "sound {name:?} has two recordings, {} and {}",
                        other.display(),
                        path.display()
                    ),
                    suggested_fix: None,
                }));
            }
        }
        records.extend(sounds.into_keys().map(|name| json!({ "sound": name })));
        Ok(Ok(records))
    }
}
