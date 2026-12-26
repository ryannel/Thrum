//! One preparation transaction for the primary scene's resources and pipelines.

use super::forward::CameraDraw;
use super::lamp_shadows::LampShadows;
use super::live_materials::LiveMaterials;
use super::mesh_route::drawn_mesh;
use super::upload::Tables;
use super::{
    AirShadowPrepared, ArenaLimits, BucketRoute, CasterBox, CasterCulling, CasterInputs,
    ClusterCompute, ClusterTable, ContributionPasses, CullMode, CullingSelection, DEPTH_FORMAT,
    DeviceCapabilities, ExposureResolve, FrameLighting, InstanceUpload, MOTION_FORMAT,
    MeshSelection, NativeWitness, PackedInstances, PreparedSynthetic, REACTIVE_FORMAT,
    RayStructureSelection, RenderError, RetainedRayMeshes, SCENE_FORMAT, SYNTHETIC_REVISION,
    SdrToneStage, ShadowPrepared, ShadowSelection, StarPrepared, SunShadowMethod, SurfaceParts,
    SyntheticScene, TextureClasses, TransformHistory, VIEW_BYTES, VIEW_SLOTS, abi, admit_meshes,
    camera_culling, checked_display_gain, cluster, draw_witness_usage, forward, history_gpu,
    mesh_arena, mesh_rows, native_witness, pack_frame_lighting, packed_light_direction, raytrace,
    scene_source, storage_buffer, taau, temporal,
};
use crate::abi::AbiError;
use crate::atmosphere::{AtmospherePrepared, CloudPrepared, ground_band};
use crate::binding;
use crate::capabilities::{GlobalIlluminationFallback, LampShadowMethod, RayProvider};
use crate::light::{DIRECTIONAL_BYTES, ENVIRONMENT_BYTES};
use crate::pass_key::PipelineRole;
use crate::records::{CloudField, ClusterHead, LocalSource};
use std::sync::Arc;

impl PreparedSynthetic {
    pub(super) async fn prepare_with_meshes(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        scene: &SyntheticScene,
        lighting: FrameLighting,
        exposure: f32,
        internal: Option<MeshSelection>,
        mut retained_ray_meshes: Option<RetainedRayMeshes>,
    ) -> Result<Self, RenderError> {
        capabilities.recipe().map_err(RenderError::Recipe)?;
        let mut admission = scene.ray_admission(capabilities);
        loop {
            match Box::pin(Self::prepare_admitted(
                capabilities,
                queue,
                scene,
                lighting,
                exposure,
                internal.clone(),
                retained_ray_meshes.take(),
                admission,
            ))
            .await
            {
                Err(error @ (RenderError::RayPreparation | RenderError::Gpu(_)))
                    if admission == RayStructureSelection::Enabled =>
                {
                    capabilities.rays_failed(&error);
                    admission = RayStructureSelection::PreparationFailed;
                }
                result => return result,
            }
        }
    }

    /// Prepare the scene with the rays it is admitted to. One whose probes a shader would light is
    /// prepared without them where the device makes nothing of that shader.
    pub(super) async fn prepare_admitted(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        scene: &SyntheticScene,
        lighting: FrameLighting,
        exposure: f32,
        internal: Option<MeshSelection>,
        mut retained_ray_meshes: Option<RetainedRayMeshes>,
        admission: RayStructureSelection,
    ) -> Result<Self, RenderError> {
        let asks = matches!(
            scene.global_illumination,
            crate::capabilities::GlobalIlluminationRequest::Probes { .. }
        );
        let mut without_probes = false;
        loop {
            match Box::pin(Self::prepare_candidate(
                capabilities,
                queue,
                scene,
                lighting,
                exposure,
                internal.clone(),
                retained_ray_meshes.take(),
                admission,
                without_probes,
            ))
            .await
            {
                Err(RenderError::RayPreparation | RenderError::Gpu(_))
                    if asks && !without_probes && admission != RayStructureSelection::Enabled =>
                {
                    without_probes = true;
                }
                result => return result,
            }
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one finite pipeline preparation transaction keeps the layouts and validation together"
    )]
    pub(super) async fn prepare_candidate(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        scene: &SyntheticScene,
        lighting: FrameLighting,
        exposure: f32,
        internal: Option<MeshSelection>,
        retained_ray_meshes: Option<RetainedRayMeshes>,
        ray_structure_selection: RayStructureSelection,
        without_probes: bool,
    ) -> Result<Self, RenderError> {
        let culling_selection = CullingSelection::resolve(scene.camera_culling, capabilities);
        let camera_mode = culling_selection.resolved;
        let device = capabilities.device();
        // Admit the whole selection before GPU work.
        let (mut mesh_arena, admitted) = admit_meshes(
            scene,
            ArenaLimits::for_binding(device.limits().max_storage_buffer_binding_size),
        )?;
        let selection = internal.or(admitted);
        let meshes = selection.as_ref();
        let generation = capabilities.generation();
        let prepared_draws = crate::command_recording::prepares_draws(
            capabilities.recipe().map_err(RenderError::Recipe)?,
        );
        checked_display_gain(exposure)?;
        let (light_data, background, presentation_light_clamps) = pack_frame_lighting(lighting)?;
        // Prepare the declared shadow recipe even while the Sun is dark, so a
        // later live light change can use the same pipelines and target maps.
        let shadow_enabled = scene.sun_shadows;
        let view_volume =
            matches!(lighting, FrameLighting::Atmosphere(frame) if frame.view_volume());
        let atmosphere_lit = matches!(lighting, FrameLighting::Atmosphere(_));
        let shadow_selection = ShadowSelection::resolve(
            scene.sun_shadow_method,
            scene.lamp_shadows,
            ray_structure_selection,
        );
        let mut global_illumination = crate::capabilities::GlobalIlluminationSelection::resolve(
            scene.global_illumination,
            ray_structure_selection,
            if !atmosphere_lit {
                Some(GlobalIlluminationFallback::NoSky)
            } else if without_probes {
                Some(GlobalIlluminationFallback::NotMade)
            } else {
                None
            },
        )?;
        let mut reflections = crate::capabilities::ReflectionsSelection::resolve(scene.reflections);
        let probes_enabled = global_illumination.probes();
        let probe_structure = global_illumination.ray_provider == Some(RayProvider::Hardware);
        let hit_radiance_selection = crate::capabilities::HitRadianceSelection::resolve(
            scene.ray_hit_radiance || scene.view.traced_reflection() || probe_structure,
            ray_structure_selection,
        );
        let ambient_selection = crate::capabilities::AmbientOcclusionSelection::resolve(
            scene.ambient_occlusion,
            ray_structure_selection,
        )?;
        let camera_chain = crate::capabilities::CameraChainSelection::resolve(scene.camera_chain);
        camera_chain.validate_effects(scene.view.camera_effects())?;
        let trace_sun = shadow_enabled && shadow_selection.sun == SunShadowMethod::Traced;
        let trace_lights = trace_sun || shadow_selection.lamps == Some(LampShadowMethod::Traced);
        let traced_forward = trace_lights || ambient_selection.traced_radius().is_some();
        let ambient_enabled = ambient_selection.method.is_some();
        let soft_sun_enabled = trace_sun && scene.sun_penumbra;
        let gpu_clusters = (1..=cluster::GPU_MAX_SOURCES).contains(&scene.local_lights.len());
        let clusters = if gpu_clusters {
            ClusterTable::build_gpu(&scene.local_lights, &scene.view)?
        } else {
            ClusterTable::build(&scene.local_lights, &scene.view)?
        };
        let light_data = light_data.with_local_lights(clusters.active);
        let [local_light_bytes, cluster_head_bytes, cluster_index_bytes] = clusters.capacities();
        let dropped_light_references = clusters.dropped_references;
        let limits = capabilities.limits();
        if scene.sun_optical_depth.is_some() && !matches!(lighting, FrameLighting::Atmosphere(_)) {
            return Err(RenderError::InvalidLighting);
        }
        let receiver = scene
            .sun_path
            .and_then(crate::sun_path::SunPathProvider::active);
        let refraction = receiver.and_then(crate::sun_path::SunPathProvider::refraction);
        if refraction.is_some_and(|index| !index.is_finite() || index < 1.0) {
            return Err(RenderError::InvalidLighting);
        }
        let mut features = LightFeatures {
            atmosphere: atmosphere_lit,
            overlay: scene.sky_overlay,
            cloud: crate::shaders::CloudVariant::from_provider(scene.sun_optical_depth.as_ref()),
            sun_path: receiver.is_some(),
            wetness: scene.wetness.is_some(),
            trace_lights,
            ambient_enabled,
            soft_sun: soft_sun_enabled,
            lamp_shadows: shadow_selection.lamps,
            bounce: global_illumination.screen_bounce.then_some(
                ambient_selection.method
                    != Some(crate::capabilities::AmbientOcclusionMethod::ScreenSpace),
            ),
            probes: probes_enabled,
            reflections: reflections.screen(),
        };
        let (forward_weather, light_entries, mapped) = fit_lights(
            limits,
            shadow_enabled,
            atmosphere_lit && !view_volume,
            &mut features,
        )?;
        let bounce = features.bounce.is_some();
        if !bounce {
            global_illumination.give_way();
        }
        let reflections_enabled = features.reflections;
        if !reflections_enabled {
            reflections.method = None;
        }
        if light_entries
            .iter()
            .any(|entry| entry.binding >= limits.max_bindings_per_bind_group)
            || atmosphere_lit
                && limits.max_samplers_per_shader_stage
                    < 3 + u32::from(shadow_enabled)
                        + u32::from(receiver.is_some())
                        + u32::from(probes_enabled)
        {
            return Err(AbiError::DeviceLimits.into());
        }
        let sun_path = receiver
            .map(|provider| crate::sun_path::SunPathTarget::new(device, provider))
            .transpose()?;
        let wetness = scene
            .wetness
            .as_ref()
            .map(|field| crate::wetness::PreparedWetness::new(device, queue, field))
            .transpose()?;
        let cloud = scene
            .sun_optical_depth
            .as_ref()
            .map(|field| {
                CloudPrepared::new(
                    device,
                    queue,
                    field,
                    match lighting {
                        FrameLighting::Atmosphere(frame) => frame.simulation_time_seconds(),
                        _ => 0.0,
                    },
                )
            })
            .transpose()?;
        for (bytes, error) in [
            (local_light_bytes, RenderError::LocalLightBufferCapacity),
            (cluster_head_bytes, RenderError::ClusterHeadBufferCapacity),
            (cluster_index_bytes, RenderError::ClusterIndexBufferCapacity),
        ] {
            if bytes > limits.max_storage_buffer_binding_size {
                return Err(error);
            }
        }
        let classes = TextureClasses::defaults(limits)?;
        let (material_bytes, instance_bytes) =
            abi::table_bytes(scene.materials.len(), scene.instances.len(), limits)?;
        let material_count =
            u32::try_from(scene.materials.len()).map_err(|_| RenderError::MaterialTableCapacity)?;
        let instance_count =
            u32::try_from(scene.instances.len()).map_err(|_| RenderError::InstanceTableCapacity)?;
        if u64::from(instance_count) * history_gpu::ENTRY_BYTES
            > limits.max_storage_buffer_binding_size
        {
            return Err(RenderError::TransformHistoryCapacity);
        }
        let tables = Tables {
            materials: material_count,
            meshes: meshes.map_or(0, |_| {
                u32::try_from(mesh_arena.selected_count()).unwrap_or(u32::MAX)
            }),
        };
        let mut packed_instances = PackedInstances::new(&scene.instances, tables)?;
        let needs_structure = traced_forward
            || scene.ray_structure
            || scene.view.traced_geometry()
            || hit_radiance_selection.enabled;
        let ray_structure_selection = if needs_structure {
            ray_structure_selection
        } else if ray_structure_selection == RayStructureSelection::Enabled {
            RayStructureSelection::NotRequested
        } else {
            ray_structure_selection
        };
        let ray_structure = if ray_structure_selection == RayStructureSelection::Enabled {
            let structure = raytrace::prepare(
                capabilities,
                queue,
                &mut mesh_arena,
                instance_count,
                retained_ray_meshes,
                hit_radiance_selection.enabled,
            )
            .await;
            Some(structure.ok_or(RenderError::RayPreparation)?)
        } else {
            None
        };
        let ray_tree =
            (global_illumination.ray_provider == Some(RayProvider::Compute)).then(|| {
                mesh_arena.enable_ray_shapes();
                raytrace::SceneTree::new(device, instance_count)
            });
        // Separate locals keep the scopes in stack order even on an early return.
        let internal_scope = ray_structure
            .is_some()
            .then(|| device.push_error_scope(wgpu::ErrorFilter::Internal));
        let memory_scope = ray_structure
            .is_some()
            .then(|| device.push_error_scope(wgpu::ErrorFilter::OutOfMemory));
        let validation_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let live_materials = LiveMaterials::new(
            device,
            queue,
            &scene.materials,
            classes.clone(),
            scene.laid.is_some(),
        )?;
        let caster_boxes = meshes
            .map(|selection| {
                selection
                    .slots
                    .iter()
                    .zip(&scene.instances)
                    .map(|(&prepared, instance)| {
                        mesh_arena
                            .row(drawn_mesh(instance, prepared))
                            .map(CasterBox::from_mesh)
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or(RenderError::MissingMeshRow)
            })
            .transpose()?;
        packed_instances.set_cast_widths(caster_boxes.as_deref());
        let instance_buffer = storage_buffer(
            device,
            queue,
            "synthetic forward opaque",
            bytemuck::cast_slice(&packed_instances.rows),
            instance_bytes,
        );
        let instance_upload = InstanceUpload::new(
            instance_buffer,
            packed_instances,
            &scene.instances,
            tables,
            instance_count,
        );
        let view_alignment = limits.min_uniform_buffer_offset_alignment.max(1);
        let view_stride = u32::try_from(VIEW_BYTES)
            .expect("view record fits u32")
            .checked_add(view_alignment - 1)
            .map(|bytes| bytes / view_alignment * view_alignment)
            .filter(|stride| *stride <= u32::MAX / VIEW_SLOTS)
            .ok_or(RenderError::ViewBufferCapacity)?;
        let view_capacity = u64::from(view_stride) * u64::from(VIEW_SLOTS);
        if view_capacity > limits.max_buffer_size {
            return Err(RenderError::ViewBufferCapacity);
        }
        let view_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("synthetic ABI2 view"),
            size: view_capacity,
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::COPY_DST
                | draw_witness_usage(),
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &view_buffer,
            0,
            &scene.view.pack_view(&scene.view, exposure),
        );
        let view_entries = forward::view_entries(
            meshes.is_some(),
            camera_mode,
            shadow_enabled.then_some(if sun_path.is_some() {
                wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE
            } else {
                wgpu::ShaderStages::FRAGMENT
            }),
            !view_volume && matches!(lighting, FrameLighting::Atmosphere(_)),
        );
        let view_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("synthetic view and target aux"),
            entries: &view_entries,
        });
        let map_light_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("synthetic directional and clustered sources"),
            entries: &light_entries[..mapped],
        });
        let ambient = ambient_selection
            .traced_radius()
            .map(|radius| raytrace::ambient::Ambient::new(device, radius));
        let soft_sun = soft_sun_enabled.then(|| {
            raytrace::soft::SoftSun::new(device, ambient.as_ref().map(|ambient| &ambient.pipelines))
        });
        // The bounce reads the occlusion gather: at the occlusion's radius where
        // the scene gave one, and at the request's reach otherwise.
        let screen_occlusion = ambient_selection
            .screen_radius()
            .or_else(|| global_illumination.reach.filter(|_| bounce))
            .map(|radius| {
                super::screen_occlusion::ScreenOcclusion::new(
                    device,
                    radius,
                    super::screen_occlusion::Outputs {
                        contact: ambient_selection.screen_radius().is_some(),
                        bounce,
                    },
                )
            });
        let screen_reflection = reflections_enabled.then(|| {
            super::screen_reflection::ScreenReflection::new(
                super::screen_reflection::Pipelines::new(device, false),
            )
        });
        let extended_light_layout = light_entries.len() > mapped;
        let light_layout = if extended_light_layout {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("synthetic forward light effects"),
                entries: &light_entries,
            })
        } else {
            map_light_layout.clone()
        };
        let directional = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("synthetic directional source"),
            size: DIRECTIONAL_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&directional, 0, bytemuck::bytes_of(&light_data));
        let mut environment_usage = wgpu::BufferUsages::UNIFORM;
        if matches!(lighting, FrameLighting::Atmosphere(_)) {
            environment_usage |= wgpu::BufferUsages::STORAGE;
            #[cfg(all(test, feature = "creation-counters"))]
            {
                environment_usage |= wgpu::BufferUsages::COPY_SRC;
            }
        }
        // WebGPU initializes this buffer to zero. Only the atmosphere can write it.
        let environment_light = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("environment light"),
            size: ENVIRONMENT_BYTES,
            usage: environment_usage,
            mapped_at_creation: false,
        });
        let exposure_samples = ExposureResolve::allocate_samples(device);
        let mut atmosphere = match lighting {
            FrameLighting::Atmosphere(frame) if scene.sky_overlay => {
                Some(AtmospherePrepared::prepare(
                    device,
                    queue,
                    generation,
                    frame,
                    &scene.view,
                    &environment_light,
                    &exposure_samples,
                    scene.sky_overlay.then_some((&directional, cloud.as_ref())),
                ))
            }
            FrameLighting::Atmosphere(frame) => Some(AtmospherePrepared::new(
                device,
                queue,
                generation,
                frame,
                &scene.view,
                &environment_light,
                &exposure_samples,
            )),
            _ => None,
        };
        if scene.sky_overlay && atmosphere.is_none() {
            return Err(RenderError::GraphPassMismatch);
        }
        if let Some(air) = &mut atmosphere {
            air.prepare_view_volume(
                device,
                queue,
                &scene.view,
                shadow_enabled,
                scene.sun_optical_depth.as_ref().zip(cloud.as_ref()),
                &environment_light,
            );
            if prepared_draws {
                air.prepare_draws(device);
            }
        }
        let local_lights = storage_buffer(
            device,
            queue,
            "synthetic local lights",
            &clusters.lights,
            local_light_bytes,
        );
        let cluster_heads = storage_buffer(
            device,
            queue,
            "synthetic cluster heads",
            &clusters.heads,
            cluster_head_bytes,
        );
        let cluster_indices = storage_buffer(
            device,
            queue,
            "synthetic cluster indices",
            &clusters.indices,
            cluster_index_bytes,
        );
        let cluster_compute = gpu_clusters.then(|| {
            let bounds = storage_buffer(
                device,
                queue,
                "synthetic cluster source bounds",
                &clusters.bounds,
                u64::try_from(clusters.bounds.len()).expect("32 sources fit u64"),
            );
            ClusterCompute::new(device, bounds, &cluster_heads, &cluster_indices)
        });
        let light = forward::LightBindings {
            directional: &directional,
            environment_light: &environment_light,
            local: &local_lights,
            heads: &cluster_heads,
            indices: &cluster_indices,
            atmosphere: atmosphere.as_ref(),
            cloud: cloud.as_ref(),
            weather: forward_weather,
            wetness: wetness.as_ref(),
            sun_path: sun_path.as_ref(),
            aerial: None,
            probes: None,
            reflections: None,
        }
        .bind(
            device,
            &map_light_layout,
            &exposure_samples,
            None,
            None,
            None,
            None,
            None,
        );
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ABI2 material table and classes"),
            entries: &binding::scene_material_entries(),
        });
        if mesh_arena.buffers().is_none() {
            mesh_arena.upload(device, queue);
        }
        let cube_draw = mesh_arena
            .row(mesh_arena::MeshId::CUBE)
            .and_then(|row| {
                let base = row.draw_base_vertex().ok()?;
                Some((row.first_index..row.first_index + row.index_count, base))
            })
            .ok_or(RenderError::MissingMeshRow)?;
        let arena_buffers = mesh_arena
            .buffers()
            .ok_or(RenderError::MissingMeshBuffers)?;
        let instance_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ABI2 instance table"),
            entries: &[
                binding::storage(
                    0,
                    wgpu::ShaderStages::VERTEX,
                    true,
                    abi::INSTANCE_BYTES as u64,
                ),
                binding::storage(
                    1,
                    wgpu::ShaderStages::VERTEX,
                    true,
                    history_gpu::ENTRY_BYTES,
                ),
                binding::uniform(2, wgpu::ShaderStages::VERTEX, history_gpu::SERIAL_BYTES),
                binding::storage(
                    3,
                    wgpu::ShaderStages::VERTEX,
                    true,
                    mesh_arena::VERTEX_BYTES,
                ),
            ],
        });
        let history = TransformHistory::new(
            device,
            queue,
            instance_upload.buffer(),
            &arena_buffers.vertices,
            &instance_layout,
            instance_count,
        );
        let lamp_shadows = shadow_selection.lamps.map(|method| {
            let mut lamps = LampShadows::new(device, queue, method, &instance_layout);
            lamps.update(
                queue,
                (&scene.local_lights, &scene.carried),
                scene.view.eye(),
            );
            lamps
        });
        let shadow = if shadow_enabled {
            let direction = packed_light_direction(&light_data);
            Some(ShadowPrepared::new(
                device,
                queue,
                &scene.view,
                (&scene.instances, caster_boxes.as_deref()),
                direction,
                refraction,
                &instance_layout,
                shadow_selection.sun == SunShadowMethod::Maps || sun_path.is_some() || view_volume,
            )?)
        } else {
            None
        };
        #[cfg(all(feature = "creation-counters", target_os = "macos"))]
        let copy_heights = capabilities.observe_ray_preparation;
        #[cfg(not(all(feature = "creation-counters", target_os = "macos")))]
        let copy_heights = false;
        let air_shadow = shadow
            .as_ref()
            .filter(|_| atmosphere.is_some() && !view_volume)
            .map(|shadow| AirShadowPrepared::new(device, shadow, &directional, copy_heights));
        let views: Vec<wgpu::TextureView> = classes
            .arrays()
            .iter()
            .map(|array| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("typed default texture class"),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: array.class.format(),
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &array.class.default_texel(),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4),
                        rows_per_image: Some(1),
                    },
                    wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                );
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
            })
            .collect();
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let mut laid = scene
            .laid
            .clone()
            .map(|pictures| super::laid::Grains::new(device, pictures, views.clone()));
        if let Some(grains) = &mut laid {
            grains.follow(device, queue, live_materials.rows());
        }
        let materials = laid.as_ref().map_or_else(
            || {
                material_group(
                    device,
                    &material_layout,
                    live_materials.buffer(),
                    [&views[0], &views[1], &views[2], &views[3]],
                    &sampler,
                )
            },
            |grains| grains.group(device, &material_layout, live_materials.buffer()),
        );
        let row_materials = scene
            .meshes
            .as_ref()
            .and_then(|selection| selection.updates.as_ref())
            .and_then(|reader| {
                mesh_rows::material::RowMaterials::new(
                    device,
                    reader,
                    live_materials.buffer().clone(),
                    views,
                )
            });
        let bind_group_layouts: [Option<&wgpu::BindGroupLayout>; 4] = [
            Some(&view_layout),
            Some(&light_layout),
            Some(&material_layout),
            Some(&instance_layout),
        ];
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("synthetic ABI2"),
            bind_group_layouts: &bind_group_layouts,
            immediate_size: 0,
        });
        let depth_layout =
            (extended_light_layout && camera_mode == CullMode::Occlusion).then(|| {
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("synthetic depth prepass"),
                    bind_group_layouts: &[
                        Some(&view_layout),
                        Some(&map_light_layout),
                        Some(&material_layout),
                        Some(&instance_layout),
                    ],
                    immediate_size: 0,
                })
            });
        #[cfg(feature = "creation-counters")]
        let fail_traced_pipeline = traced_forward && capabilities.fail_traced_pipeline;
        #[cfg(not(feature = "creation-counters"))]
        let fail_traced_pipeline = false;
        let translucent = live_materials.translucent();
        let prepare_shader = |wetness| {
            scene_source::prepare(
                device,
                if let Some(volume) = atmosphere.as_ref().and_then(|air| air.view_volume.as_ref()) {
                    crate::shaders::AtmosphereVariant::ViewVolume(volume.grid())
                } else {
                    crate::shaders::AtmosphereVariant::new(
                        atmosphere.is_some(),
                        air_shadow.is_some(),
                    )
                },
                forward_weather,
                wetness,
                sun_path
                    .as_ref()
                    .map(crate::sun_path::SunPathTarget::source),
                scene_source::SunShadows::from(shadow.is_some()),
                shadow_selection,
                scene_source::MappedSunFilter::for_main_view(
                    capabilities.adapter().backend,
                    shadow.is_some(),
                ),
                (
                    soft_sun.is_some(),
                    ambient_selection.method,
                    bounce,
                    probes_enabled,
                    translucent,
                    reflections_enabled,
                    scene.laid.is_some(),
                ),
                fail_traced_pipeline,
                atmosphere.as_ref(),
            )
        };
        let (shader_source, shader, fragment_entry) = prepare_shader(
            scene
                .wetness
                .as_ref()
                .map(crate::wetness::WetnessProvider::source),
        );
        let (dry_shader_source, dry_shader) = if wetness.is_some() {
            let (source, module, _) = prepare_shader(None);
            (Some(source), Some(module))
        } else {
            (None, None)
        };
        let vertex_entry = camera_culling::vertex_entry(camera_mode);
        let opaque_targets = [
            Some(wgpu::ColorTargetState {
                format: SCENE_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: MOTION_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: REACTIVE_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
        ];
        let receiver_targets = [Some(wgpu::ColorTargetState {
            format: raytrace::ambient::RECEIVER_FORMAT,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let create_route_pipeline = |module: &crate::runtime::PipelineInput<wgpu::ShaderModule>,
                                     vertex_entry,
                                     primitive,
                                     draw| {
            let receiver = draw == CameraDraw::AmbientReceiver;
            device.render(&wgpu::RenderPipelineDescriptor {
                label: Some("prepared opaque synthetic role"),
                layout: Some(if draw == CameraDraw::Depth {
                    depth_layout.as_ref().unwrap_or(&layout)
                } else {
                    &layout
                }),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(super::laid::entry(vertex_entry, scene.laid.is_some())),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive,
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(!receiver),
                    depth_compare: Some(if receiver {
                        wgpu::CompareFunction::Equal
                    } else {
                        wgpu::CompareFunction::Greater
                    }),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                // The depth prepass shares the module, vertex entry, primitive
                // and depth state, so it rasterizes the same depth.
                fragment: (draw != CameraDraw::Depth).then_some(wgpu::FragmentState {
                    module,
                    entry_point: Some(if receiver {
                        raytrace::ambient::RECEIVER_ENTRY
                    } else {
                        super::laid::entry(fragment_entry, scene.laid.is_some())
                    }),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: if receiver {
                        &receiver_targets
                    } else {
                        &opaque_targets
                    },
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let create_pipeline = |cull_mode, draw| {
            let primitive = wgpu::PrimitiveState {
                cull_mode,
                ..Default::default()
            };
            let module = if draw == CameraDraw::Forward {
                &shader
            } else {
                dry_shader.as_ref().unwrap_or(&shader)
            };
            create_route_pipeline(module, vertex_entry, primitive, draw)
        };
        let mut bucket_route = meshes
            .map(|selection| {
                BucketRoute::new(
                    device,
                    queue,
                    selection,
                    &mesh_arena,
                    &instance_upload,
                    &scene.instances,
                    |primitive, draw| {
                        let module = if draw == CameraDraw::Forward {
                            &shader
                        } else {
                            dry_shader.as_ref().unwrap_or(&shader)
                        };
                        create_route_pipeline(module, "compacted_vertex", primitive, draw)
                    },
                    (camera_mode == CullMode::Occlusion, ambient.is_some()),
                )
            })
            .transpose()?;
        if let (Some(route), Some(module)) = (bucket_route.as_mut(), dry_shader.as_ref()) {
            route.prepare_dry(|primitive| {
                create_route_pipeline(module, "compacted_vertex", primitive, CameraDraw::Forward)
            });
        }
        let dry_pipelines = dry_shader.as_ref().map(|module| {
            [Some(wgpu::Face::Back), None].map(|cull_mode| {
                create_route_pipeline(
                    module,
                    vertex_entry,
                    wgpu::PrimitiveState {
                        cull_mode,
                        ..Default::default()
                    },
                    CameraDraw::Forward,
                )
            })
        });
        let visibility = camera_culling::prepare(
            device,
            queue,
            generation,
            camera_mode,
            (instance_count, instance_upload.active_count()),
            bucket_route.as_ref(),
            &mesh_arena,
        )?;
        let front_pipelines = || {
            let pipeline = create_pipeline(Some(wgpu::Face::Back), CameraDraw::Forward);
            let depth = (camera_mode == CullMode::Occlusion)
                .then(|| create_pipeline(Some(wgpu::Face::Back), CameraDraw::Depth));
            let ambient = ambient
                .as_ref()
                .map(|_| create_pipeline(Some(wgpu::Face::Back), CameraDraw::AmbientReceiver));
            (pipeline, depth, ambient)
        };
        let two_sided_pipelines = || {
            let pipeline = create_pipeline(None, CameraDraw::Forward);
            let depth = (camera_mode == CullMode::Occlusion)
                .then(|| create_pipeline(None, CameraDraw::Depth));
            let ambient = ambient
                .as_ref()
                .map(|_| create_pipeline(None, CameraDraw::AmbientReceiver));
            (pipeline, depth, ambient)
        };
        #[cfg(native_pinned_metal)]
        let (front, two_sided) =
            prepare_pipeline_pair(device, front_pipelines, two_sided_pipelines)?;
        #[cfg(not(native_pinned_metal))]
        let (front, two_sided) = (front_pipelines(), two_sided_pipelines());
        let (pipeline, depth_front, ambient_front) = front;
        let (pipeline_two_sided, depth_two_sided, ambient_two_sided) = two_sided;
        let depth_prepass = depth_front
            .zip(depth_two_sided)
            .map(|(front, two_sided)| [front, two_sided]);
        let ambient_receiver_pipelines = ambient_front
            .zip(ambient_two_sided)
            .map(|(front, two_sided)| [front, two_sided]);
        let shadow_members = shadow
            .as_ref()
            .and_then(ShadowPrepared::member_layout)
            .zip(bucket_route.as_ref())
            .map(|(layout, route)| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("synthetic Sun caster members"),
                    layout,
                    entries: &[route.members_entry(0)],
                })
            });
        // Direct draws every admitted caster in every Sun pass: the oracle.
        let caster_culling = match (&shadow, &bucket_route, &visibility) {
            (Some(shadow), Some(route), Some(_)) => {
                let layout = shadow
                    .member_layout()
                    .ok_or(RenderError::GraphPassMismatch)?;
                let mut culling = CasterCulling::new(
                    device,
                    queue,
                    &camera_culling::mesh_records(&mesh_arena)?,
                    route.shape()?,
                    &CasterInputs {
                        instances: instance_upload.buffer(),
                        serials: history.serial_buffer(),
                        members: route.member_inputs(),
                        views: shadow.caster_views(),
                    },
                );
                culling.set_member_counts(route.counts());
                let groups = culling
                    .lists()
                    .map(|(list, _)| {
                        device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("synthetic Sun culled casters"),
                            layout,
                            entries: &[wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: list,
                                    offset: 0,
                                    size: wgpu::BufferSize::new(culling.segment_bytes()),
                                }),
                            }],
                        })
                    })
                    .collect();
                Some((culling, groups))
            }
            _ => None,
        };
        let exposure_resolve = if scene.sky_overlay {
            ExposureResolve::prepare(
                device,
                &directional,
                &environment_light,
                history.serial_buffer(),
                exposure_samples,
                (cloud.as_ref(), atmosphere.as_ref()),
            )
        } else {
            ExposureResolve::new(
                device,
                &directional,
                &environment_light,
                history.serial_buffer(),
                exposure_samples,
                cloud.as_ref().zip(atmosphere.as_ref()),
            )
        };
        exposure_resolve.update(
            queue,
            scene.view.exposure_policy(exposure, atmosphere.is_some()),
        );
        let prepare_display = || {
            SdrToneStage::new(
                device,
                PipelineRole::Display.pipeline_key(generation, SYNTHETIC_REVISION),
                scene.lens,
                camera_chain.bloom,
            )
            .with_prepared_draws(prepared_draws)
        };
        let prepare_temporal = || {
            let temporal = temporal::TemporalInputs::new(device);
            let taau = scene.view.reconstruction().then(|| {
                taau::Taau::new(device, scene.view.reconstruction_reference(), view_volume)
            });
            (temporal, taau)
        };
        #[cfg(native_pinned_metal)]
        let (display, (temporal, taau)) =
            prepare_pipeline_pair(device, prepare_display, prepare_temporal)?;
        #[cfg(not(native_pinned_metal))]
        let (display, (temporal, taau)) = (prepare_display(), prepare_temporal());
        let stars = if atmosphere.is_some() {
            scene
                .star_catalogue
                .map(|records| {
                    StarPrepared::new(
                        device,
                        records,
                        limits.max_storage_buffer_binding_size,
                        &light_data,
                        view_volume,
                    )
                })
                .transpose()?
        } else {
            None
        };
        let hit_radiance = if ray_tree.is_some() {
            Some(RayProvider::Compute)
        } else {
            (hit_radiance_selection.enabled && ray_structure.is_some())
                .then_some(RayProvider::Hardware)
        }
        .map(|provider| raytrace::HitRadianceState::new(device, queue, provider, cloud.is_some()));
        let traced_view = (scene.view.traced_geometry() && ray_structure.is_some())
            .then(|| Box::new(raytrace::TracedView::new(device, &view_layout)));
        let traced_reflection_view = if scene.view.traced_reflection()
            && let (Some(hr), Some(atmo)) = (hit_radiance.as_ref(), atmosphere.as_ref())
        {
            let env = crate::atmosphere::products::create(
                atmo,
                device,
                &directional,
                &environment_light,
                &exposure_resolve.samples,
                crate::atmosphere::products::ProductSelection {
                    far_aerial: cloud.is_some(),
                    cloud: cloud.as_ref(),
                    reflection: true,
                    surface_sky: true,
                    ground_band: crate::atmosphere::products::GroundBand::Bound,
                    charts: crate::atmosphere::overlay::ChartBindings::Uniform,
                },
            );
            Some(Box::new(raytrace::TracedReflectionView::new(
                device,
                env,
                &hr.products(),
                &view_layout,
            )))
        } else {
            None
        };
        let probe_volume = if probes_enabled
            && let (Some(hr), Some(atmo)) = (hit_radiance.as_ref(), atmosphere.as_ref())
        {
            let env = crate::atmosphere::products::create(
                atmo,
                device,
                &directional,
                &environment_light,
                &exposure_resolve.samples,
                crate::atmosphere::products::ProductSelection {
                    far_aerial: cloud.is_some(),
                    cloud: cloud.as_ref(),
                    reflection: true,
                    surface_sky: true,
                    ground_band: crate::atmosphere::products::GroundBand::Bound,
                    charts: crate::atmosphere::overlay::ChartBindings::Uniform,
                },
            );
            Some(Box::new(super::probe_volume::ProbeVolume::new(
                device,
                queue,
                env,
                &hr.products(),
            )))
        } else {
            None
        };
        let bloom = camera_chain
            .bloom
            .then(|| super::camera_bloom::BloomPipelines::new(capabilities.site()));
        let eye = camera_chain
            .eye
            .then(|| super::camera_eye::EyePipelines::new(capabilities.site(), &exposure_resolve));
        let mut pipeline_error = None;
        for scope in [Some(validation_scope), memory_scope, internal_scope]
            .into_iter()
            .flatten()
        {
            pipeline_error = scope.pop().await.or(pipeline_error);
        }
        #[cfg(feature = "creation-counters")]
        if (global_illumination.ray_provider)
            .is_some_and(|provider| capabilities.fails_probes_by.contains(&provider))
        {
            return Err(RenderError::RayPreparation);
        }
        #[cfg(feature = "creation-counters")]
        if traced_forward && capabilities.fail_traced_pipeline_internal {
            let description = String::from("injected native traced pipeline linkage failure");
            pipeline_error = Some(wgpu::Error::Internal {
                source: Box::new(std::io::Error::other(description.clone())),
                description,
            });
        }
        if let Some(error) = pipeline_error {
            return Err(RenderError::Gpu(error));
        }
        Ok(Self {
            native: if scene.view.requests_metalfx() {
                Some(crate::apple_tile::metalfx::Factory::new(
                    capabilities,
                    queue,
                    scene.view.metalfx_probe(),
                ))
            } else if scene.view.native_witness() == NativeWitness::Off {
                None
            } else {
                Some(native_witness::Factory::new(
                    capabilities,
                    queue,
                    scene.view.native_witness(),
                ))
            },
            temporal_inputs: scene.view.temporal_inputs(),
            temporal,
            taau,
            capabilities: capabilities.clone(),
            culling_selection,
            classes,
            owner: Arc::new(()),
            key: PipelineRole::Opaque.pipeline_key(generation, SYNTHETIC_REVISION),
            pipeline,
            pipeline_two_sided,
            dry_pipelines,
            depth_prepass,
            ambient_receiver_pipelines,
            row_updates: scene
                .meshes
                .as_ref()
                .and_then(|meshes| meshes.updates.clone())
                .map(|updates| mesh_rows::LiveRows::new(updates, &mut mesh_arena)),
            mesh_arena,
            queue: queue.clone(),
            live_materials,
            ray_structure,
            ray_tree,
            hit_radiance,
            hit_radiance_selection,
            traced_view,
            traced_reflection_view,
            ray_structure_selection,
            shadow_selection,
            lamp_shadows,
            still_light_groups: std::sync::OnceLock::new(),
            soft_sun,
            ambient,
            ambient_selection,
            global_illumination,
            camera_chain,
            bloom,
            eye,
            reflections,
            screen_occlusion,
            screen_reflection,
            probe_volume,
            translucent,
            bucket_route,
            caster_boxes,
            shadow_members,
            caster_culling,
            cube_draw,
            display,
            interface_inputs: None,
            view_layout,
            view_entries,
            view_buffer,
            view_stride,
            view_sample: scene.view,
            jitter_phase: 0,
            pending_view: None,
            frame_revision: 0,
            cloud,
            forward_weather,
            wetness,
            sun_path,
            directional_buffer: directional,
            environment_light,
            local_light_buffer: local_lights,
            cluster_head_buffer: cluster_heads,
            cluster_index_buffer: cluster_indices,
            clusters,
            cluster_compute,
            light,
            map_light_layout,
            materials,
            laid,
            row_materials,
            history,
            visibility,
            stars,
            secondary: Vec::new(),
            secondary_handles: Vec::new(),
            secondary_sources: Vec::new(),
            last_lamps: Vec::new(),
            lamps_jumped: [0.0; 4],
            exposure: exposure_resolve,
            history_source: None,
            instance_upload,
            material_bytes,
            instance_bytes,
            instance_count,
            exposure_bits: exposure.to_bits(),
            local_light_bytes,
            cluster_head_bytes,
            cluster_index_bytes,
            dropped_light_references,
            presentation_light_clamps,
            background,
            shadow,
            air_shadow,
            atmosphere,
            surface: SurfaceParts {
                shader_source,
                dry_shader_source,
                pipeline_layout: layout,
                light_layout,
                material_layout,
                fragment_entry,
            },
            contribution_passes: ContributionPasses::default(),
            contribution_owners: crate::timing::ContributionOwners::default(),
            effect_graph: crate::contribution::EffectGraph::default(),
            effect_time: crate::contribution::EffectTime {
                epoch: 0,
                timeline: 0,
                tick: 0,
                tick_duration: std::time::Duration::from_secs_f64(1.0 / 60.0),
                alpha: 1.0,
                display_phase: 1.0,
                capture: false,
            },
        })
    }
}

// The scoped worker owns its wgpu error scopes. The parent still records errors
// in the existing preparation transaction, and neither side can outlive it.
#[cfg(native_pinned_metal)]
fn prepare_pipeline_pair<A: Send, B: Send>(
    device: &crate::runtime::DeviceSite,
    front: impl FnOnce() -> A + Send,
    two_sided: impl FnOnce() -> B + Send,
) -> Result<(A, B), RenderError> {
    let Some((phase, label)) = device.pipeline_worker_scope() else {
        return Ok((front(), two_sided()));
    };
    let detached = device.ledger().detach();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            let _region = detached.region(phase, label);
            run_pipeline_worker(device, front)
        });
        let second = scope.spawn(|| {
            let _region = detached.region(phase, label);
            run_pipeline_worker(device, two_sided)
        });
        let first = first.join().expect("pipeline worker completed")?;
        let second = second.join().expect("pipeline worker completed")?;
        Ok((first, second))
    })
}

#[cfg(native_pinned_metal)]
fn run_pipeline_worker<T>(
    device: &crate::runtime::DeviceSite,
    create: impl FnOnce() -> T,
) -> Result<T, RenderError> {
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let result = create();
    let mut error = None;
    for scope in [memory, internal, validation] {
        error = pollster::block_on(scope.pop()).or(error);
    }
    error.map_or(Ok(result), |error| Err(RenderError::Gpu(error)))
}

fn admit_forward_textures(
    limits: &wgpu::Limits,
    base: u32,
    lighting: binding::StageBindings,
) -> Result<(), RenderError> {
    if limits.max_sampled_textures_per_shader_stage < base + lighting.sampled_textures {
        return Err(AbiError::DeviceLimits.into());
    }
    Ok(())
}

pub(super) fn material_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    table: &wgpu::Buffer,
    views: [&wgpu::TextureView; 4],
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("synthetic material classes"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: table.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(views[0]),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(views[1]),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(views[2]),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(views[3]),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent optional light resources"
)]
#[derive(Clone, Copy)]
struct LightFeatures {
    atmosphere: bool,
    overlay: bool,
    cloud: crate::shaders::CloudVariant,
    sun_path: bool,
    wetness: bool,
    trace_lights: bool,
    ambient_enabled: bool,
    soft_sun: bool,
    lamp_shadows: Option<LampShadowMethod>,
    /// The bounce's bindings; `Some(true)` when its frame is bound apart.
    bounce: Option<bool>,
    /// LIGHTING's probe volume read bindings (slots 35..=37).
    probes: bool,
    /// LIGHTING's screen-space reflection bindings (slots 40..=43).
    reflections: bool,
}

/// The light step's layout. What the picture can best do without gives way until its images and records
/// fit one pass of this device: first the bounce of what the camera sees, and then the reflections. The
/// probes stay, because without their light a room is dark or a sealed one is lit by the sky.
fn fit_lights(
    limits: &wgpu::Limits,
    shadows: bool,
    air_shadow: bool,
    features: &mut LightFeatures,
) -> Result<(forward::Weather, Vec<wgpu::BindGroupLayoutEntry>, usize), RenderError> {
    let mut laid = forward_layout(limits, shadows, air_shadow, *features);
    if laid.is_err() && features.bounce.take().is_some() {
        laid = forward_layout(limits, shadows, air_shadow, *features);
    }
    if laid.is_err() && std::mem::take(&mut features.reflections) {
        laid = forward_layout(limits, shadows, air_shadow, *features);
    }
    laid
}

// Four material arrays and the two shadow fields are shared with cooked
// forward draws. The secondary view trades the AO input for a height map.
// Count the actual light group so adding an effect also updates admission.
fn forward_layout(
    limits: &wgpu::Limits,
    shadows: bool,
    air_shadow: bool,
    mut features: LightFeatures,
) -> Result<(forward::Weather, Vec<wgpu::BindGroupLayoutEntry>, usize), RenderError> {
    use crate::atmosphere::overlay::{ChartBindings, LENT};
    let mut charts = ChartBindings::for_ground(features.cloud.ground());
    let (mut entries, mut mapped) = light_layout_entries(features, charts);
    let count = |entries: &[wgpu::BindGroupLayoutEntry]| {
        binding::StageBindings::count([entries], wgpu::ShaderStages::FRAGMENT)
    };
    let textures = |entries: &[wgpu::BindGroupLayoutEntry], mapped: usize| {
        let shared = 4 + u32::from(shadows) * (1 + u32::from(air_shadow));
        admit_forward_textures(limits, shared, count(entries))?;
        admit_forward_textures(
            limits,
            shared + u32::from(shadows),
            count(&entries[..mapped]),
        )
    };
    if features.cloud.ground() && textures(&entries, mapped).is_err() {
        features.cloud = features.cloud.without_ground();
        charts = ChartBindings::Uniform;
        (entries, mapped) = light_layout_entries(features, charts);
    }
    textures(&entries, mapped)?;
    // WebGPU gives a stage twelve uniform buffers, and one more leaves the whole page black. The view
    // and auxiliary records, the shadow and the lights take most of them. A draw brings one: a ground's
    // frame or a cooked material's clock. A plant brings two, which are left free where that takes
    // nothing else from the picture. A mirror has a clip record too, and a material's table is in storage.
    let mut fits = |features: LightFeatures| {
        [2, 1].into_iter().any(|spare| {
            let ways = [ChartBindings::Uniform, ChartBindings::Storage].into_iter();
            let ways = ways.chain((1..=LENT.len()).map(ChartBindings::Lent));
            // Weather near the ground always reads the charts from storage.
            ways.skip(usize::from(features.cloud.ground())).any(|way| {
                charts = way;
                (entries, mapped) = light_layout_entries(features, way);
                let (all, mirror) = (count(&entries), count(&entries[..mapped]));
                let uniforms = all.uniform_buffers.max(mirror.uniform_buffers + 1);
                2 + u32::from(shadows) + spare + uniforms
                    <= limits.max_uniform_buffers_per_shader_stage
                    && all.storage_buffers < limits.max_storage_buffers_per_shader_stage
            })
        })
    };
    if !fits(features) {
        let had = features.cloud;
        features.cloud = had.without_ground();
        if !had.ground() || !fits(features) {
            return Err(AbiError::DeviceLimits.into());
        }
    }
    Ok((
        forward::Weather {
            cloud: features.cloud,
            charts,
            mapped: count(&entries[..mapped]),
        },
        entries,
        mapped,
    ))
}

// Secondary views use the mapped prefix. Primary views may append traced effects.
fn light_layout_entries(
    LightFeatures {
        atmosphere,
        overlay,
        cloud,
        sun_path,
        wetness,
        trace_lights,
        ambient_enabled,
        soft_sun,
        lamp_shadows,
        bounce,
        probes,
        reflections,
    }: LightFeatures,
    charts: crate::atmosphere::overlay::ChartBindings,
) -> (Vec<wgpu::BindGroupLayoutEntry>, usize) {
    use crate::light_group as slots;
    let mut light_entries = vec![
        binding::uniform(
            slots::LIGHT,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            DIRECTIONAL_BYTES,
        ),
        binding::storage(
            slots::LOCAL_LIGHTS,
            wgpu::ShaderStages::FRAGMENT,
            true,
            size_of::<LocalSource>() as u64,
        ),
        binding::storage(
            slots::CLUSTER_HEADS,
            wgpu::ShaderStages::FRAGMENT,
            true,
            size_of::<ClusterHead>() as u64,
        ),
        binding::storage(
            slots::CLUSTER_INDICES,
            wgpu::ShaderStages::FRAGMENT,
            true,
            size_of::<u32>() as u64,
        ),
        binding::uniform(
            slots::ENVIRONMENT_LIGHT,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            ENVIRONMENT_BYTES,
        ),
    ];
    if atmosphere {
        if overlay {
            light_entries.extend(charts.layout(wgpu::ShaderStages::FRAGMENT));
        }
        for (binding, dimension) in [
            (slots::AERIAL_SCATTER, wgpu::TextureViewDimension::D2Array),
            (
                slots::AERIAL_TRANSMITTANCE,
                wgpu::TextureViewDimension::D2Array,
            ),
            (slots::SKY_REFLECTION, wgpu::TextureViewDimension::Cube),
            (slots::SKY_DFG, wgpu::TextureViewDimension::D2),
            (slots::SURFACE_TRANSMITTANCE, wgpu::TextureViewDimension::D2),
        ] {
            light_entries.push(binding::texture(
                binding,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::TextureSampleType::Float { filterable: true },
                dimension,
            ));
        }
        for binding in [slots::AERIAL_SAMPLER, slots::SKY_REFLECTION_SAMPLER] {
            light_entries.push(binding::sampler(
                binding,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::SamplerBindingType::Filtering,
            ));
        }
        light_entries.push(binding::uniform(
            slots::AERIAL_FRAME,
            wgpu::ShaderStages::FRAGMENT,
            size_of::<crate::records::Atmosphere>() as u64,
        ));
    }
    light_entries.push(binding::uniform(
        slots::SCENE_EXPOSURE,
        wgpu::ShaderStages::FRAGMENT,
        size_of::<[f32; 4]>() as u64,
    ));
    if cloud.present() {
        light_entries.push(binding::texture(
            slots::CLOUD_OPTICAL_DEPTH,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2,
        ));
        light_entries.push(binding::uniform(
            slots::CLOUD_FIELD,
            wgpu::ShaderStages::FRAGMENT,
            if cloud.gpu() {
                size_of::<crate::atmosphere::GpuSunMapping>() as u64
            } else {
                size_of::<CloudField>() as u64
            },
        ));
    }
    if cloud.ground() {
        light_entries.extend(ground_band::GroundBandPrepared::layout(
            wgpu::ShaderStages::FRAGMENT,
        ));
    }
    if sun_path {
        light_entries.extend(crate::sun_path::SunPathTarget::layouts());
    }
    if wetness {
        light_entries.push(crate::wetness::PreparedWetness::forward_layout());
    }
    let mapped = light_entries.len();
    if trace_lights {
        light_entries.push(binding::acceleration_structure(
            slots::SCENE_STRUCTURE,
            wgpu::ShaderStages::FRAGMENT,
        ));
    }
    if ambient_enabled {
        light_entries.extend(raytrace::ambient::Ambient::light_entries());
    }
    if soft_sun {
        light_entries.extend(raytrace::soft::SoftPipelines::light_entries());
    }
    if let Some(method) = lamp_shadows {
        light_entries.extend(LampShadows::layout_entries(method));
    }
    if let Some(frame) = bounce {
        light_entries.extend(super::screen_occlusion::bounce_light_entries(frame));
    }
    if probes {
        light_entries.extend(super::probe_volume::forward_layout_entries());
    }
    if reflections {
        light_entries.extend(super::screen_reflection::light_layout_entries());
    }
    charts.lend(&mut light_entries);
    (light_entries, mapped)
}

#[cfg(test)]
mod ambient_occlusion_selection {
    use super::*;
    use crate::capabilities::{
        AmbientOcclusionMethod, AmbientOcclusionRequest, AmbientOcclusionSelection,
    };

    #[test]
    fn both_methods_use_one_fragment_texture() {
        let limits = wgpu::Limits {
            max_sampled_textures_per_shader_stage: 9,
            ..Default::default()
        };
        assert!(admit_forward_textures(&limits, 9, binding::StageBindings::default()).is_ok());
        for preferred in [
            AmbientOcclusionMethod::ScreenSpace,
            AmbientOcclusionMethod::Traced,
        ] {
            let selection = AmbientOcclusionSelection::resolve(
                AmbientOcclusionRequest::Radius {
                    metres: 1.0,
                    preferred,
                },
                RayStructureSelection::Enabled,
            )
            .unwrap();
            assert!(selection.method.is_some());
            let inputs = binding::StageBindings::count(
                [raytrace::ambient::Ambient::light_entries().as_slice()],
                wgpu::ShaderStages::FRAGMENT,
            );
            assert!(matches!(
                admit_forward_textures(&limits, 9, inputs),
                Err(RenderError::Abi(AbiError::DeviceLimits))
            ));
            assert!(admit_forward_textures(&limits, 8, inputs).is_ok());
        }
    }
}

#[cfg(test)]
mod light_group_binding;
