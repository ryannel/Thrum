//! What a model is made of, as a row of the renderer's material table, and the pictures that such rows
//! name.
use std::sync::Arc;

use thrum_asset_gpu::{CookedSource, ProductLease};
use thrum_land_gpu::{Pictures, PicturesOnShapes, SheetPicture};
use thrum_render::{
    abi::MaterialRecord,
    sprite::{SpriteSheetPublication, SpriteSheetSource},
    synthetic::laid::{self, Body, Lie},
};

use super::{
    super::super::assets::Assets,
    lands::{Cooked, MADE},
};
use crate::{
    Model, Num, Pose3d, SoilAsset,
    data::names,
    frame::model::{Cover, Laid, Material, Pattern, Shape, Solid},
};

/// How much brighter than sunlit white a surface with a glow of one is. Much brighter and the
/// picture's curve bleaches its colour, as film does.
pub(super) const GLOW: f32 = 1.2;
/// The most pictures that lie on shapes at once.
const MOST_PICTURES: usize = 64;

/// What a slot of the world is made of, and how that lies on its shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Covered {
    pub(super) material: Material,
    pub(super) lie: Lie,
}

impl From<Material> for Covered {
    fn from(material: Material) -> Self {
        Self {
            material,
            lie: Lie::default(),
        }
    }
}

/// Where a shape stands that something is laid on.
#[derive(Clone, Copy)]
pub(super) enum Stands {
    /// On an entity, which may go anywhere. The pattern goes with it.
    Free { seed: u16 },
    /// In a level, whose patterns go on from one piece to the next.
    Level { pose: Pose3d, seed: u16 },
}

impl Covered {
    /// A model's own material, laid on its shape at a scale.
    pub(super) fn new(model: &Model, scale: [f32; 3], stands: Stands) -> Self {
        Self::with(model.material, model, scale, stands)
    }

    /// A material that a screen shows on a model.
    pub(super) fn with(material: Material, model: &Model, scale: [f32; 3], stands: Stands) -> Self {
        let lie = material
            .cover
            .laid()
            .map(|laid| lie(laid, model, scale, stands));
        Self {
            material,
            lie: lie.unwrap_or_default(),
        }
    }

    /// Level ground, whose pattern is the world's.
    pub(super) fn ground(material: Material) -> Self {
        let lie = Lie {
            scale: [1.0; 3],
            body: Body::Ground,
            ..Lie::default()
        };
        Self { material, lie }
    }

    /// Its row of the table, in daylight that makes a white surface this bright.
    pub(super) fn record(&self, light: f32, pictures: &mut Shown) -> MaterialRecord {
        let material = &self.material;
        let light_of = |color: crate::Color| {
            let [r, g, b, _] = color.0.map(Num::float);
            [r, g, b].map(|channel| channel.clamp(0.0, 1.0))
        };
        let [r, g, b] = light_of(material.color);
        let shine = material.glow.float() * GLOW * light;
        let [red, green, blue, _] = material.color.0.map(Num::float);
        let plain = MaterialRecord {
            base_rgba: [r, g, b, 1.0],
            surface: [
                1.0,
                material.roughness.float().clamp(0.0, 1.0),
                f32::from(u8::from(material.metal)),
                1.0,
            ],
            emissive_cutoff: [red * shine, green * shine, blue * shine, 0.0],
            ..MaterialRecord::default()
        };
        let Cover::Laid(asked) = &material.cover else {
            return plain;
        };
        let second = light_of(asked.second);
        let pattern = match asked.pattern {
            Pattern::Coat => laid::Pattern::Coat,
            Pattern::Stripes => laid::Pattern::Stripes,
            Pattern::Checks => laid::Pattern::Checks,
            Pattern::Paper => laid::Pattern::Paper,
            Pattern::Wood => laid::Pattern::Wood,
            Pattern::Planks => laid::Pattern::Planks,
            Pattern::Tiles => laid::Pattern::Tiles,
            Pattern::Brick => laid::Pattern::Brick,
            Pattern::Stone => laid::Pattern::Stone,
            Pattern::Plaster => laid::Pattern::Plaster,
            Pattern::Cloth => laid::Pattern::Cloth,
            Pattern::Rust => laid::Pattern::Rust,
            Pattern::Soil | Pattern::Papered => laid::Pattern::Picture,
            Pattern::Hung => laid::Pattern::Hung,
        };
        let mut row = laid::Laid {
            pattern,
            colours: [[r, g, b], second],
            size: asked.size.float(),
            turn: asked.turn.turns_f32() * std::f32::consts::TAU,
            tall: 1.0,
            age: asked.age.float(),
            layer: 0,
            lie: self.lie,
        };
        if !matches!(pattern, laid::Pattern::Picture | laid::Pattern::Hung) {
            return row.on(plain);
        }
        let Some(found) = pictures.find(asked) else {
            // Its colour from far off, until the picture is here.
            let [x, y, z] = [0, 1, 2].map(|channel| second[channel] * plain.base_rgba[channel]);
            return MaterialRecord {
                base_rgba: [x, y, z, 1.0],
                ..plain
            };
        };
        row.layer = found.layer;
        row.tall = found.tall;
        let mut on = row.on(plain);
        for (mean, by) in on.base_rgba.iter_mut().zip(found.mean) {
            *mean *= by;
        }
        on
    }
}

/// How far it is until a pattern comes again round a shape, if it has to meet itself there.
fn period(laid: &Laid) -> Option<f32> {
    let size = laid.size.float();
    match laid.pattern {
        Pattern::Stripes | Pattern::Checks | Pattern::Cloth => Some(2.0 * size),
        Pattern::Paper
        | Pattern::Planks
        | Pattern::Tiles
        | Pattern::Brick
        | Pattern::Soil
        | Pattern::Papered => Some(size),
        Pattern::Coat
        | Pattern::Wood
        | Pattern::Stone
        | Pattern::Plaster
        | Pattern::Rust
        | Pattern::Hung => None,
    }
}

fn lie(laid: &Laid, model: &Model, scale: [f32; 3], stands: Stands) -> Lie {
    let size = model.size.f32();
    let size: [f32; 3] = std::array::from_fn(|axis| (size[axis] * scale[axis]).abs());
    let (made, sharp) = match model.solid {
        Solid::Made(made) => (Some(made.0), made.0.is_sharp()),
        solid => (None, solid == Solid::Cuboid),
    };
    let boxed = made.map_or(sharp, Shape::is_block);
    let drawn = made.is_some_and(Shape::is_drawn);
    let round = made.map_or(
        matches!(model.solid, Solid::Cylinder | Solid::Cone),
        Shape::is_round,
    );
    // A pattern goes round a whole number of times, so that it meets itself.
    let whole = |length: f32| {
        period(laid).map_or(length, |period| (length / period).round().max(1.0) * period)
    };
    let mean = scale.iter().map(|by| by.abs()).sum::<f32>() / 3.0;
    let wrap = if drawn {
        [mean; 2]
    } else if round {
        // Stripes run on over a round end and meet at its pole. Anything else lies flat on it.
        let ends = laid.pattern != Pattern::Stripes || !made.is_some_and(Shape::is_capsule);
        let around = whole(std::f32::consts::PI * size[0].max(size[2]));
        [around, f32::from(u8::from(ends))]
    } else {
        [0.0; 2]
    };
    let hung = laid.pattern == Pattern::Hung;
    let (shift, seed) = match stands {
        _ if hung => ([0.0; 3], 0),
        // From its lowest corner, so that a whole course stands on its foot.
        Stands::Free { seed } => (size.map(|size| size / 2.0), seed),
        Stands::Level { pose, seed } => {
            let turn = (pose.rotation * model.facing()).axes();
            let at = crate::Vec3::from(pose.position)
                + pose.rotation.rotate(model.centre() * pose.scale);
            (turn.map(|axis| axis.dot(at).float()), seed)
        }
    };
    Lie {
        scale: size,
        shift,
        wrap,
        body: match (boxed, drawn) {
            (true, _) => Body::Box,
            (_, true) => Body::Drawn,
            _ => Body::Turned,
        },
        // The pieces of a wall are one wall, and show no edges where they meet.
        edged: sharp
            && !hung
            && (laid.pattern == Pattern::Wood || matches!(stands, Stands::Free { .. })),
        seed,
    }
}

/// The pictures that lie on shapes in this game, in the places that rows name them by.
pub(super) struct Shown {
    pictures: laid::Pictures,
    soils: Cooked,
    lease: Option<ProductLease>,
    offered: Option<Arc<SpriteSheetPublication>>,
    places: Vec<Place>,
    /// Somebody asked for a picture that has no place yet.
    new: bool,
    given: Option<PicturesOnShapes>,
    crowded: bool,
}

struct Place {
    id: u128,
    /// Its place among those that are here.
    here: Option<Found>,
}

#[derive(Clone, Copy, PartialEq)]
struct Found {
    layer: u8,
    tall: f32,
    /// Its colour from far off.
    mean: [f32; 3],
}

impl Shown {
    pub(super) fn new(cooked: Option<CookedSource>, lease: Option<ProductLease>) -> Self {
        Self {
            pictures: laid::Pictures::default(),
            soils: Cooked::new(cooked),
            lease,
            offered: None,
            places: Vec::new(),
            new: false,
            given: None,
            crowded: false,
        }
    }

    /// What the scene is prepared with.
    pub(super) fn pictures(&self) -> laid::Pictures {
        self.pictures.clone()
    }

    /// Read from where a reload's assets are.
    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn read(&mut self, cooked: Option<CookedSource>, lease: Option<ProductLease>) {
        self.soils = Cooked::new(cooked);
        self.lease = lease;
        self.offered = None;
        self.new = true;
    }

    fn find(&mut self, laid: &Laid) -> Option<Found> {
        let id = laid.picture();
        if let Some(place) = self.places.iter().find(|place| place.id == id) {
            return place.here;
        }
        if self.places.len() == MOST_PICTURES {
            self.crowded = true;
            return None;
        }
        self.places.push(Place { id, here: None });
        self.new = true;
        None
    }

    /// Say once that some pictures have no place.
    pub(super) fn take_notice(&mut self) -> Option<String> {
        std::mem::take(&mut self.crowded).then(|| {
            format!("shapes show {MOST_PICTURES} different pictures at once, and the scene asks for more")
        })
    }

    /// Take in what was read since the last picture. It is true when rows that show pictures have to be
    /// written again.
    pub(super) fn follow(&mut self, catalog: &Assets) -> bool {
        if self.places.is_empty() {
            return false;
        }
        let offered = self
            .lease
            .as_ref()
            .and_then(SpriteSheetSource::sheet_publication);
        let same = match (&offered, &self.offered) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        let soils = self.places.iter().filter_map(|place| names::of(place.id));
        let soils: Vec<_> = soils.map(SoilAsset::new).collect();
        let read = self.soils.follow(soils.into_iter());
        if same && !read && !self.new {
            return false;
        }
        self.new = false;
        self.offered = offered;
        let mut list = Vec::new();
        let mut changed = false;
        for at in 0..self.places.len() {
            let found = self
                .read_one(self.places[at].id, catalog)
                .map(|(pictures, tall, mean)| {
                    let layer = u8::try_from(2 * list.len()).unwrap_or(u8::MAX);
                    list.push(pictures);
                    Found { layer, tall, mean }
                });
            changed |= self.places[at].here != found;
            self.places[at].here = found;
        }
        let list = PicturesOnShapes(list);
        if self.given.as_ref() != Some(&list) && !list.0.is_empty() {
            #[cfg_attr(
                target_arch = "wasm32",
                expect(
                    clippy::arc_with_non_send_sync,
                    reason = "the browser device is not Send; the browser host is single-threaded"
                )
            )]
            let shown = Arc::new(list.clone());
            self.pictures.show(shown);
            self.given = Some(list);
        }
        changed
    }

    /// The pictures of an asset with their height for their width and their colour from far off.
    fn read_one(&self, id: u128, catalog: &Assets) -> Option<(Pictures, f32, [f32; 3])> {
        let soil = names::of(id).map(SoilAsset::new);
        let made = soil.and_then(|soil| SoilAsset::MADE.iter().position(|(made, _)| *made == soil));
        if let Some((made, soil)) = made.zip(soil) {
            let [r, g, b, _] = soil.colour().0.map(Num::float);
            return Some((Pictures::Made(MADE[made]), 1.0, [r, g, b]));
        }
        if let Some(held) = soil.and_then(|soil| self.soils.pictures(soil)) {
            return Some((Pictures::Held(Arc::clone(held)), 1.0, held.far_colour()));
        }
        let frame = catalog.frames.get(&id)?;
        let sheet = catalog.sheets.get(frame.sheet)?;
        let page = self
            .offered
            .as_ref()?
            .sheets
            .iter()
            .find(|page| page.name == *sheet)?;
        let mut frames = page.product.frames();
        let (_, own) = frames.find(|(name, _)| *name == frame.cooked_name)?;
        let [width, height] = own.source_size.map(|side| side.max(1));
        #[expect(
            clippy::cast_precision_loss,
            reason = "a picture has a few thousand pixels a side"
        )]
        let tall = height as f32 / width as f32;
        let picture = SheetPicture {
            sheet: page.view.clone(),
            page: own.page,
            held: [own.origin, own.size],
            whole: [own.trim, [width, height]],
        };
        // Nobody has looked at it: the middle grey of most pictures.
        Some((Pictures::Sheet(picture), tall, [0.35; 3]))
    }
}

#[cfg(test)]
mod tests;
