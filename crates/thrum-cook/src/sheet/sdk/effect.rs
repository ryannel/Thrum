//! Authored particle effect files (`assets/effects/<name>.effect.ron`) for the SDK catalog.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::fs;

use super::{Diagnostic, at, at_offset, distance};

mod deep;

const FIELDS: &[&str] = &[
    "sprite",
    "count",
    "rate",
    "from",
    "life",
    "speed",
    "direction",
    "spread",
    "spin",
    "gravity",
    "drag",
    "size",
    "color",
    "glow",
    "unlit",
    "layer",
    "follows",
];

pub(super) fn is_effect(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".effect.ron"))
}

/// An effect whose file's name does not say so, which would be drawn as nothing with nobody told.
/// A game's own content may call a type `Effect` as well, so that one counts among the effects alone.
pub(super) fn misnamed(root: &Path, path: &Path) -> std::io::Result<Option<Diagnostic>> {
    if path.extension().is_none_or(|ending| ending != "ron") {
        return Ok(None);
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        // It is no effect, and whoever loads it says what is wrong with it.
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => return Ok(None),
        Err(error) => return Err(error),
    };
    let word = deep::first_word(&text);
    let among_effects = || {
        let folder = path.strip_prefix(root).ok().and_then(Path::parent);
        folder.is_some_and(|folder| folder.starts_with("effects"))
    };
    if word != "Effect3d" && !(word == "Effect" && among_effects()) {
        return Ok(None);
    }
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = name.split('.').next().unwrap_or_default();
    Ok(Some(at_offset(
        path,
        &text,
        0,
        "this file holds an effect, and an effect is found by a name that ends in .effect.ron"
            .to_owned(),
        Some(format!("Name it {name}.effect.ron.")),
    )))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Range {
    min: f32,
    max: f32,
}

impl Default for Range {
    fn default() -> Self {
        Self { min: 0.0, max: 0.0 }
    }
}

impl<'de> Deserialize<'de> for Range {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RangeVisitor;

        impl<'de> serde::de::Visitor<'de> for RangeVisitor {
            type Value = Range;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a number or a (min, max) tuple")
            }

            fn visit_f32<E: serde::de::Error>(self, value: f32) -> Result<Self::Value, E> {
                Ok(Range {
                    min: value,
                    max: value,
                })
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                #[expect(clippy::cast_possible_truncation, reason = "RON range scalar")]
                let value = value as f32;
                Ok(Range {
                    min: value,
                    max: value,
                })
            }

            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                #[expect(clippy::cast_precision_loss, reason = "RON range scalar")]
                let value = value as f32;
                Ok(Range {
                    min: value,
                    max: value,
                })
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                #[expect(clippy::cast_precision_loss, reason = "RON range scalar")]
                let value = value as f32;
                Ok(Range {
                    min: value,
                    max: value,
                })
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let min: f32 = seq
                    .next_element()?
                    .ok_or_else(|| serde::de::Error::invalid_length(0, &self))?;
                let max: f32 = seq
                    .next_element()?
                    .ok_or_else(|| serde::de::Error::invalid_length(1, &self))?;
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(serde::de::Error::invalid_length(3, &self));
                }
                Ok(Range { min, max })
            }
        }

        deserializer.deserialize_any(RangeVisitor)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
enum EffectSprite {
    Frame(String),
    Frames(Vec<String>),
    Clip(String),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
enum EmitFrom {
    #[default]
    Point,
    Circle(f32),
    Rect(f32, f32),
    Line((f32, f32), (f32, f32)),
}

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn default_life() -> Range {
    Range {
        min: 0.25,
        max: 0.25,
    }
}

fn default_size() -> Vec<(f32, f32)> {
    vec![(0.0, 0.15), (1.0, 0.15)]
}

fn default_color() -> Vec<(f32, (f32, f32, f32, f32))> {
    vec![(0.0, (1.0, 1.0, 1.0, 1.0))]
}

fn default_layer() -> i32 {
    2
}

#[derive(Deserialize, Serialize)]
#[serde(rename = "Effect", deny_unknown_fields)]
struct Effect {
    #[serde(default, deserialize_with = "present")]
    sprite: Option<EffectSprite>,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    rate: f32,
    #[serde(default)]
    from: EmitFrom,
    #[serde(default = "default_life")]
    life: Range,
    #[serde(default)]
    speed: Range,
    #[serde(default)]
    direction: Range,
    #[serde(default)]
    spread: Range,
    #[serde(default)]
    spin: Range,
    #[serde(default)]
    gravity: (f32, f32),
    #[serde(default)]
    drag: f32,
    #[serde(default = "default_size")]
    size: Vec<(f32, f32)>,
    #[serde(default = "default_color")]
    color: Vec<(f32, (f32, f32, f32, f32))>,
    #[serde(default)]
    glow: f32,
    #[serde(default)]
    unlit: bool,
    #[serde(default = "default_layer")]
    layer: i32,
    #[serde(default)]
    follows: bool,
    /// What an `Effect3d` file says beside the fields it shares with this one.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    deep: Option<deep::Deep>,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            sprite: None,
            count: 0,
            rate: 0.0,
            from: EmitFrom::default(),
            life: default_life(),
            speed: Range::default(),
            direction: Range::default(),
            spread: Range::default(),
            spin: Range::default(),
            gravity: (0.0, 0.0),
            drag: 0.0,
            size: default_size(),
            color: default_color(),
            glow: 0.0,
            unlit: false,
            layer: default_layer(),
            follows: false,
            deep: None,
        }
    }
}

fn logical_name(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?.to_str()?;
    let stripped = relative.strip_suffix(".effect.ron")?;
    Some(stripped.replace(std::path::MAIN_SEPARATOR, "/"))
}

fn field_offset(text: &str, field: &str) -> usize {
    let needle = format!("{field}:");
    text.find(&needle).or_else(|| text.find(field)).unwrap_or(0)
}

fn field_error(
    path: &Path,
    text: &str,
    field: &str,
    message: String,
    suggested_fix: Option<String>,
) -> Diagnostic {
    at_offset(
        path,
        text,
        field_offset(text, field),
        message,
        suggested_fix,
    )
}

fn nearest<'a>(needle: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    candidates
        .into_iter()
        .min_by_key(|candidate| distance(needle, candidate))
        .map(str::to_owned)
}

fn nearest_in_sheet(needle: &str, candidates: &BTreeSet<String>) -> Option<String> {
    if let Some((sheet, _)) = needle.rsplit_once('/') {
        let prefix = format!("{sheet}/");
        let same_sheet: Vec<&str> = candidates
            .iter()
            .filter(|name| name.starts_with(&prefix))
            .map(String::as_str)
            .collect();
        if !same_sheet.is_empty() {
            return nearest(needle, same_sheet);
        }
    }
    nearest(needle, candidates.iter().map(String::as_str))
}

fn parse_effect(path: &Path, text: &str) -> Result<Effect, Diagnostic> {
    let deep = deep::is_deep(text);
    let fields = if deep { deep::FIELDS } else { FIELDS };
    let parsed = if deep {
        ron::from_str::<deep::Effect3d>(text).map(Effect::from)
    } else {
        ron::from_str(text)
    };
    parsed.map_err(|error: ron::error::SpannedError| {
        let suggested_fix = match &error.code {
            ron::error::Error::NoSuchStructField { found, .. } => {
                nearest(found, fields.iter().copied())
            }
            _ => None,
        };
        let message = match &error.code {
            ron::error::Error::NoSuchStructField { found, .. } => {
                if let Some(fix) = &suggested_fix {
                    format!("unknown field `{found}` (did you mean `{fix}`?)")
                } else {
                    format!("unknown field `{found}`")
                }
            }
            _ => error.code.to_string(),
        };
        Diagnostic {
            code: "T0610",
            file: path.display().to_string(),
            line: error.span.start.line,
            column: error.span.start.col,
            message,
            suggested_fix,
        }
    })
}

fn validate_range(
    path: &Path,
    text: &str,
    field: &str,
    range: Range,
    min_bound: Option<(f32, bool)>,
) -> Result<(), Diagnostic> {
    if !range.min.is_finite() || !range.max.is_finite() {
        return Err(field_error(
            path,
            text,
            field,
            format!("field `{field}` must have finite range ends"),
            None,
        ));
    }
    if range.min > range.max {
        return Err(field_error(
            path,
            text,
            field,
            format!(
                "field `{field}` has reversed range ends ({} > {})",
                range.min, range.max
            ),
            None,
        ));
    }
    if let Some((bound, strict)) = min_bound {
        let bad = if strict {
            range.min <= bound
        } else {
            range.min < bound
        };
        if bad {
            return Err(field_error(
                path,
                text,
                field,
                format!(
                    "field `{field}` must be {} {bound}",
                    if strict { "greater than" } else { "at least" }
                ),
                None,
            ));
        }
    }
    Ok(())
}

fn validate(
    path: &Path,
    text: &str,
    mut effect: Effect,
    known_frames: &BTreeSet<String>,
    known_clips: &BTreeSet<String>,
) -> Result<Effect, Diagnostic> {
    if let Some(deep) = &effect.deep {
        deep.validate(path, text)?;
    }
    if !effect.rate.is_finite() || effect.rate < 0.0 {
        return Err(field_error(
            path,
            text,
            "rate",
            "field `rate` must be finite and nonnegative".into(),
            None,
        ));
    }
    match effect.from {
        EmitFrom::Point => {}
        EmitFrom::Circle(radius) => {
            if !radius.is_finite() || radius < 0.0 {
                return Err(field_error(
                    path,
                    text,
                    "from",
                    "field `from` Circle radius must be finite and nonnegative".into(),
                    None,
                ));
            }
        }
        EmitFrom::Rect(width, height) => {
            if !width.is_finite() || !height.is_finite() || width < 0.0 || height < 0.0 {
                return Err(field_error(
                    path,
                    text,
                    "from",
                    "field `from` Rect dimensions must be finite and nonnegative".into(),
                    None,
                ));
            }
        }
        EmitFrom::Line((x0, y0), (x1, y1)) => {
            if ![x0, y0, x1, y1].into_iter().all(f32::is_finite) {
                return Err(field_error(
                    path,
                    text,
                    "from",
                    "field `from` Line endpoints must be finite".into(),
                    None,
                ));
            }
        }
    }
    validate_range(path, text, "life", effect.life, Some((0.0, true)))?;
    validate_range(path, text, "speed", effect.speed, Some((0.0, false)))?;
    validate_range(path, text, "direction", effect.direction, None)?;
    validate_range(path, text, "spread", effect.spread, None)?;
    validate_range(path, text, "spin", effect.spin, None)?;

    if !effect.gravity.0.is_finite() || !effect.gravity.1.is_finite() {
        return Err(field_error(
            path,
            text,
            "gravity",
            "field `gravity` must be finite".into(),
            None,
        ));
    }
    if !effect.drag.is_finite() || effect.drag < 0.0 {
        return Err(field_error(
            path,
            text,
            "drag",
            "field `drag` must be finite and nonnegative".into(),
            None,
        ));
    }
    if !effect.glow.is_finite() || !(0.0..=1.0).contains(&effect.glow) {
        return Err(field_error(
            path,
            text,
            "glow",
            "field `glow` must be between 0 and 1".into(),
            None,
        ));
    }

    if effect.size.is_empty() {
        return Err(field_error(
            path,
            text,
            "size",
            "field `size` must have at least one key".into(),
            None,
        ));
    }
    for &(t, value) in &effect.size {
        if !t.is_finite() || !(0.0..=1.0).contains(&t) {
            return Err(field_error(
                path,
                text,
                "size",
                format!("field `size` key time {t} is outside a life of 0 to 1"),
                None,
            ));
        }
        if !value.is_finite() || value < 0.0 {
            return Err(field_error(
                path,
                text,
                "size",
                format!("field `size` value {value} must be finite and nonnegative"),
                None,
            ));
        }
    }
    effect
        .size
        .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    if effect.color.is_empty() {
        return Err(field_error(
            path,
            text,
            "color",
            "field `color` must have at least one key".into(),
            None,
        ));
    }
    for &(t, (r, g, b, a)) in &effect.color {
        if !t.is_finite() || !(0.0..=1.0).contains(&t) {
            return Err(field_error(
                path,
                text,
                "color",
                format!("field `color` key time {t} is outside a life of 0 to 1"),
                None,
            ));
        }
        if ![r, g, b, a].into_iter().all(f32::is_finite) {
            return Err(field_error(
                path,
                text,
                "color",
                "field `color` channels must be finite".into(),
                None,
            ));
        }
    }
    effect
        .color
        .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    if let Some(sprite) = &effect.sprite {
        match sprite {
            EffectSprite::Frame(name) => {
                if !known_frames.contains(name) {
                    let fix = nearest_in_sheet(name, known_frames);
                    return Err(at(
                        path,
                        text,
                        name,
                        format!("field `sprite` names missing frame {name:?}"),
                        fix,
                    ));
                }
            }
            EffectSprite::Frames(names) => {
                if names.is_empty() {
                    return Err(field_error(
                        path,
                        text,
                        "sprite",
                        "field `sprite` Frames list must not be empty".into(),
                        None,
                    ));
                }
                for name in names {
                    if !known_frames.contains(name) {
                        let fix = nearest_in_sheet(name, known_frames);
                        return Err(at(
                            path,
                            text,
                            name,
                            format!("field `sprite` names missing frame {name:?}"),
                            fix,
                        ));
                    }
                }
            }
            EffectSprite::Clip(name) => {
                if !known_clips.contains(name) {
                    let fix = nearest_in_sheet(name, known_clips);
                    return Err(at(
                        path,
                        text,
                        name,
                        format!("field `sprite` names missing clip {name:?}"),
                        fix,
                    ));
                }
            }
        }
    }

    Ok(effect)
}

pub(super) fn records(
    root: &Path,
    mut paths: Vec<PathBuf>,
    known_frames: &BTreeSet<String>,
    known_clips: &BTreeSet<String>,
) -> Result<Result<Vec<Value>, Diagnostic>, Box<dyn std::error::Error>> {
    paths.sort_unstable();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let Some(name) = logical_name(root, &path) else {
            continue;
        };
        let text = fs::read_to_string(&path)?;
        let parsed = match parse_effect(&path, &text) {
            Ok(effect) => effect,
            Err(error) => return Ok(Err(error)),
        };
        let effect = match validate(&path, &text, parsed, known_frames, known_clips) {
            Ok(effect) => effect,
            Err(error) => return Ok(Err(error)),
        };
        out.push(json!({
            "effect": name,
            "spec": effect,
        }));
    }
    Ok(Ok(out))
}
