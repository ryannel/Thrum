//! Authored particle effects: closed-form evaluation, bursts, streams, and screen state.

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::{
    cell::RefCell,
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap},
    panic::Location,
};

use serde::Deserialize;

use crate::{Color, EffectAsset, Vec2, data::schema_id};

use super::look::{Looks, opacity};

/// Default maximum number of live particles in a scene.
pub(crate) const DEFAULT_MAX_PARTICLES: usize = 4_096;

/// Local setting controlling how many particles this screen spawns, from 0.25 to 1.0.
/// Registered automatically for games with particle effects; games do not read it.
#[derive(crate::Settings)]
pub(crate) struct Particles {
    #[slider(0.25..=1.0, default = 1.0, label = "Particle amount")]
    pub(crate) amount: f32,
}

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
        }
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
                let parsed: RonEffect = ron::from_str(&text)
                    .map_err(|e| crate::Error::invalid(&logical, e.to_string()))?;
                let _ = default_life_ron;
                map.insert(schema_id(&logical, &[]), EffectSpec::from(parsed));
            }
        }
    }
    Ok(map)
}

impl EffectSpec {
    fn sample_size(&self, u: f32) -> f32 {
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

    fn sample_color(&self, u: f32) -> [f32; 4] {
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

/// One live particle as evaluated for the current picture, returned by [`crate::TestScreen::particles`].
///
/// ```
/// fn place(particle: &thrum::DrawnParticle) -> [f32; 2] { particle.at }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnParticle {
    /// The effect asset that spawned this particle.
    ///
    /// ```
    /// fn effect(particle: &thrum::DrawnParticle) -> thrum::EffectAsset { particle.effect }
    /// ```
    pub effect: EffectAsset,
    /// The particle's world position at this picture's moment.
    ///
    /// ```
    /// fn place(particle: &thrum::DrawnParticle) -> [f32; 2] { particle.at }
    /// ```
    pub at: [f32; 2],
    /// The particle's rotation in radians at this picture's moment.
    ///
    /// ```
    /// fn turn(particle: &thrum::DrawnParticle) -> f32 { particle.turn }
    /// ```
    pub turn: f32,
    /// The particle's size in world units (or scale multiplier for a sheet frame).
    ///
    /// ```
    /// fn size(particle: &thrum::DrawnParticle) -> f32 { particle.size }
    /// ```
    pub size: f32,
    /// The particle's RGBA colour at this picture's moment.
    ///
    /// ```
    /// fn color(particle: &thrum::DrawnParticle) -> [f32; 4] { particle.color }
    /// ```
    pub color: [f32; 4],
    /// The layer this particle draws on.
    ///
    /// ```
    /// fn layer(particle: &thrum::DrawnParticle) -> i32 { particle.layer }
    /// ```
    pub layer: i32,
    /// The additive glow amount, from 0 to 1.
    ///
    /// ```
    /// fn glow(particle: &thrum::DrawnParticle) -> f32 { particle.glow }
    /// ```
    pub glow: f32,
    /// Whether this particle draws at its own colours in a lit scene.
    ///
    /// ```
    /// fn bright(particle: &thrum::DrawnParticle) -> bool { particle.unlit }
    /// ```
    pub unlit: bool,
    /// Seconds elapsed since this particle was born.
    ///
    /// ```
    /// fn age(particle: &thrum::DrawnParticle) -> f32 { particle.age }
    /// ```
    pub age: f32,
    /// This particle's total lifetime in seconds.
    ///
    /// ```
    /// fn life(particle: &thrum::DrawnParticle) -> f32 { particle.life }
    /// ```
    pub life: f32,
}

/// Which sprite frame or clip a settled particle draws, if not the SDK's soft dot.
#[cfg_attr(
    not(feature = "play"),
    expect(dead_code, reason = "only the play host reads particle art")
)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum ParticleArt {
    SoftDot,
    Frame(u128),
    Clip(u128),
}

/// Settings for a particle stream asked in the current picture, returned by [`crate::Draw2d::emit`].
///
/// ```
/// fn rain(mut draw: thrum::Draw2d) {
///     draw.emit(thrum::EffectAsset::new("effects/rain"), thrum::Vec2::ZERO)
///         .direction(-1.4)
///         .rate(1.0);
/// }
/// ```
pub struct EmitDraw<'a> {
    pub(crate) looks: &'a RefCell<Looks>,
    pub(crate) index: usize,
}

impl EmitDraw<'_> {
    fn edit(self, change: impl FnOnce(&mut PendingEmit)) -> Self {
        let mut looks = self.looks.borrow_mut();
        if let Some(particles) = looks.particles.as_mut()
            && let Some(emit) = particles.pending_emits.get_mut(self.index)
        {
            change(emit);
        }
        self
    }

    /// Multiply the effect's colour keys for particles born from this stream.
    ///
    /// ```
    /// fn tint(draw: thrum::EmitDraw<'_>) { let _ = draw.color(thrum::Color::rgb(0.6, 0.8, 1.0)); }
    /// ```
    #[must_use = "the stream emits either way; chain the next setting or end the statement"]
    pub fn color(self, color: Color) -> Self {
        self.edit(|emit| emit.color = color)
    }

    /// Multiply the effect's size keys for particles born from this stream.
    ///
    /// ```
    /// fn big(draw: thrum::EmitDraw<'_>) { let _ = draw.scale(1.5); }
    /// ```
    #[must_use = "the stream emits either way; chain the next setting or end the statement"]
    pub fn scale(self, scale: f32) -> Self {
        self.edit(|emit| emit.scale = scale)
    }

    /// Set the base emission direction in radians for particles born from this stream.
    ///
    /// ```
    /// fn gust(draw: thrum::EmitDraw<'_>) { let _ = draw.direction(-1.3); }
    /// ```
    #[must_use = "the stream emits either way; chain the next setting or end the statement"]
    pub fn direction(self, radians: f32) -> Self {
        self.edit(|emit| emit.direction = Some(radians))
    }

    /// Multiply the effect's emission rate for this picture.
    ///
    /// ```
    /// fn heavy(draw: thrum::EmitDraw<'_>) { let _ = draw.rate(2.0); }
    /// ```
    #[must_use = "the stream emits either way; chain the next setting or end the statement"]
    pub fn rate(self, scale: f32) -> Self {
        self.edit(|emit| emit.rate = scale)
    }

    /// Distinguish streams played from the same call site (for example inside a loop over entities).
    ///
    /// ```
    /// fn trail(draw: thrum::EmitDraw<'_>, id: u64) { let _ = draw.key(id); }
    /// ```
    #[must_use = "the stream emits either way; chain the next setting or end the statement"]
    pub fn key(self, key: u64) -> Self {
        self.edit(|emit| emit.key = key)
    }
}

pub(crate) struct PendingEmit {
    pub(crate) effect: EffectAsset,
    pub(crate) at: [f32; 2],
    pub(crate) caller: &'static Location<'static>,
    pub(crate) key: u64,
    pub(crate) color: Color,
    pub(crate) scale: f32,
    pub(crate) direction: Option<f32>,
    pub(crate) rate: f32,
}

#[derive(Clone, Copy)]
struct LiveParticle {
    effect: EffectAsset,
    stream_id: u64,
    birth_time: f64,
    life: f64,
    origin: [f32; 2],
    offset: [f32; 2],
    velocity: [f32; 2],
    spin: f32,
    scale: f32,
    color_mul: [f32; 4],
    unlit_override: bool,
    seed: u64,
}

impl LiveParticle {
    /// The last moment this particle is alive.
    fn dies(&self) -> f64 {
        self.birth_time + self.life + CLOCK_ROUNDING
    }
}

struct StreamState {
    /// When and where the stream was last asked. Births lie between two asks, never before the first.
    last_time: f64,
    last_pos: [f32; 2],
    current_pos: [f32; 2],
    accumulator: f64,
    emitted: u64,
    active_picture: u64,
    /// The longest a particle of this stream lives. A stream not asked for longer starts afresh,
    /// so what it gives next does not depend on which pictures fell in between.
    longest_life: f64,
}

/// Seconds that one moment may differ by between two picture rates, from adding up their steps.
const CLOCK_ROUNDING: f64 = 1e-5;

/// The most births one stream catches up on in a picture after a very long gap.
const MOST_CAUGHT_UP: f64 = 65_536.0;

/// Screen-owned particle storage. Allocated lazily on the first particle burst or stream so a
/// scene that plays no effect holds no particle storage.
#[derive(Default)]
pub(crate) struct ScreenParticles {
    pub(crate) pending_emits: Vec<PendingEmit>,
    live: Vec<LiveParticle>,
    /// This picture's births, admitted in the order they are born once all are known.
    births: Vec<LiveParticle>,
    streams: HashMap<u64, StreamState>,
    burst_counter: u64,
    picture_counter: u64,
    pub(crate) settled: Vec<DrawnParticle>,
    pub(crate) settled_art: Vec<ParticleArt>,
    pub(crate) skipped_births: u64,
    /// Where one stream was asked twice in this picture, and whether that has been reported.
    repeated: Option<&'static Location<'static>>,
    repeated_reported: bool,
    /// CPU time in nanoseconds spent settling particles in the latest picture.
    pub(crate) last_settle_ns: u64,
}

pub(super) fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

pub(super) fn unit_f32(seed: u64, channel: u64) -> f32 {
    let bits = mix64(seed ^ channel.wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 40;
    #[expect(clippy::cast_precision_loss, reason = "24-bit mantissa exact in f32")]
    let value = (bits as f32) / ((1_u32 << 24) as f32);
    value
}

fn sample_range(range: Range, seed: u64, channel: u64) -> f32 {
    if (range.max - range.min).abs() <= f32::EPSILON {
        range.min
    } else {
        range.min + (range.max - range.min) * unit_f32(seed, channel)
    }
}

fn sample_from(from: EmitFrom, seed: u64) -> [f32; 2] {
    match from {
        EmitFrom::Point => [0.0, 0.0],
        EmitFrom::Circle(radius) => {
            let angle = unit_f32(seed, 10) * std::f32::consts::TAU;
            let r = radius * unit_f32(seed, 11).sqrt();
            [r * angle.cos(), r * angle.sin()]
        }
        EmitFrom::Rect(width, height) => [
            (unit_f32(seed, 10) - 0.5) * width,
            (unit_f32(seed, 11) - 0.5) * height,
        ],
        EmitFrom::Line((x0, y0), (x1, y1)) => {
            let t = unit_f32(seed, 10);
            [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t]
        }
    }
}

fn stream_id(caller: &'static Location<'static>, effect: EffectAsset, key: u64) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    // Use a deterministic FNV-style hash rather than randomized DefaultHasher so two runs produce
    // the exact same stream IDs and particle seeds.
    let _ = &mut hasher;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(caller.file().as_bytes());
    feed(&caller.line().to_le_bytes());
    feed(&caller.column().to_le_bytes());
    feed(&effect.id.to_le_bytes());
    feed(&key.to_le_bytes());
    mix64(h)
}

fn spawn_one(
    effect: EffectAsset,
    stream_id: u64,
    spec: &EffectSpec,
    birth_time: f64,
    emitter_pos: [f32; 2],
    scale: f32,
    color_mul: [f32; 4],
    direction_override: Option<f32>,
    unlit_override: bool,
    seed: u64,
) -> LiveParticle {
    let offset = sample_from(spec.from, seed);
    let origin = [emitter_pos[0] + offset[0], emitter_pos[1] + offset[1]];
    let life = f64::from(sample_range(spec.life, seed, 1).max(1e-4));
    let speed = sample_range(spec.speed, seed, 2);
    let base_dir = direction_override.unwrap_or_else(|| sample_range(spec.direction, seed, 3));
    let spread = sample_range(spec.spread, seed, 4);
    let angle = base_dir + spread;
    let velocity = [speed * angle.cos(), speed * angle.sin()];
    let spin = sample_range(spec.spin, seed, 5);
    LiveParticle {
        effect,
        stream_id,
        birth_time,
        life,
        origin,
        offset,
        velocity,
        spin,
        scale: if scale.is_finite() && scale >= 0.0 {
            scale
        } else {
            1.0
        },
        color_mul,
        unlit_override,
        seed,
    }
}

impl ScreenParticles {
    pub(crate) fn begin_picture(&mut self) {
        self.pending_emits.clear();
    }

    pub(crate) fn spawn_burst(
        &mut self,
        effect: EffectAsset,
        spec: &EffectSpec,
        now: f64,
        at: [f32; 2],
        color: Color,
        scale: f32,
        direction: Option<f32>,
        rate: f32,
        unlit: bool,
        amount: f32,
        max_particles: usize,
    ) {
        if !at[0].is_finite() || !at[1].is_finite() {
            return;
        }
        let burst_id = self.burst_counter;
        self.burst_counter = self.burst_counter.wrapping_add(1);
        let rate = if rate.is_finite() && rate >= 0.0 {
            rate
        } else {
            1.0
        };
        let amount = if amount.is_finite() {
            amount.clamp(0.25, 1.0)
        } else {
            1.0
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "nonnegative scaled particle count"
        )]
        let count =
            ((f64::from(spec.count) * f64::from(rate) * f64::from(amount)).round()) as usize;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "folding 128-bit asset ID into a 64-bit seed"
        )]
        let base_seed = mix64(
            (effect.id as u64)
                ^ ((effect.id >> 64) as u64).rotate_left(17)
                ^ burst_id.wrapping_mul(0x9e37_79b9_7f4a_7c15),
        );
        let color_mul = color.0.map(crate::Num::float);
        // One moment's births past the limit are skipped whatever else is alive.
        let most = count.min(max_particles);
        self.skipped_births = self.skipped_births.saturating_add((count - most) as u64);
        for i in 0..most {
            let seed = mix64(base_seed ^ (i as u64).wrapping_mul(0x517c_c1b7_2722_0a95));
            self.births.push(spawn_one(
                effect, 0, spec, now, at, scale, color_mul, direction, unlit, seed,
            ));
        }
    }

    /// Bring this picture's births to life in the order they are born. A birth is skipped when the
    /// scene's limit are alive at its own moment, so neither a particle whose life is over nor the
    /// moment a picture falls on takes a place.
    fn admit(&mut self, now: f64, max_particles: usize) {
        self.births
            .sort_by(|a, b| a.birth_time.total_cmp(&b.birth_time));
        if self.live.len() + self.births.len() > max_particles {
            // Deaths still to come, soonest first. The clock never runs below zero, where the bits
            // of a float order as its value does.
            let mut deaths: BinaryHeap<Reverse<u64>> = self
                .live
                .iter()
                .map(|p| Reverse(p.dies().to_bits()))
                .collect();
            let mut skipped = 0_u64;
            self.births.retain(|p| {
                while deaths
                    .peek()
                    .is_some_and(|death| f64::from_bits(death.0) < p.birth_time)
                {
                    deaths.pop();
                }
                let room = deaths.len() < max_particles;
                if room {
                    deaths.push(Reverse(p.dies().to_bits()));
                } else {
                    skipped += 1;
                }
                room
            });
            self.skipped_births = self.skipped_births.saturating_add(skipped);
        }
        self.live.append(&mut self.births);
        self.live.retain(|p| now <= p.dies());
    }

    /// The diagnostic to publish when one stream is first asked twice in a picture.
    pub(crate) fn repeated_diagnostic(&mut self) -> Option<String> {
        let Some(caller) = self.repeated.take() else {
            self.repeated_reported = false;
            return None;
        };
        if std::mem::replace(&mut self.repeated_reported, true) {
            return None;
        }
        Some(format!(
            "Draw2d::emit at {}:{}: one stream was asked twice in this picture, and only the first ask plays. Give each stream of one call its own .key(..).",
            caller.file(),
            caller.line()
        ))
    }

    pub(crate) fn settle(
        &mut self,
        now: f64,
        max_particles: usize,
        amount: f32,
        effects: &BTreeMap<u128, EffectSpec>,
    ) {
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();
        #[cfg(all(target_arch = "wasm32", any(feature = "dev", feature = "play")))]
        let started = web_time::Instant::now();

        self.picture_counter = self.picture_counter.wrapping_add(1);
        let pic = self.picture_counter;

        // 1. Gather each stream's births since it was last asked, beside the bursts'.
        let amount = if amount.is_finite() {
            amount.clamp(0.25, 1.0)
        } else {
            1.0
        };
        let emits = std::mem::take(&mut self.pending_emits);
        for req in emits {
            if !req.at[0].is_finite() || !req.at[1].is_finite() {
                continue;
            }
            let Some(spec) = effects.get(&req.effect.id) else {
                continue;
            };
            let id = stream_id(req.caller, req.effect, req.key);
            let req_rate = if req.rate.is_finite() && req.rate >= 0.0 {
                req.rate
            } else {
                1.0
            };
            let effective_rate = f64::from(spec.rate) * f64::from(req_rate) * f64::from(amount);
            let color_mul = req.color.0.map(crate::Num::float);

            let state = self.streams.entry(id).or_insert(StreamState {
                last_time: now,
                last_pos: req.at,
                current_pos: req.at,
                accumulator: 0.0,
                emitted: 0,
                active_picture: 0,
                longest_life: 0.0,
            });
            if state.active_picture == pic {
                self.repeated = Some(req.caller);
                continue;
            }
            if state.active_picture.saturating_add(1) != pic {
                // Asked for the first time, or again after a pause: it starts here and now.
                if now - state.last_time > state.longest_life + CLOCK_ROUNDING {
                    state.emitted = 0;
                }
                state.accumulator = 0.0;
                state.last_time = now;
                state.last_pos = req.at;
            }
            state.longest_life = f64::from(spec.life.min.max(spec.life.max));
            let (step_start_time, step_start_pos) = (state.last_time, state.last_pos);
            let step_dt = (now - step_start_time).max(0.0);
            state.current_pos = req.at;

            if effective_rate > 0.0 && step_dt > 0.0 {
                state.accumulator += step_dt * effective_rate;
                let missed = (state.accumulator - MOST_CAUGHT_UP).max(0.0).floor();
                state.accumulator -= missed;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a nonnegative whole count"
                )]
                {
                    state.emitted = state.emitted.wrapping_add(missed as u64);
                }
                // A birth due as the picture is drawn is in it, however the clock's steps rounded.
                let due = 1.0 - (CLOCK_ROUNDING * effective_rate).min(0.01);
                while state.accumulator >= due {
                    state.accumulator -= 1.0;
                    let back = state.accumulator.max(0.0) / effective_rate;
                    let birth_time = (now - back).clamp(step_start_time, now);
                    let frac = if step_dt > 1e-12 {
                        ((birth_time - step_start_time) / step_dt).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    #[expect(clippy::cast_possible_truncation, reason = "interpolated 2D position")]
                    let pos = [
                        step_start_pos[0] + (req.at[0] - step_start_pos[0]) * (frac as f32),
                        step_start_pos[1] + (req.at[1] - step_start_pos[1]) * (frac as f32),
                    ];
                    let seq = state.emitted;
                    state.emitted = state.emitted.wrapping_add(1);
                    let seed = mix64(id ^ seq.wrapping_mul(0x517c_c1b7_2722_0a95));
                    self.births.push(spawn_one(
                        req.effect,
                        id,
                        spec,
                        birth_time,
                        pos,
                        req.scale,
                        color_mul,
                        req.direction,
                        false,
                        seed,
                    ));
                }
            }
            state.last_time = now;
            state.last_pos = req.at;
            state.active_picture = pic;
        }

        // 2. Admit the births, then let go of streams that would start afresh if asked again.
        self.admit(now, max_particles);
        self.streams
            .retain(|_, state| now - state.last_time <= state.longest_life + CLOCK_ROUNDING);

        self.evaluate(now, effects);

        #[cfg(any(not(target_arch = "wasm32"), feature = "dev", feature = "play"))]
        #[expect(
            clippy::cast_possible_truncation,
            reason = "single-picture particle settle fits u64 nanoseconds"
        )]
        {
            self.last_settle_ns = started.elapsed().as_nanos() as u64;
        }
    }

    /// Evaluate all live particles by closed form into `settled` and `settled_art`.
    fn evaluate(&mut self, now: f64, effects: &BTreeMap<u128, EffectSpec>) {
        self.settled.clear();
        self.settled_art.clear();
        self.settled.reserve(self.live.len());
        self.settled_art.reserve(self.live.len());

        for p in &self.live {
            let Some(spec) = effects.get(&p.effect.id) else {
                continue;
            };
            let age = (now - p.birth_time).max(0.0);
            if age > p.life + CLOCK_ROUNDING {
                continue;
            }
            let drag = f64::from(spec.drag.max(0.0));
            let (a, b) = if drag == 0.0 {
                (age, 0.5 * age * age)
            } else {
                let x = drag * age;
                if x < 1e-4 {
                    let a = age * (1.0 - x * (0.5 - x * (1.0 / 6.0 - x / 24.0)));
                    let b = age * age * (0.5 - x * (1.0 / 6.0 - x * (1.0 / 24.0 - x / 120.0)));
                    (a, b)
                } else {
                    let em = (-x).exp();
                    let a = (1.0 - em) / drag;
                    let b = (age - a) / drag;
                    (a, b)
                }
            };
            let origin = if spec.follows
                && p.stream_id != 0
                && let Some(stream) = self.streams.get(&p.stream_id)
            {
                [
                    f64::from(stream.current_pos[0]) + f64::from(p.offset[0]),
                    f64::from(stream.current_pos[1]) + f64::from(p.offset[1]),
                ]
            } else {
                [f64::from(p.origin[0]), f64::from(p.origin[1])]
            };
            #[expect(
                clippy::cast_possible_truncation,
                reason = "world particle position in f32"
            )]
            let at = [
                (origin[0] + f64::from(p.velocity[0]) * a + f64::from(spec.gravity.0) * b) as f32,
                (origin[1] + f64::from(p.velocity[1]) * a + f64::from(spec.gravity.1) * b) as f32,
            ];
            #[expect(
                clippy::cast_possible_truncation,
                reason = "particle life fraction in f32"
            )]
            let u = (age / p.life).clamp(0.0, 1.0) as f32;
            let size = spec.sample_size(u) * p.scale;
            let base_color = spec.sample_color(u);
            let color = [
                base_color[0] * p.color_mul[0],
                base_color[1] * p.color_mul[1],
                base_color[2] * p.color_mul[2],
                opacity(base_color[3] * p.color_mul[3]),
            ];
            #[expect(clippy::cast_possible_truncation, reason = "particle age/life in f32")]
            let (age_f32, life_f32) = (age as f32, p.life as f32);
            let turn = p.spin * age_f32;
            let art = match &spec.sprite {
                None => ParticleArt::SoftDot,
                Some(EffectSprite::Frame(name)) => ParticleArt::Frame(schema_id(name, &[])),
                Some(EffectSprite::Frames(names)) => {
                    if names.is_empty() {
                        ParticleArt::SoftDot
                    } else {
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "index modulo small frame list"
                        )]
                        let idx = (p.seed as usize) % names.len();
                        ParticleArt::Frame(schema_id(&names[idx], &[]))
                    }
                }
                Some(EffectSprite::Clip(name)) => ParticleArt::Clip(schema_id(name, &[])),
            };
            self.settled.push(DrawnParticle {
                effect: p.effect,
                at,
                turn,
                size,
                color,
                layer: spec.layer,
                glow: opacity(spec.glow),
                unlit: spec.unlit || p.unlit_override,
                age: age_f32,
                life: life_f32,
            });
            self.settled_art.push(art);
        }
    }
}

impl crate::Draw2d<'_> {
    /// Play a continuous particle stream at the supplied world position for as long as this
    /// frame function asks for it each picture. When it is no longer asked, no more particles
    /// are born and those alive live out their lives. The first particle is born one interval of
    /// the effect's `rate` after the first ask, at any picture rate.
    ///
    /// ```
    /// fn rain(mut draw: thrum::Draw2d) {
    ///     draw.emit(thrum::EffectAsset::new("effects/rain"), thrum::Vec2::ZERO);
    /// }
    /// ```
    #[track_caller]
    pub fn emit(&mut self, effect: EffectAsset, at: Vec2) -> EmitDraw<'_> {
        let caller = Location::caller();
        let mut looks = self.looks.borrow_mut();
        let particles = looks
            .particles
            .get_or_insert_with(|| Box::new(ScreenParticles::default()));
        let index = particles.pending_emits.len();
        particles.pending_emits.push(PendingEmit {
            effect,
            at: [at.x.float(), at.y.float()],
            caller,
            key: 0,
            color: Color::WHITE,
            scale: 1.0,
            direction: None,
            rate: 1.0,
        });
        EmitDraw {
            looks: self.looks,
            index,
        }
    }
}
