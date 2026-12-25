use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    Description, Frame, PreparedSheet, Sampling, default_page_size, frame_rect, invalid, pages,
};
use crate::{CookError, fs};

mod effect;
pub(crate) mod model;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub(crate) enum Kind {
    #[default]
    #[serde(alias = "pixel")]
    Pixel,
    #[serde(alias = "smooth")]
    Smooth,
}

impl Kind {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Pixel => "pixel",
            Self::Smooth => "smooth",
        }
    }

    pub(super) const fn sampling(self) -> Sampling {
        match self {
            Self::Pixel => Sampling::Pixel,
            Self::Smooth => Sampling::Smooth,
        }
    }
}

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
    kind: Kind,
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
    product: String,
    kind: &'static str,
    unit: f32,
    frames: Vec<String>,
    clips: BTreeMap<String, Clip>,
    tiles: BTreeMap<String, Tile>,
    cells: BTreeMap<u32, String>,
}

/// One validated SDK sheet ready to be grouped and planned by the cooker.
pub(crate) struct ParsedSheet {
    pub(crate) name: String,
    pub(crate) ron_path: PathBuf,
    pub(crate) png_path: PathBuf,
    sheet: Sheet,
}

impl ParsedSheet {
    pub(crate) fn kind(&self) -> Kind {
        self.sheet.kind
    }

    pub(crate) fn unit(&self) -> f32 {
        self.sheet.metrics().2
    }

    fn frame_sizes(&self) -> Vec<[u32; 2]> {
        let count = self.sheet.frame_names().len();
        vec![[self.sheet.grid.0, self.sheet.grid.1]; count]
    }
}

/// One cooked sheet product shared by SDK sheets of the same sampling kind and unit.
pub(crate) struct PlannedGroup<'a> {
    pub(crate) product: String,
    pub(crate) sheets: Vec<&'a ParsedSheet>,
}

/// Parse one SDK `.sheet.ron` file for planning.
pub(crate) fn parse_for_plan(
    name: String,
    ron_path: PathBuf,
    bytes: &[u8],
) -> Result<ParsedSheet, String> {
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let sheet = load(&ron_path, text).map_err(|error| error.to_string())?;
    let image_name = Sheet::image_name(&ron_path)
        .ok_or_else(|| format!("{}: expected a *.sheet.ron description", ron_path.display()))?;
    let png_path = ron_path.parent().map_or_else(
        || PathBuf::from(&image_name),
        |parent| parent.join(&image_name),
    );
    Ok(ParsedSheet {
        name,
        ron_path,
        png_path,
        sheet,
    })
}

/// Partition validated SDK sheets into cooked products by `(kind, unit)`, splitting any bucket
/// whose packed pages would pass `byte_limit`.
pub(crate) fn plan_groups<'a>(sheets: &'a [ParsedSheet], byte_limit: u64) -> Vec<PlannedGroup<'a>> {
    let mut buckets = BTreeMap::<(Kind, u32), Vec<&'a ParsedSheet>>::new();
    for sheet in sheets {
        buckets
            .entry((sheet.kind(), sheet.unit().to_bits()))
            .or_default()
            .push(sheet);
    }
    let page_size = default_page_size();
    let mut groups = Vec::new();
    for ((kind, unit_bits), mut members) in buckets {
        members.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        let mut part = 0_u32;
        let mut current: Vec<&'a ParsedSheet> = Vec::new();
        let mut current_sizes: Vec<[u32; 2]> = Vec::new();
        for member in members {
            let member_sizes = member.frame_sizes();
            let candidate_overflows = !current.is_empty()
                && pages::measure_mip0_bytes(
                    kind.sampling(),
                    page_size,
                    current_sizes.iter().chain(&member_sizes).copied(),
                )
                .is_some_and(|bytes| bytes > byte_limit);
            if candidate_overflows {
                groups.push(PlannedGroup {
                    product: group_product_name(kind, unit_bits, part),
                    sheets: std::mem::take(&mut current),
                });
                part += 1;
                current_sizes.clear();
            }
            current.push(member);
            current_sizes.extend(member_sizes);
        }
        if !current.is_empty() {
            groups.push(PlannedGroup {
                product: group_product_name(kind, unit_bits, part),
                sheets: current,
            });
        }
    }
    groups
}

fn group_product_name(kind: Kind, unit_bits: u32, part: u32) -> String {
    format!("__sdk_sheets/{}_{unit_bits:08x}_{part}", kind.as_str())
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
        kind: sheet.kind.sampling(),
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

/// Pack one group of SDK sheets (sharing sampling kind and unit) into one sheet product.
/// Each frame is named `<sheet>/<frame>` inside the product, keeping its own sheet's grid cell,
/// origin pivot, gutter and tile mark.
pub(crate) fn prepare_group(
    inputs: &[(PathBuf, Vec<u8>)],
    byte_limit: u64,
) -> Result<PreparedSheet, CookError> {
    struct PendingSheet {
        sheet_name: String,
        image_name: String,
        sheet: Sheet,
        image: image::RgbaImage,
    }
    let mut rons = Vec::new();
    let mut pngs = BTreeMap::new();
    for (path, bytes) in inputs {
        if super::is_sdk_description(path) {
            rons.push((path.as_path(), bytes.as_slice()));
        } else if super::is_png(path) {
            pngs.insert(path.as_path(), bytes.as_slice());
        }
    }
    if rons.is_empty() {
        return Err(invalid("sheet group has no descriptions"));
    }
    let mut kind = None;
    let mut density = None;
    let mut description = Description {
        kind: Sampling::Pixel,
        density: 1.0,
        page_size: default_page_size(),
        grids: BTreeMap::new(),
        pivots: BTreeMap::new(),
        tiles: BTreeSet::new(),
    };
    let mut pending = Vec::with_capacity(rons.len());
    for (ron_path, bytes) in rons {
        let text = std::str::from_utf8(bytes).map_err(|error| invalid(error.to_string()))?;
        let sheet = load(ron_path, text).map_err(|error| invalid(error.to_string()))?;
        let image_name = Sheet::image_name(ron_path).expect("SDK description extension");
        let png_path = ron_path.parent().map_or_else(
            || PathBuf::from(&image_name),
            |parent| parent.join(&image_name),
        );
        let png_bytes = pngs.get(png_path.as_path()).ok_or_else(|| {
            invalid(format!(
                "{}: missing image {image_name}",
                ron_path.display()
            ))
        })?;
        let image = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png)
            .map_err(|error| invalid(format!("{image_name}: {error}")))?
            .into_rgba8();
        let (_, pivot, unit) = sheet.metrics();
        if let Some(expected) = kind {
            if expected != sheet.kind {
                return Err(invalid("sheet group mixes sampling kinds"));
            }
        } else {
            kind = Some(sheet.kind);
            description.kind = sheet.kind.sampling();
        }
        if let Some(expected) = density {
            if expected != unit.to_bits() {
                return Err(invalid("sheet group mixes sheet units"));
            }
        } else {
            density = Some(unit.to_bits());
            description.density = unit;
        }
        let sheet_name = ron_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let names = sheet.frame_names();
        for name in names.values() {
            description
                .pivots
                .insert(format!("{sheet_name}/{name}"), pivot);
        }
        for tile in sheet.tiles.values() {
            for index in [Some(tile.fill), tile.top].into_iter().flatten() {
                if let Some(name) = names.get(&index) {
                    description.tiles.insert(format!("{sheet_name}/{name}"));
                }
            }
        }
        pending.push(PendingSheet {
            sheet_name,
            image_name,
            sheet,
            image,
        });
    }
    let mut images = Vec::with_capacity(pending.len());
    let mut frames = Vec::new();
    for entry in pending {
        let image_index = images.len();
        let size = [entry.sheet.grid.0, entry.sheet.grid.1];
        if !entry.image.width().is_multiple_of(size[0])
            || !entry.image.height().is_multiple_of(size[1])
        {
            return Err(invalid(format!(
                "{}: grid cells must divide the image",
                entry.image_name
            )));
        }
        let cols = entry.image.width() / size[0];
        let cells = cols * (entry.image.height() / size[1]);
        let names = entry.sheet.frame_names();
        if names.is_empty() {
            return Err(invalid(format!(
                "{}: no frames are named",
                entry.image_name
            )));
        }
        for (index, name) in names {
            if index >= cells {
                return Err(invalid(format!(
                    "{}: frame {name:?} is outside the grid",
                    entry.image_name
                )));
            }
            let qualified = format!("{}/{name}", entry.sheet_name);
            let cell = [(index % cols) * size[0], (index / cols) * size[1]];
            let rect = frame_rect(&description, &qualified, &entry.image, cell, size)?;
            frames.push(Frame {
                name: qualified,
                image: image_index,
                cell,
                rect,
            });
        }
        images.push(entry.image);
    }
    frames.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    pages::pack_with_limit(&description, frames, &images, byte_limit)
}

pub(crate) fn catalog(root: &Path) -> Result<(String, bool), Box<dyn std::error::Error>> {
    catalog_with_limit(root, pages::PAGE_BYTE_LIMIT)
}

pub(crate) fn catalog_with_limit(
    root: &Path,
    byte_limit: u64,
) -> Result<(String, bool), Box<dyn std::error::Error>> {
    let mut parsed_sheets = Vec::new();
    let mut directories = vec![root.to_path_buf()];
    let mut audio = Vec::new();
    let mut effects = Vec::new();
    let mut models = Vec::new();
    let mut told = Vec::new();
    while let Some(folder) = directories.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                directories.push(path);
            } else if sound::is_recording(&path)
                || sound::is_music(&path)
                || crate::audio::is_stand_in(&path)
            {
                audio.push(path);
            } else if effect::is_effect(&path) {
                effects.push(path);
            } else if model::is_model(&path) {
                models.push(path);
            } else if crate::figure::file::is_figure(&path) {
                told.push(path);
            } else if super::is_sdk_description(&path) {
                let text = fs::read_to_string(&path)?;
                let sheet = match load(&path, &text) {
                    Ok(sheet) => sheet,
                    Err(error) => return Ok((serde_json::to_string(&error)?, false)),
                };
                let folder = path.parent().expect("asset folder").strip_prefix(root)?;
                let sheet_name = folder
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                let rel_ron = path.strip_prefix(root)?.to_path_buf();
                let image_name = Sheet::image_name(&path).expect("SDK description extension");
                let rel_png = folder.join(image_name);
                parsed_sheets.push(ParsedSheet {
                    name: sheet_name,
                    ron_path: rel_ron,
                    png_path: rel_png,
                    sheet,
                });
            } else if let Some(refused) = effect::misnamed(root, &path)? {
                return Ok((serde_json::to_string(&refused)?, false));
            }
        }
    }
    let groups = plan_groups(&parsed_sheets, byte_limit);
    let mut product_by_sheet = BTreeMap::new();
    for group in groups {
        for member in group.sheets {
            product_by_sheet.insert(member.name.clone(), group.product.clone());
        }
    }
    let mut records: Vec<Record> = parsed_sheets
        .into_iter()
        .map(|entry| {
            let metrics = entry.sheet.metrics();
            let cells = entry.sheet.frame_names();
            let product = product_by_sheet
                .remove(&entry.name)
                .unwrap_or_else(|| entry.name.clone());
            Record {
                metrics,
                kind: entry.sheet.kind.as_str(),
                unit: metrics.2,
                sheet: entry.name,
                product,
                cells,
                frames: entry.sheet.frames,
                clips: entry.sheet.clips,
                tiles: entry.sheet.tiles,
            }
        })
        .collect();
    records.sort_unstable_by(|a, b| a.sheet.cmp(&b.sheet));
    let mut known_frames = BTreeSet::new();
    let mut known_clips = BTreeSet::new();
    for record in &records {
        for frame in &record.frames {
            known_frames.insert(format!("{}/{frame}", record.sheet));
        }
        for clip in record.clips.keys() {
            known_clips.insert(format!("{}/{clip}", record.sheet));
        }
    }
    let effect_records = match effect::records(root, effects, &known_frames, &known_clips)? {
        Ok(effects) => effects,
        Err(error) => return Ok((serde_json::to_string(&error)?, false)),
    };
    let sounds = match sound::records(root, audio)? {
        Ok(sounds) => sounds,
        Err(error) => return Ok((serde_json::to_string(&error)?, false)),
    };
    let lent = crate::figure::file::motions(Path::new(""), told.iter().map(PathBuf::as_path));
    models.retain(|path| !lent.contains(path));
    let models = match model::records(root, models)? {
        Ok(models) => models,
        Err(error) => return Ok((serde_json::to_string(&error)?, false)),
    };
    let mut document = serde_json::to_value(&records)?;
    if let Some(list) = document.as_array_mut() {
        list.extend(models);
        list.extend(sounds);
        list.extend(effect_records);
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
    use crate::audio::is_stand_in;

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
            let text = crate::fs::read_to_string(path)?;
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
                "loop_from": music.loop_from,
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
        // A recording takes the place of the stand-in with its name.
        for path in paths.iter().filter(|path| is_stand_in(path)) {
            let named = path.with_extension("").with_extension("");
            let name = logical(root, &named).ok_or("non-UTF-8 asset path")?;
            sounds.entry(name).or_insert_with(|| path.clone());
        }
        records.extend(sounds.into_iter().map(|(name, path)| {
            if is_stand_in(&path) {
                json!({ "sound": name, "stand_in": true })
            } else {
                json!({ "sound": name })
            }
        }));
        Ok(Ok(records))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_groups_default_512_mib_limit_splits_large_sheets_into_two() {
        // 34 sheets each with one 2000x2000 tile frame (2008x2008 padded = 16,128,256 bytes/page):
        // 33 pages = 532,232,448 bytes (<= 512 MiB), 34 pages = 548,360,704 bytes (> 512 MiB),
        // so plan_groups splits into 2 products.
        let sheets: Vec<ParsedSheet> = (0..34)
            .map(|i| {
                let name = format!("page{i:02}");
                let ron = "Sheet(grid: (2000, 2000), unit: 16.0, tiles: {\"fill\": Tile(fill: 0)})";
                parse_for_plan(
                    name.clone(),
                    PathBuf::from(format!("{name}/{name}.sheet.ron")),
                    ron.as_bytes(),
                )
                .expect("parse virtual sheet")
            })
            .collect();
        let groups = plan_groups(&sheets, pages::PAGE_BYTE_LIMIT);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].sheets.len(), 33);
        assert_eq!(groups[1].sheets.len(), 1);
    }
}
