//! SPIKE: entities' models as rows of the 3D scene.
use std::{cell::Cell, sync::Arc, time::Duration};

use thrum_core::sim::PublicationPage;
use thrum_render::{
    abi::{InstanceRecord, MaterialRecord},
    atmosphere::AtmosphereFrame,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameError, SceneFrame},
    synthetic::{
        FrameLighting, SdrToneMap, SyntheticMesh, SyntheticMeshChoice, SyntheticMeshes,
        SyntheticScene, SyntheticVertex, SyntheticView,
    },
};

use crate::{
    Entity, Model, Player, Pose3d, TestGame, Transform3d,
    data::Stored,
    frame::model::{Material, Solid},
};

const SOLIDS: u32 = 4;
const GROUND_HALF_WIDTH: f32 = 4_000.0;

pub(super) struct Solids {
    capacity: u32,
    materials: Vec<Material>,
    ground: Option<crate::Ground>,
    clock: Cell<Duration>,
}

fn rough(material: Material) -> MaterialRecord {
    let [r, g, b, _] = material.color.0.map(crate::Num::float);
    MaterialRecord {
        base_rgba: [r, g, b, 1.0],
        surface: [1.0, material.roughness.float(), material.metal.float(), 1.0],
        ..MaterialRecord::default()
    }
}

impl Solids {
    pub(super) fn new(game: &TestGame, capacity: u32) -> Self {
        let mut materials: Vec<Material> = Vec::new();
        if let Some(page) = game.runtime.latest() {
            page.visit(|handle, _| {
                if let Some(model) = page.component::<Stored<Model>>(handle)
                    && !materials.contains(&model.0.material)
                {
                    materials.push(model.0.material);
                }
            });
        }
        Self {
            capacity,
            materials,
            ground: game.views.iter().find_map(|view| view.ground),
            clock: Cell::default(),
        }
    }

    pub(super) fn scene(&self) -> SyntheticScene {
        let rows = self.capacity * SOLIDS + 1;
        let mut scene = SyntheticScene::grid(1).expect("one row");
        scene.sun_shadows = true;
        let ground = self.ground.unwrap_or_else(crate::Ground::flat);
        scene.materials = std::iter::once(rough(ground.material))
            .chain(self.materials.iter().copied().map(rough))
            .collect();
        scene.instances = (0..rows)
            .map(|slot| {
                let mut row = InstanceRecord::identity(slot, 0);
                row.deactivate();
                row
            })
            .collect();
        scene.meshes = Some(Arc::new(SyntheticMeshes {
            meshes: vec![
                cuboid(),
                lathe(&ball(0.0)),
                lathe(&capsule()),
                lathe(&tube()),
            ],
            slots: (0..rows)
                .map(|slot| {
                    SyntheticMeshChoice::Mesh(if slot == 0 {
                        0
                    } else {
                        (slot - 1) / self.capacity
                    })
                })
                .collect(),
            updates: None,
        }));
        scene
    }

    pub(super) fn extract(
        &self,
        into: &mut RenderExtractor,
        page: &Arc<PublicationPage>,
        game: &TestGame,
    ) -> ExtractReport {
        let id = page.id();
        let source = SourceTick {
            epoch: id.epoch.0,
            tick: id.tick,
            timeline: page.timeline(),
        };
        into.extract(source, [0.0; 3], |sink| {
            if self.ground.is_some() {
                let wide = GROUND_HALF_WIDTH * 2.0;
                let basis = [[wide, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, wide]];
                sink.push_placed(0, 1, 1, [0.0, -0.5, 0.0], basis, 0);
            }
            page.visit(|handle, _| {
                let Some(entity) = page.stable_id(handle.slot) else {
                    return;
                };
                let Some(model) = page.component::<Stored<Model>>(handle) else {
                    return;
                };
                let Some(at) = page.component::<Stored<Transform3d>>(handle) else {
                    return;
                };
                if game.authority.state.tree.is_disabled(Entity(entity.0)) {
                    return;
                }
                let (model, at) = (model.0, at.0);
                let kind = match model.solid {
                    Solid::Cuboid => 0,
                    Solid::Sphere => 1,
                    Solid::Capsule => 2,
                    Solid::Cylinder => 3,
                };
                let axis = |axis: crate::Vec3, length: crate::Num| {
                    let v = at.rotation.rotate(axis);
                    let length = length.float() * at.scale.float();
                    [
                        v.x.float() * length,
                        v.y.float() * length,
                        v.z.float() * length,
                    ]
                };
                let basis = [
                    axis(crate::vec3(1, 0, 0), model.size.x),
                    axis(crate::vec3(0, 1, 0), model.size.y),
                    axis(crate::vec3(0, 0, 1), model.size.z),
                ];
                let material = self
                    .materials
                    .iter()
                    .position(|known| *known == model.material)
                    .map_or(0, |index| index as u64 + 1);
                sink.push_placed(
                    1 + kind * self.capacity + handle.slot,
                    handle.generation,
                    entity.0,
                    [at.position.x, at.position.y, at.position.z].map(|v| f64::from(v.float())),
                    basis,
                    material,
                );
            });
        })
    }

    pub(super) fn frame(
        &self,
        game: &mut TestGame,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SceneFrame, FrameError> {
        let now = game.screen.observed;
        let dt = now.saturating_sub(self.clock.replace(now)).as_secs_f32();
        game.draw_sample(dt, Some(alpha), Some(extent.map(|axis| axis as f32)))
            .map_err(|error| FrameError::Scene(error.to_string()))?;
        let state = &game.authority.state;
        let player = game.screen.player.unwrap_or(Player::FIRST);
        let character = state.roster.get(player).and_then(|entry| entry.character);
        let page = game
            .runtime
            .latest()
            .filter(|page| page.id().tick == source.tick);
        let pose = character.zip(page).and_then(|(entity, page)| {
            let handle = game.runtime.handle(entity.stable())?;
            let at = page.component::<Stored<Transform3d>>(handle)?.0;
            let before = page
                .previous_component::<Stored<Transform3d>>(handle)
                .map(|at| at.0);
            Some(Pose3d::sample(
                at,
                before,
                alpha,
                state.cuts.contains(&entity),
                false,
            ))
        });
        let mut camera = game.screen.value::<crate::Camera3d>().unwrap_or_default();
        let sky = game.screen.value::<crate::Sky>().unwrap_or_default();
        let [eye, target] = camera.settle(pose, dt);
        game.screen.set_value(camera);
        let (sin_height, cos_height) = sky.sun_height.to_radians().sin_cos();
        let (sin_bearing, cos_bearing) = sky.sun_bearing.to_radians().sin_cos();
        let toward_sun = [
            cos_height * sin_bearing,
            sin_height,
            -cos_height * cos_bearing,
        ];
        let view = SyntheticView::perspective(
            eye,
            target,
            [0.0, 1.0, 0.0],
            camera.fov.to_radians(),
            extent[0] as f32 / extent[1].max(1) as f32,
            0.1,
            30_000.0,
        )?
        .with_sdr_tone_map(SdrToneMap::NeutralHighlights)
        .with_temporal_inputs(true)
        .with_reconstruction(true)
        .with_jitter_sequence(0, extent)
        .with_incident_exposure(0.0, 0.0, 18.0)?
        .with_low_light_adaptation()?;
        let air = AtmosphereFrame::new(toward_sun, 127_000.0, [1.0; 3], eye[1].max(0.0), 1)?;
        Ok(SceneFrame {
            view,
            lighting: FrameLighting::Atmosphere(air),
        })
    }
}

fn vertex(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> SyntheticVertex {
    let n = glam::Vec3::from_array(normal);
    let axis = if n.z.abs() < 0.9 {
        glam::Vec3::Z
    } else {
        glam::Vec3::Y
    };
    let t = axis.cross(n).normalize();
    SyntheticVertex {
        position,
        normal,
        uv,
        tangent: [t.x, t.y, t.z, 1.0],
    }
}

fn cuboid() -> SyntheticMesh {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for axis in 0..3 {
        for sign in [-1.0_f32, 1.0] {
            let mut n = glam::Vec3::ZERO;
            n[axis] = sign;
            let mut u = glam::Vec3::ZERO;
            u[(axis + 1) % 3] = 1.0;
            let v = n.cross(u);
            let base = u32::try_from(vertices.len()).expect("a box has 24 corners");
            for [a, b] in [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]] {
                let p = n * 0.5 + u * a + v * b;
                vertices.push(vertex(p.to_array(), n.to_array(), [a + 0.5, b + 0.5]));
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
    }
    SyntheticMesh { vertices, indices }
}

type Ring = ([f32; 2], [f32; 2]);

/// A half circle from the top down, stretched apart by `gap` at the middle.
fn ball(gap: f32) -> Vec<Ring> {
    let radius = 0.5 - gap / 2.0;
    (0..=24)
        .map(|step| {
            let (sin, cos) = (std::f32::consts::PI * step as f32 / 24.0).sin_cos();
            let sin = if step % 24 == 0 { 0.0 } else { sin };
            let lift = if step <= 12 { gap / 2.0 } else { -gap / 2.0 };
            ([0.5 * sin, radius * cos + lift], [sin * radius, cos * 0.5])
        })
        .collect()
}

fn capsule() -> Vec<Ring> {
    ball(0.6)
}

fn tube() -> Vec<Ring> {
    vec![
        ([0.0, 0.5], [0.0, 1.0]),
        ([0.5, 0.5], [0.0, 1.0]),
        ([0.5, 0.5], [1.0, 0.0]),
        ([0.5, -0.5], [1.0, 0.0]),
        ([0.5, -0.5], [0.0, -1.0]),
        ([0.0, -0.5], [0.0, -1.0]),
    ]
}

/// Turn a profile, from the top down, about the upright axis.
fn lathe(profile: &[Ring]) -> SyntheticMesh {
    const TURNS: u32 = 48;
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (row, ([radius, height], normal)) in profile.iter().enumerate() {
        let normal = glam::Vec2::from_array(*normal).normalize();
        for turn in 0..=TURNS {
            let (sin, cos) =
                (std::f32::consts::TAU * (turn % TURNS) as f32 / TURNS as f32).sin_cos();
            vertices.push(vertex(
                [radius * cos, *height, radius * sin],
                [normal.x * cos, normal.y, normal.x * sin],
                [
                    turn as f32 / TURNS as f32,
                    row as f32 / (profile.len() - 1) as f32,
                ],
            ));
        }
    }
    for row in 1..u32::try_from(profile.len()).expect("a short profile") {
        let row = row - 1;
        for turn in 0..TURNS {
            let a = row * (TURNS + 1) + turn;
            let b = a + TURNS + 1;
            for triangle in [[a, a + 1, b], [a + 1, b + 1, b]] {
                let [p, q, r] =
                    triangle.map(|i| glam::Vec3::from_array(vertices[i as usize].position));
                if (q - p).cross(r - p).length_squared() > 1e-12 {
                    indices.extend(triangle);
                }
            }
        }
    }
    SyntheticMesh { vertices, indices }
}
