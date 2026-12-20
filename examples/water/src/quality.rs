//! The water's quality preset in this example: a launch value and a control.
//!
//! `main` sets the launch selection from `THRUM_WATER_QUALITY` or the page's `quality=`
//! parameter before any scene is built, and every scene builds its water at it. Scenes with a
//! panel also offer the `water.quality` choice, which asks the running water for another preset.

use std::sync::Mutex;
use thrum_app::sky::{ControlId, Controls, Text};
use thrum_water::quality::{Control, Preset, Resolved, Selection};

static PROJECTION: Mutex<Option<thrum_water::CausticProjection>> = Mutex::new(None);

/// Select the requested caustic projection before constructing the scene.
///
/// # Panics
/// If another holder panicked, or the launch value is invalid.
pub fn set_projection(value: Option<&str>) {
    *PROJECTION.lock().expect("launch projection") = value.map(|name| match name {
        "auto" => thrum_water::CausticProjection::Automatic,
        "sheets" => thrum_water::CausticProjection::Sheets,
        "cells" => thrum_water::CausticProjection::Cells,
        _ => panic!("projection must be auto, sheets or cells"),
    });
}

pub(crate) fn projection() -> thrum_water::CausticProjection {
    PROJECTION
        .lock()
        .expect("launch projection")
        .unwrap_or_default()
}

static LAUNCH: Mutex<Option<Selection>> = Mutex::new(None);

/// Choices of the panel's quality control, from least to most.
pub const CHOICES: &[&str] = &["low", "medium", "high", "ultra"];

/// Set the selection every scene built afterwards starts at.
///
/// # Panics
/// If a previous holder of the launch value panicked.
pub fn set_launch(selection: Selection) {
    *LAUNCH.lock().expect("launch quality") = Some(selection);
}

/// The launch selection: High unless one was set.
///
/// # Panics
/// If a previous holder of the launch value panicked.
#[must_use]
pub fn launch() -> Selection {
    LAUNCH.lock().expect("launch quality").unwrap_or_default()
}

// Use the prepared scene's contact visibility for solid receivers. The
// mirrored view has its own projection and never samples this history.
pub(crate) fn light_scene(
    game: thrum_app::sky::SkyGame,
    quality: Selection,
) -> Result<thrum_app::sky::SkyGame, Box<dyn std::error::Error>> {
    use thrum_render::capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest};
    let game = game
        .with_nightglow()
        .with_sdr_tone_map(thrum_render::synthetic::SdrToneMap::Filmic);
    match quality.preset() {
        None | Some(Preset::Low | Preset::Medium) => Ok(game),
        Some(Preset::High | Preset::Ultra) => Ok(game.with_ambient_occlusion(
            AmbientOcclusionRequest::Radius {
                metres: 0.6,
                preferred: AmbientOcclusionMethod::ScreenSpace,
            },
        )?),
    }
}

/// The panel's quality choice and the request it drives.
pub(crate) struct QualityControl {
    choice: Text,
    status: ControlId,
    control: Control,
    applied: Mutex<String>,
}

impl QualityControl {
    /// Declare `water.quality` and its status table.
    pub(crate) fn new(
        controls: &mut Controls,
        control: Control,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let launch = launch();
        let default = launch.preset().unwrap_or(Preset::High).name();
        let choice = controls.text_choices("water.quality", "Water quality", default, CHOICES)?;
        controls.table("water.quality_status", "Water quality resolved")?;
        let status = controls.lookup("water.quality_status")?;
        Ok(Self {
            choice,
            status,
            control,
            applied: Mutex::new(default.to_owned()),
        })
    }

    /// Ask for the chosen preset when the choice changes.
    pub(crate) fn apply(&self, controls: &Controls) {
        let chosen = controls.text_of(self.choice);
        let mut applied = self.applied.lock().expect("applied quality");
        if *applied != chosen
            && let Some(preset) = Preset::parse(chosen)
        {
            self.control.request(preset);
            chosen.clone_into(&mut applied);
        }
    }

    /// Show what was asked, what runs and why any setting runs lower.
    pub(crate) fn show(&self, controls: &mut Controls, resolved: Option<&Resolved>) {
        controls.replace_rows(self.status, rows(resolved));
    }
}

/// The rows a page or panel shows for a resolved selection.
#[must_use]
pub fn rows(resolved: Option<&Resolved>) -> Vec<(String, String)> {
    let Some(resolved) = resolved else {
        return vec![("Water quality".into(), "not prepared".into())];
    };
    let mut rows = vec![
        ("Asked".into(), resolved.asked.to_string()),
        ("Runs".into(), resolved.runs.to_string()),
    ];
    if resolved.lowered.is_empty() {
        rows.push(("Resolved lower".into(), "none".into()));
    }
    for lowered in &resolved.lowered {
        rows.push((
            format!("{} resolved lower", lowered.setting.name()),
            format!(
                "{} → {}: {}",
                lowered.setting.levels()[usize::from(lowered.asked)],
                lowered.setting.levels()[usize::from(lowered.runs)],
                lowered.reason
            ),
        ));
    }
    rows
}

/// River depth is a presentation knob. Only a choice change sends a
/// request, so a client can also set the knob on the host.
pub(crate) struct RiverControl {
    choice: Text,
    control: Control,
    previous: std::cell::Cell<thrum_water::quality::RiverDepth>,
}

impl RiverControl {
    pub(crate) fn new(
        controls: &mut Controls,
        control: Control,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            choice: controls.text_choices(
                "river.depth",
                "River depth",
                "full",
                &["full", "play"],
            )?,
            control,
            previous: std::cell::Cell::default(),
        })
    }
    pub(crate) fn apply(&self, c: &Controls) {
        use thrum_water::quality::RiverDepth;
        let depth = match c.text_of(self.choice) {
            "play" => RiverDepth::Play,
            _ => RiverDepth::Full,
        };
        if self.previous.replace(depth) != depth {
            self.control.request_river_depth(depth);
        }
    }
}
