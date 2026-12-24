use super::dock_mesh::staves;
use super::{Geometry, Instance, Vertex, opaque_pipeline, prepare_shadow};
use crate::floating::dock::{Dock, FLOOR};
use glam::{Mat4, Vec3};
use std::sync::{Arc, Mutex};
use thrum_render::contribution::{
    CasterChanges, CasterTargets, ContributionFrame, ContributionPasses, SceneContribution,
    SceneSurface, SecondaryShadowCascade, ShadowBounds,
};
use thrum_water::{BodyBounds, Cavity, OpticsBodies};
use wgpu::util::DeviceExt;

// Three tears, two faces, two rings of 24 quads. A closed
// plate uses fewer vertices. Size the barrel by the actual staves.
const MAX_DYNAMIC: usize = 3 * 2 * 2 * 24 * 6;

struct Prepared {
    pipeline: thrum_render::runtime::RenderPipeline,
    shadow: CasterTargets<thrum_render::runtime::RenderPipeline>,
    secondary: Vec<super::secondary::View>,
    mesh: wgpu::Buffer,
    streams: wgpu::Buffer,
    poses: wgpu::Buffer,
    queue: wgpu::Queue,
    staves: Vec<Vertex>,
    pier: u32,
    end: u32,
    boat: bool,
}

pub(in crate::floating) struct DockDraw {
    state: Arc<Mutex<Dock>>,
    optics: OpticsBodies,
    prepared: Option<Prepared>,
    effects: Vec<Vertex>,
    openings: Option<(u8, u64)>,
    previous: Option<Mat4>,
    recorded: Mat4,
    /// The openings the last submitted picture drew.
    cast_openings: Option<(u8, u64)>,
}

impl DockDraw {
    pub(in crate::floating) fn new(state: Arc<Mutex<Dock>>, optics: OpticsBodies) -> Self {
        Self {
            state,
            optics,
            prepared: None,
            effects: Vec::with_capacity(MAX_DYNAMIC),
            openings: None,
            previous: None,
            recorded: Mat4::IDENTITY,
            cast_openings: None,
        }
    }

    fn cast(&self, layer: Option<&SecondaryShadowCascade>, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(p) = &self.prepared
            && let Some(shadow) = p.shadow.get(layer)
        {
            pass.set_pipeline(shadow);
            self.solid(p, pass);
        }
    }

    fn solid(&self, p: &Prepared, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, p.mesh.slice(..));
        pass.set_vertex_buffer(1, p.poses.slice(..));
        pass.draw(0..p.pier, 0..1);
        if p.end > p.pier {
            pass.draw(p.pier..p.end, 1..2);
        }
        if !self.effects.is_empty() {
            pass.set_vertex_buffer(0, p.streams.slice(..));
            pass.draw(
                0..u32::try_from(self.effects.len()).expect("bounded streams"),
                if p.boat { 1..2 } else { 2..3 },
            );
        }
    }
}

impl SceneContribution for DockDraw {
    fn secondary_views_enabled(&self) -> bool {
        true
    }
    fn draw_secondary(&self, index: usize, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(p) = &self.prepared
            && let Some(pipeline) = p.secondary.get(index)
        {
            pass.set_pipeline(&pipeline.colour);
            self.solid(p, pass);
        }
    }
    fn draw_secondary_shadow(
        &self,
        index: usize,
        _layer: &SecondaryShadowCascade,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        if let Some(p) = &self.prepared
            && let Some(sun) = p.secondary.get(index).and_then(|v| v.sun.as_ref())
        {
            pass.set_pipeline(sun);
            self.solid(p, pass);
        }
    }
    fn passes(&self) -> ContributionPasses {
        ContributionPasses {
            upload: true,
            compute: false,
        }
    }

    fn rebuild(
        &mut self,
        surface: &SceneSurface<'_>,
    ) -> Result<(), thrum_render::runtime::FrameError> {
        let device = surface.device;
        let mut mesh = Vec::new();
        let boat = self.state.lock().expect("dock").boat;
        super::dock_mesh::pier(&mut mesh, boat);
        let staves = if boat {
            Vec::new()
        } else {
            staves::take(&mut mesh)
        };
        let capacity = if boat {
            MAX_DYNAMIC
        } else {
            staves::capacity(&staves)
        };
        let pier = u32::try_from(mesh.len()).expect("bounded pier");
        if boat {
            super::dock_mesh::hull(&mut mesh);
        }
        let end = u32::try_from(mesh.len()).expect("bounded dock");
        let dynamic = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        self.previous = None;
        self.openings = None;
        self.prepared = Some(Prepared {
            pipeline: opaque_pipeline(surface, include_str!("dock.wgsl"), Geometry::Floating),
            secondary: surface
                .secondary_surfaces
                .iter()
                .map(|view| {
                    super::secondary::prepare(
                        surface,
                        view,
                        Geometry::Floating,
                        include_str!("dock.wgsl"),
                    )
                })
                .collect(),
            shadow: CasterTargets::new(surface, |shadow| {
                prepare_shadow(device, shadow, Geometry::Floating)
            }),
            mesh: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Dock solids"),
                contents: bytemuck::cast_slice(&mesh),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            streams: dynamic("Dock openings", (capacity * size_of::<Vertex>()) as u64),
            staves,
            poses: dynamic("Dock transforms", (3 * size_of::<Instance>()) as u64),
            pier,
            end,
            boat,
            queue: surface.queue.clone(),
        });
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, frame: &ContributionFrame) {
        let Some(p) = &self.prepared else {
            return;
        };
        let (boat, s) = {
            let dock = self.state.lock().expect("dock");
            (dock.boat, dock.display(frame.time.alpha))
        };
        let pose = s.pose().as_mat4();
        self.recorded = pose;
        let prior = self.previous.filter(|_| !frame.history_reset);
        let apertures = (
            s.breached,
            if boat || s.breached == 0 {
                0
            } else {
                s.sill.to_bits()
            },
        );
        let fixed = Instance {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            previous: Mat4::IDENTITY.to_cols_array_2d(),
            valid: u32::from(prior.is_some()),
            hold_level: 0.0,
        };
        let poses = [
            fixed,
            Instance {
                model: pose.to_cols_array_2d(),
                previous: prior.unwrap_or(pose).to_cols_array_2d(),
                hold_level: if boat && !s.submerged() {
                    #[expect(clippy::cast_possible_truncation, reason = "local metres in the hold")]
                    let surface = (FLOOR + s.depth) as f32;
                    surface
                } else {
                    0.0
                },
                ..fixed
            },
            Instance {
                valid: fixed.valid * u32::from(self.openings == Some(apertures)),
                ..fixed
            },
        ];
        p.queue
            .write_buffer(&p.poses, 0, bytemuck::cast_slice(&poses));
        if self.openings != Some(apertures) {
            self.openings = Some(apertures);
            self.effects.clear();
            if boat {
                super::dock_mesh::ports(&mut self.effects, s);
            } else {
                staves::wall(
                    &mut self.effects,
                    &p.staves,
                    (s.breached > 0).then_some(s.sill),
                );
            }
            if !self.effects.is_empty() {
                assert!(size_of_val(self.effects.as_slice()) as u64 <= p.streams.size());
                p.queue
                    .write_buffer(&p.streams, 0, bytemuck::cast_slice(&self.effects));
            }
        }
        // The pier, staves and their supports are static scenery. A
        // single body enclosing the pier would also contain the bed
        // between its posts, excluding it from the shallow gather.
        // Only the moving hull needs a separate trace and air volume.
        if boat {
            let centre = pose.transform_point3(Vec3::Y * 0.53);
            let half = pose.x_axis.truncate().abs() * 2.72
                + pose.y_axis.truncate().abs() * 0.53
                + pose.z_axis.truncate().abs() * 0.83;
            let hull = BodyBounds::new((centre - half).to_array(), (centre + half).to_array())
                .expect("hull");
            let rigid = [(hull, prior.map(|p| p * pose.inverse()))];
            // The hold still contains air above the captive surface
            // when water overtops one side. The other rails remain dry.
            let cavity = Cavity::new(
                pose.transform_point3(Vec3::Y * 0.82).to_array(),
                [1.53, 0.82, 0.73],
                glam::Quat::from_mat4(&pose),
            )
            .expect("hold");
            let air = if s.submerged() {
                &[][..]
            } else {
                std::slice::from_ref(&cavity)
            };
            self.optics.publish_hulls(&rigid, air);
        } else {
            self.optics.publish(&[]);
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(p) = &self.prepared {
            pass.set_pipeline(&p.pipeline);
            self.solid(p, pass);
        }
    }

    fn shadow_bounds(&self) -> Option<ShadowBounds> {
        ShadowBounds::new([-7.4, -2.5, -3.5], [7.4, 2.0, 0.85])
    }

    fn caster_changes(&self, changes: &mut CasterChanges) {
        let Some(bounds) = self.shadow_bounds() else {
            return;
        };
        match self.previous {
            Some(before) if self.cast_openings == self.openings => {
                let [before, after] = [before, self.recorded].map(|pose| pose.to_cols_array_2d());
                changes.moved(bounds, super::moved(&before, &after, 2.8));
            }
            _ => changes.replaced(bounds),
        }
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.cast(None, pass);
    }

    fn draw_main_shadow(&self, layer: &SecondaryShadowCascade, pass: &mut wgpu::RenderPass<'_>) {
        self.cast(Some(layer), pass);
    }

    fn submitted(&mut self, advanced: bool) {
        if advanced {
            self.previous = Some(self.recorded);
            self.cast_openings = self.openings;
        }
    }
}
