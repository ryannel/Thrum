//! `Effect3d(..)`: an effect file for a 3D game. What it shares with a 2D one is written to the
//! same fields of the catalog, and the rest is its [`Deep`] part.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{
    Diagnostic, Effect, EffectSprite, Range, default_color, default_life, default_size,
    field_error, present,
};

pub(super) const FIELDS: &[&str] = &[
    "sprite", "look", "count", "rate", "from", "life", "speed", "cone", "spin", "gravity", "drag",
    "size", "stretch", "flat", "color", "glow", "follows",
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
enum Look {
    #[default]
    Dot,
    Puff,
    Flame,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
enum From3d {
    #[default]
    Point,
    Sphere(f32),
    Disc(f32),
}

/// What only a 3D effect says.
#[derive(Clone, Debug, Serialize)]
pub(super) struct Deep {
    look: Look,
    from: From3d,
    cone: Option<f32>,
    gravity: (f32, f32, f32),
    stretch: f32,
    flat: bool,
    glow: Option<f32>,
}

#[derive(Deserialize)]
#[serde(rename = "Effect3d", deny_unknown_fields)]
pub(super) struct Effect3d {
    #[serde(default, deserialize_with = "present")]
    sprite: Option<EffectSprite>,
    #[serde(default)]
    look: Look,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    rate: f32,
    #[serde(default)]
    from: From3d,
    #[serde(default = "default_life")]
    life: Range,
    #[serde(default)]
    speed: Range,
    #[serde(default, deserialize_with = "present")]
    cone: Option<f32>,
    #[serde(default)]
    spin: Range,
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

impl From<Effect3d> for Effect {
    fn from(file: Effect3d) -> Self {
        Self {
            sprite: file.sprite,
            count: file.count,
            rate: file.rate,
            life: file.life,
            speed: file.speed,
            spin: file.spin,
            drag: file.drag,
            size: file.size,
            color: file.color,
            follows: file.follows,
            deep: Some(Deep {
                look: file.look,
                from: file.from,
                cone: file.cone,
                gravity: file.gravity,
                stretch: file.stretch,
                flat: file.flat,
                glow: file.glow,
            }),
            ..Self::default()
        }
    }
}

/// Whether an effect file is an `Effect3d`.
pub(super) fn is_deep(text: &str) -> bool {
    first_word(text) == "Effect3d"
}

/// The first word of a file that is no comment.
pub(super) fn first_word(text: &str) -> &str {
    let mut rest = text.trim_start();
    loop {
        rest = if let Some(line) = rest.strip_prefix("//") {
            line.split_once('\n').map_or("", |(_, rest)| rest)
        } else if let Some(block) = rest.strip_prefix("/*") {
            block.split_once("*/").map_or("", |(_, rest)| rest)
        } else {
            let end = rest.find(|letter: char| !letter.is_alphanumeric());
            return &rest[..end.unwrap_or(rest.len())];
        }
        .trim_start();
    }
}

impl Deep {
    pub(super) fn validate(&self, path: &Path, text: &str) -> Result<(), Diagnostic> {
        let held = |field: &str, good: bool, must: &str| {
            let message = || format!("field `{field}` must be {must}");
            good.then_some(())
                .ok_or_else(|| field_error(path, text, field, message(), None))
        };
        let size = |value: f32| value.is_finite() && value >= 0.0;
        let (From3d::Sphere(radius) | From3d::Disc(radius)) = self.from else {
            return self.rest(&held);
        };
        held(
            "from",
            size(radius),
            "a radius that is finite and nonnegative",
        )?;
        self.rest(&held)
    }

    fn rest(
        &self,
        held: &dyn Fn(&str, bool, &str) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        let (x, y, z) = self.gravity;
        let size = |value: f32| value.is_finite() && value >= 0.0;
        held(
            "cone",
            self.cone.is_none_or(|cone| (0.0..=360.0).contains(&cone)),
            "from 0 to 360 degrees",
        )?;
        held(
            "gravity",
            [x, y, z].into_iter().all(f32::is_finite),
            "finite",
        )?;
        held("stretch", size(self.stretch), "finite and nonnegative")?;
        held("glow", self.glow.is_none_or(size), "finite and nonnegative")?;
        held(
            "flat",
            !(self.flat && self.stretch > 0.0),
            "false for an effect with `stretch`, whose streaks lie along their way",
        )
    }
}
