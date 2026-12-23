//! Entities' models as rows of the prepared 3D scene, and the picture's camera and sky.
//!
//! The scene is prepared once for a world's capacity. World slot `s` owns the same slot in each
//! mesh's pool of rows and one row of the material table, so an entity can appear, change shape
//! or change colour at any tick without a limit to reach and without preparing again.
#[cfg(feature = "dev")]
use std::cell::Cell;
use std::{
    cell::RefCell,
    sync::{Arc, LazyLock},
};

use glam::Vec3;
use thrum_app::device_picture;
use thrum_core::sim::PublicationPage;
#[cfg(feature = "dev")]
use thrum_render::look::ResolvedLook;
use thrum_render::{
    abi::{InstanceRecord, MaterialRecord},
    atmosphere::{Aerosol, AtmosphereFrame, HARVARD_1908},
    capabilities::DeviceCapabilities,
    extract::{Basis, ExtractReport, RenderExtractor, RenderRow, SourceTick},
    look::Look,
    runtime::{FrameError, SceneFrame},
    synthetic::{
        FrameLighting, LightCone, MAX_CANDELA, MAX_LIGHT_RADIUS, PictureRows, Reconstruction,
        SyntheticMeshChoice, SyntheticMeshes, SyntheticPointLight, SyntheticScene, SyntheticView,
    },
};

use crate::{
    Entity, Ground, LightLook3d, Model, Pose3d, Sky, TestGame, Transform3d,
    data::Stored,
    frame::model::{Material, Solid},
};

use super::meshes::Mesh;

/// Rows a world slot owns: one for each mesh, and a second dome for a capsule's other end.
const POOLS: u32 = FAR_DOME + 1;
const FAR_DOME: u32 = 5;
const _: () = assert!(Mesh::ALL.len() == FAR_DOME as usize);
const GROUND_WIDTH: f32 = 8_000.0;
/// The most rows one model draws.
const PARTS: usize = 3;
/// How much brighter than sunlit white a surface with a glow of one is. Much brighter and the
/// picture's curve bleaches its colour, as film does.
const GLOW: f32 = 1.2;
/// The light of a full Moon, in lux. The real one gives a quarter of this, which reads as black.
const MOON_LUX: f32 = 1.0;
/// The Moon's grey light, which an eye in the dark sees as blue. Its luminance is one.
const MOON_COLOUR: [f32; 3] = [0.76, 1.0, 1.707];
/// The brightest a lamp's own model shines, in candela a square metre.
const MOST_SHINE: f32 = 400.0;
/// The darkest light the eye adapts to, in EV at ISO 100.
const DARKEST_EV: f32 = -2.0;

/// The light of a star of the first magnitude, in lux.
const FIRST_STAR: f32 = 1.0e-6;
/// The stars, brighter than they are, as the Moon is, and the faint ones more so. In their own
/// light a player sees none beside a full Moon.
static STARS: LazyLock<Vec<[f32; 4]>> = LazyLock::new(|| {
    let shown = |lux: f32| 30.0 * FIRST_STAR * (lux / FIRST_STAR).powf(0.8);
    HARVARD_1908
        .iter()
        .map(|&[x, y, z, lux]| [x, y, z, shown(lux)])
        .collect()
});

pub(super) struct Solids {
    capacity: u32,
    asked: crate::Look,
    look: Look,
    reconstruction: Reconstruction,
    retained: RefCell<Retained>,
    /// The look last told to `status`.
    #[cfg(feature = "dev")]
    reported: Cell<Option<ResolvedLook>>,
}

/// What the renderer holds of the world, kept between pictures.
struct Retained {
    /// Each world slot's own material as the last extraction read it.
    materials: Vec<Material>,
    /// World slots whose row of the table must be written in the next picture.
    changed: Vec<u32>,
    /// World slots whose row holds this screen's colours instead of the world's.
    dressed: Vec<u32>,
    /// Counts each world slot's cuts, so that a cut row starts a new life in the renderer.
    cuts: Vec<u32>,
    source: Option<SourceTick>,
    /// The daylight the glowing rows were written for.
    light: f32,
}

/// One drawn piece of a model.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    pool: u32,
    position: [f32; 3],
    basis: Basis,
}

fn record(material: Material, light: f32) -> MaterialRecord {
    let [r, g, b, _] = material.color.0.map(crate::Num::float);
    let shine = material.glow.float() * GLOW * light;
    MaterialRecord {
        base_rgba: [r, g, b, 1.0].map(|channel| channel.clamp(0.0, 1.0)),
        surface: [
            1.0,
            material.roughness.float().clamp(0.0, 1.0),
            f32::from(u8::from(material.metal)),
            1.0,
        ],
        emissive_cutoff: [r * shine, g * shine, b * shine, 0.0],
        ..MaterialRecord::default()
    }
}

/// The luminance of a white surface lying in this sky's light, in steps of a quarter stop so
/// that a slow sunset does not write every glowing row in every picture.
fn white_in(sky: Sky) -> f32 {
    let stops = (sky.daylight() / std::f32::consts::PI).log2();
    ((stops * 4.0).round() / 4.0).exp2()
}

/// The pieces a model draws at a pose, with a scale on each of its own axes. A piece with no
/// volume is left out.
fn parts(model: Model, pose: Pose3d, scale: [f32; 3]) -> impl Iterator<Item = Part> {
    let axis = |x, y, z| Vec3::from_array(pose.rotation.rotate(crate::vec3(x, y, z)).f32());
    let axes = [axis(1, 0, 0), axis(0, 1, 0), axis(0, 0, 1)];
    let size = model.size.f32();
    let foot = if model.standing { size[1] / 2.0 } else { 0.0 };
    let piece = |pool: u32, lift: f32, size: [f32; 3]| {
        let columns: [Vec3; 3] =
            std::array::from_fn(|column| axes[column] * (size[column] * scale[column]));
        let volume = columns[0].dot(columns[1].cross(columns[2]));
        let position = Vec3::from_array(pose.position) + axes[1] * ((foot + lift) * scale[1]);
        (volume.is_finite() && volume.abs() > 1e-12 && position.is_finite()).then(|| Part {
            pool,
            position: position.to_array(),
            basis: columns.map(|column| column.to_array()),
        })
    };
    let pieces: [Option<Part>; PARTS] = match model.solid {
        Solid::Capsule => {
            let across = size[0];
            let straight = (size[1] - across).max(0.0);
            let ball = [across; 3];
            // The far dome hangs upside down: turned half round its front-to-back axis.
            let under = piece(FAR_DOME, -straight / 2.0, ball).map(|part| {
                let [x, y, z] = part.basis;
                Part {
                    basis: [x.map(|v| -v), y.map(|v| -v), z],
                    ..part
                }
            });
            [
                piece(Mesh::Dome as u32, straight / 2.0, ball),
                under,
                piece(Mesh::Tube as u32, 0.0, [across, straight, across]),
            ]
        }
        solid => {
            let mesh = match solid {
                Solid::Cuboid => Mesh::Cuboid,
                Solid::Sphere => Mesh::Ball,
                Solid::Cylinder => Mesh::Tube,
                Solid::Cone | Solid::Capsule => Mesh::Cone,
            };
            [piece(mesh as u32, 0.0, size), None, None]
        }
    };
    pieces.into_iter().flatten()
}

impl Solids {
    pub(super) fn new(game: &TestGame, capacity: u32, device: &DeviceCapabilities) -> Self {
        Self::of(
            game,
            capacity,
            game.look.drawn().sampling.reconstruction(device),
        )
    }

    /// The game that a reload brings, on the same device.
    #[cfg(feature = "dev")]
    pub(super) fn reloaded(&self, game: &TestGame, capacity: u32) -> Self {
        // How edges are drawn is chosen with the device, so a new choice waits for the next start.
        Self::of(game, capacity, self.reconstruction)
    }

    /// Whether `game` asks for the look this scene was prepared with.
    #[cfg(all(feature = "dev", target_os = "macos"))]
    pub(super) fn draws(&self, game: &TestGame) -> bool {
        self.asked == game.look
    }

    /// What each part of the look became, once for each change.
    #[cfg(feature = "dev")]
    pub(super) fn report(&self, resolved: ResolvedLook) -> Option<serde_json::Value> {
        (self.reported.replace(Some(resolved)) != Some(resolved)).then(|| {
            resolved
                .parts(&self.look)
                .into_iter()
                .map(|part| {
                    serde_json::json!({
                        "part": part.part,
                        "asked": part.asked,
                        "chosen": part.chosen,
                        "why": part.why,
                    })
                })
                .collect()
        })
    }

    fn of(game: &TestGame, capacity: u32, reconstruction: Reconstruction) -> Self {
        let slots = capacity as usize;
        let mut materials = vec![Material::matte(crate::Color::WHITE); slots];
        if let Some(page) = game.runtime.latest() {
            page.visit(|handle, _| {
                if let Some(model) = page.component::<Stored<Model>>(handle)
                    && let Some(row) = materials.get_mut(handle.slot as usize)
                {
                    *row = model.0.material;
                }
            });
        }
        Self {
            capacity,
            asked: game.look,
            look: game.look.drawn(),
            reconstruction,
            #[cfg(feature = "dev")]
            reported: Cell::new(None),
            retained: RefCell::new(Retained {
                materials,
                changed: Vec::new(),
                dressed: Vec::new(),
                cuts: vec![0; slots],
                source: None,
                // No daylight matches it, so the first picture writes the whole table.
                light: f32::NAN,
            }),
        }
    }

    /// The most entities the game holds.
    pub(super) const fn limit(&self) -> u32 {
        self.capacity
    }

    /// How the scene is drawn, and the reconstruction its device has for it.
    pub(super) const fn look(&self) -> (Look, Reconstruction) {
        (self.look, self.reconstruction)
    }

    fn slot(&self, pool: u32, slot: u32) -> u32 {
        1 + pool * self.capacity + slot
    }

    /// The scene to prepare: row 0 is the ground, and every other row waits for an entity.
    pub(super) fn scene(&self) -> Result<SyntheticScene, thrum_render::error::RenderError> {
        let rows = self.capacity * POOLS + 1;
        let mut scene = SyntheticScene::grid(1)?;
        scene.local_lights = vec![SyntheticPointLight::DARK; self.asked.lamps as usize];
        scene.star_catalogue = Some(&STARS);
        self.look.request(&mut scene)?;
        scene.sun_shadows = true;
        let materials = &self.retained.borrow().materials;
        scene.materials = std::iter::once(Ground::flat().material)
            .chain(materials.iter().copied())
            .map(|material| record(material, 0.0))
            .collect();
        scene.instances = (0..rows)
            .map(|slot| {
                let mut row = InstanceRecord::identity(slot, 0);
                row.deactivate();
                row
            })
            .collect();
        scene.meshes = Some(Arc::new(SyntheticMeshes {
            meshes: Mesh::ALL.map(Mesh::build).into(),
            slots: (0..rows)
                .map(|slot| {
                    let pool = slot.saturating_sub(1) / self.capacity.max(1);
                    let mesh = if pool == FAR_DOME {
                        Mesh::Dome as u32
                    } else {
                        pool
                    };
                    SyntheticMeshChoice::Mesh(mesh)
                })
                .collect(),
            updates: None,
        }));
        Ok(scene)
    }

    pub(super) fn extract(
        &self,
        into: &mut RenderExtractor,
        page: &PublicationPage,
        game: &TestGame,
    ) -> ExtractReport {
        let id = page.id();
        let source = SourceTick {
            epoch: id.epoch.0,
            tick: id.tick,
            timeline: page.timeline(),
        };
        let state = &game.authority.state;
        let mut retained = self.retained.borrow_mut();
        let retained = &mut *retained;
        let new_tick = retained.source.replace(source) != Some(source);
        into.extract(source, [0.0; 3], |sink| {
            if game.views[state.scene].ground.is_some() {
                let wide = [
                    [GROUND_WIDTH, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, GROUND_WIDTH],
                ];
                sink.push_row(RenderRow::new(0, 1, 1, [0.0, -0.5, 0.0], 0).with_basis(wide));
            }
            page.visit(|handle, _| {
                let (Some(id), Some(model), Some(at)) = (
                    page.stable_id(handle.slot),
                    page.component::<Stored<Model>>(handle),
                    page.component::<Stored<Transform3d>>(handle),
                ) else {
                    return;
                };
                let (model, at) = (model.0, at.0);
                if state.tree.is_disabled(Entity(id.0)) {
                    return;
                }
                let slot = handle.slot as usize;
                if retained.materials[slot] != model.material {
                    retained.materials[slot] = model.material;
                    retained.changed.push(handle.slot);
                }
                let cut = state.cuts.contains(&Entity(id.0));
                if cut && new_tick {
                    retained.cuts[slot] = retained.cuts[slot].wrapping_add(1);
                }
                let life = life(handle.generation, retained.cuts[slot]);
                let pose = Pose3d::sample(at, None, 1.0, cut, false);
                for part in parts(model, pose, [at.scale.float(); 3]) {
                    sink.push_row(
                        RenderRow::new(
                            self.slot(part.pool, handle.slot),
                            life,
                            id.0,
                            part.position.map(f64::from),
                            u64::from(handle.slot) + 1,
                        )
                        .with_basis(part.basis)
                        .with_cut(cut),
                    );
                }
            });
        })
    }

    /// Write the table rows whose material or light changed: the world's, then this screen's.
    pub(super) fn materials(&self, game: &TestGame, table: &mut [MaterialRecord]) {
        let state = &game.authority.state;
        let sky = game.screen.value::<Sky>().unwrap_or_default();
        let light = white_in(sky);
        let mut retained = self.retained.borrow_mut();
        let retained = &mut *retained;
        if let (Some(ground), Some(row)) = (game.views[state.scene].ground, table.first_mut()) {
            *row = record(ground.material, light);
        }
        let mut write = |slot: u32, material: Material| {
            if let Some(row) = table.get_mut(slot as usize + 1) {
                *row = record(material, light);
            }
        };
        let relit = retained.light.to_bits() != light.to_bits();
        let first = retained.light.is_nan();
        retained.light = light;
        if relit {
            for (slot, material) in (0..).zip(&retained.materials) {
                if first || material.glow > crate::Num::ZERO {
                    write(slot, *material);
                }
            }
        }
        for slot in retained.changed.drain(..).chain(retained.dressed.drain(..)) {
            write(slot, retained.materials[slot as usize]);
        }
        let looks = game.screen.looks.borrow();
        for (entity, dressing) in looks.models.iter() {
            let Some(handle) = game.runtime.handle(entity.stable()) else {
                continue;
            };
            let Some(own) = retained.materials.get(handle.slot as usize).copied() else {
                continue;
            };
            let shown = dressing.material(own);
            if shown != own {
                write(handle.slot, shown);
                retained.dressed.push(handle.slot);
            }
        }
        // A model that is one thing with its lamp is as bright as the light it gives.
        for look in looks.lamps.lights.iter().filter(|look| look.glow) {
            let Some(handle) = game.runtime.handle(look.entity.stable()) else {
                continue;
            };
            let Some(own) = retained.materials.get(handle.slot as usize).copied() else {
                continue;
            };
            let shown = looks
                .models
                .get(look.entity)
                .map_or(own, |dressing| dressing.material(own));
            if let Some(row) = table.get_mut(handle.slot as usize + 1) {
                *row = lamp_record(shown, look, light);
            }
            retained.dressed.push(handle.slot);
        }
    }

    /// The lamps of the picture the game last drew, in the places the scene was prepared with.
    pub(super) fn lamps(game: &TestGame, places: &mut [SyntheticPointLight]) {
        let looks = game.screen.looks.borrow();
        let mut lamps = looks.lamps.lights.iter().map(lamp);
        for place in places {
            *place = lamps.next().unwrap_or(SyntheticPointLight::DARK);
        }
    }

    /// Place the models this picture shows elsewhere than the tick has them: those a frame
    /// function dressed, and the player's predicted character.
    pub(super) fn rows(
        &self,
        game: &TestGame,
        source: SourceTick,
        alpha: f32,
        rows: &mut PictureRows<'_>,
    ) {
        let Some(page) = game
            .runtime
            .latest()
            .filter(|page| page.id().tick == source.tick && page.timeline() == source.timeline)
        else {
            return;
        };
        let cuts = &self.retained.borrow().cuts;
        let looks = game.screen.looks.borrow();
        let place = |rows: &mut PictureRows<'_>, entity: Entity| {
            let Some(shown) = game.shown_model(&page, &looks.models, entity, alpha) else {
                return;
            };
            let slot = shown.handle.slot;
            let life = life(shown.handle.generation, cuts[slot as usize]);
            let mut drawn = [false; POOLS as usize];
            let row = |pool: u32, position: [f32; 3], basis: Basis| {
                RenderRow::new(
                    self.slot(pool, slot),
                    life,
                    entity.0,
                    position.map(f64::from),
                    u64::from(slot) + 1,
                )
                .with_basis(basis)
            };
            if !shown.hidden {
                for part in parts(shown.model, shown.pose, shown.scale) {
                    drawn[part.pool as usize] = true;
                    rows.place(row(part.pool, part.position, part.basis));
                }
            }
            // The tick's own pieces that this picture does not show.
            let own = Pose3d {
                scale: 1.0,
                ..Pose3d::default()
            };
            for part in parts(shown.model, own, [1.0; 3]) {
                if !drawn[part.pool as usize] {
                    rows.place(row(part.pool, [0.0; 3], [[0.0; 3]; 3]));
                }
            }
        };
        for (entity, dressing) in looks.models.iter() {
            if dressing.moves() || dressing.hides() {
                place(rows, entity);
            }
        }
        #[cfg(feature = "multiplayer")]
        if let Ok(entity) = game.my_character()
            && game.screen.prediction.pose3d(entity).is_some()
            && looks
                .models
                .get(entity)
                .is_none_or(|dressing| !dressing.moves() && !dressing.hides())
        {
            place(rows, entity);
        }
    }

    /// The view and light of the picture the game last drew, or those its scene starts with
    /// before the first.
    pub(super) fn frame(
        &self,
        game: &TestGame,
        extent: [u32; 2],
    ) -> Result<SceneFrame, FrameError> {
        let state = &game.authority.state;
        let shown = game.shown_scene == Some(state.scene_entry);
        let start = &game.views[state.scene];
        let view = game
            .screen
            .view3d
            .filter(|_| shown)
            .unwrap_or_else(|| start.camera3d.unwrap_or_default().view());
        let sky = game
            .screen
            .value::<Sky>()
            .filter(|_| shown)
            .unwrap_or(start.sky);
        let eye = Vec3::from_array(view.eye);
        #[expect(clippy::cast_precision_loss, reason = "surface dimensions fit a float")]
        let aspect = extent[0] as f32 / extent[1].max(1) as f32;
        let seen = SyntheticView::perspective(
            view.eye,
            (eye + Vec3::from_array(view.forward())).to_array(),
            view.up(),
            view.fov.to_radians(),
            aspect,
            view.near,
            device_picture::FAR_M,
        )?
        .with_history_epoch(game.screen.view3d_cuts);
        let mut seen = device_picture::meter_daylight(&seen, self.asked.exposure, DARKEST_EV)?;
        // By day the sky outshines every star, and a view with none does not draw their pass.
        if sky.toward_sun()[1] < 0.0 {
            seen = seen
                .with_celestial_basis(stars(sky))?
                .with_celestial_epoch(game.screen.view3d_cuts);
        }
        let air = air(sky, start.ground, eye.y)?;
        Ok(SceneFrame {
            view: self.look.dress(&seen, self.reconstruction, extent)?,
            lighting: FrameLighting::Atmosphere(self.look.light(air)?),
        })
    }
}

/// The light of a sky: the Sun's by day and the Moon's, which stands opposite it, by night.
fn air(
    sky: Sky,
    ground: Option<Ground>,
    height: f32,
) -> Result<AtmosphereFrame, thrum_render::error::RenderError> {
    let sun = sky.toward_sun();
    let (toward, lux, colour) = if sky.is_night() {
        let moon = if sky.moon.is_finite() {
            sky.moon.clamp(0.0, 1.0)
        } else {
            1.0
        };
        (sun.map(|axis| -axis), MOON_LUX * moon, MOON_COLOUR)
    } else {
        (sun, device_picture::SOLAR_LUX, [1.0; 3])
    };
    let frame = AtmosphereFrame::new(toward, lux, colour, height.max(0.0), 1)?
        .with_aerosol(Aerosol::with_visual_range(sky.visual_range()));
    let frame = if sun[1] < 0.0 {
        frame.with_nightglow()
    } else {
        frame
    };
    match sky.land.or(ground.map(|ground| ground.material.color)) {
        Some(land) => {
            let [r, g, b, _] = land.0.map(|channel| channel.float().clamp(0.0, 1.0));
            frame.with_ground_colour([r, g, b])
        }
        None => Ok(frame),
    }
}

/// The turn of the stars, as columns. They go round a pole 40 degrees up in the way a camera with
/// no turn faces, with the Sun's bearing, so that they wheel through a night the game plays.
fn stars(sky: Sky) -> [[f32; 3]; 3] {
    let bearing = if sky.sun_bearing.is_finite() {
        sky.sun_bearing
    } else {
        0.0
    };
    let tilt = glam::Mat3::from_rotation_x((40.0_f32 - 90.0).to_radians());
    let turn = glam::Mat3::from_rotation_y(-bearing.to_radians());
    // A catalogue's pole is its z axis, and the world's upward one is y.
    let upright = glam::Mat3::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    (tilt * turn * upright).to_cols_array_2d()
}

/// The renderer's light for a lamp of the picture.
fn lamp(look: &LightLook3d) -> SyntheticPointLight {
    let candela = look.candela();
    let [r, g, b, _] = look.color.0.map(crate::Num::float);
    SyntheticPointLight {
        position: look.at,
        radius: look.reach.clamp(0.01, MAX_LIGHT_RADIUS),
        candela: [r, g, b].map(|channel| (channel.max(0.0) * candela).min(MAX_CANDELA)),
        cone: look
            .toward
            .zip(look.cone())
            .map(|(direction, [inner, outer])| LightCone {
                direction: Vec3::from_array(direction)
                    .normalize_or(Vec3::NEG_Z)
                    .to_array(),
                inner,
                outer,
            }),
        body: look.body,
    }
}

/// The row of a model that is one thing with its lamp: its surface gives the lamp's light evenly,
/// but never so bright that its colour is lost.
fn lamp_record(material: Material, look: &LightLook3d, light: f32) -> MaterialRecord {
    let [r, g, b, _] = material.color.0.map(crate::Num::float);
    // A convex body shows a quarter of its surface, taken over every side it is seen from.
    let face = look.surface / 4.0;
    let shine = (look.candela() / face.max(1e-4)).min(MOST_SHINE.max(GLOW * light));
    MaterialRecord {
        emissive_cutoff: [r * shine, g * shine, b * shine, 0.0],
        ..record(
            Material {
                glow: crate::Num::ZERO,
                ..material
            },
            light,
        )
    }
}

/// A row's generation in the renderer: a new one for each entity in the slot and for each cut,
/// so that neither blending nor motion runs across a jump.
fn life(generation: u64, cuts: u32) -> u64 {
    // An odd multiplier keeps a slot's lives apart for four thousand million cuts.
    (generation ^ u64::from(cuts).wrapping_mul(0x9e37_79b9)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(at: Transform3d) -> Pose3d {
        Pose3d::sample(at, None, 1.0, false, false)
    }

    /// The lowest and highest points of the pieces of an upright model.
    fn span(model: Model) -> [f32; 2] {
        parts(model, pose(Transform3d::at(0, 2, 0)), [1.0; 3]).fold(
            [f32::MAX, f32::MIN],
            |[low, high], part| {
                let (y, up) = (part.position[1], part.basis[1][1]);
                // A dome is the half of its unit that its upright axis points at.
                let ends = if part.pool == Mesh::Dome as u32 || part.pool == FAR_DOME {
                    [0.0, up / 2.0]
                } else {
                    [-up / 2.0, up / 2.0]
                };
                ends.iter().fold([low, high], |[low, high], end| {
                    [low.min(y + end), high.max(y + end)]
                })
            },
        )
    }

    #[test]
    fn a_model_is_as_tall_as_it_says_about_its_centre_or_on_its_foot() {
        for model in [
            Model::cuboid(1, 3, 1),
            Model::cylinder(0.5, 3),
            Model::cone(0.5, 3),
            Model::capsule(0.5, 3),
            Model::sphere(1.5),
        ] {
            let near = |got: [f32; 2], want: [f32; 2]| {
                assert!(
                    got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5),
                    "{model:?}: {got:?}"
                );
            };
            near(span(model), [0.5, 3.5]);
            near(span(model.standing()), [2.0, 5.0]);
        }
        // Shorter than its own ends, a capsule is a ball.
        assert!((span(Model::capsule(1, 0.5))[1] - 3.0).abs() < 1e-5);
        assert_eq!(
            parts(Model::cuboid(1, 0, 1), pose(Transform3d::ORIGIN), [1.0; 3]).count(),
            0
        );
    }

    #[test]
    fn a_cut_starts_a_new_life_and_none_is_empty() {
        assert_ne!(life(3, 0), life(3, 1));
        assert_ne!(life(3, 1), life(4, 1));
        assert_ne!(life(0, 0), 0);
    }

    #[test]
    fn a_glow_outshines_a_white_surface_at_noon_and_at_night() {
        let glow = Material::glowing(crate::Color::WHITE);
        for height in [60.0, 5.0, -10.0] {
            let sky = Sky::clear().sun(height, 0.0);
            let white = sky.daylight() / std::f32::consts::PI;
            let shine = record(glow, white_in(sky)).emissive_cutoff[0];
            assert!(
                shine > white && shine < white * 1.5,
                "{height}: {shine} over {white}"
            );
        }
        assert_eq!(
            record(Material::matte(crate::Color::WHITE), 9e4).emissive_cutoff,
            [0.0; 4]
        );
    }

    #[test]
    fn a_lamp_gives_its_lumens_and_its_model_shines_as_bright() {
        let bulb = LightLook3d {
            entity: Entity(1),
            at: [0.0; 3],
            color: crate::Color::WHITE,
            lumens: 800.0,
            reach: 6.0,
            toward: None,
            angle: std::f32::consts::TAU,
            body: [[0.1, 0.0, 0.0], [0.0, 0.1, 0.0], [0.0, 0.0, 0.1]],
            surface: std::f32::consts::PI * 0.04,
            glow: true,
        };
        let round = lamp(&bulb);
        assert!((round.candela[0] - 63.66).abs() < 0.1, "{round:?}");
        assert!(round.cone.is_none());
        let spot = lamp(&LightLook3d {
            toward: Some([0.0, -1.0, 0.0]),
            angle: 0.5,
            ..bulb
        });
        assert!(spot.candela[0] > round.candela[0] * 20.0, "{spot:?}");
        let glow = Material::glowing(crate::Color::WHITE);
        let shine =
            |lumens| lamp_record(glow, &LightLook3d { lumens, ..bulb }, 0.0).emissive_cutoff[0];
        assert!((shine(8.0) - 20.26).abs() < 0.1, "{}", shine(8.0));
        assert!(shine(0.0) < f32::EPSILON, "a lamp that is out is dark");
        assert!(shine(1e6) <= MOST_SHINE);
    }

    #[test]
    fn the_stars_keep_their_order_and_the_faint_ones_gain_most() {
        let mut order: Vec<_> = (0..HARVARD_1908.len()).collect();
        order.sort_by(|a, b| HARVARD_1908[*a][3].total_cmp(&HARVARD_1908[*b][3]));
        assert!(order.is_sorted_by(|a, b| STARS[*a][3] <= STARS[*b][3]));
        let (faintest, brightest) = (order[0], order[order.len() - 1]);
        let gain = |star: usize| STARS[star][3] / HARVARD_1908[star][3];
        assert!(gain(faintest) > gain(brightest) && gain(brightest) > 10.0);
        assert!(STARS[brightest][3] < 1e-3, "within what the renderer takes");
    }

    #[test]
    fn the_night_glows_and_any_sky_is_drawn() {
        let light = |sky| air(sky, None, 0.0).expect("a valid sky").nightglow_active();
        assert!(!light(Sky::clear()));
        assert!(light(Sky::night()));
        let odd = Sky {
            haze: f32::NAN,
            moon: -4.0,
            land: Some(crate::Color::rgb(9.0, -1.0, 0.5)),
            ..Sky::night().sun(f32::INFINITY, f32::NAN)
        };
        assert!(!light(odd));
    }
}
