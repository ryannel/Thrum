//! What `Draw3d` drew, on its way to the graphics chip: each picture's particles, lines and decals
//! as records that [`gpu`] draws over the finished scene.
//!
//! Nothing here is named but by [`HOST_DRAWN3D`], which a frame function that takes `Draw3d` brings
//! with it. A game without one is built without this file and its shaders.
use std::{
    collections::HashMap,
    ops::Range,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
};

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use thrum_asset::layout::SheetFrame;
use thrum_asset_gpu::{CookedAssets, ProductLease};
use thrum_render::{
    contribution::{SceneContribution, SceneContributions},
    sprite::{SpriteSheetPublication, SpriteSheetSource},
};

use super::super::super::assets::Assets;
use crate::{
    TestGame,
    frame::{
        ScreenState,
        camera3d::View,
        draw3d::{Drawings, Joint, ShownDecal, UsesDraw3d},
        light3d::LightLook3d,
        particle::{Look3d, ParticleArt, ScreenParticles, deep::Settled},
    },
};

mod gpu;
#[cfg(test)]
mod tests;

/// The joints of trails and the lines of a picture that have a place beside its particles.
const LINES: u32 = 3_072;
/// The most decals of a picture.
const DECALS: usize = crate::frame::draw3d::MOST_DECALS;
/// How far a decal reaches to each side of its surface, in metres.
const DEEP: f32 = 0.05;
/// The most lamps that light one burst.
const LAMPS: usize = 8;

/// What the host needs to draw what `Draw3d` asks for.
#[derive(Clone, Copy)]
pub(crate) struct HostDrawn3d {
    make: fn(Option<ProductLease>, u32) -> Made,
}

pub(crate) const HOST_DRAWN3D: HostDrawn3d = HostDrawn3d { make: made };

#[cfg_attr(
    target_arch = "wasm32",
    expect(
        clippy::arc_with_non_send_sync,
        reason = "the browser device is not Send; the browser host is single-threaded"
    )
)]
fn made(lease: Option<ProductLease>, capacity: u32) -> Made {
    let shared = Arc::new(Shared::default());
    let drawer = gpu::Drawer::new(Arc::clone(&shared), capacity);
    (
        Box::new(Writer::new(shared, lease, capacity)),
        Box::new(drawer),
    )
}

type Made = (Box<dyn Write>, Box<dyn SceneContribution>);

/// Writes one picture's records.
pub(in crate::game::play) trait Write: wgpu::WasmNotSend {
    /// Take this picture's drawings.
    fn write(&self, game: &TestGame, catalog: &Assets);
    /// The part of the asked particles that new bursts and streams throw on this device.
    fn thrown(&self) -> f32;
}

/// Prepare the drawing of a 3D game some frame function of which takes `Draw3d`.
pub(in crate::game::play) fn prepare(
    game: &TestGame,
    cooked: Option<&CookedAssets>,
) -> Option<Made> {
    let uses = uses(game).filter(|_| game.is_3d())?;
    let particles = game.max_particle_capacity();
    let lease = cooked.map(CookedAssets::lease);
    Some((uses.host.make)(lease, particles.saturating_add(LINES)))
}

fn uses(game: &TestGame) -> Option<UsesDraw3d> {
    let mut scenes = game.frames.iter();
    scenes.find_map(|callbacks| ScreenState::draws3d(callbacks))
}

/// Whether a frame function of the game takes `Draw3d`.
pub(in crate::game::play) fn used(game: &TestGame) -> bool {
    uses(game).is_some()
}

/// One thing to attach to the scene: the cooked content first, and what is drawn over it last.
pub(in crate::game::play) fn together(
    cooked: Option<Box<dyn SceneContribution>>,
    drawn: Option<Box<dyn SceneContribution>>,
) -> Option<Box<dyn SceneContribution>> {
    match (cooked, drawn) {
        (Some(cooked), Some(drawn)) => Some(Box::new(SceneContributions::new(vec![cooked, drawn]))),
        (one, other) => one.or(other),
    }
}

/// The cooked content as something to attach.
pub(in crate::game::play) fn boxed(cooked: CookedAssets) -> Box<dyn SceneContribution> {
    Box::new(cooked)
}

/// One particle, or one straight piece of a line. `drawn3d/quads.wgsl` declares the same.
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
struct Quad {
    /// Its middle, or one end of a line.
    a: [f32; 3],
    /// The width there, in metres.
    wide_a: f32,
    /// The other end. For a particle that faces the eye, where its middle was in the last picture,
    /// and for one that lies flat, the way out of what it lies on.
    b: [f32; 3],
    /// The width at the other end. For a streak, how much of its length it flew since the last
    /// picture, and for any other particle its turn.
    wide_b: f32,
    /// Its colour and opacity as half floats.
    colour: [u32; 2],
    /// The light of the lamps on it, and the light it gives in times that of white paper.
    light: [u32; 2],
    /// Its kind, look and flags, above them how much of the sky it is under, and above that the
    /// page of its sheet.
    look: u32,
    /// A particle's seed and how much of its life is over, or how much of a line's colour is left
    /// at each end.
    seed: u32,
    /// Where its frame lies in the sheet, or the way to one edge of a line at each end.
    extra: [u32; 2],
}

/// One decal: a box about a place on a surface. `drawn3d/decals.wgsl` declares the same.
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
struct Mark {
    at: [f32; 3],
    alpha: f32,
    right: [f32; 3],
    half_width: f32,
    up: [f32; 3],
    half_height: f32,
    normal: [f32; 3],
    deep: f32,
    /// The light of the lamps on it.
    light: [f32; 3],
    /// Whether it has a frame, how much of the sky it is under, and the page of its sheet, in the
    /// places a quad has them.
    look: u32,
    /// The frame's place and size in the sheet, and the trimmed edge and size of its whole picture.
    frame: [u32; 4],
}

mod look {
    //! The bits of a record's look, as the shaders read them.
    pub(super) const FACING: u32 = 0;
    pub(super) const STREAK: u32 = 1;
    pub(super) const LYING: u32 = 2;
    pub(super) const RIBBON: u32 = 3;
    pub(super) const LYING_RIBBON: u32 = 4;
    pub(super) const PUFF: u32 = 1 << 4;
    pub(super) const FLAME: u32 = 2 << 4;
    pub(super) const HELD: u32 = 1 << 7;
    pub(super) const FRAME: u32 = 1 << 8;
    pub(super) const MOVES: u32 = 1 << 9;
    const SKY: u32 = 16;
    const PAGE: u32 = 24;

    /// How much of the sky a thing is under, from 0 to 1.
    pub(super) fn sky(open: f32) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a part of one in eight bits"
        )]
        let part = (open.clamp(0.0, 1.0) * 255.0).round() as u32;
        part << SKY
    }

    pub(super) const fn page(page: u32) -> u32 {
        page << PAGE
    }
}

/// Records that follow each other and read the same sheet.
#[derive(Clone, Debug, PartialEq)]
struct Batch {
    sheet: Option<usize>,
    records: Range<u32>,
}

/// One picture's records.
#[derive(Default)]
struct Picture {
    quads: Vec<Quad>,
    batches: Vec<Batch>,
    marks: Vec<Mark>,
    mark_batches: Vec<Batch>,
    /// The sheets that the records were written for.
    sheets: Option<Arc<SpriteSheetPublication>>,
}

/// What the writer and the drawer of one window share.
struct Shared {
    picture: Mutex<Picture>,
    /// How many parts of a hundred of the asked particles new bursts throw.
    thrown: AtomicU32,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            picture: Mutex::default(),
            thrown: AtomicU32::new(100),
        }
    }
}

impl Shared {
    fn picture(&self) -> MutexGuard<'_, Picture> {
        self.picture.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A frame as a record needs it.
#[derive(Clone, Copy)]
struct Art {
    /// The place of its sheet among those that are offered.
    sheet: usize,
    frame: SheetFrame,
}

struct Writer {
    shared: Arc<Shared>,
    lease: Option<ProductLease>,
    capacity: usize,
    kept: std::cell::RefCell<Kept>,
}

/// What a writer keeps from picture to picture.
#[derive(Default)]
struct Kept {
    /// The frames of the sheets that were last offered, by the sheet's place in the catalog and the
    /// name that the cook gave them.
    frames: HashMap<(usize, String), Art>,
    offered: Option<Arc<SpriteSheetPublication>>,
    order: Vec<(f32, Option<usize>, Quad)>,
    /// Sprites with no frame, each told once.
    told: Vec<u128>,
}

impl Writer {
    fn new(shared: Arc<Shared>, lease: Option<ProductLease>, capacity: u32) -> Self {
        Self {
            shared,
            lease,
            capacity: capacity as usize,
            kept: std::cell::RefCell::default(),
        }
    }
}

impl Kept {
    /// Read the frames of new sheets. The catalog names them, and the publication has their places.
    fn renew(&mut self, lease: Option<&ProductLease>, catalog: &Assets) {
        let offered = lease.and_then(SpriteSheetSource::sheet_publication);
        let same = match (&offered, &self.offered) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.frames.clear();
        let pages = offered.iter().flat_map(|offered| &offered.sheets);
        for (index, page) in pages.enumerate() {
            let Some(sheet) = catalog.sheets.iter().position(|name| *name == page.name) else {
                continue;
            };
            for (name, frame) in page.product.frames() {
                let art = Art {
                    sheet: index,
                    frame: *frame,
                };
                self.frames.insert((sheet, name.to_owned()), art);
            }
        }
        self.offered = offered;
    }

    fn art(&self, catalog: &Assets, art: ParticleArt, age: f32) -> Option<Art> {
        let frame = match art {
            ParticleArt::SoftDot => return None,
            ParticleArt::Frame(id) => catalog.frames.get(&id)?,
            ParticleArt::Clip(id) => catalog.clips.get(&id)?.frame(age)?,
        };
        let name = (frame.sheet, frame.cooked_name.clone());
        self.frames.get(&name).copied()
    }
}

impl Write for Writer {
    fn thrown(&self) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "a part of a hundred")]
        let part = self.shared.thrown.load(Ordering::Relaxed) as f32;
        part / 100.0
    }

    fn write(&self, game: &TestGame, catalog: &Assets) {
        let kept = &mut *self.kept.borrow_mut();
        kept.renew(self.lease.as_ref(), catalog);
        let mut picture = self.shared.picture();
        let picture = &mut *picture;
        picture.quads.clear();
        picture.batches.clear();
        picture.marks.clear();
        picture.mark_batches.clear();
        picture.sheets.clone_from(&kept.offered);
        let looks = game.screen.looks.borrow();
        let (Some(view), Some(drawn)) = (game.screen.view3d, looks.drawn3d.as_deref()) else {
            return;
        };
        let lamps = &looks.lamps.lights[..];
        let mut order = std::mem::take(&mut kept.order);
        order.clear();
        if let Some(particles) = looks.particles.as_deref() {
            kept.particles(particles, lamps, view, catalog, &mut order);
        }
        lines(drawn, lamps, view, &mut order);
        // What is far is drawn first, and what is near over it.
        order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let spare = order.len().saturating_sub(self.capacity);
        for (_, sheet, quad) in order.drain(..).skip(spare) {
            join(&mut picture.batches, sheet, picture.quads.len());
            picture.quads.push(quad);
        }
        kept.order = order;
        kept.marks(&drawn.shown_decals, lamps, catalog, picture);
    }
}

/// Let a record join the batch before it if both can be drawn with one sheet.
fn join(batches: &mut Vec<Batch>, sheet: Option<usize>, index: usize) {
    let index = u32::try_from(index).expect("a picture has fewer than 2^32 records");
    match batches.last_mut() {
        Some(last) if sheet.is_none() || last.sheet.is_none() || last.sheet == sheet => {
            last.sheet = last.sheet.or(sheet);
            last.records.end = index + 1;
        }
        _ => batches.push(Batch {
            sheet,
            records: index..index + 1,
        }),
    }
}

impl Kept {
    fn particles(
        &self,
        particles: &ScreenParticles,
        lamps: &[LightLook3d],
        view: View,
        catalog: &Assets,
        into: &mut Vec<(f32, Option<usize>, Quad)>,
    ) {
        // Every lamp is asked once for a burst as a whole, and only the strongest two for each of
        // its particles.
        let mut lit = vec![None; particles.groups.len()];
        for settled in &particles.settled3d {
            let group = settled.group as usize;
            let around = lit[group].get_or_insert_with(|| {
                CloudLight::new(lamps, particles.groups[group].middle.into())
            });
            let light = around.on(lamps, settled.drawn.at.into(), settled.drawn.size);
            let art = self.art(catalog, settled.art, settled.drawn.age);
            let mut quad = particle(settled, art, light, view);
            quad.look |= look::sky(particles.groups[group].sky.open);
            into.push((
                ahead(view, settled.drawn.at.into()),
                art.map(|art| art.sheet),
                quad,
            ));
        }
    }

    fn marks(
        &mut self,
        decals: &[ShownDecal],
        lamps: &[LightLook3d],
        catalog: &Assets,
        picture: &mut Picture,
    ) {
        for decal in decals.iter().take(DECALS) {
            let sprite = decal.drawn.sprite;
            let art = self.art(catalog, ParticleArt::Frame(sprite.id), 0.0);
            // Sheets come a moment after the game starts, so only a name that the game does not
            // know is a mistake.
            if !catalog.frames.contains_key(&sprite.id) && !self.told.contains(&sprite.id) {
                self.told.push(sprite.id);
                crate::notice::say(&format!(
                    "Draw3d::decal: no sheet has a frame named {}, so a soft dark spot shows in its place. Add its picture under assets/ and name it by its constant in src/art.rs.",
                    sprite.label.unwrap_or("(unnamed)")
                ));
            }
            join(
                &mut picture.mark_batches,
                art.map(|art| art.sheet),
                picture.marks.len(),
            );
            picture.marks.push(mark(decal, art, lamps));
        }
    }
}

/// How far ahead of the eye a place is.
fn ahead(view: View, at: Vec3) -> f32 {
    Vec3::from_array(view.forward()).dot(at - Vec3::from_array(view.eye))
}

fn half(value: f32) -> u32 {
    let value = value.clamp(0.0, 65_504.0);
    if value < 6.2e-5 {
        return 0;
    }
    // A half float has ten bits of fraction for 23, and its exponent starts 112 later.
    ((value.to_bits() + 0x0fff) >> 13)
        .saturating_sub(112 << 10)
        .min(0x7bff)
}

fn halves([r, g, b, a]: [f32; 4]) -> [u32; 2] {
    [half(r) | half(g) << 16, half(b) | half(a) << 16]
}

fn parts([one, other]: [f32; 2]) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a part of one in sixteen bits"
    )]
    let part = |value: f32| (value.clamp(0.0, 1.0) * 65_535.0).round() as u32;
    part(one) | part(other) << 16
}

/// A way of length one in 30 bits.
fn way(way: Vec3) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a part of one in ten bits"
    )]
    let part = |value: f32| ((value.clamp(-1.0, 1.0) * 0.5 + 0.5) * 1_023.0).round() as u32;
    part(way.x) | part(way.y) << 10 | part(way.z) << 20
}

const fn pair([x, y]: [u32; 2]) -> u32 {
    (x & 0xffff) | (y & 0xffff) << 16
}

#[expect(clippy::cast_precision_loss, reason = "texels of a sheet")]
fn texels([x, y]: [u32; 2]) -> Vec2 {
    Vec2::new(x as f32, y as f32)
}

/// Two ways square to `normal`, as `drawn3d/quads.wgsl` finds them again.
fn across(normal: Vec3) -> [Vec3; 2] {
    let (one, two) = normal.any_orthonormal_pair();
    [one, two]
}

fn particle(settled: &Settled, art: Option<Art>, light: Vec3, view: View) -> Quad {
    let drawn = &settled.drawn;
    let streak = settled.streak;
    let kind = if settled.facing.is_some() {
        look::LYING
    } else if streak {
        look::STREAK
    } else {
        look::FACING
    };
    let mut quad = Quad {
        a: drawn.at,
        wide_a: drawn.size,
        colour: halves(drawn.color),
        light: halves([light.x, light.y, light.z, drawn.glow]),
        look: kind
            | match settled.look {
                Look3d::Dot => 0,
                Look3d::Puff => look::PUFF,
                Look3d::Flame => look::FLAME,
            }
            | if settled.held { look::HELD } else { 0 }
            | if settled.follows || streak {
                look::MOVES
            } else {
                0
            },
        seed: (settled.seed & 0xffff) | parts([0.0, drawn.age / drawn.life.max(1e-4)]),
        ..Quad::default()
    };
    if let Some(normal) = settled.facing {
        (quad.b, quad.wide_b) = (normal, drawn.turn);
    } else if streak {
        let long = Vec3::from_array(drawn.at).distance(drawn.tail.into());
        let flew = Vec3::from_array(drawn.at).distance(settled.before.into());
        (quad.b, quad.wide_b) = (drawn.tail, flew / long.max(1e-4));
    } else {
        (quad.b, quad.wide_b) = (settled.before, drawn.turn);
    }
    let Some(Art { frame, .. }) = art else {
        return quad;
    };
    quad.look |= look::FRAME | look::page(frame.page);
    quad.extra = [pair(frame.origin), pair(frame.size)];
    // Its size is the width of the whole picture, and the sheet keeps what is left of that once
    // the empty edges are cut away.
    let metre = drawn.size / texels(frame.source_size).x.max(1.0);
    quad.wide_a = texels(frame.size).x * metre;
    if !streak {
        let off = (texels(frame.trim) + texels(frame.size) * 0.5 - Vec2::from_array(frame.pivot))
            * metre
            * Vec2::new(1.0, -1.0);
        let off = Vec2::from_angle(drawn.turn).rotate(off);
        let [right, up] = settled.facing.map_or_else(
            || [view.right(), view.up()].map(Vec3::from_array),
            |normal| across(normal.into()),
        );
        let off = right * off.x + up * off.y;
        quad.a = (Vec3::from_array(quad.a) + off).to_array();
        if settled.facing.is_none() {
            quad.b = (Vec3::from_array(quad.b) + off).to_array();
        }
    }
    quad
}

/// The straight pieces of a picture's tracers, trails and lines.
fn lines(
    drawn: &Drawings,
    lamps: &[LightLook3d],
    view: View,
    into: &mut Vec<(f32, Option<usize>, Quad)>,
) {
    let eye = Vec3::from_array(view.eye);
    for ribbon in &drawn.ribbons {
        let joints = ribbon.joints(&drawn.joints);
        let edges = edges(joints, eye);
        // One light for a whole skid mark would jump as it grows, so each piece asks for its own.
        let light = |at: Vec3| {
            if ribbon.flat {
                light_on(lamps, at, Vec3::Y)
            } else {
                Vec3::ZERO
            }
        };
        for (pair, sides) in joints.windows(2).zip(edges.windows(2)) {
            let (a, b) = (Vec3::from_array(pair[0].at), Vec3::from_array(pair[1].at));
            let light = light((a + b) * 0.5);
            into.push((
                ahead(view, a).midpoint(ahead(view, b)),
                None,
                Quad {
                    a: pair[0].at,
                    wide_a: ribbon.width * sides[0].1,
                    b: pair[1].at,
                    wide_b: ribbon.width * sides[1].1,
                    colour: halves(ribbon.color.0.map(crate::Num::float)),
                    light: halves([light.x, light.y, light.z, ribbon.glow]),
                    look: look::sky(ribbon.open)
                        | if ribbon.flat {
                            look::LYING_RIBBON
                        } else {
                            look::RIBBON
                        },
                    seed: parts([pair[0].fade, pair[1].fade]),
                    extra: [way(sides[0].0), way(sides[1].0)],
                },
            ));
        }
    }
}

/// The way to one edge at each joint, which the two pieces that meet there share, and how much
/// wider the line is there so that it is as wide all along.
fn edges(joints: &[Joint], eye: Vec3) -> Vec<(Vec3, f32)> {
    let mut last = Vec3::ZERO;
    let place = |index: usize| Vec3::from_array(joints[index].at);
    let mut edges: Vec<(Vec3, f32)> = Vec::with_capacity(joints.len());
    for (index, joint) in joints.iter().enumerate() {
        let before = (index > 0).then(|| (place(index) - place(index - 1)).normalize_or_zero());
        let after = (index + 1 < joints.len())
            .then(|| (place(index + 1) - place(index)).normalize_or_zero());
        let (one, other) = (before.or(after), after.or(before));
        let (Some(one), Some(other)) = (one, other) else {
            edges.push((Vec3::X, 1.0));
            continue;
        };
        let along = (one + other).normalize_or(one);
        let away = joint.up.map_or(eye - place(index), Vec3::from_array);
        let mut side = along.cross(away).normalize_or_zero();
        if side == Vec3::ZERO {
            // It runs straight at the eye, where any side is as good, and the last is no jump.
            side = if last == Vec3::ZERO {
                across(along)[0]
            } else {
                last
            };
        }
        last = side;
        edges.push((side, along.dot(one).max(0.6).recip()));
    }
    edges
}

fn mark(decal: &ShownDecal, art: Option<Art>, lamps: &[LightLook3d]) -> Mark {
    let normal = Vec3::from_array(decal.drawn.normal);
    let right = Vec3::from_array(decal.right);
    let at = Vec3::from_array(decal.drawn.at);
    let light = light_on(lamps, at + normal * 0.02, normal);
    let mut mark = Mark {
        at: decal.drawn.at,
        alpha: decal.drawn.alpha,
        right: decal.right,
        half_width: decal.drawn.size * 0.5,
        up: normal.cross(right).to_array(),
        half_height: decal.drawn.size * 0.5,
        normal: decal.drawn.normal,
        deep: DEEP,
        light: light.to_array(),
        look: look::sky(decal.open),
        ..Mark::default()
    };
    if let Some(Art { frame, .. }) = art {
        let whole = texels(frame.source_size).max(Vec2::ONE);
        mark.half_height *= whole.y / whole.x;
        mark.look |= look::FRAME | look::page(frame.page);
        mark.frame = [frame.origin, frame.size, frame.trim, frame.source_size].map(pair);
    }
    mark
}

/// The light that the strongest lamps leave on a place, as the brightness of white paper there.
fn light_on(lamps: &[LightLook3d], at: Vec3, normal: Vec3) -> Vec3 {
    let strongest = strongest(lamps, |lamp| lamp_light(lamp, at, Meets::Surface(normal)));
    strongest.iter().map(|(_, light, _)| *light).sum()
}

/// What the lamps give a cloud: the strongest two for each of its particles, and the others as one.
#[derive(Clone, Copy)]
struct CloudLight {
    near: [Option<usize>; 2],
    rest: Vec3,
}

impl CloudLight {
    fn new(lamps: &[LightLook3d], middle: Vec3) -> Self {
        let strongest = strongest(lamps, |lamp| lamp_light(lamp, middle, Meets::Cloud(0.0)));
        let (near, rest) = strongest.split_at(2);
        Self {
            near: [near[0], near[1]].map(|(strong, _, lamp)| (strong > 0.0).then_some(lamp)),
            rest: rest.iter().map(|(_, light, _)| *light).sum(),
        }
    }

    fn on(&self, lamps: &[LightLook3d], at: Vec3, size: f32) -> Vec3 {
        let near = self.near.iter().flatten();
        near.map(|&lamp| lamp_light(&lamps[lamp], at, Meets::Cloud(size)))
            .fold(self.rest, |sum, light| sum + light)
    }
}

/// The lamps that give most, the strongest first: how strong, the light and which lamp.
fn strongest(
    lamps: &[LightLook3d],
    light: impl Fn(&LightLook3d) -> Vec3,
) -> [(f32, Vec3, usize); LAMPS] {
    let mut most = [(0.0_f32, Vec3::ZERO, 0); LAMPS];
    for (index, lamp) in lamps
        .iter()
        .enumerate()
        .filter(|(_, lamp)| lamp.lumens > 0.0)
    {
        let light = light(lamp);
        let strong = light.element_sum();
        let last = &mut most[LAMPS - 1];
        if strong > last.0 {
            *last = (strong, light, index);
            most.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        }
    }
    most
}

/// What a lamp's light falls on.
#[derive(Clone, Copy)]
enum Meets {
    /// A surface that faces this way.
    Surface(Vec3),
    /// A particle this wide, which light enters from every side.
    Cloud(f32),
}

fn lamp_light(lamp: &LightLook3d, at: Vec3, meets: Meets) -> Vec3 {
    let to = Vec3::from_array(lamp.at) - at;
    let far = to.length_squared();
    if far >= lamp.reach * lamp.reach {
        return Vec3::ZERO;
    }
    let toward = to.normalize_or(Vec3::Y);
    // As the scene's own lamps fall off, but softer at the lamp itself: a cloud round one is as far
    // from it as the cloud is wide.
    let near = 1.0 - (far / (lamp.reach * lamp.reach)).powi(2);
    let beam = lamp
        .toward
        .zip(lamp.cone())
        .map_or(1.0, |(way, [inner, outer])| {
            let along = (-toward).dot(Vec3::from_array(way).normalize_or(Vec3::NEG_Z));
            ((along - outer.cos()) / (inner.cos() - outer.cos()).max(1e-4)).clamp(0.0, 1.0)
        });
    let (leaning, soft) = match meets {
        Meets::Surface(normal) => (normal.dot(toward).max(0.0), 0.01),
        // Half of it, for light that is thrown on in every direction.
        Meets::Cloud(size) => (0.5, 0.25 + size * size),
    };
    let [r, g, b, _] = lamp.color.0.map(crate::Num::float);
    let light = lamp.candela() * (near * beam).powi(2) * leaning / (far + soft);
    Vec3::new(r, g, b).max(Vec3::ZERO) * (light / std::f32::consts::PI)
}
