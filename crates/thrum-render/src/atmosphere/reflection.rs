//! Disk-free sky reflection products. All passes record into the existing
//! frame graph; generation/profile validity is owned by AtmospherePrepared.

use crate::error::RenderError;
use crate::pass_key::AtmosphereStage;
use crate::shaders::wgsl;

pub(crate) mod chain;

pub(super) const CUBE_SIZE: u32 = 64;
pub(super) const MIP_COUNT: u32 = 7;
pub(super) const DFG_SIZE: u32 = 65;
// Mip zero's minimum-roughness lobe is narrower than a cube texel.
// Allocate the quadrature to the wider kernels that expose discrete taps
// against the high-contrast twilight horizon.
const PREFILTER_COUNTS: [u32; MIP_COUNT as usize] = [8, 512, 1024, 512, 512, 512, 512];
const PREFILTER_CAPACITY: u32 = 1024;
// Taps of the filtered chain. Level zero is the chain's source and keeps its own.
// The rough levels have few texels, so their taps cost little and hide the horizon best.
const CHAIN_COUNTS: [u32; MIP_COUNT as usize] = [0, 96, 192, 256, 256, 512, 1024];
// Bilinear reads already spread past their texel, so read a little finer than the share.
const CHAIN_LEVEL_BIAS: f32 = -0.5;
const CUBE_TEXELS_PER_GROUP: u32 = 16;
const DFG_WORKGROUP_EDGE: u32 = 8;
const PREFILTER_WORKGROUP: u32 = 64;
pub(super) const DFG_SAMPLES: u32 = 1024;
pub(super) const SAMPLE_BYTES: u64 =
    (sample_count(PREFILTER_COUNTS) + sample_count(CHAIN_COUNTS)) as u64 * 16;

const fn sample_count(counts: [u32; MIP_COUNT as usize]) -> u32 {
    let mut total = 0;
    let mut mip = 0;
    while mip < counts.len() {
        assert!(counts[mip] <= PREFILTER_CAPACITY);
        total += counts[mip];
        mip += 1;
    }
    total
}

/// How levels 1 to 6 are filtered from the refresh's sky.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ReflectionFilter {
    /// A few taps, each read from the mip chain of level 0 at its own footprint.
    Chain,
    /// Every original tap, read from the sky at full resolution.
    #[default]
    Full,
}

impl ReflectionFilter {
    pub(super) const KNOB: &str = "atmosphere.reflection filter";

    pub(super) fn from_knob(value: u32) -> Self {
        if value == 0 { Self::Chain } else { Self::Full }
    }

    /// The quality control that chooses the filter, holding the shipped choice.
    pub(super) fn knob() -> crate::contribution::QualityKnob {
        crate::contribution::QualityKnob {
            name: Self::KNOB.into(),
            effect: "Sky reflection filter: 0 reads a prepared mip chain, 1 sums the original full-resolution taps",
            value: u32::from(Self::default() == Self::Full),
            range: 0..=1,
            invalidation: crate::contribution::QualityInvalidation::None,
            governor_steps: None,
        }
    }
}

#[derive(Clone)]
pub(super) struct ReflectionPrepared {
    pub(super) cube: wgpu::Texture,
    pub(super) dfg: wgpu::Texture,
    cube_view: wgpu::TextureView,
    dfg_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    cube_pipeline: crate::runtime::ComputePipeline,
    #[cfg(target_os = "macos")]
    governed_cube_pipeline: Option<crate::runtime::ComputePipeline>,
    cube_groups: [wgpu::BindGroup; MIP_COUNT as usize],
    dfg_pipeline: crate::runtime::ComputePipeline,
    dfg_group: wgpu::BindGroup,
    samples_pipeline: crate::runtime::ComputePipeline,
    samples_group: wgpu::BindGroup,
    samples: wgpu::Buffer,
    chain: Option<Box<chain::ReflectionChain>>,
}

impl ReflectionPrepared {
    pub(super) fn new(
        device: &crate::runtime::DeviceSite,
        uniform: &wgpu::Buffer,
        charts: &[wgpu::BindGroupEntry<'_>],
        sky_sampler: &wgpu::Sampler,
    ) -> Self {
        Self::prepare(device, uniform, charts, sky_sampler, None)
    }

    pub(super) fn prepare(
        device: &crate::runtime::DeviceSite,
        uniform: &wgpu::Buffer,
        charts: &[wgpu::BindGroupEntry<'_>],
        sky_sampler: &wgpu::Sampler,
        overlay: Option<(&wgpu::TextureView, [&wgpu::Buffer; 3])>,
    ) -> Self {
        let cube = texture(device, "atmosphere specular cube", CUBE_SIZE, 6, MIP_COUNT);
        let dfg = texture(device, "atmosphere DFG", DFG_SIZE, 1, 1);
        let samples = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atmosphere prepared GGX samples"),
            size: SAMPLE_BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let cube_view = cube.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let dfg_view = dfg.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atmosphere specular trilinear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            lod_max_clamp: (MIP_COUNT - 1) as f32,
            ..Default::default()
        });
        let cube_label = if overlay.is_some() {
            "atmosphere overlay specular prefilter"
        } else {
            "atmosphere sky specular prefilter"
        };
        let cube_shader = if overlay.is_some() {
            crate::shaders::Shader::AtmosphereOverlayReflection
        } else {
            crate::shaders::Shader::AtmosphereReflection
        };
        let cube_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(cube_label),
            entries: &reflection_bindings(overlay.is_some()),
        });
        let cube_pipeline = pipeline_with_group(
            device,
            cube_label,
            "reflection_main",
            cube_shader,
            &cube_layout,
        );
        // Overlay products retain the reference projection arithmetic at
        // every cadence, including when they switch per-level encoding.
        #[cfg(target_os = "macos")]
        let governed_cube_pipeline = overlay.is_none().then(|| {
            pipeline_with_group(
                device,
                "atmosphere governed specular prefilter",
                "reflection_main",
                crate::shaders::Shader::AtmosphereGovernedReflection,
                &cube_layout,
            )
        });
        let cube_groups = std::array::from_fn(|mip| {
            let output = cube.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: u32::try_from(mip).expect("seven prepared mips"),
                mip_level_count: Some(1),
                ..Default::default()
            });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere specular mip"),
                layout: &cube_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(sky_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&output),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: samples.as_entire_binding(),
                    },
                ]
                .into_iter()
                .chain(charts.iter().cloned())
                .chain(
                    overlay
                        .into_iter()
                        .flat_map(|(view, [flags, lighting, tags])| {
                            [
                                wgpu::BindGroupEntry {
                                    binding: 5,
                                    resource: wgpu::BindingResource::TextureView(view),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 6,
                                    resource: flags.as_entire_binding(),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 7,
                                    resource: lighting.as_entire_binding(),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 8,
                                    resource: tags.as_entire_binding(),
                                },
                            ]
                        }),
                )
                .collect::<Vec<_>>(),
            })
        });
        let dfg_pipeline = pipeline(
            device,
            "atmosphere DFG integration",
            "dfg_main",
            crate::shaders::Shader::AtmosphereDfg,
            &[crate::binding::storage_texture(
                0,
                wgpu::ShaderStages::COMPUTE,
                wgpu::StorageTextureAccess::WriteOnly,
                wgpu::TextureFormat::Rgba16Float,
                wgpu::TextureViewDimension::D2,
            )],
        );
        let dfg_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmosphere DFG output"),
            layout: &dfg_pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&dfg_view),
            }],
        });
        let samples_pipeline = pipeline(
            device,
            "atmosphere GGX sample preparation",
            "prefilter_samples_main",
            crate::shaders::Shader::AtmosphereDfg,
            &[crate::binding::storage(
                1,
                wgpu::ShaderStages::COMPUTE,
                false,
                SAMPLE_BYTES,
            )],
        );
        let samples_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmosphere GGX sample output"),
            layout: &samples_pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 1,
                resource: samples.as_entire_binding(),
            }],
        });
        Self {
            cube,
            dfg,
            cube_view,
            dfg_view,
            sampler,
            cube_pipeline,
            #[cfg(target_os = "macos")]
            governed_cube_pipeline,
            cube_groups,
            dfg_pipeline,
            dfg_group,
            samples_pipeline,
            samples_group,
            samples,
            chain: None,
        }
    }

    /// Prepare the filtered chain beside the original filter, so either can be chosen
    /// between frames. `tags` holds each level's encoding when the sky has an overlay.
    pub(super) fn attach_chain(
        &mut self,
        device: &crate::runtime::DeviceSite,
        tags: Option<&wgpu::Buffer>,
    ) {
        self.chain = Some(Box::new(chain::ReflectionChain::new(device, self, tags)));
    }

    pub(super) fn chain_texture(&self) -> Option<&wgpu::Texture> {
        self.chain.as_deref().map(chain::ReflectionChain::texture)
    }

    pub(super) fn chain_encoding(&self) -> Option<&wgpu::Buffer> {
        self.chain.as_deref()?.encoding()
    }

    pub(super) fn sampled(&self) -> (&wgpu::TextureView, &wgpu::TextureView, &wgpu::Sampler) {
        (&self.cube_view, &self.dfg_view, &self.sampler)
    }

    pub(super) fn encode(
        &self,
        stage: AtmosphereStage,
        governed: bool,
        filter: ReflectionFilter,
        pass: &mut wgpu::ComputePass<'_>,
    ) -> Result<(), RenderError> {
        if stage == AtmosphereStage::Dfg {
            pass.set_pipeline(&self.dfg_pipeline);
            pass.set_bind_group(0, &self.dfg_group, &[]);
            let groups = DFG_SIZE.div_ceil(DFG_WORKGROUP_EDGE);
            pass.dispatch_workgroups(groups, groups, 1);
            pass.set_pipeline(&self.samples_pipeline);
            pass.set_bind_group(0, &self.samples_group, &[]);
            pass.dispatch_workgroups(
                PREFILTER_CAPACITY.div_ceil(PREFILTER_WORKGROUP),
                2 * MIP_COUNT,
                1,
            );
        } else {
            let AtmosphereStage::Reflection(mip) = stage else {
                return Err(RenderError::GraphPassMismatch);
            };
            let chain = match filter {
                ReflectionFilter::Full => None,
                ReflectionFilter::Chain => {
                    Some(self.chain.as_ref().ok_or(RenderError::GraphPassMismatch)?)
                }
            };
            if let Some(chain) = chain.filter(|_| mip > 0) {
                return chain.filter(mip, pass);
            }
            let group = self
                .cube_groups
                .get(mip as usize)
                .ok_or(RenderError::GraphPassMismatch)?;
            #[cfg(target_os = "macos")]
            let pipeline = self
                .governed_cube_pipeline
                .as_ref()
                .filter(|_| governed)
                .unwrap_or(&self.cube_pipeline);
            #[cfg(not(target_os = "macos"))]
            let pipeline = {
                let _ = governed;
                &self.cube_pipeline
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            let width = CUBE_SIZE >> mip;
            pass.dispatch_workgroups(width.div_ceil(CUBE_TEXELS_PER_GROUP), width, 6);
            if let Some(chain) = chain {
                chain.build(pass);
            }
        }
        Ok(())
    }
}

fn pipeline_with_group(
    device: &crate::runtime::DeviceSite,
    label: &str,
    entry: &str,
    source: crate::shaders::Shader,
    group: &wgpu::BindGroupLayout,
) -> crate::runtime::ComputePipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(group)],
        immediate_size: 0,
    });
    let module = source.compile(device, label);
    device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        module: &module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn shader_constants() -> String {
    let mut source = format!(
        "const REFLECTION_SIZE:u32={CUBE_SIZE}u;\nconst REFLECTION_MIPS:u32={MIP_COUNT}u;\nconst DFG_SAMPLES:u32={DFG_SAMPLES}u;\nconst CUBE_TEXELS_PER_GROUP:u32={CUBE_TEXELS_PER_GROUP}u;\nconst PREFILTER_SPANS=array<vec2<u32>,{MIP_COUNT}>(\n"
    );
    push_spans(&mut source, 0, PREFILTER_COUNTS);
    source.push_str(");\n");
    source
}

fn chain_constants() -> String {
    let mut source = format!(
        "const REFLECTION_CHAIN_EDGE:u32={}u;\nconst REFLECTION_CHAIN_GROUP:u32={}u;\nconst CHAIN_LANES=array<u32,{MIP_COUNT}>({});\nconst CHAIN_LEVEL_BIAS:f32={CHAIN_LEVEL_BIAS:?};\nconst CHAIN_SPANS=array<vec2<u32>,{MIP_COUNT}>(\n",
        chain::WORKGROUP_EDGE,
        chain::FILTER_GROUP,
        chain::LANES.map(|lanes| format!("{lanes}u")).join(","),
    );
    push_spans(&mut source, sample_count(PREFILTER_COUNTS), CHAIN_COUNTS);
    source.push_str(");\n");
    source
}

fn push_spans(source: &mut String, mut offset: u32, counts: [u32; MIP_COUNT as usize]) {
    use std::fmt::Write as _;
    for count in counts {
        writeln!(source, "vec2<u32>({offset}u,{count}u),").expect("write WGSL constants");
        offset += count;
    }
}

fn texture(device: &wgpu::Device, label: &str, size: u32, layers: u32, mips: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | if cfg!(all(test, feature = "creation-counters")) {
                wgpu::TextureUsages::COPY_SRC
            } else {
                wgpu::TextureUsages::empty()
            },
        view_formats: &[],
    })
}

fn reflection_bindings(overlay: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    use crate::binding;
    let compute = wgpu::ShaderStages::COMPUTE;
    let sample = wgpu::TextureSampleType::Float { filterable: true };
    let mut entries = vec![
        binding::uniform(0, compute, size_of::<crate::records::Atmosphere>() as u64),
        binding::texture(1, compute, sample, wgpu::TextureViewDimension::D2),
        binding::sampler(2, compute, wgpu::SamplerBindingType::Filtering),
        binding::storage_texture(
            3,
            compute,
            wgpu::StorageTextureAccess::WriteOnly,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureViewDimension::D2Array,
        ),
        binding::storage(4, compute, true, SAMPLE_BYTES),
    ];
    if overlay {
        entries.extend([
            binding::texture(5, compute, sample, wgpu::TextureViewDimension::Cube),
            binding::uniform(6, compute, crate::light::ENVIRONMENT_BYTES),
            binding::uniform(7, compute, super::overlay::CHART_LIGHTING_BYTES),
            binding::storage(8, compute, false, super::overlay::REFLECTION_TAGS_BYTES),
        ]);
    }
    entries
}

fn pipeline(
    device: &crate::runtime::DeviceSite,
    label: &str,
    entry: &str,
    source: crate::shaders::Shader,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> crate::runtime::ComputePipeline {
    let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    });
    pipeline_with_group(device, label, entry, source, &group)
}

/// The sky chart source, the work shared by a texel's taps and the tap lookup.
#[derive(Clone, Copy)]
pub(super) struct ReflectionCoordinates {
    common: &'static str,
    setup: &'static str,
    tap: &'static str,
}

impl ReflectionCoordinates {
    pub(super) const REFERENCE: Self = Self {
        common: wgsl!("atmosphere/common.wgsl"),
        setup: "",
        tap: "            let uv=sky_uv(direction,atmosphere.sun_lux.xyz);\n",
    };

    const GOVERNED: Self = Self {
        // Preserve the byte identity of the Metal shader used by the route proofs.
        common: wgsl!(@atmosphere_common concat!(include_str!("reflection_azimuth.wgsl"), "\n        ")),
        setup: "    let sun_phi = sun_azimuth(atmosphere.sun_lux.xyz);\n",
        tap: "            let uv=sky_uv(direction,sun_phi);\n",
    };
}

pub(crate) fn cube_source() -> String {
    cube_source_for(ReflectionCoordinates::REFERENCE)
}

pub(crate) fn governed_cube_source() -> String {
    cube_source_for(ReflectionCoordinates::GOVERNED)
}

fn cube_source_for(coordinates: ReflectionCoordinates) -> String {
    cube_source_with(
        coordinates,
        concat!(
            "fn reflection_is_cloudy() -> bool { return false; }\n",
            "fn publish_reflection_encoding(mip: u32, cloudy: bool) {}\n",
        ),
        "            radiance+=prepared.w*textureSampleLevel(reflection_sky,reflection_sampler,uv,0.0);\n",
    )
}

pub(super) fn cube_source_with(
    coordinates: ReflectionCoordinates,
    encoding: &str,
    sample: &str,
) -> String {
    let constants = shader_constants();
    let ReflectionCoordinates { common, setup, tap } = coordinates;
    let transport = concat!(
        wgsl!("atmosphere/storage.wgsl"),
        "\n",
        wgsl!("atmosphere/geometry.wgsl"),
        "\n",
    );
    let brdf = wgsl!("atmosphere/brdf.wgsl");
    let reflection = concat!(
        wgsl!(@bytes "atmosphere/reflection.wgsl"),
        wgsl!(@bytes "atmosphere/cube_direction.wgsl"),
        wgsl!(@bytes "atmosphere/reflection_lanes.wgsl"),
    );
    let taps = wgsl!(@bytes "atmosphere/reflection_taps.wgsl");
    let reduce = wgsl!(@bytes "atmosphere/reflection_reduce.wgsl");
    format!(
        "{constants}\n{transport}{common}\n{brdf}\n{encoding}\n// thrum-wgsl-source: atmosphere/reflection.wgsl\n{reflection}{setup}{taps}{tap}{sample}{reduce}\n// thrum-wgsl-end\n",
    )
}

pub(crate) fn dfg_source() -> String {
    format!(
        "const DFG_WORKGROUP_EDGE: u32 = {DFG_WORKGROUP_EDGE}u;
const PREFILTER_WORKGROUP: u32 = {PREFILTER_WORKGROUP}u;
{}
{}
{}
{}",
        shader_constants(),
        chain_constants(),
        wgsl!("atmosphere/brdf.wgsl"),
        wgsl!("atmosphere/dfg.wgsl")
    )
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(in crate::atmosphere) mod tests;
