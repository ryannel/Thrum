//! Metal guard for WP8.2: radiance at a hit traces against the scene's structure
//! and hit table, returning the lit colour from the scene's lent environment products.
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::ray_support;
#[cfg(all(target_os = "macos", feature = "creation-counters"))]
use crate::support;

#[cfg(feature = "creation-counters")]
thrum_test_support::macos_gpu_test! {
fn radiance_at_a_hit_matches_scene_geometry_lighting_motion_edits_and_mask() {
    use ray_support::support as ray_test;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use support::Source;
    use thrum_core::{
        WorldEpoch,
        sim::{SnapshotId, WorldAdvance, WorldPublication},
    };
    use thrum_render::{
        atmosphere::{AtmosphereFrame, EnvironmentProducts, SunOpticalDepth},
        contribution::{
            AfterOpaqueImages, AfterOpaqueKind, AfterOpaquePass, ContributionCandidate,
            ContributionFrame, ContributionPasses, EffectAccess, EffectCadence, EffectGraph,
            HitRadianceProducts, RAY_MASK_CAST_SHADOW, RAY_MASK_OCCLUDE_AMBIENT,
            RAY_MASK_REFLECTED, RayInstances, RayNormals, SceneContribution, SceneSurface,
        },
        abi::MaterialRecord,
        extract::{ExtractReport, RenderExtractor, RenderRow, SourceTick},
        graph::{AccessKind, ResourceDescriptor, ResourceScope},
        present::SurfaceProfile,
        runtime::{
            FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource, SurfaceOutput,
        },
        synthetic::{
            FrameLighting, PictureRows, SyntheticMesh, SyntheticMeshChoice, SyntheticMeshes, SyntheticScene,
            SyntheticVertex, SyntheticView,
            mesh_rows::{MeshRowGeometry, MeshRowStatus, MeshRows},
        },
    };
    use wgpu::util::DeviceExt;

    struct SteppingWorld {
        tick: u64,
    }

    impl FrameWorld for SteppingWorld {
        type Page = SourceTick;

        fn source(&self) -> SourceTick {
            SourceTick {
                epoch: 1,
                tick: self.tick,
                timeline: 1,
            }
        }

        fn has_current_page(&self) -> bool {
            true
        }

        fn is_threaded(&self) -> bool {
            false
        }

        fn advance(&mut self, _: Duration) -> Result<WorldAdvance, FrameError> {
            self.tick += 1;
            Ok(WorldAdvance {
                tick: self.tick,
                overload: None,
                completed_ticks: 1,
                queued_ticks: 0,
                projected_changes: 0,
                projection_lost_ticks: 0,
                skipped_publications: 0,
                recovered_publication: false,
                tick_cpu: Duration::ZERO,
            })
        }

        fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
            let page = self.source();
            Ok(WorldPublication {
                id: SnapshotId {
                    epoch: WorldEpoch(1),
                    tick: self.tick,
                },
                timeline: 1,
                page,
            })
        }

        fn presentation_alpha_at(&self, _: Duration) -> f32 {
            1.0
        }

        fn display_phase_at(&self, _: Duration) -> f32 {
            1.0
        }

        fn is_interpolating(&self) -> bool {
            false
        }

        fn tick_due_time(&self) -> Option<Duration> {
            None
        }
    }

    /// The fixture's rows, with a material and a row each picture sets itself.
    struct Live {
        base: Source,
        glow: Option<f32>,
        placed: Option<RenderRow>,
    }

    impl std::ops::Deref for Live {
        type Target = Source;
        fn deref(&self) -> &Source {
            &self.base
        }
    }

    impl std::ops::DerefMut for Live {
        fn deref_mut(&mut self) -> &mut Source {
            &mut self.base
        }
    }

    impl SceneSource<SourceTick> for Live {
        fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
            self.base.extract(into, page)
        }

        fn frame(
            &self,
            source: SourceTick,
            alpha: f32,
            extent: [u32; 2],
            lighting: Option<FrameLighting>,
        ) -> Result<SceneFrame, FrameError> {
            self.base.frame(source, alpha, extent, lighting)
        }

        fn sample_materials(&self, _: SourceTick, _: f32, materials: &mut [MaterialRecord]) {
            if let Some(glow) = self.glow {
                materials[1].base_rgba = [0.0, 0.0, 0.0, 1.0];
                materials[1].emissive_cutoff = [0.0, 0.0, glow, 0.0];
            }
        }

        fn sample_rows(&self, _: SourceTick, _: f32, rows: &mut PictureRows<'_>) {
            if let Some(row) = self.placed {
                assert!(rows.place(row));
            }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    struct ProbeRay {
        origin: [f32; 3],
        reach: f32,
        direction: [f32; 3],
        _pad: f32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
    struct ProbeAnswer {
        radiance: [f32; 3],
        distance: f32,
        hit: u32,
        _pad: [u32; 3],
    }

    struct SharedProbe {
        panel_mask: u8,
        panel_color: [f32; 3],
        ray_buf: Option<wgpu::Buffer>,
        readback: Option<wgpu::Buffer>,
    }

    struct RadianceProbe {
        shared: Arc<Mutex<SharedProbe>>,
        env: Option<EnvironmentProducts>,
        hit: Option<HitRadianceProducts>,
        pipeline: Option<thrum_render::runtime::ComputePipeline>,
        io_group: Option<wgpu::BindGroup>,
        out_buf: Option<wgpu::Buffer>,
        readback: Option<wgpu::Buffer>,
        panel_blas: Option<wgpu::Blas>,
        panel_verts: Option<wgpu::Buffer>,
        panel_normals: Option<RayNormals>,
        panel_built: bool,
    }

    impl RadianceProbe {
        fn new(shared: Arc<Mutex<SharedProbe>>) -> Self {
            Self {
                shared,
                env: None,
                hit: None,
                pipeline: None,
                io_group: None,
                out_buf: None,
                readback: None,
                panel_blas: None,
                panel_verts: None,
                panel_normals: None,
                panel_built: false,
            }
        }
    }

    const MAX_RAYS: usize = 16;

    const PROBE_ENTRY: &str = "
struct ProbeRay {
    origin: vec3<f32>,
    reach: f32,
    direction: vec3<f32>,
    _pad: f32,
}
struct ProbeAnswer {
    radiance: vec3<f32>,
    distance: f32,
    hit: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}
@group(2) @binding(0) var<storage, read> probe_rays: array<ProbeRay>;
@group(2) @binding(1) var<storage, read_write> probe_out: array<ProbeAnswer>;

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let idx = id.x;
    if idx >= arrayLength(&probe_rays) {
        return;
    }
    let ray = probe_rays[idx];
    let sample = ray_hit_radiance(ray.origin, normalize(ray.direction), ray.reach);
    probe_out[idx] = ProbeAnswer(
        sample.radiance,
        sample.distance,
        select(0u, 1u, sample.hit),
        0u, 0u, 0u,
    );
}
";

    fn panel_vertices() -> [[f32; 3]; 6] {
        [
            [-2.0, -2.0, 0.0],
            [2.0, -2.0, 0.0],
            [2.0, 2.0, 0.0],
            [-2.0, -2.0, 0.0],
            [2.0, 2.0, 0.0],
            [-2.0, 2.0, 0.0],
        ]
    }

    fn panel_size() -> wgpu::BlasTriangleGeometrySizeDescriptor {
        wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: 6,
            index_format: None,
            index_count: None,
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        }
    }

    impl SceneContribution for RadianceProbe {
        fn passes(&self) -> ContributionPasses {
            ContributionPasses {
                upload: true,
                compute: false,
            }
        }

        fn requests_ray_hit_radiance(&self) -> bool {
            true
        }

        fn supports_candidate_preparation(&self) -> bool {
            true
        }

        fn effect_graph(&self) -> EffectGraph {
            let bytes = (MAX_RAYS * size_of::<ProbeAnswer>()) as u64;
            EffectGraph {
                resources: vec![(
                    ResourceDescriptor::Buffer {
                        bytes,
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                    },
                    ResourceScope::Persistent {
                        owner: 981,
                        epoch: 1,
                        initialized: false,
                    },
                )],
                after_opaque: vec![AfterOpaquePass {
                    name: "ray hit radiance test probe".into(),
                    kind: AfterOpaqueKind::Compute,
                    cadence: EffectCadence::EveryFrame,
                    depth: false,
                    write_depth: false,
                    refraction: false,
                    images: AfterOpaqueImages::None,
                    accesses: vec![EffectAccess {
                        resource: 0,
                        range: 0..bytes,
                        kind: AccessKind::StorageWrite,
                        history: None,
                        view: None,
                    }],
                }],
                ..EffectGraph::default()
            }
        }

        fn prepare_candidate(
            &self,
            surface: &SceneSurface<'_>,
        ) -> Result<ContributionCandidate, FrameError> {
            let mut staged = Self::new(Arc::clone(&self.shared));
            let (ray_buf, readback) = staged.build_resources(surface);
            let shared = Arc::clone(&self.shared);
            Ok(ContributionCandidate::new(
                self.passes(),
                self.effect_graph(),
                move |owner: &mut Self| {
                    owner.env = staged.env;
                    owner.hit = staged.hit;
                    owner.pipeline = staged.pipeline;
                    owner.io_group = staged.io_group;
                    owner.out_buf = staged.out_buf;
                    owner.readback = staged.readback;
                    owner.panel_blas = staged.panel_blas;
                    owner.panel_verts = staged.panel_verts;
                    owner.panel_normals = staged.panel_normals;
                    owner.panel_built = staged.panel_built;
                    let mut guard = shared.lock().unwrap();
                    guard.ray_buf = Some(ray_buf);
                    guard.readback = Some(readback);
                },
            ))
        }

        fn rebuild(
            &mut self,
            surface: &SceneSurface<'_>,
        ) -> Result<(), FrameError> {
            let (ray_buf, readback) = self.build_resources(surface);
            let mut guard = self.shared.lock().unwrap();
            guard.ray_buf = Some(ray_buf);
            guard.readback = Some(readback);
            Ok(())
        }

        fn encode_upload(
            &mut self,
            encoder: &mut wgpu::CommandEncoder,
            _frame: &ContributionFrame,
        ) {
            if !self.panel_built
                && let (Some(blas), Some(verts)) = (&self.panel_blas, &self.panel_verts)
            {
                let size = panel_size();
                let entry = wgpu::BlasBuildEntry {
                    blas,
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                        wgpu::BlasTriangleGeometry {
                            size: &size,
                            vertex_buffer: verts,
                            first_vertex: 0,
                            vertex_stride: 12,
                            index_buffer: None,
                            first_index: None,
                            transform_buffer: None,
                            transform_buffer_offset: None,
                        },
                    ]),
                };
                encoder.build_acceleration_structures([&entry], []);
                self.panel_built = true;
            }
        }

        fn ray_instances(&self, instances: &mut RayInstances<'_>) {
            let shared = self.shared.lock().unwrap();
            if let Some(blas) = &self.panel_blas {
                let transform = [1.0, 0.0, 0.0, 30.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
                instances.offer_reflected(
                    blas,
                    [transform; 2],
                    shared.panel_mask,
                    Some(shared.panel_color),
                    self.panel_normals.as_ref(),
                );
            }
        }

        fn encode_after_opaque(
            &mut self,
            _index: usize,
            pass: &mut wgpu::ComputePass<'_>,
            frame: &ContributionFrame,
        ) {
            let env_group = self
                .env
                .as_ref()
                .unwrap()
                .group(frame.exposure_side)
                .expect("env group");
            let hit_group = self.hit.as_ref().unwrap().group().expect("hit group");
            pass.set_pipeline(self.pipeline.as_ref().unwrap());
            pass.set_bind_group(0, env_group, &[]);
            pass.set_bind_group(1, &hit_group, &[]);
            pass.set_bind_group(2, self.io_group.as_ref().unwrap(), &[]);
            pass.dispatch_workgroups(u32::try_from(MAX_RAYS).expect("MAX_RAYS fits u32"), 1, 1);
        }

        fn encode_after_opaque_readback(
            &mut self,
            _index: usize,
            encoder: &mut wgpu::CommandEncoder,
        ) {
            if let (Some(out), Some(rb)) = (&self.out_buf, &self.readback) {
                encoder.copy_buffer_to_buffer(out, 0, rb, 0, rb.size());
            }
        }
    }

    impl RadianceProbe {
        fn build_resources(&mut self, surface: &SceneSurface<'_>) -> (wgpu::Buffer, wgpu::Buffer) {
            let env = surface
                .environment_products_with_cloud()
                .expect("physical atmosphere required");
            let hit = surface
                .ray_hit_radiance()
                .expect("ray hit radiance must be admitted");
            let io_layout = surface
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("radiance probe io layout"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: true },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: false },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                    ],
                })
                .into_raw();
            let pipeline_layout =
                surface
                    .device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("radiance probe pipeline layout"),
                        bind_group_layouts: &[
                            Some(&env.layout),
                            Some(&hit.layout),
                            Some(&io_layout),
                        ],
                        immediate_size: 0,
                    });
            let source = format!(
                "{}\n{}\n{}\n{}",
                HitRadianceProducts::SHADER_ENABLE,
                env.shader_source,
                hit.shader_source(1),
                PROBE_ENTRY,
            );
            let module = surface
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("radiance probe shader"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
            let pipeline = surface.device.compute(&wgpu::ComputePipelineDescriptor {
                label: Some("radiance probe"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
            let ray_buf = surface.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("probe rays"),
                size: (MAX_RAYS * size_of::<ProbeRay>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let out_buf = surface.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("probe answers"),
                size: (MAX_RAYS * size_of::<ProbeAnswer>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let readback = surface.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("probe readback"),
                size: (MAX_RAYS * size_of::<ProbeAnswer>()) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let io_group = surface
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("probe io"),
                    layout: &io_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: ray_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: out_buf.as_entire_binding(),
                        },
                    ],
                });
            let verts = panel_vertices();
            let panel_verts =
                surface
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("contributed panel verts"),
                        contents: bytemuck::cast_slice(&verts),
                        usage: wgpu::BufferUsages::BLAS_INPUT,
                    });
            let panel_blas = surface.device.create_blas(
                &wgpu::CreateBlasDescriptor {
                    label: Some("contributed panel blas"),
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                },
                wgpu::BlasGeometrySizeDescriptors::Triangles {
                    descriptors: vec![panel_size()],
                },
            );
            let panel_normals = RayNormals::from_triangles(&verts, &[0, 1, 2, 3, 4, 5]);
            self.env = Some(env);
            self.hit = Some(hit);
            self.pipeline = Some(pipeline);
            self.io_group = Some(io_group);
            self.out_buf = Some(out_buf.clone());
            self.readback = Some(readback);
            self.panel_blas = Some(panel_blas);
            self.panel_verts = Some(panel_verts);
            self.panel_normals = Some(panel_normals);
            self.panel_built = false;
            (ray_buf, out_buf)
        }
    }

    fn box_mesh(center: [f32; 3], half: [f32; 3]) -> SyntheticMesh {
        let [cx, cy, cz] = center;
        let [hx, hy, hz] = half;
        let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
            (
                [
                    [cx - hx, cy - hy, cz + hz],
                    [cx + hx, cy - hy, cz + hz],
                    [cx + hx, cy + hy, cz + hz],
                    [cx - hx, cy + hy, cz + hz],
                ],
                [0.0, 0.0, 1.0],
            ),
            (
                [
                    [cx + hx, cy - hy, cz - hz],
                    [cx - hx, cy - hy, cz - hz],
                    [cx - hx, cy + hy, cz - hz],
                    [cx + hx, cy + hy, cz - hz],
                ],
                [0.0, 0.0, -1.0],
            ),
            (
                [
                    [cx - hx, cy + hy, cz + hz],
                    [cx + hx, cy + hy, cz + hz],
                    [cx + hx, cy + hy, cz - hz],
                    [cx - hx, cy + hy, cz - hz],
                ],
                [0.0, 1.0, 0.0],
            ),
            (
                [
                    [cx - hx, cy - hy, cz - hz],
                    [cx + hx, cy - hy, cz - hz],
                    [cx + hx, cy - hy, cz + hz],
                    [cx - hx, cy - hy, cz + hz],
                ],
                [0.0, -1.0, 0.0],
            ),
            (
                [
                    [cx + hx, cy - hy, cz + hz],
                    [cx + hx, cy - hy, cz - hz],
                    [cx + hx, cy + hy, cz - hz],
                    [cx + hx, cy + hy, cz + hz],
                ],
                [1.0, 0.0, 0.0],
            ),
            (
                [
                    [cx - hx, cy - hy, cz - hz],
                    [cx - hx, cy - hy, cz + hz],
                    [cx - hx, cy + hy, cz + hz],
                    [cx - hx, cy + hy, cz - hz],
                ],
                [-1.0, 0.0, 0.0],
            ),
        ];
        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);
        for (corners, normal) in faces {
            let base = u32::try_from(vertices.len()).expect("box vertex count fits u32");
            for pos in corners {
                vertices.push(SyntheticVertex {
                    position: pos,
                    normal,
                    uv: [0.0, 0.0],
                    tangent: [1.0, 0.0, 0.0, 1.0],
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        SyntheticMesh { vertices, indices }
    }

    let Some(gpu) = ray_test::gate("ray hit radiance") else {
        return;
    };
    let (device, queue, caps) = ray_test::device(&gpu, "ray-query", 1);
    let max_binding = device.limits().max_storage_buffer_binding_size;

    let panel_mesh = box_mesh([0.0, 0.0, 0.0], [2.0, 2.0, 0.1]);
    let wall_mesh = box_mesh([0.0, 0.0, 0.0], [6.0, 6.0, 0.5]);
    let mover_mesh = box_mesh([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    let edit_v1 = box_mesh([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    let edit_v2 = box_mesh([5.0, 0.0, 0.0], [1.0, 1.0, 1.0]);

    let added_mesh = mover_mesh.clone();

    let rows_reader = MeshRows::from_geometry(&[
        MeshRowGeometry::new(panel_mesh.clone(), max_binding).unwrap(),
        MeshRowGeometry::new(wall_mesh.clone(), max_binding).unwrap(),
        MeshRowGeometry::new(mover_mesh.clone(), max_binding).unwrap(),
        MeshRowGeometry::new(edit_v1.clone(), max_binding).unwrap(),
    ])
    .with_spare_meshes(1);
    rows_reader
        .declare_base_colours(vec![false, false, false, false])
        .unwrap();

    let mut scene = SyntheticScene::grid(4).expect("scene");
    for inst in &mut scene.instances {
        inst.current = glam::Mat4::IDENTITY.to_cols_array_2d();
        inst.previous = glam::Mat4::IDENTITY.to_cols_array_2d();
    }
    let mut red = scene.materials[0];
    red.base_rgba = [0.85, 0.08, 0.08, 1.0];
    let mut grey = scene.materials[0];
    grey.base_rgba = [0.5, 0.5, 0.5, 1.0];
    let mut green = scene.materials[0];
    green.base_rgba = [0.1, 0.8, 0.1, 1.0];
    let mut blue = scene.materials[0];
    blue.base_rgba = [0.1, 0.2, 0.9, 1.0];
    scene.materials = vec![red, grey, green, blue];
    scene.meshes = Some(Arc::new(SyntheticMeshes {
        meshes: vec![panel_mesh, wall_mesh, mover_mesh, edit_v1],
        slots: vec![
            SyntheticMeshChoice::Mesh(0),
            SyntheticMeshChoice::Mesh(1),
            SyntheticMeshChoice::Mesh(2),
            SyntheticMeshChoice::Mesh(3),
        ],
        updates: Some(rows_reader.clone()),
    }));

    let sun_up = glam::Vec3::new(0.0, 0.6, 0.8).normalize().to_array();
    let sun_below = glam::Vec3::new(0.0, -0.3, 0.95).normalize().to_array();
    let atmo_up = AtmosphereFrame::new(sun_up, 80_000.0, [1.0; 3], 40.0, 1).expect("day");
    let atmo_below = AtmosphereFrame::new(sun_below, 80_000.0, [1.0; 3], 40.0, 1).expect("night");

    let extent = [32, 32];
    let surface = SurfaceProfile {
        format: wgpu::TextureFormat::Rgba8Unorm,
        extent,
    };
    let output_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("radiance test output"),
        size: wgpu::Extent3d {
            width: extent[0],
            height: extent[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: surface.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output_view = output_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let source = Source {
        instances: vec![
            ([0.0, 0.0, 0.0], 0),       // red panel
            ([0.0, -200.0, 0.0], 1),    // wall out of the way
            ([-10.0, 0.0, 0.0], 2),     // mover
            ([0.0, 20.0, 0.0], 3),      // editable mesh
        ],
        lights: Vec::new(),
        view: SyntheticView::perspective(
            [0.0, 2.0, 12.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            50.0_f32.to_radians(),
            1.0,
            0.1,
            500.0,
        )
        .unwrap(),
        lighting: FrameLighting::Atmosphere(atmo_up),
    };
    let mut cloud_scene = scene.clone();
    cloud_scene.sun_optical_depth = Some(
        SunOpticalDepth::new([2, 2], &[4.0; 4], 10.0, [-100.0, -100.0, 100.0, 100.0], 0.1, 1)
            .expect("cloud optical depth"),
    );

    let mut host = pollster::block_on(FrameHost::new(
        &caps,
        &queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(surface),
        },
        SteppingWorld { tick: 0 },
        Live {
            base: source,
            glow: None,
            placed: None,
        },
        scene,
        1.0,
    ))
    .expect("host");

    let shared = Arc::new(Mutex::new(SharedProbe {
        panel_mask: RAY_MASK_CAST_SHADOW | RAY_MASK_OCCLUDE_AMBIENT | RAY_MASK_REFLECTED,
        panel_color: [0.2, 0.9, 0.2],
        ray_buf: None,
        readback: None,
    }));

    host.attach_scene_contribution(Box::new(RadianceProbe::new(Arc::clone(&shared))))
        .expect("attach probe");
    host.finish_preparation();
    assert!(host.hit_radiance_selection().enabled);

    let mut frame_ms = 0u64;
    let mut trace = |host: &mut FrameHost<SteppingWorld, Live>,
                     rays: &[ProbeRay]|
     -> Vec<ProbeAnswer> {
            let mut padded = vec![
                ProbeRay {
                    origin: [0.0, 1000.0, 0.0],
                    reach: 1.0,
                    direction: [0.0, 1.0, 0.0],
                    _pad: 0.0,
                };
                MAX_RAYS
            ];
            padded[..rays.len()].copy_from_slice(rays);
            let (ray_buf, out_buf) = {
                let guard = shared.lock().unwrap();
                (
                    guard.ray_buf.as_ref().unwrap().clone(),
                    guard.readback.as_ref().unwrap().clone(),
                )
            };
            queue.write_buffer(&ray_buf, 0, bytemuck::cast_slice(&padded));
            frame_ms += 17;
            assert!(
                host.drive(
                    Duration::from_millis(frame_ms),
                    Some(&SurfaceOutput {
                        view: &output_view,
                        extent,
                    }),
                )
                .expect("drive")
                .submitted
            );
            let data = thrum_test_support::readback::buffer(&device, &queue, &out_buf, ..);
            bytemuck::cast_slice::<u8, ProbeAnswer>(&data)[..rays.len()].to_vec()
        };

    // 1. Hit at panel's distance, miss with no light, and red channel largest in Sun.
    let rays_1 = [
        ProbeRay {
            origin: [0.0, 0.0, 5.1],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
        ProbeRay {
            origin: [10.0, 0.0, 5.1],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
        ProbeRay {
            origin: [30.0, 0.0, 5.0],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
    ];
    let lit = trace(&mut host, &rays_1);
    assert_eq!(lit[0].hit, 1, "panel ray must hit");
    assert!(
        (lit[0].distance - 5.0).abs() < 0.02,
        "expected distance ~5.0, got {}",
        lit[0].distance
    );
    assert!(
        lit[0].radiance[0] > lit[0].radiance[1] && lit[0].radiance[0] > lit[0].radiance[2],
        "red panel in Sun must have R largest: {:?}",
        lit[0].radiance
    );
    assert!(lit[0].radiance[0] > 0.0, "positive radiance");
    assert_eq!(lit[1].hit, 0, "clear ray must miss");
    assert_eq!(lit[1].radiance, [0.0, 0.0, 0.0], "miss returns no light");
    assert_eq!(lit[2].hit, 1, "contributed panel with reflected bit must hit");
    assert!(
        lit[2].radiance[1] > lit[2].radiance[0] && lit[2].radiance[1] > lit[2].radiance[2],
        "green contributed panel must have G largest: {:?}",
        lit[2].radiance
    );

    // 2. Shadow wall between red panel and Sun: less light than lit, more than zero.
    host.continuous_source_mut().instances[1] = ([0.0, 6.0, 8.0], 1);
    drop(trace(&mut host, &rays_1[..1]));
    let shadowed = trace(&mut host, &rays_1[..1]);
    assert_eq!(shadowed[0].hit, 1);
    let lit_lum: f32 = lit[0].radiance.iter().sum();
    let shad_lum: f32 = shadowed[0].radiance.iter().sum();
    assert!(
        shad_lum > 0.0 && shad_lum < lit_lum * 0.6,
        "shadowed panel must be dimmer than sunlit ({shad_lum} vs {lit_lum}) and > 0"
    );

    // 3. Sun below horizon: returns sky light alone (unaffected by wall).
    host.continuous_source_mut().lighting = FrameLighting::Atmosphere(atmo_below);
    let below_walled = trace(&mut host, &rays_1[..1]);
    host.continuous_source_mut().instances[1] = ([0.0, -200.0, 0.0], 1);
    drop(trace(&mut host, &rays_1[..1]));
    let below_open = trace(&mut host, &rays_1[..1]);
    assert_eq!(below_walled[0].hit, 1);
    assert_eq!(below_open[0].hit, 1);
    let bw_lum: f32 = below_walled[0].radiance.iter().sum();
    let bo_lum: f32 = below_open[0].radiance.iter().sum();
    assert!(
        bw_lum > 0.0 && (bw_lum - bo_lum).abs() <= bw_lum * 0.02 + 1e-6,
        "below horizon returns sky light alone: walled={bw_lum}, open={bo_lum}"
    );

    // 4. Moving entity: hit at the pose the frame draws, miss at old pose.
    host.continuous_source_mut().lighting = FrameLighting::Atmosphere(atmo_up);
    host.continuous_source_mut().instances[2] = ([-2.0, 0.0, 0.0], 2);
    drop(trace(&mut host, &rays_1[..1]));
    let mover_rays = [
        ProbeRay {
            origin: [-2.0, 0.0, 5.0],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
        ProbeRay {
            origin: [-10.0, 0.0, 5.0],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
    ];
    let mover_ans = trace(&mut host, &mover_rays);
    assert_eq!(mover_ans[0].hit, 1, "mover hit at current pose");
    assert_eq!(mover_ans[1].hit, 0, "mover missed at previous pose");

    // 5. Edited mesh row: hit where new triangles are in switch frame, miss where old were.
    let edit_rays = [
        ProbeRay {
            origin: [0.0, 20.0, 5.0],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
        ProbeRay {
            origin: [5.0, 20.0, 5.0],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
    ];
    let before_edit = trace(&mut host, &edit_rays);
    assert_eq!(before_edit[0].hit, 1, "before edit: hit old mesh");
    assert_eq!(before_edit[1].hit, 0, "before edit: miss new mesh");

    rows_reader
        .prepare(
            1,
            vec![(3, MeshRowGeometry::new(edit_v2, max_binding).unwrap())],
        )
        .expect("prepare row edit");
    for _ in 0..8 {
        if rows_reader.status(1) == Some(MeshRowStatus::Ready) {
            break;
        }
        drop(trace(&mut host, &edit_rays));
    }
    assert_eq!(rows_reader.status(1), Some(MeshRowStatus::Ready));
    assert!(rows_reader.offer(1), "offer switch");
    host.continuous_source_mut().instances[3] = ([0.0, 20.0, 0.0], 0);
    let after_edit = trace(&mut host, &edit_rays);
    assert_eq!(after_edit[0].hit, 0, "switch frame: old triangles miss");
    assert_eq!(after_edit[1].hit, 1, "switch frame: new triangles hit");
    assert!(
        after_edit[1].radiance[0] > after_edit[1].radiance[2],
        "switch frame: new colour (red) reflected: {:?}",
        after_edit[1].radiance
    );

    //    A mesh added now, in a row this picture places itself, with a material
    //    changed now: the same frame's rays hit it and see its glow.
    let index = rows_reader
        .add(MeshRowGeometry::new(added_mesh, max_binding).unwrap())
        .expect("spare place");
    let placed = RenderRow::new(2, 9, 2, [50.0, 20.0, 0.0], 1).with_mesh(index);
    let glow_rays = [
        ProbeRay {
            origin: [50.0, 20.0, 5.0],
            reach: 100.0,
            direction: [0.0, 0.0, -1.0],
            _pad: 0.0,
        },
        mover_rays[0],
    ];
    // The panel stands behind the mover, so a hit has to be at its front face.
    let mover_stands = |answer: &ProbeAnswer| (answer.distance - 4.0).abs() < 0.02;
    host.continuous_source_mut().placed = Some(placed);
    let glows = [2_000.0, 4_000.0].map(|glow| {
        host.continuous_source_mut().glow = Some(glow);
        let answers = trace(&mut host, &glow_rays);
        assert_eq!(answers[0].hit, 1, "glow {glow}");
        assert!(!mover_stands(&answers[1]), "the placed row covers its slot");
        answers[0].radiance
    });
    let ratio = glows[1][2] / glows[0][2];
    assert!((ratio - 2.0).abs() < 0.05, "emission at a hit: {glows:?}");
    assert!(glows[0][2] > 5.0 * glows[0][0], "only the glow: {glows:?}");
    // The next picture lets the row go back to where the tick has it.
    host.continuous_source_mut().placed = None;
    let released = trace(&mut host, &glow_rays);
    assert_eq!(released[0].hit, 0);
    assert!(mover_stands(&released[1]));

    // 6. Instance that clears reflected bit is not hit.
    shared.lock().unwrap().panel_mask = RAY_MASK_CAST_SHADOW | RAY_MASK_OCCLUDE_AMBIENT;
    let cleared = trace(&mut host, &rays_1[2..3]);
    assert_eq!(
        cleared[0].hit, 0,
        "instance with reflected bit cleared must not be hit"
    );

    // 7. Cloud-enabled scene: the documented environment_products_with_cloud() +
    //    ray_hit_radiance() pattern compiles and attenuates direct sunlight via cloud_factor.
    let cloud_source = Source {
        instances: vec![
            ([0.0, 0.0, 0.0], 0),
            ([0.0, -200.0, 0.0], 1),
            ([-10.0, 0.0, 0.0], 2),
            ([0.0, 20.0, 0.0], 3),
        ],
        lights: Vec::new(),
        view: SyntheticView::perspective(
            [0.0, 2.0, 12.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            50.0_f32.to_radians(),
            1.0,
            0.1,
            500.0,
        )
        .unwrap(),
        lighting: FrameLighting::Atmosphere(atmo_up),
    };
    let mut host_cloud = pollster::block_on(FrameHost::new(
        &caps,
        &queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(surface),
        },
        SteppingWorld { tick: 0 },
        cloud_source,
        cloud_scene,
        1.0,
    ))
    .expect("cloud host");
    let shared_cloud = Arc::new(Mutex::new(SharedProbe {
        panel_mask: RAY_MASK_CAST_SHADOW | RAY_MASK_OCCLUDE_AMBIENT | RAY_MASK_REFLECTED,
        panel_color: [0.2, 0.9, 0.2],
        ray_buf: None,
        readback: None,
    }));
    host_cloud
        .attach_scene_contribution(Box::new(RadianceProbe::new(Arc::clone(&shared_cloud))))
        .expect("attach cloud probe");
    host_cloud.finish_preparation();
    assert!(
        host_cloud.hit_radiance_selection().enabled,
        "cloud-enabled scene must admit ray hit radiance without PreparationFailed: {:?}",
        host_cloud.hit_radiance_selection()
    );
    let mut padded_cloud = vec![
        ProbeRay {
            origin: [0.0, 1000.0, 0.0],
            reach: 1.0,
            direction: [0.0, 1.0, 0.0],
            _pad: 0.0,
        };
        MAX_RAYS
    ];
    padded_cloud[0] = rays_1[0];
    let (cloud_ray_buf, cloud_out_buf) = {
        let guard = shared_cloud.lock().unwrap();
        (
            guard.ray_buf.as_ref().unwrap().clone(),
            guard.readback.as_ref().unwrap().clone(),
        )
    };
    queue.write_buffer(&cloud_ray_buf, 0, bytemuck::cast_slice(&padded_cloud));
    frame_ms += 17;
    assert!(
        host_cloud
            .drive(
                Duration::from_millis(frame_ms),
                Some(&SurfaceOutput {
                    view: &output_view,
                    extent,
                }),
            )
            .expect("drive cloud host")
            .submitted
    );
    let cloud_data = thrum_test_support::readback::buffer(&device, &queue, &cloud_out_buf, ..);
    let cloud_hit = bytemuck::cast_slice::<u8, ProbeAnswer>(&cloud_data)[0];
    assert_eq!(cloud_hit.hit, 1, "cloud scene must hit red panel");
    let cloud_lum: f32 = cloud_hit.radiance.iter().sum();
    assert!(
        cloud_lum > 0.0 && cloud_lum < lit_lum * 0.6,
        "cloud optical depth 4.0 must attenuate sunlit panel ({cloud_lum} vs clear {lit_lum}) while keeping sky diffuse > 0"
    );
}
}
