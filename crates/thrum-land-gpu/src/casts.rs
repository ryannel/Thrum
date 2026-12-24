//! What the ground tells the Sun's maps: which of it slid since the last submitted picture.
//!
//! A map of the Sun is kept until something in it moves by enough of its texels to see. The ground
//! stands still but for the last part of each ring, where it slides onto the coarser ground as the
//! eye goes by. A whole slide takes the eye the depth of that part, so a walk moves the ground by a
//! millimetre or two in a picture, and only the maps that reach the end of a ring hear of it.
use std::{collections::HashMap, sync::Arc};

use thrum_land::Land;
use thrum_render::contribution::{CasterChanges, ShadowBounds};

use crate::select::{Cone, Eye, PATCH, Patch, RING, START};

/// A patch as one picture casts it.
#[derive(Clone, Copy)]
pub(crate) struct Lying {
    pub(crate) patch: Patch,
    pub(crate) bounds: ShadowBounds,
    /// How far a vertex of it slides in all, at the most, in metres. Zero for the coarsest ground.
    pub(crate) slides: f32,
}

/// The ground of one picture.
pub(crate) struct Cast {
    pub(crate) land: Arc<Land>,
    pub(crate) eye: Eye,
    pub(crate) bounds: ShadowBounds,
    pub(crate) patches: Vec<Lying>,
    pub(crate) cones: Vec<Cone>,
}

impl Cast {
    /// The ground beside it that has not come yet, or is coming up.
    fn late(&self, patch: Patch) -> &[Cone] {
        let [first, count] = patch.cones.map(|at| usize::try_from(at).unwrap_or(0));
        self.cones.get(first..first + count).unwrap_or(&[])
    }

    /// The most that the distance of any cell from the eye changed, as the lens has it.
    fn passed(&self, before: &Self) -> f32 {
        let (now, then) = (self.eye, before.eye);
        let walked = (now.at[0] - then.at[0]).hypot(now.at[1] - then.at[1]);
        let zoomed = (now.lens - then.lens).abs();
        let farthest = if zoomed > 0.0 {
            farthest(now, [0.0; 2], self.land.cells().map(whole))
        } else {
            0.0
        };
        now.lens.max(then.lens) * walked + zoomed * farthest
    }

    /// The most a vertex of a patch slid while no distance from the eye changed by more than
    /// `passed`. Infinite where the patch may have been another one.
    fn slid(&self, lying: &Lying, passed: f32) -> f32 {
        let Patch { corner, level, .. } = lying.patch;
        let ring = RING * whole(1 << level);
        let low = corner.map(whole);
        let high = corner.map(|at| whole(at + (PATCH << level)));
        // What pretends to a distance may slide anywhere.
        let far = if self.late(lying.patch).is_empty() {
            self.eye.lens * farthest(self.eye, low, high)
        } else {
            f32::INFINITY
        };
        if lying.slides <= 0.0 || far + passed <= START * ring {
            return 0.0;
        }
        let share = passed / (ring * (1.0 - START));
        if share < 1.0 {
            share * lying.slides
        } else {
            f32::INFINITY
        }
    }
}

/// Cells from the eye to the farthest corner of a square.
fn farthest(eye: Eye, low: [f32; 2], high: [f32; 2]) -> f32 {
    let along = |axis: usize| (eye.at[axis] - low[axis]).max(high[axis] - eye.at[axis]);
    along(0).hypot(along(1))
}

fn whole(value: i32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "cells are far fewer than 2^24")]
    let value = value as f32;
    value
}

/// Tell the maps where the ground is not what the last submitted picture cast.
pub(crate) fn changes(before: Option<&Cast>, now: Option<&Cast>, out: &mut CasterChanges) {
    let (before, now) = match (before, now) {
        (Some(before), Some(now)) if Arc::ptr_eq(&before.land, &now.land) => (before, now),
        _ => {
            for cast in before.into_iter().chain(now) {
                out.replaced(cast.bounds);
            }
            return;
        }
    };
    let passed = now.passed(before);
    for (cast, other) in [(before, now), (now, before)] {
        let known: HashMap<_, _> = other
            .patches
            .iter()
            .map(|lying| (lying.patch, other.late(lying.patch)))
            .filter(|(_, late)| !late.is_empty())
            .map(|(patch, late)| ((patch.corner, patch.level), late))
            .collect();
        for lying in &cast.patches {
            let (patch, late) = (lying.patch, cast.late(lying.patch));
            let waits = late.is_empty() || known.get(&(patch.corner, patch.level)) == Some(&late);
            if waits {
                out.moved(lying.bounds, cast.slid(lying, passed));
            } else {
                out.replaced(lying.bounds);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{Drawn, Pages};
    use thrum_land::{Heights, Noise, Number, Soil};

    const CELLS: i32 = 512;

    /// Crags with humps on them, by the corner of a cell two metres wide.
    fn height(noise: Noise, x: Number, z: Number) -> Number {
        let n = Number::literal;
        n(70.0) * noise.ridges(x, z, n(380.0)) + n(6.0) * noise.hills(x, z, n(70.0))
    }

    /// The ground as a picture from a place casts it, once all of it has come.
    fn cast(pages: &mut Pages, at: [f32; 2]) -> Cast {
        let eye = Eye { at, lens: 1.0 };
        let mut drawn = Drawn::default();
        loop {
            pages.draw(eye, None, &mut drawn);
            if pages
                .wants
                .iter()
                .all(|want| pages.source(want.key).is_some())
            {
                break;
            }
            for (want, page) in crate::maker::make_all(&pages.land, &pages.wants) {
                pages.accept(want, page);
            }
            pages.paint(usize::MAX);
        }
        Cast {
            land: Arc::clone(&pages.land),
            eye,
            bounds: pages.bounds().unwrap(),
            patches: drawn.lying,
            cones: drawn.selection.cones,
        }
    }

    /// How far a vertex has slid, as the shader works it out.
    fn share(eye: Eye, level: u8, place: [i32; 2]) -> f32 {
        let ring = RING * whole(1 << level);
        let [x, z] = [0, 1].map(|axis| whole(place[axis]) - eye.at[axis]);
        ((x.hypot(z) - ring * START) / (ring * (1.0 - START))).clamp(0.0, 1.0)
    }

    #[test]
    fn the_maps_hear_of_every_vertex_that_slides_and_of_no_ground_that_lies_still() {
        let noise = Noise::new(44);
        let cell = Number::literal(2.0);
        let rule = Heights::Rule(Box::new(move |x, z| height(noise, x, z)));
        let soils = vec![Soil::default()];
        let land = Land::new([CELLS; 2], cell, [Number::ZERO; 2], rule, soils).unwrap();
        let noise = Noise::new(44);
        let level = |place: [i32; 2]| {
            let [x, z] = place.map(|at| Number::literal(whole(at)) * cell);
            crate::pages::float(height(noise, x, z))
        };
        let mut pages = Pages::new(Arc::new(land));
        let mut before = cast(&mut pages, [150.0, 170.0]);
        let (mut slid, mut still, mut taken) = (0.0_f32, 0, 0);
        for step in 1..16_i16 {
            let now = cast(&mut pages, [150.0 + 0.9 * f32::from(step), 170.0]);
            let passed = now.passed(&before);
            assert!((passed - 0.9).abs() < 1e-3);
            for lying in &now.patches {
                let patch = lying.patch;
                let told = now.slid(lying, passed);
                still += usize::from(told <= 0.0);
                if !before.patches.iter().any(|old| old.patch == patch) {
                    continue;
                }
                let stride = 1 << patch.level;
                for at in 0..(PATCH + 1) * (PATCH + 1) {
                    let grid = [at % (PATCH + 1), at / (PATCH + 1)];
                    let place = [0, 1].map(|axis| patch.corner[axis] + grid[axis] * stride);
                    let even = [0, 1].map(|axis| place[axis] - (grid[axis] & 1) * stride);
                    let by =
                        share(now.eye, patch.level, place) - share(before.eye, patch.level, place);
                    if by.abs() <= 0.0 {
                        continue;
                    }
                    let along = [0, 1].map(|axis| whole(place[axis] - even[axis]) * 2.0);
                    let went =
                        by.abs() * along[0].hypot(along[1]).hypot(level(place) - level(even));
                    slid = slid.max(went);
                    assert!(went <= told + 1e-4, "{place:?} slid {went} m of {told}");
                }
            }
            // Where the level changed, the finer patch says that it slid.
            for (cast, other) in [(&before, &now), (&now, &before)] {
                let finer = cast.patches.iter().filter(|lying| {
                    let [x, z] = lying.patch.corner;
                    other.patches.iter().any(|over| {
                        let [from_x, from_z] = over.patch.corner;
                        let side = PATCH << over.patch.level;
                        over.patch.level > lying.patch.level
                            && (from_x..from_x + side).contains(&x)
                            && (from_z..from_z + side).contains(&z)
                    })
                });
                for lying in finer {
                    taken += 1;
                    let told = cast.slid(lying, passed);
                    assert!(told > 0.0, "{:?} went unheard", lying.patch);
                }
            }
            before = now;
        }
        assert!(
            slid > 0.1 && still > 300 && taken > 0,
            "{slid} {still} {taken}"
        );
        // Somebody who jumps finds the ground of any other place.
        let far = cast(&mut pages, [400.0, 420.0]);
        let passed = far.passed(&before);
        let moved = |lying: &&Lying| far.slid(lying, passed).is_infinite();
        assert!(far.patches.iter().filter(moved).count() > 20);
    }
}
