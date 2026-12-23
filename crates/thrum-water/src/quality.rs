//! Quality settings and presets: how much of the water's presentation a machine draws.
//!
//! A [`Setting`] is one named choice for one costly part of how water is presented, with
//! ordered levels from least to most. A [`Preset`] sets all seven at once. Neither touches the
//! physical profile: the map, waves, interaction waves, surf, the bands admitted to the body
//! query and what a query returns are the same at every level.
//!
//! A scene names a [`Selection`] beside its [`crate::Profile`]. Preparation resolves it
//! against the profile's capabilities and the device into a [`Resolved`] selection, which names
//! what was asked and what runs, and turns it into the declared presentation capabilities and
//! each quality knob's value. The governor's steps for a knob start at that value and never
//! exceed it.

use thrum_render::contribution::{QualityKnob, QualitySettings};

/// One costly part of how water is presented.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Setting {
    /// Mesh density, sky integration, long-wave reach and visual cascade cadence.
    SurfaceDetail,
    /// Which providers of the reflection slot run and how hard: the screen's trace and the
    /// mirror views.
    Reflections,
    /// The see-through gather's resolution and the sight depth.
    SeeThroughWater,
    /// Underwater Sun focusing: its window, rungs and cadence, or off.
    Caustics,
    /// The modulated Sun beam's march steps and resolution, or off.
    Shafts,
    /// Level size and cadence of the foam stocks. Births, transport and ageing are unchanged.
    Foam,
    /// Water thrown off breaking crests, or off.
    ThrownWater,
}

impl Setting {
    /// The seven settings in their documented order.
    pub const ALL: [Self; 7] = [
        Self::SurfaceDetail,
        Self::Reflections,
        Self::SeeThroughWater,
        Self::Caustics,
        Self::Shafts,
        Self::Foam,
        Self::ThrownWater,
    ];

    /// The setting's stable name, as a launch value or page control spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SurfaceDetail => "surface-detail",
            Self::Reflections => "reflections",
            Self::SeeThroughWater => "see-through-water",
            Self::Caustics => "caustics",
            Self::Shafts => "shafts",
            Self::Foam => "foam",
            Self::ThrownWater => "thrown-water",
        }
    }

    /// The names of the setting's levels, from least to most.
    #[must_use]
    pub const fn levels(self) -> &'static [&'static str] {
        match self {
            Self::SurfaceDetail | Self::SeeThroughWater | Self::Foam => {
                &["coarse", "reduced", "full"]
            }
            Self::Reflections => &["sky and screen", "one mirror view", "two mirror views"],
            Self::Caustics => &["off", "coarse", "reduced", "full"],
            Self::Shafts => &["off", "coarse", "reduced", "standard", "full"],
            Self::ThrownWater => &["off", "on"],
        }
    }

    /// The highest level.
    #[must_use]
    pub const fn highest(self) -> u8 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "no setting has more than five levels"
        )]
        let top = self.levels().len() as u8 - 1;
        top
    }

    const fn index(self) -> usize {
        self as usize
    }

    /// Parse a setting's name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|setting| setting.name() == name)
    }
}

/// A set of levels for all seven settings at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Preset {
    /// The least water that still reads as the same water, for a machine weaker than this one.
    Low,
    /// Gives up what a player notices least first; aims at the display's refresh.
    Medium,
    /// The water as it stood before presets: the values its accepted looks were judged at.
    #[default]
    High,
    /// Every setting at its highest level, with nothing reduced for cost.
    Ultra,
}

impl Preset {
    /// The four presets from least to most.
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

    /// The preset's stable name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Ultra => "ultra",
        }
    }

    /// Parse a preset's name, ignoring case.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.name().eq_ignore_ascii_case(name.trim()))
    }

    /// The preset's level for each setting, in [`Setting::ALL`] order.
    #[must_use]
    pub const fn levels(self) -> [u8; 7] {
        match self {
            // Surface, reflections, see-through, caustics, shafts, foam, thrown water.
            Self::Low => [0, 0, 0, 0, 0, 0, 0],
            Self::Medium => [1, 1, 1, 1, 1, 1, 1],
            Self::High => [2, 2, 2, 3, 3, 2, 1],
            Self::Ultra => [2, 2, 2, 3, 4, 2, 1],
        }
    }
}

/// A level for each of the seven settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Selection {
    levels: [u8; 7],
    preset: Option<Preset>,
}

impl Default for Selection {
    fn default() -> Self {
        Preset::High.into()
    }
}

impl From<Preset> for Selection {
    fn from(preset: Preset) -> Self {
        Self {
            levels: preset.levels(),
            preset: Some(preset),
        }
    }
}

impl Selection {
    /// A level for each setting, in [`Setting::ALL`] order. Levels above a setting's highest
    /// are held at its highest.
    #[must_use]
    pub fn levels(levels: [u8; 7]) -> Self {
        let mut selection = Self {
            levels,
            preset: None,
        };
        for setting in Setting::ALL {
            selection.levels[setting.index()] = levels[setting.index()].min(setting.highest());
        }
        selection.preset = Preset::ALL
            .into_iter()
            .find(|preset| preset.levels() == selection.levels);
        selection
    }

    /// The same selection with one setting at another level.
    #[must_use]
    pub fn with(self, setting: Setting, level: u8) -> Self {
        let mut levels = self.levels;
        levels[setting.index()] = level;
        Self::levels(levels)
    }

    /// One setting's level.
    #[must_use]
    pub const fn level(self, setting: Setting) -> u8 {
        self.levels[setting.index()]
    }

    /// The name of one setting's level.
    #[must_use]
    pub const fn level_name(self, setting: Setting) -> &'static str {
        setting.levels()[self.levels[setting.index()] as usize]
    }

    /// The preset whose levels these are, if any.
    #[must_use]
    pub const fn preset(self) -> Option<Preset> {
        self.preset
    }

    /// Parse a preset name, or a comma-separated list of `setting=level` pairs applied over
    /// High, where a level is its index or its name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(preset) = Preset::parse(text) {
            return Some(preset.into());
        }
        let mut selection = Self::default();
        for pair in text.split(',').filter(|pair| !pair.trim().is_empty()) {
            let (name, level) = pair.split_once('=')?;
            let setting = Setting::parse(name.trim())?;
            let level = level.trim();
            let level = level.parse::<u8>().ok().or_else(|| {
                setting
                    .levels()
                    .iter()
                    .position(|candidate| *candidate == level)
                    .and_then(|index| u8::try_from(index).ok())
            })?;
            if level > setting.highest() {
                return None;
            }
            selection = selection.with(setting, level);
        }
        Some(selection)
    }
}

impl std::fmt::Display for Selection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(preset) = self.preset {
            return f.write_str(preset.name());
        }
        for (index, setting) in Setting::ALL.into_iter().enumerate() {
            if index != 0 {
                f.write_str(",")?;
            }
            write!(f, "{}={}", setting.name(), self.level(setting))?;
        }
        Ok(())
    }
}

/// What the device offers that a level may need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    /// Largest storage buffer binding, in bytes.
    pub max_storage_buffer_binding_size: u64,
    /// Largest buffer, in bytes.
    pub max_buffer_size: u64,
}

impl Default for Support {
    fn default() -> Self {
        Self {
            max_storage_buffer_binding_size: u64::MAX,
            max_buffer_size: u64::MAX,
        }
    }
}

impl Support {
    /// The support a device's limits give.
    #[must_use]
    pub fn from_limits(limits: &wgpu::Limits) -> Self {
        Self {
            max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
            max_buffer_size: limits.max_buffer_size,
        }
    }
}

/// One setting that runs lower than it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lowered {
    /// The setting.
    pub setting: Setting,
    /// The level asked for.
    pub asked: u8,
    /// The level that runs.
    pub runs: u8,
    /// Why the asked level cannot run.
    pub reason: &'static str,
}

/// A selection resolved against the scene's profile and the device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    /// What the scene asked for.
    pub asked: Selection,
    /// What runs. Equal to `asked` except where a level resolved lower.
    pub runs: Selection,
    /// Each setting that resolved lower, and why.
    pub lowered: Vec<Lowered>,
    /// Settings whose capability the scene's profile leaves out. Nothing is prepared for them
    /// at any level.
    pub absent: Vec<Setting>,
}

/// Which presentation capabilities a scene's profile asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each presentation capability is independently admitted"
)]
pub(crate) struct Present {
    pub(crate) optics: bool,
    pub(crate) mirrors: bool,
    pub(crate) caustics: bool,
    pub(crate) shafts: bool,
    pub(crate) foam: bool,
    pub(crate) thrown_water: bool,
}

/// Bytes of the caustic ray buffer, which every caustic level but off binds as storage.
pub(crate) const CAUSTIC_RAY_BYTES: u64 = crate::caustics::RAY_BYTES;

/// Resolve a selection against what the profile asks for and what the device offers.
#[must_use]
pub(crate) fn resolve(asked: Selection, present: Present, support: Support) -> Resolved {
    let mut runs = asked;
    let mut lowered = Vec::new();
    let mut lower = |runs: &mut Selection, setting, level, reason| {
        let from = runs.level(setting);
        if level < from {
            *runs = runs.with(setting, level);
            lowered.push(Lowered {
                setting,
                asked: asked.level(setting),
                runs: level,
                reason,
            });
        }
    };
    if present.caustics
        && (CAUSTIC_RAY_BYTES > support.max_storage_buffer_binding_size
            || CAUSTIC_RAY_BYTES > support.max_buffer_size)
    {
        lower(
            &mut runs,
            Setting::Caustics,
            0,
            "the device's storage binding cannot hold the caustic rays",
        );
    }
    if present.shafts && present.caustics && runs.level(Setting::Caustics) == 0 {
        lower(
            &mut runs,
            Setting::Shafts,
            0,
            "shafts march the caustics' Sun path, which is off",
        );
    }
    let absent = Setting::ALL
        .into_iter()
        .filter(|setting| match setting {
            Setting::SurfaceDetail => false,
            Setting::Reflections | Setting::SeeThroughWater => !present.optics,
            Setting::Caustics => !present.caustics,
            Setting::Shafts => !(present.shafts && present.caustics),
            Setting::Foam => !present.foam,
            Setting::ThrownWater => !present.thrown_water,
        })
        .collect();
    Resolved {
        asked,
        runs,
        lowered,
        absent,
    }
}

/// The knob values one setting's level holds. High's levels hold the values the water
/// prepared before presets, so they are each knob's declared default.
fn knob_values(setting: Setting, level: u8) -> &'static [(&'static str, u32)] {
    use crate::caustics::quality as light;
    match (setting, level) {
        (Setting::SurfaceDetail, 0) => &[
            (
                "water.field_cache_levels",
                thrum_sea::MIN_ACTIVE_CACHE_LEVELS,
            ),
            ("water.field_cache_cadence", 2),
            ("water.visual_cascade_cadence", 2),
            ("water.surface_mesh_density", 1),
        ],
        (Setting::SurfaceDetail, 1) => &[
            ("water.field_cache_levels", thrum_sea::LEVELS - 1),
            ("water.field_cache_cadence", 1),
            ("water.visual_cascade_cadence", 2),
            ("water.surface_mesh_density", 2),
        ],
        (Setting::SurfaceDetail, _) => &[
            ("water.field_cache_levels", thrum_sea::LEVELS),
            ("water.field_cache_cadence", 1),
            ("water.visual_cascade_cadence", 1),
            ("water.surface_mesh_density", 2),
        ],
        // Low keeps the trace's whole reach and slope so a far shore on screen still reflects;
        // it saves its cost in coarser steps and in drawing no mirror view.
        (Setting::Reflections, 0) => &[
            ("water.reflection_steps", 16),
            ("water.reflection_reach", 100),
            ("water.reflection_slope_allowance", 100),
            ("water.reflection_mirror_limit", 100),
        ],
        (Setting::Reflections, 1) => &[
            ("water.reflection_steps", 32),
            ("water.reflection_reach", 100),
            ("water.reflection_slope_allowance", 100),
            ("water.reflection_mirror_limit", 100),
            ("water.mirror_view_count", 1),
            ("water.mirror_view_extent", 37),
        ],
        (Setting::Reflections, _) => &[
            ("water.reflection_steps", 48),
            ("water.reflection_reach", 100),
            ("water.reflection_slope_allowance", 100),
            ("water.reflection_mirror_limit", 100),
            ("water.mirror_view_count", 2),
            ("water.mirror_view_extent", 50),
        ],
        (Setting::SeeThroughWater, 0) => &[
            ("water.sight_depth", 75),
            ("water.gather_resolution_divisor", 2),
        ],
        (Setting::SeeThroughWater, 1) => &[
            ("water.sight_depth", 100),
            ("water.gather_resolution_divisor", 2),
        ],
        (Setting::SeeThroughWater, _) => &[
            ("water.sight_depth", 100),
            ("water.gather_resolution_divisor", 1),
        ],
        (Setting::Caustics | Setting::Shafts, 0) | (Setting::ThrownWater, _) => &[],
        // Coarse caustics save their cost in a coarser cell and a smaller window. They keep
        // every depth rung and evaluate every frame: a deep bed's light is a broad, soft net,
        // and a ladder cut short would show it a shallow, sharp one instead; a net that jumps
        // every other frame reads as a twinkle. Neither is less detail.
        (Setting::Caustics, 1) => &[
            (light::WINDOW, 15),
            (light::CELL, 2),
            (light::RUNGS, 13),
            (light::CADENCE, 1),
        ],
        (Setting::Caustics, 2) => &[
            (light::WINDOW, 15),
            (light::CELL, 1),
            (light::RUNGS, 9),
            (light::CADENCE, 1),
        ],
        (Setting::Caustics, _) => &[
            (light::WINDOW, 18),
            (light::CELL, 1),
            (light::RUNGS, 13),
            (light::CADENCE, 1),
        ],
        (Setting::Shafts, 1) => &[(light::STEPS, 8), (light::RESOLUTION, 4)],
        (Setting::Shafts, 2) => &[(light::STEPS, 12), (light::RESOLUTION, 3)],
        (Setting::Shafts, 3) => &[(light::STEPS, 16), (light::RESOLUTION, 2)],
        (Setting::Shafts, _) => &[(light::STEPS, 32), (light::RESOLUTION, 2)],
        // The least foam saves by its cadence. A fine level of 128 cells ends 16 m from the camera,
        // beside a chased craft, where the coarse level's 2 m cells show as a slab with straight edges.
        (Setting::Foam, 0) => &[("water.foam_level_size", 192), ("water.foam_cadence", 2)],
        (Setting::Foam, 1) => &[("water.foam_level_size", 192), ("water.foam_cadence", 1)],
        (Setting::Foam, _) => &[
            ("water.foam_level_size", crate::foam::LEVEL_SIDE),
            ("water.foam_cadence", 1),
        ],
    }
}

/// The value a selection holds for one knob, when a setting governs it.
pub(crate) fn knob_value(selection: Selection, name: &str) -> Option<u32> {
    Setting::ALL.into_iter().find_map(|setting| {
        knob_values(setting, selection.level(setting))
            .iter()
            .find(|(knob, _)| *knob == name)
            .map(|&(_, value)| value)
    })
}

/// Set each governed knob to the selection's value, with governor steps that start at it and
/// never exceed it. A knob whose declared steps fall in value is better higher; one whose
/// steps rise is better lower.
pub(crate) fn shape(settings: &QualitySettings, selection: Selection) -> QualitySettings {
    let knobs = settings
        .knobs()
        .iter()
        .cloned()
        .map(|mut knob: QualityKnob| {
            if let Some(value) = knob_value(selection, &knob.name) {
                let value = value.clamp(*knob.range.start(), *knob.range.end());
                knob.governor_steps = knob.governor_steps.map(|[normal, middle, low]| {
                    let higher_is_better = low <= normal;
                    let bound = |step: u32| {
                        if higher_is_better {
                            step.min(value)
                        } else {
                            step.max(value)
                        }
                    };
                    [value, bound(middle), bound(low)]
                });
                knob.value = value;
            }
            knob
        })
        .collect();
    QualitySettings::new(knobs).expect("shaped water quality declarations")
}

/// Precision policy for registered river intersections at presentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RiverDepth {
    /// Keep the original residual targets and trial limits everywhere.
    #[default]
    Full,
    /// Also accept an owned crossing bounded in depth and projected area.
    Play,
}

#[derive(Default)]
pub(crate) struct Requests {
    pub(crate) selection: Option<Selection>,
    depth: Option<RiverDepth>,
}

/// Asks for another quality selection while the water runs. Clones share one request.
#[derive(Clone, Default)]
pub struct Control(pub(crate) std::sync::Arc<std::sync::Mutex<Requests>>);

impl std::fmt::Debug for Control {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Control").field(&self.pending()).finish()
    }
}

impl Control {
    /// Ask for a selection. A later request before the water re-prepares replaces it.
    ///
    /// # Panics
    /// If another holder of the request panicked while holding it.
    pub fn request(&self, selection: impl Into<Selection>) {
        self.0.lock().expect("water quality request").selection = Some(selection.into());
    }

    /// The selection asked for and not yet applied.
    ///
    /// # Panics
    /// If another holder of the request panicked while holding it.
    #[must_use]
    pub fn pending(&self) -> Option<Selection> {
        self.0.lock().expect("water quality request").selection
    }

    /// Set the river depth knob at the next view without reallocating water.
    /// No effect on a view without a prepared flow field.
    /// # Panics
    /// If another holder of the request panicked while holding it.
    pub fn request_river_depth(&self, depth: RiverDepth) {
        self.0.lock().expect("water quality request").depth = Some(depth);
    }

    pub(crate) fn take_depth(&self) -> Option<RiverDepth> {
        self.0.lock().expect("water quality request").depth.take()
    }
}

#[cfg(test)]
mod tests;
