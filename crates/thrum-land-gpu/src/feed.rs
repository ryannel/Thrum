//! What a game wants its ground to show.
use std::sync::{Arc, Mutex, PoisonError};

use thrum_asset::{Ktx2, Ktx2Format};
use thrum_land::Land;

/// A soil that Thrum makes itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MadeSoil {
    /// Meadow grass, short and a little dry.
    Grass,
    /// Grey rock, split and weathered.
    Rock,
    /// Wet brown mud with stones in it.
    Mud,
    /// Wind-packed snow.
    Snow,
    /// Rippled sand.
    Sand,
    /// Loose grey stones.
    Gravel,
}

/// The two cooked pictures of a soil, [`Self::SIDE`] pixels a side, with four bytes a pixel.
#[derive(Debug)]
pub struct SoilPictures {
    colour: Ktx2,
    shape: Ktx2,
}

impl SoilPictures {
    /// Pixels along a side.
    pub const SIDE: u32 = 1_024;

    /// The square root of the colour with the height, and the normal along x and z with the
    /// roughness and the occlusion. `None` when either is not the size and format of a soil.
    #[must_use]
    pub fn new(colour: Ktx2, shape: Ktx2) -> Option<Self> {
        let sound = |picture: &Ktx2| {
            let first = picture.levels().first();
            picture.format() == Ktx2Format::Rgba8Unorm
                && first.is_some_and(|level| {
                    [level.width, level.height, level.depth] == [Self::SIDE, Self::SIDE, 1]
                })
        };
        (sound(&colour) && sound(&shape)).then_some(Self { colour, shape })
    }

    /// The pixels of both.
    pub(crate) fn bytes(&self) -> [&[u8]; 2] {
        [&self.colour, &self.shape].map(|picture| picture.level_data(&picture.levels()[0]))
    }

    /// Its colour in light from so far off that it is one colour.
    #[must_use]
    pub fn far_colour(&self) -> [f32; 3] {
        // One pixel in 61 says as much as all of them.
        let texels = self.bytes()[0].as_chunks::<4>().0.iter().step_by(61);
        let mut sum = [0.0; 3];
        let mut count = 0.0_f32;
        for texel in texels {
            count += 1.0;
            for (sum, code) in sum.iter_mut().zip(texel) {
                *sum += (f32::from(*code) / 255.0).powi(2);
            }
        }
        sum.map(|sum| sum / count.max(1.0))
    }
}

/// Where a soil's pictures come from.
#[derive(Clone, Debug)]
pub enum Pictures {
    /// It has none, and is one material all over.
    None,
    /// Thrum makes them.
    Made(MadeSoil),
    /// The game brings them.
    Held(Arc<SoilPictures>),
    /// A flat one that lies in a sheet of the game's.
    Sheet(SheetPicture),
}

/// A picture in a sheet that is on the device.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetPicture {
    /// The sheet's pages.
    pub sheet: wgpu::TextureView,
    /// The page that it is on.
    pub page: u32,
    /// Texels of what the page holds of it: where that begins, and its size.
    pub held: [[u32; 2]; 2],
    /// How much was cut off before that, and the size of the whole picture.
    pub whole: [[u32; 2]; 2],
}

impl PartialEq for Pictures {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (Self::Made(a), Self::Made(b)) => a == b,
            (Self::Held(a), Self::Held(b)) => Arc::ptr_eq(a, b),
            (Self::Sheet(a), Self::Sheet(b)) => a == b,
            _ => false,
        }
    }
}

/// How one soil of a land looks.
#[derive(Clone, Debug, PartialEq)]
pub struct SoilLook {
    /// Its pictures.
    pub pictures: Pictures,
    /// Metres of ground they cover.
    pub covers: f32,
    /// The colour of a soil with no pictures, and otherwise what theirs is multiplied by.
    pub colour: [f32; 3],
    /// Its colour from far off, which light that comes back from it has.
    pub far_colour: [f32; 3],
    /// The roughness of a soil with no pictures.
    pub roughness: f32,
    /// How much of a soil with no pictures is metal.
    pub metal: f32,
    /// Whether it lies on cliffs, where its pictures are laid from the side.
    pub cliff: bool,
    /// The grass that stands on it.
    pub grass: Option<GrassLook>,
}

/// The grass that stands on a soil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrassLook {
    /// How tall it is, in metres.
    pub height: f32,
    /// Of the blades that a thick meadow has, how many there are.
    pub thick: f32,
    /// How much of it has died and dried, from 0 to 1.
    pub dry: f32,
    /// The colour of what is green of it.
    pub leaf: [f32; 3],
    /// Flowers a square metre, and their colour.
    pub flowers: f32,
    /// The colour of a flower.
    pub petals: [f32; 3],
}

/// A land and how each of its soils looks, in its soils' order.
#[derive(Clone, Debug)]
pub struct Shown {
    /// The ground.
    pub land: Arc<Land>,
    /// Its soils.
    pub soils: Arc<[SoilLook]>,
}

impl Shown {
    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.land, &other.land) && self.soils == other.soils
    }
}

/// The air near the ground as a picture shows it, by the rule that a game's own rules read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Air {
    /// The mean wind along x and z, in metres a second.
    pub wind: [f32; 2],
    /// How far it has carried the air since a time long gone, in metres.
    pub travel: [f64; 2],
    /// Seconds since then, for what swings by itself.
    pub seconds: f64,
    /// Three waves of gusts, each of so many whole cycles along x and along z in [`Self::TILE`]
    /// metres, with its share of the wind.
    pub gusts: [[f32; 3]; 3],
}

impl Air {
    /// Metres after which the gusts begin again.
    pub const TILE: f64 = 1_024.0;
    /// Seconds after which what swings by itself does.
    pub(crate) const BEAT: f64 = 64.0;

    /// What the mean wind is multiplied by at a point along x and z, as `breeze.wgsl` has it.
    #[must_use]
    pub fn gust(&self, at: [f64; 2]) -> f64 {
        let from = [0, 1].map(|axis| (at[axis] - self.travel[axis]) / Self::TILE);
        self.gusts.iter().fold(1.0, |gust, &wave| {
            let [x, z, share] = wave.map(f64::from);
            let turns = (x * from[0] + z * from[1]).rem_euclid(1.0);
            gust + share * (turns * std::f64::consts::TAU).sin()
        })
    }
}

/// A stretch of the way that somebody went through grass, which parts round it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Walker {
    /// Where the stretch begins and ends, along x and z.
    pub from: [f32; 2],
    /// Where it ends.
    pub to: [f32; 2],
    /// The height of the feet.
    pub height: f32,
    /// How far to either side grass is pressed aside, in metres.
    pub wide: f32,
    /// How much of that is left where the stretch begins and where it ends, from 1 while somebody
    /// stands there to 0.
    pub left: [f32; 2],
}

/// The shape of a piece of the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceShape {
    /// Flat on every side.
    Box,
    /// Round about its own upright axis.
    Cylinder,
    /// Round every way.
    Ball,
}

/// A piece of the level that stands on the ground or over it. No grass grows up through it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// Its middle in the world.
    pub middle: [f32; 3],
    /// Half its size along each of its own axes.
    pub half: [f32; 3],
    /// Its own axes in the world, each one metre long.
    pub axes: [[f32; 3]; 3],
    /// What it is like.
    pub shape: PieceShape,
}

#[derive(Debug, Default)]
struct State {
    shown: Option<Shown>,
    patient: bool,
    withheld: Option<u32>,
    stands: Option<[f32; 2]>,
    air: Air,
    walkers: Arc<[Walker]>,
    pieces: Arc<[Piece]>,
}

/// What a picture is to draw, and how.
pub(crate) struct Asked {
    pub(crate) shown: Option<Shown>,
    pub(crate) patient: bool,
    pub(crate) withheld: Option<u32>,
    pub(crate) stands: Option<[f32; 2]>,
    pub(crate) air: Air,
    pub(crate) walkers: Arc<[Walker]>,
    pub(crate) pieces: Arc<[Piece]>,
}

/// Tells a [`Ground`](crate::Ground) what to draw, from the next picture on.
#[derive(Clone, Debug, Default)]
pub struct Feed(Arc<Mutex<State>>);

impl Feed {
    /// Show this ground, or none. The same one again costs nothing.
    pub fn show(&self, shown: Option<Shown>) {
        self.state().shown = shown;
    }

    /// Wait in every picture until all it shows is there and sharp, as a still needs.
    pub fn wait(&self, wait: bool) {
        self.state().patient = wait;
    }

    /// Never bring one page in so many, so that somebody can look at ground that is late.
    pub fn withhold(&self, one_in: Option<u32>) {
        self.state().withheld = one_in;
    }

    /// Choose the ground for somebody who stands here, along x and z, and not for the camera. Two
    /// pictures from one camera then differ in nothing but what a change of level does.
    pub fn stand(&self, at: Option<[f32; 2]>) {
        self.state().stands = at;
    }

    /// Let this air blow over the grass in the next picture.
    pub fn blow(&self, air: Air) {
        self.state().air = air;
    }

    /// Let the grass part round these in the next picture, the first ones first.
    pub fn part(&self, walkers: impl Into<Arc<[Walker]>>) {
        self.state().walkers = walkers.into();
    }

    /// Let no grass grow up through these. The same ones again cost nothing.
    pub fn build(&self, pieces: Arc<[Piece]>) {
        self.state().pieces = pieces;
    }

    pub(crate) fn asked(&self) -> Asked {
        let state = self.state();
        Asked {
            shown: state.shown.clone(),
            patient: state.patient,
            withheld: state.withheld,
            stands: state.stands,
            air: state.air,
            walkers: Arc::clone(&state.walkers),
            pieces: Arc::clone(&state.pieces),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
