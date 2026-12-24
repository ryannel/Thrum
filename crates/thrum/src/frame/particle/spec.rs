//! An effect file as the running game has it, from the catalog or, in a headless test, from the
//! file itself. `Effect(..)` is a 2D one and `Effect3d(..)` a 3D one, in one catalog.

use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use serde::Deserialize;

#[cfg(not(target_arch = "wasm32"))]
use crate::data::schema_id;

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct Range {
    pub(crate) min: f32,
    pub(crate) max: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) enum EffectSprite {
    Frame(String),
    Frames(Vec<String>),
    Clip(String),
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub(crate) enum EmitFrom {
    #[default]
    Point,
    Circle(f32),
    Rect(f32, f32),
    Line((f32, f32), (f32, f32)),
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct EffectSpec {
    #[serde(default)]
    pub(crate) sprite: Option<EffectSprite>,
    #[serde(default)]
    pub(crate) count: u32,
    #[serde(default)]
    pub(crate) rate: f32,
    #[serde(default)]
    pub(crate) from: EmitFrom,
    #[serde(default = "default_life")]
    pub(crate) life: Range,
    #[serde(default)]
    pub(crate) speed: Range,
    #[serde(default)]
    pub(crate) direction: Range,
    #[serde(default)]
    pub(crate) spread: Range,
    #[serde(default)]
    pub(crate) spin: Range,
    #[serde(default)]
    pub(crate) gravity: (f32, f32),
    #[serde(default)]
    pub(crate) drag: f32,
    #[serde(default = "default_size")]
    pub(crate) size: Vec<(f32, f32)>,
    #[serde(default = "default_color")]
    pub(crate) color: Vec<(f32, (f32, f32, f32, f32))>,
    #[serde(default)]
    pub(crate) glow: f32,
    #[serde(default)]
    pub(crate) unlit: bool,
    #[serde(default = "default_layer")]
    pub(crate) layer: i32,
    #[serde(default)]
    pub(crate) follows: bool,
    /// What only an `Effect3d` file says. Without it this is a 2D effect.
    #[serde(default)]
    pub(crate) deep: Option<DeepSpec>,
}

/// What a particle of an `Effect3d` file with no sprite is drawn as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) enum Look3d {
    #[default]
    Dot,
    Puff,
    Flame,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub(crate) enum EmitFrom3d {
    #[default]
    Point,
    Sphere(f32),
    Disc(f32),
}

/// The part of an `Effect3d` file that a 2D effect says in another way or not at all.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct DeepSpec {
    #[serde(default)]
    pub(crate) look: Look3d,
    #[serde(default)]
    pub(crate) from: EmitFrom3d,
    /// Degrees from side to side, or every direction.
    #[serde(default)]
    pub(crate) cone: Option<f32>,
    #[serde(default)]
    pub(crate) gravity: (f32, f32, f32),
    /// Seconds of flight that one streak is long.
    #[serde(default)]
    pub(crate) stretch: f32,
    #[serde(default)]
    pub(crate) flat: bool,
    /// In times the brightness of white paper in the same picture.
    #[serde(default)]
    pub(crate) glow: Option<f32>,
}

/// How bright a flame is unless its file says.
const FLAME: f32 = 3.0;

impl DeepSpec {
    pub(crate) fn glow(&self) -> f32 {
        let own = if self.look == Look3d::Flame {
            FLAME
        } else {
            0.0
        };
        self.glow.unwrap_or(own)
    }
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

/// RON-level parser for loading `.effect.ron` files directly in headless tests when no catalog
/// JSON was pre-built.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
#[serde(rename = "Effect", deny_unknown_fields)]
struct RonEffect {
    #[serde(default, deserialize_with = "present")]
    sprite: Option<EffectSprite>,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    rate: f32,
    #[serde(default)]
    from: EmitFrom,
    #[serde(default = "default_life_ron")]
    life: RonRange,
    #[serde(default)]
    speed: RonRange,
    #[serde(default)]
    direction: RonRange,
    #[serde(default)]
    spread: RonRange,
    #[serde(default)]
    spin: RonRange,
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
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct RonRange(Range);

#[cfg(not(target_arch = "wasm32"))]
impl<'de> Deserialize<'de> for RonRange {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = RonRange;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a number or (min, max) tuple")
            }
            fn visit_f32<E: serde::de::Error>(self, v: f32) -> Result<Self::Value, E> {
                Ok(RonRange(Range { min: v, max: v }))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                #[expect(clippy::cast_possible_truncation, reason = "RON range scalar")]
                let v = v as f32;
                Ok(RonRange(Range { min: v, max: v }))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                #[expect(clippy::cast_precision_loss, reason = "RON range scalar")]
                let v = v as f32;
                Ok(RonRange(Range { min: v, max: v }))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                #[expect(clippy::cast_precision_loss, reason = "RON range scalar")]
                let v = v as f32;
                Ok(RonRange(Range { min: v, max: v }))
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
                Ok(RonRange(Range { min, max }))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[cfg(not(target_arch = "wasm32"))]
fn default_life_ron() -> RonRange {
    RonRange(default_life())
}

#[cfg(not(target_arch = "wasm32"))]
impl From<RonEffect> for EffectSpec {
    fn from(mut value: RonEffect) -> Self {
        value
            .size
            .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        value
            .color
            .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        Self {
            sprite: value.sprite,
            count: value.count,
            rate: value.rate,
            from: value.from,
            life: value.life.0,
            speed: value.speed.0,
            direction: value.direction.0,
            spread: value.spread.0,
            spin: value.spin.0,
            gravity: value.gravity,
            drag: value.drag,
            size: value.size,
            color: value.color,
            glow: value.glow,
            unlit: value.unlit,
            layer: value.layer,
            follows: value.follows,
            deep: None,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
#[serde(rename = "Effect3d", deny_unknown_fields)]
struct RonEffect3d {
    #[serde(default, deserialize_with = "present")]
    sprite: Option<EffectSprite>,
    #[serde(default)]
    look: Look3d,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    rate: f32,
    #[serde(default)]
    from: EmitFrom3d,
    #[serde(default = "default_life_ron")]
    life: RonRange,
    #[serde(default)]
    speed: RonRange,
    #[serde(default, deserialize_with = "present")]
    cone: Option<f32>,
    #[serde(default)]
    spin: RonRange,
    #[serde(default)]
    gravity: (f32, f32, f32),
    #[serde(default)]
    drag: f32,
    #[serde(default = "default_size")]
    size: Vec<(f32, f32)>,
    #[serde(default)]
    stretch: f32,
    #[serde(default)]
    flat: bool,
    #[serde(default = "default_color")]
    color: Vec<(f32, (f32, f32, f32, f32))>,
    #[serde(default, deserialize_with = "present")]
    glow: Option<f32>,
    #[serde(default)]
    follows: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl From<RonEffect3d> for EffectSpec {
    fn from(mut value: RonEffect3d) -> Self {
        value.size.sort_by(|a, b| a.0.total_cmp(&b.0));
        value.color.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            sprite: value.sprite,
            count: value.count,
            rate: value.rate,
            life: value.life.0,
            speed: value.speed.0,
            spin: value.spin.0,
            drag: value.drag,
            size: value.size,
            color: value.color,
            follows: value.follows,
            deep: Some(DeepSpec {
                look: value.look,
                from: value.from,
                cone: value.cone,
                gravity: value.gravity,
                stretch: value.stretch,
                flat: value.flat,
                glow: value.glow,
            }),
            ..Self::default()
        }
    }
}

/// Whether the value of an effect file is an `Effect3d`: the first word that is no comment.
#[cfg(not(target_arch = "wasm32"))]
fn is_deep(text: &str) -> bool {
    let mut rest = text.trim_start();
    loop {
        rest = if let Some(line) = rest.strip_prefix("//") {
            line.split_once('\n').map_or("", |(_, rest)| rest)
        } else if let Some(block) = rest.strip_prefix("/*") {
            block.split_once("*/").map_or("", |(_, rest)| rest)
        } else {
            return rest.starts_with("Effect3d");
        }
        .trim_start();
    }
}

/// Load all `*.effect.ron` files under `root` into an effect catalog map keyed by `EffectAsset` ID.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_effects_from_dir(root: &Path) -> crate::Result<BTreeMap<u128, EffectSpec>> {
    let mut map = BTreeMap::new();
    if !root.is_dir() {
        return Ok(map);
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".effect.ron"))
            {
                let Ok(relative) = path.strip_prefix(root) else {
                    continue;
                };
                let Some(rel_str) = relative.to_str() else {
                    continue;
                };
                let Some(name) = rel_str.strip_suffix(".effect.ron") else {
                    continue;
                };
                let logical = name.replace(std::path::MAIN_SEPARATOR, "/");
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| crate::Error::invalid(&logical, e.to_string()))?;
                let parsed = if is_deep(&text) {
                    ron::from_str::<RonEffect3d>(&text).map(EffectSpec::from)
                } else {
                    ron::from_str::<RonEffect>(&text).map(EffectSpec::from)
                };
                let effect = parsed.map_err(|e| crate::Error::invalid(&logical, e.to_string()))?;
                map.insert(schema_id(&logical, &[]), effect);
            }
        }
    }
    Ok(map)
}

impl Default for EffectSpec {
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

impl EffectSpec {
    pub(super) fn sample_size(&self, u: f32) -> f32 {
        let keys = &self.size;
        if keys.is_empty() {
            return 0.15;
        }
        if u <= keys[0].0 {
            return keys[0].1;
        }
        for pair in keys.windows(2) {
            let (t0, v0) = pair[0];
            let (t1, v1) = pair[1];
            if u <= t1 {
                let span = t1 - t0;
                if span <= 1e-9 {
                    return v1;
                }
                let f = ((u - t0) / span).clamp(0.0, 1.0);
                return v0 + (v1 - v0) * f;
            }
        }
        keys[keys.len() - 1].1
    }

    pub(super) fn sample_color(&self, u: f32) -> [f32; 4] {
        let keys = &self.color;
        if keys.is_empty() {
            return [1.0; 4];
        }
        if u <= keys[0].0 {
            let (r, g, b, a) = keys[0].1;
            return [r, g, b, a];
        }
        for pair in keys.windows(2) {
            let (t0, c0) = pair[0];
            let (t1, c1) = pair[1];
            if u <= t1 {
                let span = t1 - t0;
                if span <= 1e-9 {
                    return [c1.0, c1.1, c1.2, c1.3];
                }
                let f = ((u - t0) / span).clamp(0.0, 1.0);
                return [
                    c0.0 + (c1.0 - c0.0) * f,
                    c0.1 + (c1.1 - c0.1) * f,
                    c0.2 + (c1.2 - c0.2) * f,
                    c0.3 + (c1.3 - c0.3) * f,
                ];
            }
        }
        let (r, g, b, a) = keys[keys.len() - 1].1;
        [r, g, b, a]
    }
}
