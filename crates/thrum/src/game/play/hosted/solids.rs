//! Entities' models as rows of the prepared 3D scene, and the picture's camera and sky.
//!
//! The scene is prepared once for a world's capacity. World slot `s` owns the same slot in each
//! mesh's pool of rows and one row of the material table, so an entity can appear, change shape
//! or change colour at any tick without a limit to reach and without preparing again. The rows and
//! materials of the level's pieces, which stand still, follow the entities'.
use std::{cell::RefCell, sync::Arc};

use glam::Vec3;
use thrum_app::device_picture;
use thrum_core::sim::PublicationPage;
use thrum_render::{
    abi::{InstanceRecord, MaterialRecord},
    atmosphere::AtmosphereFrame,
    capabilities::DeviceCapabilities,
    extract::{Basis, ExtractReport, RenderExtractor, RenderRow, SourceTick},
    look::{Look, Sampling},
    runtime::{FrameError, SceneFrame},
    synthetic::{
        FrameLighting, PictureRows, Reconstruction, SyntheticMeshChoice, SyntheticMeshes,
        SyntheticScene, SyntheticView,
    },
};

use crate::{
    Entity, Ground, Model, Pose3d, Sky, TestGame, Transform3d,
    data::Stored,
    frame::model::{Material, Solid},
};

use super::{level_models::LevelModels, meshes::Mesh};

/// Rows a world slot owns: one for each mesh, and a second dome for a capsule's other end.
const POOLS: u32 = FAR_DOME + 1;
const FAR_DOME: u32 = 5;
const _: () = assert!(Mesh::ALL.len() == FAR_DOME as usize);
const GROUND_WIDTH: f32 = 8_000.0;
/// The most rows one model draws.
pub(super) const PARTS: usize = 3;
/// How much brighter than sunlit white a surface with a glow of one is.
const GLOW: f32 = 2.5;

pub(super) struct Solids {
    capacity: u32,
    look: Look,
    reconstruction: Reconstruction,
    retained: RefCell<Retained>,
}

/// What the renderer holds of the world, kept between pictures.
struct Retained {
    level: LevelModels,
    /// Each world slot's own material as the last extraction read it, then each level place's.
    materials: Vec<Material>,
    /// World slots and level places whose row of the table must be written in the next picture.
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
pub(super) struct Part {
    pub(super) pool: u32,
    pub(super) position: [f32; 3],
    pub(super) basis: Basis,
}

impl Part {
    /// The mesh the piece is drawn with, among `Mesh::ALL`.
    pub(super) const fn mesh(self) -> u32 {
        mesh_of(self.pool)
    }
}

const fn mesh_of(pool: u32) -> u32 {
    if pool == FAR_DOME {
        Mesh::Dome as u32
    } else {
        pool
    }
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
pub(super) fn parts(model: Model, pose: Pose3d, scale: [f32; 3]) -> impl Iterator<Item = Part> {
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
        let look = Look {
            sampling: Sampling::Governed,
            ..Look::reference()
        };
        let reconstruction = look.sampling.reconstruction(device);
        let binding = device.limits().max_storage_buffer_binding_size;
        Self::of(game, capacity, look, reconstruction, binding)
    }

    /// The same look on the same device, for the game that a reload brings.
    #[cfg(feature = "dev")]
    pub(super) fn reloaded(&self, game: &TestGame, capacity: u32) -> Self {
        let binding = self.retained.borrow().level.binding();
        Self::of(game, capacity, self.look, self.reconstruction, binding)
    }

    /// Whether these rows hold everything another build of the game can put in a level.
    #[cfg(feature = "dev")]
    pub(super) fn holds_levels_of(&self, game: &TestGame) -> bool {
        self.retained.borrow().level.places() == LevelModels::places_in(game)
    }

    fn of(
        game: &TestGame,
        capacity: u32,
        look: Look,
        reconstruction: Reconstruction,
        binding: u64,
    ) -> Self {
        let slots = capacity as usize;
        let mut level = LevelModels::new(game, 1 + capacity * POOLS, capacity, binding);
        let places = level.places() as usize;
        let mut materials = vec![Material::matte(crate::Color::WHITE); slots + places];
        level.follow(&game.authority.state.level3d.recipe, &mut materials, |_| ());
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
            look,
            reconstruction,
            retained: RefCell::new(Retained {
                level,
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

    /// What the player should be told of a level that cannot be drawn whole.
    pub(super) fn take_notice(&self) -> Option<String> {
        self.retained.borrow_mut().level.take_notice()
    }

    fn slot(&self, pool: u32, slot: u32) -> u32 {
        1 + pool * self.capacity + slot
    }

    /// The scene to prepare: row 0 is the ground, and every other row waits for an entity.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::arc_with_non_send_sync,
            reason = "the browser device is not Send; the browser host is single-threaded"
        )
    )]
    pub(super) fn scene(&self) -> Result<SyntheticScene, thrum_render::error::RenderError> {
        let retained = self.retained.borrow();
        let entities = self.capacity * POOLS + 1;
        let rows = entities + retained.level.rows();
        let mut scene = SyntheticScene::grid(1)?;
        self.look.request(&mut scene)?;
        scene.sun_shadows = true;
        scene.materials = std::iter::once(Ground::flat().material)
            .chain(retained.materials.iter().copied())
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
            meshes: retained.level.prepared(),
            slots: (0..rows)
                .map(|slot| {
                    let pool = slot.saturating_sub(1) / self.capacity.max(1);
                    // A level's row names its mesh when it is placed.
                    SyntheticMeshChoice::Mesh(if slot < entities { mesh_of(pool) } else { 0 })
                })
                .collect(),
            updates: Some(retained.level.meshes()),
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
        let changed = &mut retained.changed;
        retained
            .level
            .follow(&state.level3d.recipe, &mut retained.materials, |material| {
                changed.push(material)
            });
        into.extract(source, [0.0; 3], |sink| {
            if game.views[state.scene].ground.is_some() {
                let wide = [
                    [GROUND_WIDTH, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, GROUND_WIDTH],
                ];
                sink.push_row(RenderRow::new(0, 1, 1, [0.0, -0.5, 0.0], 0).with_basis(wide));
            }
            for row in retained.level.standing() {
                sink.push_row(*row);
            }
            page.visit(|handle, _| {
                let (Some(id), Some(model), Some(at)) = (
                    page.stable_id(handle.slot),
                    page.component::<Stored<Model>>(handle),
                    page.component::<Stored<Transform3d>>(handle),
                ) else {
                    return;
                };
                let (model, at) = (model.0, game.world_place(page, Entity(id.0), at.0));
                if state.tree.is_disabled(Entity(id.0)) {
                    return;
                }
                let slot = handle.slot as usize;
                if retained.materials[slot] != model.material {
                    retained.materials[slot] = model.material;
                    retained.changed.push(handle.slot);
                }
                // A thing goes with what it is attached to, over a jump too.
                let mut family =
                    std::iter::successors(Some(Entity(id.0)), |&entity| state.tree.parent(entity));
                let cut = family.any(|entity| state.cuts.contains(&entity));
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
        retained.level.settle();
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
        for (entity, dressing) in game.screen.looks.borrow().models.iter() {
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
        let mut moved: Vec<Entity> = looks
            .models
            .iter()
            .filter(|(_, dressing)| dressing.moves() || dressing.hides())
            .map(|(entity, _)| entity)
            .collect();
        #[cfg(feature = "multiplayer")]
        if let Ok(entity) = game.my_character()
            && game.screen.prediction.pose3d(entity).is_some()
            && !moved.contains(&entity)
        {
            moved.push(entity);
        }
        // What is attached to a thing goes with it.
        while let Some(entity) = moved.pop() {
            place(rows, entity);
            moved.extend(game.authority.state.tree.children(entity));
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
        let air = AtmosphereFrame::new(
            sky.toward_sun(),
            device_picture::SOLAR_LUX,
            [1.0; 3],
            eye.y.max(0.0),
            1,
        )?;
        let seen = device_picture::meter_daylight(&seen, 0.0, 0.0)?;
        Ok(SceneFrame {
            view: self.look.dress(&seen, self.reconstruction, extent)?,
            lighting: FrameLighting::Atmosphere(self.look.light(air)?),
        })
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

    /// The row of an attached model stands where the rules have it, and jumps with its parent.
    #[test]
    fn a_part_has_its_row_on_its_parent() -> crate::Result {
        use crate::prelude::*;

        #[derive(Component)]
        struct Hull;

        #[derive(Resource, Default)]
        struct Go(bool);

        fn jump(mut hulls: Query<'_, &mut Transform3d, With<Hull>>, mut go: ResMut<'_, Go>) {
            for hull in &mut hulls {
                if std::mem::take(&mut go.0) {
                    hull.teleport(vec3(90, 0, 0));
                }
            }
        }

        let mut game = Game::new("Yard")
            .component::<Hull>()
            .resource(Go::default())
            .scene(|scene: &mut Scene| {
                scene.camera(Camera3d::default());
                scene.rules(jump);
            })
            .test()?;
        let hull = game.spawn((Transform3d::at(10, 0, 0), Model::cuboid(2, 1, 4), Hull))?;
        let turret = game.spawn((Transform3d::ORIGIN, Model::cuboid(1, 1, 1)))?;
        game.run(move |mut entities: Entities<'_>| {
            let mount = Transform3d::at(0, 1, 0);
            entities.attach(turret).to(hull).keep_local(mount);
        })?;
        let capacity = u32::try_from(game.runtime.read().capacity()).unwrap();
        let solids = Solids::of(
            &game,
            capacity,
            Look::reference(),
            Reconstruction::Off,
            1 << 27,
        );
        let rows = (capacity * POOLS + 1) as usize;
        let mut rows = RenderExtractor::new(rows, rows);
        let mut row = |game: &TestGame| {
            solids.extract(&mut rows, &game.runtime.latest().unwrap(), game);
            let frame = rows.frame();
            let row = frame.ids().iter().position(|id| *id == turret.0).unwrap();
            (frame.current()[row], frame.history_valid()[row])
        };
        game.step()?;
        assert_eq!(row(&game).0, [10.0, 1.0, 0.0]);
        game.step()?;
        assert_eq!(row(&game), ([10.0, 1.0, 0.0], true));
        game.run(|mut go: ResMut<'_, Go>| go.0 = true)?;
        game.step()?;
        assert_eq!(row(&game), ([90.0, 1.0, 0.0], false));
        Ok(())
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
                shine > white * 2.0 && shine < white * 3.0,
                "{height}: {shine} over {white}"
            );
        }
        assert_eq!(
            record(Material::matte(crate::Color::WHITE), 9e4).emissive_cutoff,
            [0.0; 4]
        );
    }
}
