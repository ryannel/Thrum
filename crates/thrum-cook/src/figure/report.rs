//! What a model was found to walk by, for `thrum figure`.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{Use, step::Slide};
use crate::material::Model;
use crate::rig::Gaits;
use crate::{CookError, document::guarded};

/// A foot that slides further than this in its clip has a note, in metres.
const TOLD: f32 = 0.02;

/// What a model was found to walk by.
#[doc(hidden)]
#[derive(Clone, Debug, Serialize)]
pub struct FigureReport {
    /// How many joints it has.
    pub joints: usize,
    /// The bones of each leg, from the thigh.
    pub legs: Vec<Vec<String>>,
    /// The joints that its neck and head turn by.
    pub looks_with: Vec<String>,
    pub clips: Vec<FigureClip>,
    /// The uses that no clip was found for.
    pub not_found: Vec<&'static str>,
    /// Clips that a figure goes without, in whole sentences.
    pub notes: Vec<String>,
    /// Why it cannot walk, when it cannot.
    pub missing: Option<String>,
    /// The files it was read from besides its own.
    pub files: Vec<PathBuf>,
}

/// One clip of it.
#[doc(hidden)]
#[derive(Clone, Debug, Serialize)]
pub struct FigureClip {
    pub name: String,
    pub used_as: String,
    pub seconds: f32,
    /// In metres a second.
    pub speed: Option<f32>,
    /// How far a foot slides in the clip itself, in metres.
    pub slides: Option<f32>,
    /// What to look at in it.
    pub note: Option<String>,
}

/// What the model at `path` under `root` walks by.
#[doc(hidden)]
pub fn sdk_figure(root: &Path, path: &Path) -> Result<FigureReport, CookError> {
    let bytes = crate::fs::read(path)?;
    guarded(|| {
        let model = Model::read(root, path.strip_prefix(root).unwrap_or(path), &bytes)?;
        let seconds = crate::mesh::measure(path, &model)?.seconds;
        let gaits = crate::rig::gaits(path, &model)?;
        let lacks = || {
            super::lacks(&model.clip_names(), model.figure.as_ref())
                .unwrap_or("its clips hold no pose")
        };
        let missing = match &gaits {
            None => Some(lacks().to_owned()),
            Some(gaits) => gaits.missing.clone(),
        };
        let mut report = FigureReport {
            joints: gaits.as_ref().map_or(0, |gaits| gaits.names.len() - 1),
            legs: Vec::new(),
            looks_with: Vec::new(),
            clips: Vec::new(),
            not_found: Vec::new(),
            notes: gaits.iter().flat_map(|gaits| gaits.notes.clone()).collect(),
            missing,
            files: model.buffers.iter().map(|file| root.join(file)).collect(),
        };
        if let Some(gaits) = &gaits {
            let name = |joint: u32| gaits.names[joint as usize].clone();
            let legs = gaits.set.legs.iter();
            report.legs = legs
                .map(|leg| leg.chain().iter().copied().map(name).collect())
                .collect();
            let heads = gaits.set.bends.iter().map(|bend| name(bend.joint));
            report.looks_with = heads
                .filter(|name| {
                    let name = name.to_lowercase();
                    name.contains("neck") || name.contains("head")
                })
                .collect();
        }
        for (index, clip) in model.clips.iter().enumerate() {
            report
                .clips
                .push(row(&clip.name, index, seconds[index], gaits.as_ref()));
        }
        // Clips that it walks by come first, in the order of their uses.
        let used = |name: &str| {
            let place = |used: &(usize, Use)| model.clips[used.0].name == name;
            let uses = gaits.as_ref().map(|gaits| &gaits.uses);
            uses.and_then(|uses| uses.iter().position(place))
        };
        report
            .clips
            .sort_by_key(|clip| used(&clip.name).unwrap_or(usize::MAX));
        report.not_found = [Use::Jump, Use::Fall, Use::Land, Use::Climb]
            .into_iter()
            .filter(|_| report.missing.is_none())
            .filter(|kind| report.clips.iter().all(|clip| clip.used_as != kind.word()))
            .map(Use::word)
            .collect();
        Ok(report)
    })
}

pub(crate) fn row(name: &str, index: usize, seconds: f32, gaits: Option<&Gaits>) -> FigureClip {
    let used = gaits
        .filter(|gaits| gaits.missing.is_none())
        .and_then(|gaits| gaits.uses.iter().find(|(clip, _)| *clip == index));
    let slide = gaits.and_then(|gaits| gaits.slides.get(&index));
    let note = slide.filter(|slide| slide.far > TOLD).map(|slide| {
        let foot = gaits.map_or("a foot", |gaits| gaits.set.legs[slide.leg].name());
        why(foot, slide)
    });
    FigureClip {
        name: name.to_owned(),
        used_as: used.map_or("own clip", |(_, kind)| kind.word()).to_owned(),
        seconds,
        speed: gaits.and_then(|gaits| gaits.pace(name)),
        slides: used.and(slide).map(|slide| slide.far),
        note,
    }
}

fn why(foot: &str, slide: &Slide) -> String {
    let why = if slide.landing {
        "it still moves as it comes down"
    } else {
        "it moves off before it lifts"
    };
    format!(
        "{foot} slides at {:.2}-{:.2} s: {why}",
        slide.from, slide.to
    )
}
