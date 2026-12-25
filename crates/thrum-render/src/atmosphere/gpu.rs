//! Generation-bound LUTs and prepared portable pipelines. Encoding belongs to
//! the caller's existing compiled graph; this owner never submits GPU work.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::binding;
use crate::error::RenderError;
use crate::graph::{CompiledPass, PipelineKey};
use crate::pass_key::{AtmosphereStage, PipelineRole, REFLECTION_MIPS};
use crate::shaders::wgsl;
use crate::timing::GpuTimings;
use crate::{render_config::DEPTH_FORMAT, synthetic::SyntheticView};

use super::{
    AtmosphereFrame,
    night::{self, NightProfile},
    reflection::{ReflectionFilter, ReflectionPrepared},
    spectrum::EARTH,
    stage::{
        AERIAL_VALID, Chart, Charts, DFG_VALID, DIFFUSE_VALID, GROUND_VALID, REFLECTION_VALID,
        SKY_VALID, TRANSPORT_VALID,
    },
};
mod chart_schedule;
use chart_schedule::{ChartSchedule, ChartSubmission};
mod uniform;
use uniform::AtmosphereUniform;
mod aerial_view;
pub(crate) mod aerosol;
pub(crate) use aerial_view::SecondaryAerial;
pub(crate) mod medium;
pub(crate) mod view_volume;

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(in crate::atmosphere) mod tests;

pub(super) use crate::shader_constants::AERIAL_EXTENT;
use crate::shader_constants::{AERIAL_WORKGROUP_EDGE, LUT_WORKGROUP_EDGE};
const LUT_SHADER: &str = concat!(
    concat!(
        wgsl!("atmosphere/storage.wgsl"),
        "\n",
        concat!(
            wgsl!("atmosphere/geometry.wgsl"),
            "\n",
            wgsl!("atmosphere/common.wgsl")
        )
    ),
    "\n",
    wgsl!("atmosphere/transport.wgsl"),
    "\n",
    wgsl!("atmosphere/night.wgsl"),
    "\n",
    wgsl!("atmosphere/lut.wgsl"),
    "\n",
    wgsl!("atmosphere/ground.wgsl")
);
const UNIFORM_LEN: usize = size_of::<AtmosphereUniform>();
pub(super) const SKY_MOTION_BYTES: u64 = size_of::<crate::records::SkyMotion>() as u64;
pub(super) const UNIFORM_BYTES: u64 = UNIFORM_LEN as u64;
const _: () = assert!(super::reflection::MIP_COUNT == REFLECTION_MIPS);

#[derive(Default)]
struct OverlayWrite(AtomicBool);

impl Clone for OverlayWrite {
    fn clone(&self) -> Self {
        Self(AtomicBool::new(self.0.load(Ordering::Relaxed)))
    }
}

/// Bound the angular error of the resident aerial transport near the horizon.
/// A regular five-minute day moves 0.08 degrees over four 60 Hz submissions,
/// below the bound. Fast authored light can exceed it in a single submission.
/// The test spans both endpoints so it also catches a leap across the band.
fn aerial_sun_stale(resident: [f32; 3], live: [f32; 3]) -> bool {
    const LOWER: f32 = -0.173_648_18; // -10 degrees, the chart's tight twilight band.
    const UPPER: f32 = 0.104_528_464; // +6 degrees.
    const MAX_TANGENT: f32 = 0.001_745_331; // 0.1 degree.
    let a = glam::Vec3::from_array(resident);
    let b = glam::Vec3::from_array(live);
    if a.y.min(b.y) > UPPER || a.y.max(b.y) < LOWER {
        return false;
    }
    let dot = a.dot(b);
    dot <= 0.0 || a.cross(b).length_squared() > (dot * MAX_TANGENT).powi(2)
}

#[derive(Clone)]
pub(crate) struct AtmospherePrepared {
    frame: AtmosphereFrame,
    environment: super::environment::EnvironmentState,
    pub(super) generation: u64,
    pub(super) epoch: u64,
    pub(super) textures: Charts<wgpu::Texture>,
    pub(super) night: NightProfile,
    pub(super) aerial_textures: [wgpu::Texture; 2],
    aerial_views: [wgpu::TextureView; 2],
    aerial_base_views: [wgpu::TextureView; 2],
    transmittance_view: wgpu::TextureView,
    aerial_sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    chart_uniform: wgpu::Buffer,
    schedule: ChartSchedule,
    submitted_chart_uniform: AtmosphereUniform,
    pending_chart_uniform: AtmosphereUniform,
    resident_sky_mapping: [f32; 4],
    pending_sky_mapping: [f32; 4],
    pending_charts: [ChartSubmission; 2],
    overlay_write: OverlayWrite,
    camera_cut: bool,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    omit_reflection: bool,
    pub(super) aerosol: Option<wgpu::Buffer>,
    // The four chart stages, each under the chart it integrates.
    chart_stages: Charts<(crate::runtime::ComputePipeline, wgpu::BindGroup)>,
    aerosol_chart_stages: Option<Box<Charts<(crate::runtime::ComputePipeline, wgpu::BindGroup)>>>,
    sky_motion: wgpu::Buffer,
    submitted_sky: Option<(SyntheticView, [f32; 3])>,
    pending_sky: Option<(SyntheticView, [f32; 3])>,
    sky_pipeline: crate::runtime::RenderPipeline,
    sky_groups: [wgpu::BindGroup; 2],
    sky_draws: Option<[wgpu::RenderBundle; 2]>,
    pub(super) overlay: Option<super::overlay::Target>,
    chart_lighting: Option<super::overlay::ChartLightingPass>,
    diffuse_pipeline: crate::runtime::ComputePipeline,
    diffuse_group: wgpu::BindGroup,
    aerial_pipeline: crate::runtime::ComputePipeline,
    aerial_group: wgpu::BindGroup,
    pub(crate) view_volume: Option<Box<view_volume::ViewVolume>>,
    pub(super) reflection: ReflectionPrepared,
    validity: u8,
    sky_dependencies: [u32; 8],
    diffuse_dependencies: [u32; 4],
    aerial_dependencies: [[u32; 4]; 5],
    resident_aerial_sun: [f32; 3],
    pending_aerial_dependencies: [[u32; 4]; 5],
    aerial_sky_dirty: bool,
    aerial_quality: crate::contribution::QualitySettings,
    aerial_age: u32,
    pending_aerial_age: u32,
}

impl AtmospherePrepared {
    /// Count the sky's charts, the air in front of the camera and the sky's reflection.
    pub(crate) fn tally(&self, tally: &mut crate::memory::MemoryTally) {
        for texture in self.textures.iter().chain(&self.aerial_textures) {
            tally.texture("sky charts", texture);
        }
        tally.texture("sky reflection", &self.reflection.cube);
        tally.texture("sky reflection", &self.reflection.dfg);
        if let Some(overlay) = &self.overlay {
            tally.texture("sky overlay", &overlay.texture);
        }
        for (name, bytes) in self
            .volume_storage()
            .into_iter()
            .flat_map(|volume| volume.resources)
        {
            tally.bytes(name, bytes);
        }
    }

    pub(crate) fn quality(&self) -> &[crate::contribution::QualityKnob] {
        self.aerial_quality.knobs()
    }

    pub(crate) fn set_quality(
        &mut self,
        name: &str,
        value: u32,
    ) -> Option<Result<(), crate::contribution::QualityError>> {
        self.quality()
            .iter()
            .any(|knob| knob.name == name)
            .then(|| self.aerial_quality.set(name, value))
    }

    pub(crate) fn commit_quality(&mut self) {
        self.aerial_quality.commit();
        self.schedule.filter = ReflectionFilter::from_knob(self.quality()[2].value);
    }

    pub(crate) fn pending_chart_update(&self) -> Option<&'static str> {
        self.pending_charts[0]
            .whole_update
            .map(chart_schedule::WholeUpdate::name)
    }

    pub(crate) fn pending_chart_position(&self) -> Option<(u32, u32)> {
        self.pending_charts[usize::from(self.overlay_write.0.load(Ordering::Relaxed))].position
    }

    pub(crate) fn pending_chart_change(&self) -> Option<f32> {
        self.pending_charts[usize::from(self.overlay_write.0.load(Ordering::Relaxed))].change
    }

    pub(crate) fn pending_aerial_age(&self) -> u32 {
        self.pending_aerial_age
    }

    pub(crate) fn observer_uniform(&self) -> &wgpu::Buffer {
        &self.uniform
    }

    pub(crate) fn transmittance_view(&self) -> &wgpu::TextureView {
        &self.transmittance_view
    }

    pub(crate) fn aerial_textures(&self) -> [&wgpu::Texture; 2] {
        self.aerial_textures.each_ref()
    }

    pub(crate) fn new(
        device: &crate::runtime::DeviceSite,
        queue: &wgpu::Queue,
        generation: u64,
        frame: AtmosphereFrame,
        view: &SyntheticView,
        environment_light: &wgpu::Buffer,
        exposure_samples: &[wgpu::Buffer; 2],
    ) -> Self {
        Self::prepare(
            device,
            queue,
            generation,
            frame,
            view,
            environment_light,
            exposure_samples,
            None,
        )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one preparation owns all chart and reader bindings"
    )]
    pub(crate) fn prepare(
        device: &crate::runtime::DeviceSite,
        queue: &wgpu::Queue,
        generation: u64,
        frame: AtmosphereFrame,
        view: &SyntheticView,
        environment_light: &wgpu::Buffer,
        exposure_samples: &[wgpu::Buffer; 2],
        world_light: Option<(&wgpu::Buffer, Option<&super::CloudPrepared>)>,
    ) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atmosphere frame"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let chart_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atmosphere chart snapshot"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let textures = Charts::from_fn(|chart| {
            let [width, height] = chart.extent();
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("atmosphere persistent LUT"),
                size: wgpu::Extent3d {
                    width,
                    height: height * chart.planes(),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        });
        let views =
            textures.map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atmosphere LUT linear clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let extent = if frame.view_volume() {
            view_volume::extent(frame.volume_depth_factor)
        } else {
            AERIAL_EXTENT
        };
        let aerial_textures = std::array::from_fn(|_| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("atmosphere aerial volume"),
                size: wgpu::Extent3d {
                    width: extent[0],
                    height: extent[1],
                    depth_or_array_layers: extent[2],
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        });
        let aerial_views = aerial_textures.each_ref().map(|texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        });
        let base_count = frame
            .view_volume()
            .then(|| view_volume::base_layers(frame.volume_depth_factor));
        let aerial_base_views = aerial_textures.each_ref().map(|texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_array_layer: 0,
                array_layer_count: base_count,
                ..Default::default()
            })
        });
        let aerial_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atmosphere aerial bilinear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let night = NightProfile::new(
            device,
            queue,
            frame.nightglow_active(),
            frame.night_aerial_gain,
        );
        let aerosol = frame.aerosol.map(|sample| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("atmosphere aerosol"),
                size: aerosol::BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            aerosol::write(queue, &buffer, sample);
            buffer
        });
        let chart_stages = prepare_charts(
            device,
            [&uniform, &chart_uniform],
            &views,
            &sampler,
            &night,
            None,
        );
        let aerosol_chart_stages = aerosol.as_ref().map(|buffer| {
            Box::new(prepare_charts(
                device,
                [&uniform, &chart_uniform],
                &views,
                &sampler,
                &night,
                Some(buffer),
            ))
        });
        let sky_motion = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky submitted motion"),
            size: SKY_MOTION_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (sky_pipeline, sky_groups) = prepare_sky(
            device,
            &uniform,
            &sky_motion,
            &views,
            &sampler,
            (
                exposure_samples,
                [
                    frame.view_volume().then_some(&aerial_base_views[0]),
                    frame.medium.is_some().then_some(&aerial_base_views[1]),
                ],
            ),
        );
        let overlay =
            world_light.map(|_| super::overlay::Target::new(device, queue, frame.view_volume()));
        let chart_lighting = overlay.as_ref().zip(world_light).map(|(target, inputs)| {
            super::overlay::prepare_chart_lighting(
                device,
                [&chart_uniform, &uniform],
                &views.sky_view,
                &sampler,
                target,
                inputs,
            )
        });
        let (diffuse_pipeline, diffuse_group) =
            if let Some((inputs, target)) = world_light.zip(overlay.as_ref()) {
                super::overlay::prepare_diffuse(
                    device,
                    &chart_uniform,
                    &views.sky_view,
                    &sampler,
                    environment_light,
                    target,
                    inputs,
                )
            } else {
                prepare_diffuse(device, &chart_uniform, &views, &sampler, environment_light)
            };
        let (aerial_pipeline, aerial_group) = prepare_aerial(
            device,
            &uniform,
            &views,
            &aerial_views,
            &sampler,
            &night,
            aerosol.as_ref(),
        );
        let reflection_charts = chart_entries(AtmosphereStage::Reflection(0), &views);
        let mut reflection = if let Some(overlay) = &overlay {
            ReflectionPrepared::prepare(
                device,
                &chart_uniform,
                &reflection_charts,
                &sampler,
                Some((
                    &overlay.view,
                    [
                        environment_light,
                        &overlay.chart_lighting,
                        &overlay.reflection_tags,
                    ],
                )),
            )
        } else {
            ReflectionPrepared::new(device, &chart_uniform, &reflection_charts, &sampler)
        };
        reflection.attach_chain(
            device,
            overlay.as_ref().map(|overlay| &overlay.reflection_tags),
        );
        let schedule = ChartSchedule::default();
        let pending_charts = schedule.plan(frame.into(), 1, false, false, false);
        let mut result = Self {
            frame,
            environment: super::environment::EnvironmentState::new(frame),
            generation,
            epoch: frame.profile_epoch,
            textures,
            night,
            aerial_textures,
            aerial_views,
            aerial_base_views,
            transmittance_view: views.transmittance.clone(),
            aerial_sampler,
            uniform,
            chart_uniform,
            schedule,
            submitted_chart_uniform: AtmosphereUniform::new(frame, view, frame.camera_altitude_m),
            pending_chart_uniform: AtmosphereUniform::new(frame, view, frame.camera_altitude_m),
            resident_sky_mapping: [0.0; 4],
            pending_sky_mapping: [0.0; 4],
            pending_charts: [pending_charts; 2],
            overlay_write: OverlayWrite::default(),
            camera_cut: false,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            omit_reflection: false,
            aerosol,
            chart_stages,
            aerosol_chart_stages,
            sky_motion,
            submitted_sky: None,
            pending_sky: None,
            sky_pipeline,
            sky_groups,
            sky_draws: None,
            overlay,
            chart_lighting,
            diffuse_pipeline,
            diffuse_group,
            aerial_pipeline,
            aerial_group,
            view_volume: None,
            reflection,
            validity: 0,
            sky_dependencies: [0; 8],
            diffuse_dependencies: [0; 4],
            aerial_dependencies: [[0; 4]; 5],
            resident_aerial_sun: frame.toward_sun,
            pending_aerial_dependencies: [[0; 4]; 5],
            aerial_sky_dirty: false,
            aerial_quality: crate::contribution::QualitySettings::new(vec![
                crate::contribution::QualityKnob {
                    name: "atmosphere.aerial cadence".into(),
                    effect: "Primary aerial lookup update interval in submitted frames",
                    value: 1,
                    range: 1..=4,
                    invalidation: crate::contribution::QualityInvalidation::Age,
                    governor_steps: Some([1, 2, 4]),
                },
                crate::contribution::QualityKnob {
                    name: "atmosphere.chart cadence".into(),
                    effect: "Sun-following chart refresh interval in submitted frames",
                    value: 1,
                    range: 1..=8,
                    invalidation: crate::contribution::QualityInvalidation::None,
                    governor_steps: Some([4, 6, 8]),
                },
                ReflectionFilter::knob(),
            ])
            .expect("prepared aerial update intervals"),
            aerial_age: 0,
            pending_aerial_age: 0,
        };
        result.update(queue, frame, view, [1, 1], None);
        result
    }

    pub(crate) fn overlay_lighting(&self) -> super::overlay::Lighting {
        self.overlay
            .as_ref()
            .map_or(super::overlay::Lighting::Clear, |overlay| overlay.lighting)
    }

    pub(crate) fn has_overlay(&self) -> bool {
        self.overlay.is_some()
    }

    pub(crate) fn chart_consumer_bindings(&self) -> impl Iterator<Item = wgpu::BindGroupEntry<'_>> {
        self.overlay.iter().flat_map(|overlay| {
            [
                wgpu::BindGroupEntry {
                    binding: super::overlay::CHART_LIGHTING_BINDING,
                    resource: overlay.chart_lighting.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: super::overlay::REFLECTION_TAGS_BINDING,
                    resource: overlay.reflection_tags.as_entire_binding(),
                },
            ]
        })
    }

    pub(crate) fn uses_haze_scale(&self) -> bool {
        self.overlay_lighting() == super::overlay::Lighting::OverlayAndHaze
    }

    pub(crate) fn uses_overlay_exposure_adaptation(&self) -> bool {
        self.has_overlay() && (self.uses_haze_scale() || self.frame.overlay_exposure_adaptation)
    }

    pub(crate) fn overlay_state(&self) -> [f32; 2] {
        self.frame.overlay_state
    }

    pub(crate) fn overlay_target(&self) -> Option<wgpu::Texture> {
        self.overlay.as_ref().map(|overlay| overlay.texture.clone())
    }

    #[cfg(all(test, feature = "creation-counters"))]
    pub(crate) fn overlay_classification_witness(&self) -> Option<&wgpu::Buffer> {
        self.overlay.as_ref().map(|overlay| &overlay.chart_lighting)
    }

    pub(crate) fn prepare_view_volume(
        &mut self,
        device: &crate::runtime::DeviceSite,
        queue: &wgpu::Queue,
        view: &SyntheticView,
        cascades: bool,
        cloud: Option<(&super::SunOpticalDepth, &super::CloudPrepared)>,
        sky: &wgpu::Buffer,
    ) {
        if self.frame.view_volume() {
            let mut volume = view_volume::ViewVolume::new(device, self, cascades, cloud, sky);
            volume.update(
                queue,
                self.environment.epoch(),
                [
                    cloud.map(|(field, _)| field.source_epoch()),
                    self.frame.medium.map(|m| m.epoch),
                ],
                view,
                self.frame.toward_sun,
            );
            self.view_volume = Some(Box::new(volume));
        }
    }

    pub(crate) fn update(
        &mut self,
        queue: &wgpu::Queue,
        frame: AtmosphereFrame,
        view: &SyntheticView,
        extent: [u32; 2],
        sun_path_source_epoch: Option<u64>,
    ) {
        if let Some(aerosol) = &self.aerosol
            && frame.aerosol.unwrap_or_default() != self.frame.aerosol.unwrap_or_default()
        {
            self.validity &= DFG_VALID;
            self.aerial_sky_dirty = true;
            aerosol::write(queue, aerosol, frame.aerosol.unwrap_or_default());
        }
        self.aerial_sky_dirty |=
            frame.night_aerial_gain.to_bits() != self.frame.night_aerial_gain.to_bits();
        self.frame = frame;
        self.environment.update(frame);
        if let Some(volume) = &mut self.view_volume {
            volume.update(
                queue,
                self.environment.epoch(),
                [sun_path_source_epoch, frame.medium.map(|m| m.epoch)],
                view,
                frame.toward_sun,
            );
        }
        if frame.profile_epoch != self.epoch {
            self.validity &= DFG_VALID;
            self.epoch = frame.profile_epoch;
        }
        let ground = frame.ground_record().map(f32::to_bits);
        let dependencies = [
            frame.toward_sun[0].to_bits(),
            frame.toward_sun[1].to_bits(),
            frame.toward_sun[2].to_bits(),
            frame.camera_altitude_m.to_bits(),
            ground[0],
            ground[1],
            ground[2],
            ground[3],
        ];
        let night_changed =
            self.night
                .select(queue, frame.nightglow_active(), frame.night_aerial_gain);
        if dependencies != self.sky_dependencies || night_changed {
            self.validity &= !(SKY_VALID | REFLECTION_VALID);
            self.sky_dependencies = dependencies;
        }
        let diffuse_dependencies = [
            frame.solar_illuminance_lux.to_bits(),
            frame.solar_colour[0].to_bits(),
            frame.solar_colour[1].to_bits(),
            frame.solar_colour[2].to_bits(),
        ];
        if self.validity & SKY_VALID == 0 || diffuse_dependencies != self.diffuse_dependencies {
            self.validity &= !DIFFUSE_VALID;
            self.diffuse_dependencies = diffuse_dependencies;
        }
        let (previous, sun) = self.submitted_sky.unwrap_or((*view, frame.toward_sun));
        let prior = glam::Mat4::from_cols_array_2d(&previous.view_proj_columns());
        let current = glam::Mat4::from_cols_array_2d(&view.view_proj_columns());
        let rotation = solar_rotation(frame.toward_sun, sun);
        let motion = crate::records::SkyMotion {
            camera_delta: (prior - current).to_cols_array_2d(),
            current: current.to_cols_array_2d(),
            extent: [
                extent[0] as f32,
                extent[1] as f32,
                f32::from(view.history_reset()),
                0.0,
            ],
            solar_delta: (prior * rotation - current).to_cols_array_2d(),
        };
        queue.write_buffer(&self.sky_motion, 0, bytemuck::bytes_of(&motion));
        self.pending_sky = Some((*view, frame.toward_sun));
        let mut record = AtmosphereUniform::new(frame, view, frame.camera_altitude_m);
        let [a, b, c, d] = record.inverse_view_projection;
        self.pending_aerial_dependencies =
            [a, b, c, d, record.camera_altitude].map(|lane| lane.map(f32::to_bits));
        self.aerial_sky_dirty |=
            self.validity & (SKY_VALID | DIFFUSE_VALID) != (SKY_VALID | DIFFUSE_VALID);
        let dirty =
            self.aerial_sky_dirty || self.pending_aerial_dependencies != self.aerial_dependencies;
        let age = self.aerial_age.saturating_add(1);
        let cadence = self.aerial_quality.knobs()[0].value;
        let solar_stale = aerial_sun_stale(self.resident_aerial_sun, frame.toward_sun);
        if self.validity & AERIAL_VALID == 0
            || (dirty && (age >= cadence || view.history_reset() || solar_stale))
        {
            self.validity &= !AERIAL_VALID;
            self.pending_aerial_age = 0;
        } else {
            self.pending_aerial_age = age;
        }
        self.camera_cut = view.camera_cut();
        let charts = self.plan_charts(false);
        self.pending_chart_uniform = if charts.is_live_snapshot() {
            record
        } else {
            self.submitted_chart_uniform
        };
        queue.write_buffer(
            &self.chart_uniform,
            0,
            bytemuck::bytes_of(&self.pending_chart_uniform),
        );
        self.pending_sky_mapping = if charts.writes(AtmosphereStage::SkyView) == Some(true) {
            self.pending_chart_uniform.sky_mapping
        } else {
            self.resident_sky_mapping
        };
        record.sky_mapping = self.pending_sky_mapping;
        self.pending_charts = [charts, self.plan_charts(true)];
        self.overlay_write.0.store(false, Ordering::Relaxed);
        if let Some(overlay) = &self.overlay {
            let mode = u32::from(self.quality()[1].value > 1);
            queue.write_buffer(&overlay.chart_lighting, 0, bytemuck::bytes_of(&mode));
        }
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&record));
    }

    /// Skip the geometry lighting products in the sky-only exposure fixture.
    /// Call after updating the atmosphere, with no active geometry or effects.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn omit_geometry_products_for_sky_test(&mut self) {
        self.validity |= AERIAL_VALID | DFG_VALID;
        self.omit_reflection = true;
    }

    fn plan_charts(&self, overlay_written: bool) -> ChartSubmission {
        self.schedule.plan(
            self.frame.into(),
            self.quality()[1].value,
            self.camera_cut,
            self.overlay.is_some(),
            overlay_written && self.overlay.is_some(),
        )
    }

    pub(crate) fn commit(&mut self) {
        if let Some(volume) = &mut self.view_volume {
            volume.submitted();
        }
        self.submitted_sky = self.pending_sky.take();
        let submitted_charts = self.pending_charts[usize::from(*self.overlay_write.0.get_mut())];
        self.schedule.submitted(&submitted_charts);
        self.submitted_chart_uniform = self.pending_chart_uniform;
        self.resident_sky_mapping = self.pending_sky_mapping;
        self.camera_cut = false;
        self.pending_charts = [self.plan_charts(false), self.plan_charts(true)];
        if self.validity & AERIAL_VALID == 0 {
            self.aerial_dependencies = self.pending_aerial_dependencies;
            self.resident_aerial_sun = self.frame.toward_sun;
            self.aerial_sky_dirty = false;
        }
        self.aerial_age = self.pending_aerial_age;
        self.validity = TRANSPORT_VALID
            | SKY_VALID
            | DIFFUSE_VALID
            | AERIAL_VALID
            | GROUND_VALID
            | REFLECTION_VALID
            | DFG_VALID;
    }

    pub(crate) fn environment(&self) -> super::EnvironmentFrame {
        self.environment.sample()
    }

    pub(crate) fn accepts(&self, frame: AtmosphereFrame) -> bool {
        self.view_volume.is_some() == frame.view_volume()
            && self.frame.volume_depth_factor == frame.volume_depth_factor
            && self.frame.medium.map(|m| m.grid) == frame.medium.map(|m| m.grid)
            && self.frame.overlay_exposure_adaptation == frame.overlay_exposure_adaptation
            && (!frame.variable_aerosol() || self.aerosol.is_some())
    }

    #[cfg(all(test, feature = "creation-counters"))]
    pub(crate) fn reflection_witness(&self) -> &wgpu::Texture {
        &self.reflection.cube
    }

    #[cfg(feature = "creation-counters")]
    pub(crate) fn chart_witnesses(&self) -> [&wgpu::Texture; 4] {
        let charts = &self.textures;
        [
            &charts.transmittance,
            &charts.multiple_scattering,
            &charts.sky_view,
            &charts.ground,
        ]
    }

    pub(crate) fn medium_target(&self) -> Option<super::ViewVolumeMediumTarget> {
        self.view_volume.as_ref()?.medium_target(&self.uniform)
    }

    pub(crate) fn reflection_sampled(
        &self,
    ) -> (&wgpu::TextureView, &wgpu::TextureView, &wgpu::Sampler) {
        self.reflection.sampled()
    }

    pub(crate) fn key(&self, stage: AtmosphereStage) -> PipelineKey {
        PipelineRole::Atmosphere(stage)
            .pipeline_key(self.generation, crate::render_config::SYNTHETIC_REVISION)
    }

    pub(crate) fn view_volume_base_layers(&self) -> u32 {
        if self.frame.view_volume() {
            view_volume::base_layers(self.frame.volume_depth_factor)
        } else {
            AERIAL_EXTENT[2]
        }
    }

    pub(crate) fn reflected_medium_sun(&self) -> Option<wgpu::TextureView> {
        self.frame.medium?;
        self.view_volume.as_ref()?;
        // The forward bank follows the ordinary view, including its
        // terminal layer. Skip the zero-distance boundary.
        Some(
            self.aerial_textures[0].create_view(&wgpu::TextureViewDescriptor {
                label: Some("reflected medium Sun"),
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_array_layer: self.view_volume_base_layers() + 1,
                array_layer_count: Some(view_volume::RESOLVE_INTERVALS / 2),
                ..Default::default()
            }),
        )
    }

    pub(crate) fn aerial_sampled(
        &self,
    ) -> ([&wgpu::TextureView; 2], &wgpu::Sampler, &wgpu::Buffer) {
        (
            [&self.aerial_base_views[0], &self.aerial_base_views[1]],
            &self.aerial_sampler,
            &self.uniform,
        )
    }

    pub(crate) fn aerial_forward_sampled(
        &self,
    ) -> ([&wgpu::TextureView; 2], &wgpu::Sampler, &wgpu::Buffer) {
        (
            [&self.aerial_views[0], &self.aerial_views[1]],
            &self.aerial_sampler,
            &self.uniform,
        )
    }

    pub(crate) fn prepare_volume_scene_group(
        &self,
        device: &wgpu::Device,
        shadow: Option<(&wgpu::Buffer, &wgpu::TextureView)>,
        cloud: Option<&super::CloudPrepared>,
    ) -> Option<wgpu::BindGroup> {
        self.view_volume.as_ref().map(|volume| {
            volume.prepare_scene_group(device, shadow, cloud, (&self.uniform, &self.aerial_sampler))
        })
    }

    pub(crate) fn volume_storage(&self) -> Option<super::ViewVolumeStorage> {
        self.view_volume.as_ref().map(|volume| volume.storage(self))
    }

    pub(crate) fn encode(
        &self,
        stage: AtmosphereStage,
        encoder: &mut wgpu::CommandEncoder,
        pass: &CompiledPass,
        timings: Option<&mut GpuTimings>,
        overlay_written: bool,
    ) -> Result<(), RenderError> {
        // Cached dependencies retain their graph identity without adding empty
        // GPU passes or timestamp work to an ordinary frame.
        if stage == AtmosphereStage::Diffuse {
            self.overlay_write
                .0
                .store(overlay_written, Ordering::Relaxed);
        }
        #[cfg(all(test, not(target_arch = "wasm32")))]
        if self.omit_reflection && matches!(stage, AtmosphereStage::Reflection(_)) {
            return Ok(());
        }
        let haze = stage == AtmosphereStage::OverlayLighting
            && self.quality()[1].value > 1
            && self.uses_haze_scale();
        let due = if stage == AtmosphereStage::OverlayLighting {
            overlay_written || haze
        } else {
            self.pending_charts[usize::from(overlay_written)]
                .writes(stage)
                .unwrap_or_else(|| self.validity & stage.validity() == 0)
        };
        if !due {
            return Ok(());
        }
        let mut compute = pass
            .begin_compute(encoder, self.generation, timings)?
            .ok_or(RenderError::GraphPassMismatch)?;
        let charts = self
            .aerosol_chart_stages
            .as_deref()
            .filter(|_| self.frame.aerosol.unwrap_or_default() != super::Aerosol::default())
            .unwrap_or(&self.chart_stages);
        let (pipeline, group, workgroups) = match stage {
            AtmosphereStage::Dfg | AtmosphereStage::Reflection(_) => {
                let governed = self.quality()[1].value > 1;
                let filter = self.pending_charts[usize::from(overlay_written)].filter();
                return self
                    .reflection
                    .encode(stage, governed, filter, &mut compute);
            }
            AtmosphereStage::Diffuse => (&self.diffuse_pipeline, &self.diffuse_group, [1, 1, 1]),
            AtmosphereStage::OverlayLighting => {
                let (pipeline, group) = self
                    .chart_lighting
                    .as_ref()
                    .and_then(|pass| pass.select(overlay_written, haze))
                    .ok_or(RenderError::GraphPassMismatch)?;
                (pipeline, group, [1, 1, 1])
            }
            AtmosphereStage::Aerial => (
                &self.aerial_pipeline,
                &self.aerial_group,
                [
                    AERIAL_EXTENT[0].div_ceil(AERIAL_WORKGROUP_EDGE),
                    AERIAL_EXTENT[1].div_ceil(AERIAL_WORKGROUP_EDGE),
                    1,
                ],
            ),
            AtmosphereStage::Ground => {
                let (pipeline, group) = &charts.ground;
                (pipeline, group, [Chart::Ground.extent()[0], 1, 1])
            }
            AtmosphereStage::Transmittance
            | AtmosphereStage::MultipleScattering
            | AtmosphereStage::SkyView => {
                let chart = stage
                    .chart_output()
                    .expect("a chart stage writes its chart");
                let (pipeline, group) = charts.get(chart);
                let [width, height] = chart.extent();
                (
                    pipeline,
                    group,
                    [
                        width.div_ceil(LUT_WORKGROUP_EDGE),
                        height.div_ceil(LUT_WORKGROUP_EDGE),
                        1,
                    ],
                )
            }
        };
        compute.set_pipeline(pipeline);
        compute.set_bind_group(0, group, &[]);
        compute.dispatch_workgroups(workgroups[0], workgroups[1], workgroups[2]);
        Ok(())
    }

    pub(crate) fn prepare_draws(&mut self, device: &wgpu::Device) {
        self.sky_draws = Some(self.sky_groups.each_ref().map(|group| {
            crate::command_recording::fullscreen_bundle(
                device,
                "atmosphere background draw",
                &[
                    Some(wgpu::TextureFormat::Rgba16Float),
                    Some(wgpu::TextureFormat::Rg16Float),
                    Some(wgpu::TextureFormat::R8Unorm),
                ],
                Some(DEPTH_FORMAT),
                &self.sky_pipeline,
                &[group],
            )
        }));
    }

    pub(crate) fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, exposure_side: usize) {
        crate::command_recording::draw_fullscreen(
            pass,
            &self.sky_pipeline,
            &[&self.sky_groups[exposure_side]],
            self.sky_draws.as_ref().map(|draws| &draws[exposure_side]),
        );
    }
}

fn prepare_charts(
    device: &crate::runtime::DeviceSite,
    [live, snapshot]: [&wgpu::Buffer; 2],
    views: &Charts<wgpu::TextureView>,
    sampler: &wgpu::Sampler,
    night: &NightProfile,
    aerosol: Option<&wgpu::Buffer>,
) -> Charts<(crate::runtime::ComputePipeline, wgpu::BindGroup)> {
    let shader = aerosol::compile(
        device,
        crate::shaders::Shader::AtmosphereLuts,
        "atmosphere LUT integration",
        aerosol,
    );
    Charts::from_fn(|chart| {
        let stage = AtmosphereStage::ORDER
            .into_iter()
            .find(|stage| stage.chart_output() == Some(chart))
            .expect("every chart has its stage");
        prepare_compute(
            device,
            stage,
            if stage == AtmosphereStage::SkyView {
                snapshot
            } else {
                live
            },
            views,
            sampler,
            &shader,
            (night, aerosol),
        )
    })
}

fn prepare_diffuse(
    device: &crate::runtime::DeviceSite,
    uniform: &wgpu::Buffer,
    views: &Charts<wgpu::TextureView>,
    sampler: &wgpu::Sampler,
    environment_light: &wgpu::Buffer,
) -> (crate::runtime::ComputePipeline, wgpu::BindGroup) {
    let visibility = wgpu::ShaderStages::COMPUTE;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmosphere diffuse irradiance"),
        entries: &[
            binding::uniform(0, visibility, UNIFORM_BYTES),
            binding::sampler(2, visibility, wgpu::SamplerBindingType::Filtering),
            binding::storage(3, visibility, false, crate::light::ENVIRONMENT_BYTES),
        ]
        .into_iter()
        .chain(chart_layout(AtmosphereStage::Diffuse, visibility))
        .collect::<Vec<_>>(),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmosphere diffuse irradiance"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let shader = crate::shaders::Shader::AtmosphereDiffuse
        .compile(device, "atmosphere diffuse hemisphere integration");
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("atmosphere diffuse irradiance"),
        layout: Some(&pipeline_layout),
        module: &shader,
        entry_point: Some("diffuse_main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmosphere diffuse resources"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: environment_light.as_entire_binding(),
            },
        ]
        .into_iter()
        .chain(chart_entries(AtmosphereStage::Diffuse, views))
        .collect::<Vec<_>>(),
    });
    (pipeline, group)
}

fn prepare_aerial(
    device: &crate::runtime::DeviceSite,
    uniform: &wgpu::Buffer,
    views: &Charts<wgpu::TextureView>,
    aerial: &[wgpu::TextureView; 2],
    sampler: &wgpu::Sampler,
    night: &NightProfile,
    aerosol: Option<&wgpu::Buffer>,
) -> (crate::runtime::ComputePipeline, wgpu::BindGroup) {
    let visibility = wgpu::ShaderStages::COMPUTE;
    let output = |binding| {
        binding::storage_texture(
            binding,
            visibility,
            wgpu::StorageTextureAccess::WriteOnly,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureViewDimension::D2Array,
        )
    };
    let entries = [
        binding::uniform(0, visibility, UNIFORM_BYTES),
        output(3),
        output(4),
        binding::sampler(5, visibility, wgpu::SamplerBindingType::Filtering),
    ];
    let entries = entries
        .into_iter()
        .chain(chart_layout(AtmosphereStage::Aerial, visibility))
        .chain(night::layout_entries())
        .chain(aerosol.map(|_| aerosol::layout()))
        .collect::<Vec<_>>();
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmosphere aerial integration"),
        entries: &entries,
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmosphere aerial"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let shader = aerosol::compile(
        device,
        crate::shaders::Shader::AtmosphereAerial,
        "atmosphere aerial integration",
        aerosol,
    );
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("atmosphere aerial integration"),
        layout: Some(&pipeline_layout),
        module: &shader,
        entry_point: Some("aerial_main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bindings = [
        wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::TextureView(&aerial[0]),
        },
        wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::TextureView(&aerial[1]),
        },
        wgpu::BindGroupEntry {
            binding: 5,
            resource: wgpu::BindingResource::Sampler(sampler),
        },
    ];
    let bindings = bindings
        .into_iter()
        .chain(chart_entries(AtmosphereStage::Aerial, views))
        .chain(night.bindings())
        .chain(aerosol.map(aerosol::entry))
        .collect::<Vec<_>>();
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmosphere aerial resources"),
        layout: &layout,
        entries: &bindings,
    });
    (pipeline, group)
}

/// Layout entries for the charts `stage` samples, from its one table.
fn chart_layout(
    stage: AtmosphereStage,
    visibility: wgpu::ShaderStages,
) -> impl Iterator<Item = wgpu::BindGroupLayoutEntry> {
    stage.chart_reads().iter().map(move |read| {
        binding::texture(
            read.binding,
            visibility,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2,
        )
    })
}

/// Group entries for the charts `stage` samples, from the same table.
pub(super) fn chart_entries(
    stage: AtmosphereStage,
    views: &Charts<wgpu::TextureView>,
) -> Vec<wgpu::BindGroupEntry<'_>> {
    stage
        .chart_reads()
        .iter()
        .map(|read| wgpu::BindGroupEntry {
            binding: read.binding,
            resource: wgpu::BindingResource::TextureView(views.get(read.chart)),
        })
        .collect()
}

fn prepare_compute(
    device: &crate::runtime::DeviceSite,
    stage: AtmosphereStage,
    uniform: &wgpu::Buffer,
    views: &Charts<wgpu::TextureView>,
    sampler: &wgpu::Sampler,
    shader: &wgpu::ShaderModule,
    optics: (&NightProfile, Option<&wgpu::Buffer>),
) -> (crate::runtime::ComputePipeline, wgpu::BindGroup) {
    let (night, aerosol) = optics;
    let visibility = wgpu::ShaderStages::COMPUTE;
    let output = stage
        .chart_output()
        .expect("a chart stage writes its chart");
    let mut entries = vec![binding::uniform(0, visibility, UNIFORM_BYTES)];
    entries.extend(chart_layout(stage, visibility));
    let mut bindings = vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: uniform.as_entire_binding(),
    }];
    bindings.extend(chart_entries(stage, views));
    entries.push(binding::storage_texture(
        3,
        visibility,
        wgpu::StorageTextureAccess::WriteOnly,
        wgpu::TextureFormat::Rgba16Float,
        wgpu::TextureViewDimension::D2,
    ));
    bindings.push(wgpu::BindGroupEntry {
        binding: 3,
        resource: wgpu::BindingResource::TextureView(views.get(output)),
    });
    if !stage.chart_reads().is_empty() {
        entries.push(binding::sampler(
            4,
            visibility,
            wgpu::SamplerBindingType::Filtering,
        ));
        bindings.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::Sampler(sampler),
        });
    }
    if stage == AtmosphereStage::SkyView {
        entries.extend(night::layout_entries());
        bindings.extend(night.bindings());
    }
    if let Some(aerosol) = aerosol {
        entries.push(aerosol::layout());
        bindings.push(aerosol::entry(aerosol));
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmosphere LUT closure"),
        entries: &entries,
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmosphere compute"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("atmosphere LUT"),
        layout: Some(&pipeline_layout),
        module: shader,
        entry_point: Some(match output {
            Chart::Transmittance => "transmittance_main",
            Chart::MultipleScattering => "multiple_main",
            Chart::SkyView => "sky_main",
            Chart::Ground => "ground_main",
        }),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmosphere LUT resources"),
        layout: &layout,
        entries: &bindings,
    });
    (pipeline, group)
}

// The direction pair is checked by AtmosphereFrame. Resolve the arc angle from
// its cross product in f64: f32 dot-threshold arc helpers discard subpixel solar
// steps. The existing f32 quaternion/matrix still owns the GPU representation.
#[expect(
    clippy::cast_possible_truncation,
    reason = "unit axis and bounded angle enter the f32 GPU record"
)]
fn solar_rotation(from: [f32; 3], to: [f32; 3]) -> glam::Mat4 {
    let a = from.map(f64::from);
    let b = to.map(f64::from);
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let sine = cross.iter().map(|v| v * v).sum::<f64>().sqrt();
    let rotation = if sine > 0.0 {
        let axis = glam::Vec3::from_array(cross.map(|v| (v / sine) as f32));
        let cosine = a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        glam::Quat::from_axis_angle(axis, sine.atan2(cosine) as f32)
    } else {
        glam::Quat::from_rotation_arc(glam::Vec3::from_array(from), glam::Vec3::from_array(to))
    };
    glam::Mat4::from_quat(rotation)
}

fn prepare_sky(
    device: &crate::runtime::DeviceSite,
    uniform: &wgpu::Buffer,
    motion: &wgpu::Buffer,
    views: &Charts<wgpu::TextureView>,
    sampler: &wgpu::Sampler,
    sky_output: (&[wgpu::Buffer; 2], [Option<&wgpu::TextureView>; 2]),
) -> (crate::runtime::RenderPipeline, [wgpu::BindGroup; 2]) {
    let (exposure_samples, volume) = sky_output;
    let visibility = wgpu::ShaderStages::FRAGMENT;
    let mut entries = vec![
        binding::uniform(0, visibility, UNIFORM_BYTES),
        binding::texture(
            1,
            visibility,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2,
        ),
        binding::texture(
            2,
            visibility,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2,
        ),
        binding::sampler(3, visibility, wgpu::SamplerBindingType::Filtering),
        binding::uniform(4, visibility, size_of::<[f32; 4]>() as u64),
        binding::uniform(5, visibility, SKY_MOTION_BYTES),
    ];
    for (binding, view) in [6, 7].into_iter().zip(volume) {
        if view.is_none() {
            continue;
        }
        entries.push(binding::texture(
            binding,
            visibility,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2Array,
        ));
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmosphere sky resources"),
        entries: &entries,
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmosphere sky"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let shader = if volume[1].is_some() {
        crate::shaders::Shader::AtmosphereMediumSky
    } else if volume[0].is_some() {
        crate::shaders::Shader::AtmosphereVolumeSky
    } else {
        crate::shaders::Shader::AtmosphereSky
    }
    .compile(device, "atmosphere sky");
    let pipeline = device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("atmosphere background in forward pass"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rg16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::R8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                }),
            ],
        }),
        multiview_mask: None,
        cache: None,
    });
    let groups = exposure_samples.each_ref().map(|sample| {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 5,
                resource: motion.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&views.transmittance),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&views.sky_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: sample.as_entire_binding(),
            },
        ];
        entries.extend(
            [6, 7]
                .into_iter()
                .zip(volume)
                .filter_map(|(binding, view)| {
                    Some(wgpu::BindGroupEntry {
                        binding,
                        resource: wgpu::BindingResource::TextureView(view?),
                    })
                }),
        );
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmosphere sky inputs"),
            layout: &layout,
            entries: &entries,
        })
    });
    (pipeline, groups)
}

pub(crate) fn lut_source() -> String {
    EARTH.shader(LUT_SHADER)
}

#[cfg(test)]
mod sun_freshness {
    use super::aerial_sun_stale;

    #[test]
    fn held_aerial_transport_rebuilds_at_the_fast_low_sun_rate() {
        let direction = |degrees: f32| {
            let (y, x) = degrees.to_radians().sin_cos();
            [x, y, 0.0]
        };
        let resident = direction(3.0);
        assert!(!aerial_sun_stale(resident, resident));
        assert!(!aerial_sun_stale(resident, direction(3.08)));
        assert!(aerial_sun_stale(resident, direction(3.21)));
        assert!(aerial_sun_stale(resident, direction(2.79)));
        assert!(aerial_sun_stale(direction(5.95), direction(6.16)));
        assert!(aerial_sun_stale(direction(-10.11), direction(-9.9)));
        assert!(!aerial_sun_stale(direction(13.0), direction(13.21)));
        assert!(!aerial_sun_stale(direction(-16.0), direction(-16.21)));
    }
}
