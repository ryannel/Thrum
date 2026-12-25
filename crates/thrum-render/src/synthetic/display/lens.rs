//! A lens in front of the picture, drawn by the display pass that already runs.
//!
//! A program that puts no lens into a [`SyntheticScene`](crate::synthetic::SyntheticScene) links
//! none of this text and prepares none of these pipelines, and a picture with nothing to change is
//! drawn by the plain display.
use super::display_text;
use crate::shaders::wgsl;

/// How much further out the scene is read in a corner than in the middle at full `bend`.
const BEND: f32 = 0.25;
/// How far red and blue part from green at full `fringe`.
const FRINGE: f32 = 0.01;
/// The size of a grain in pixels, in a picture of up to 1,080 lines.
const GRAIN: f32 = 1.25;
/// How far the strongest grain lifts a colour, in the square root of its light.
const ROUGH: f32 = 0.1;

/// The text a display pass draws a lens with.
#[derive(Clone, Copy, Debug)]
pub struct LensShader(fn() -> String);

impl LensShader {
    /// The engine's lens. Naming it is what links its text.
    #[must_use]
    pub const fn engine() -> Self {
        Self(source)
    }

    pub(super) fn source(self) -> String {
        (self.0)()
    }
}

pub(crate) fn source() -> String {
    format!(
        "const LENS_BEND: f32 = {BEND:?};\nconst LENS_FRINGE: f32 = {FRINGE:?};\nconst LENS_GRAIN: f32 = {GRAIN:?};\nconst LENS_ROUGH: f32 = {ROUGH:?};\n{}",
        display_text!(wgsl!("synthetic/display/lens.wgsl")),
    )
}

/// What a lens does to one picture. Each part goes from 0 for nothing to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LensPicture {
    /// How dark the corners are.
    pub vignette: f32,
    /// How strong the film grain is.
    pub grain: f32,
    /// How far red and blue part toward the corners.
    pub fringe: f32,
    /// How far straight lines bow outward.
    pub bend: f32,
    /// The number of the picture, which chooses its grain.
    pub picture: u32,
}

impl LensPicture {
    /// How much further from the middle of the picture the scene is read than where it is shown,
    /// for a point whose distance squared is `r2`, with 1 in a corner.
    #[must_use]
    pub fn bent(bend: f32, r2: f32) -> f32 {
        (1.0 + bend * BEND * r2) / (1.0 + bend * BEND)
    }

    fn parts(self) -> [f32; 4] {
        [self.vignette, self.grain, self.fringe, self.bend]
    }

    /// Whether it changes anything.
    pub(super) fn shows(self) -> bool {
        self.parts().iter().any(|&part| part > 0.0)
    }

    pub(crate) fn valid(self) -> bool {
        self.parts().iter().all(|part| (0.0..=1.0).contains(part))
    }

    pub(super) fn words(self) -> [f32; 8] {
        let [vignette, grain, fringe, bend] = self.parts();
        let picture = f32::from_bits(self.picture);
        [vignette, grain, fringe, bend, picture, 0.0, 0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bent_picture_keeps_its_corners_and_brings_its_middle_nearer() {
        assert!((LensPicture::bent(1.0, 1.0) - 1.0).abs() < 1e-6);
        assert!((LensPicture::bent(1.0, 0.0) - 0.8).abs() < 1e-6);
        assert!((LensPicture::bent(0.0, 0.3) - 1.0).abs() < 1e-6);
    }
}
