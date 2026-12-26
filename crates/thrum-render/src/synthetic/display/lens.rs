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
pub struct LensShader(fn(bool) -> String);

impl LensShader {
    /// The engine's lens. Naming it is what links its text.
    #[must_use]
    pub const fn engine() -> Self {
        Self(source)
    }

    pub(super) fn source(self, glow: bool) -> String {
        (self.0)(glow)
    }
}

/// The text of a display through the lens, of a picture with a glow or without one.
pub(crate) fn source(glow: bool) -> String {
    let display = if glow {
        display_text!(wgsl!("synthetic/display/lens.wgsl"), glow)
    } else {
        display_text!(wgsl!("synthetic/display/lens.wgsl"))
    };
    format!(
        "const LENS_BEND: f32 = {BEND:?};\nconst LENS_FRINGE: f32 = {FRINGE:?};\nconst LENS_GRAIN: f32 = {GRAIN:?};\nconst LENS_ROUGH: f32 = {ROUGH:?};\n{display}",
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

    /// The pixel of an unbent picture that a bent one shows at `pixel`.
    pub(crate) fn pixel_behind(bend: f32, pixel: [u32; 2], extent: [u32; 2]) -> [u32; 2] {
        let size = extent.map(|side| side as f32);
        let away = [0, 1].map(|axis| pixel[axis] as f32 + 0.5 - size[axis] * 0.5);
        let corner = size[0].hypot(size[1]) * 0.5;
        let r = away[0].hypot(away[1]) / corner;
        let nearer = Self::bent(bend, r * r);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "held to the picture"
        )]
        [0, 1].map(|axis| {
            let at = away[axis] * nearer + size[axis] * 0.5;
            at.clamp(0.0, size[axis] - 1.0) as u32
        })
    }

    /// The box round what a bent picture shows of a box in an unbent one: left, top, right, bottom.
    pub(crate) fn box_before(bend: f32, filled: [f32; 4], extent: [u32; 2]) -> [f32; 4] {
        if bend <= 0.0 {
            return filled;
        }
        let half = extent.map(|side| side as f32 * 0.5);
        let corner = half[0].hypot(half[1]);
        let mut whole = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        let [left, top, right, bottom] = filled;
        for x in [left, left.midpoint(right), right] {
            for y in [top, top.midpoint(bottom), bottom] {
                let away = [x - half[0], y - half[1]];
                let far = away[0].hypot(away[1]) / corner;
                // The answer of r · bent(r²) = far, by Newton's steps.
                let bow = bend * BEND;
                let mut r = far;
                for _ in 0..4 {
                    r -= (r + bow * r * r * r - far * (1.0 + bow)) / (1.0 + 3.0 * bow * r * r);
                }
                let farther = if far > 0.0 { r / far } else { 1.0 };
                let at = [0, 1].map(|axis| away[axis] * farther + half[axis]);
                whole = [
                    whole[0].min(at[0]),
                    whole[1].min(at[1]),
                    whole[2].max(at[0]),
                    whole[3].max(at[1]),
                ];
            }
        }
        whole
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

    #[test]
    fn a_pixel_and_a_box_go_through_the_bend_and_back() {
        let extent = [960, 540];
        assert_eq!(
            LensPicture::pixel_behind(0.0, [700, 100], extent),
            [700, 100]
        );
        for shown in [[700, 100], [480, 270], [3, 500]] {
            let behind = LensPicture::pixel_behind(1.0, shown, extent);
            let [x, y] = behind.map(|axis| axis as f32 + 0.5);
            let back = LensPicture::box_before(1.0, [x, y, x, y], extent);
            for axis in 0..2 {
                assert!((back[axis] - shown[axis] as f32 - 0.5).abs() < 1.3);
            }
        }
        let still = LensPicture::box_before(0.0, [1.0, 2.0, 3.0, 4.0], extent);
        assert!(
            still
                .iter()
                .zip([1.0, 2.0, 3.0, 4.0])
                .all(|(a, b)| (a - b).abs() < 1e-6)
        );
    }
}
