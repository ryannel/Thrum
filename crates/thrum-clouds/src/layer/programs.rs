//! The programs that trace the clouds and fill their light cache.
//!
//! A trace calls the density read wherever it lights a sample, and a shader compiler copies each
//! call out in full. With every reader, light and cost arm of the diagnostics in one program, a
//! first start waited nearly a minute for it. So a sparse sky's programs hold what a game draws and
//! nothing else, and the ones that can change what they do while they run are made when a
//! diagnostic is first asked for.
use super::{DeckLight, Stops, TRACE, prepare::layer_shader};
use std::sync::Arc;
use thrum_render::runtime::{ComputePipeline, DeviceSite, PipelineInput};

const FILL: &str = "cloud local light cache";

const FILL_LIGHT_SHADER: &str = concat!(
    include_str!("../layer.wgsl"),
    include_str!("billow.wgsl"),
    include_str!("trace_library.wgsl"),
    include_str!("light_cache.wgsl"),
    include_str!("light_cache_fill.wgsl"),
);

const TRACE_SHADER: &str = concat!(
    include_str!("../layer.wgsl"),
    include_str!("billow.wgsl"),
    "@group(1) @binding(0) var scene_depth:texture_depth_2d;\n",
    include_str!("trace_library.wgsl"),
    include_str!("shared_light.wgsl"),
    include_str!("stop_pixels.wgsl"),
    include_str!("trace_stops.wgsl"),
    include_str!("trace.wgsl"),
);

const DISABLED_LIGHT_CACHE_STUB: &str = r"
struct CloudLightCacheSample { day: vec2<f32>, low: vec2<f32>, probes: vec3<f32>, sky_far: f32, weight: f32 }
fn cloud_light_cache_none() -> CloudLightCacheSample { return CloudLightCacheSample(vec2(0.0), vec2(0.0), vec3(0.0), 0.0, 0.0); }
fn cloud_light_cache_selected() -> bool { return false; }
fn cloud_light_cache_read(point: vec3<f32>, distance: f32, deck: f32) -> CloudLightCacheSample { return cloud_light_cache_none(); }
fn cloud_daylight_cached(world: vec3<f32>, cache: CloudLightCacheSample, distance: f32, transmission: f32, shared_sun: f32) -> CloudDaylightLight { return CloudDaylightLight(0.0, 0.0, vec3(0.0)); }
fn cloud_valley_low_cached(world: vec3<f32>, point: vec3<f32>, cache: CloudLightCacheSample, distance: f32, twilight: f32, refine: f32) -> vec2<f32> { return vec2(0.0); }
fn cloud_valley_low_cached_light(cache: CloudLightCacheSample, distance: f32, transmission: f32) -> CloudLowLight { return CloudLowLight(0.0, vec3(0.0), 0.0); }
";

const WHOLE_TRACE: &str = concat!(
    include_str!("trace_whole.wgsl"),
    "const SURFACE_PASS: bool = false;
     fn cloud_land_carry(texel: vec2<u32>, depths: vec4<f32>, distances: vec4<f32>,
                         camera: vec3<f32>) -> bool { return false; }
     fn cloud_land_defer(texel: vec2<u32>) {}
     fn cloud_land_listed(index: u32) -> vec2<u32> { return vec2(0xffffffffu); }\n",
);
const SKY_PASS: &str = concat!(
    include_str!("trace_sky.wgsl"),
    include_str!("land_history.wgsl"),
    "const SURFACE_PASS: bool = false;\n",
);
const SURFACE_PASS: &str = concat!(
    include_str!("trace_surface.wgsl"),
    include_str!("land_history.wgsl"),
    "const SURFACE_PASS: bool = true;\n",
);

/// What a trace is composed from.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent shader composition switches"
)]
pub(super) struct Shader {
    pub(super) environment: String,
    pub(super) shapes: bool,
    pub(super) stops: Stops,
    pub(super) use_textures: bool,
    /// The mailboxes of the light cache, where the clouds have one.
    pub(super) light_requests: Option<u32>,
    pub(super) local_volumes: bool,
    pub(super) has_coarse: bool,
    pub(super) deck_light: DeckLight,
}

impl Shader {
    /// Whether every sample reads the sparse levels and takes its light from the cache, so that a
    /// program can leave out all else.
    fn has_one_way(&self) -> bool {
        self.stops == Stops::SparseSky && self.has_coarse && self.light_requests.is_some()
    }

    fn keyed(&self, source: String, choices: bool) -> String {
        crate::weather_volume::choice_shader(source, self.local_volumes, self.has_coarse, choices)
    }

    /// The trace with the entry point and pass of `entries`.
    pub(super) fn trace(&self, entries: &str, choices: bool) -> String {
        let source = layer_shader(
            &self.environment,
            TRACE_SHADER,
            self.shapes,
            self.stops == Stops::PerPixel,
            false,
            self.use_textures,
        );
        let light_cache = self.light_requests.map_or_else(
            || format!("const LIGHT_CACHE_ENABLED: bool = false;\n{DISABLED_LIGHT_CACHE_STUB}"),
            |requests| {
                format!(
                    "const LIGHT_CACHE_ENABLED: bool = true;\nconst LIGHT_REQUESTS: u32 = {requests}u;\n{}",
                    include_str!("light_cache.wgsl")
                )
            },
        );
        let surface = self.stops != Stops::Centre;
        let sparse = self.stops == Stops::SparseSky;
        self.keyed(
            format!(
                "{light_cache}\n{source}\n{entries}\nconst SURFACE_STOPS: bool = {surface};\nconst SPARSE_STOPS: bool = {sparse};\n{}",
                self.deck_light.constant()
            ),
            choices,
        )
    }

    pub(super) fn whole_trace(&self) -> String {
        self.trace(WHOLE_TRACE, true)
    }

    fn fill(&self, requests: u32, choices: bool) -> String {
        let source = layer_shader(
            &self.environment,
            FILL_LIGHT_SHADER,
            false,
            false,
            false,
            self.use_textures,
        );
        self.keyed(
            format!("const LIGHT_REQUESTS: u32 = {requests}u;\n{source}"),
            choices,
        )
    }

    /// Every program of these clouds, by its entry point.
    pub(super) fn sources(&self, choices: bool) -> Vec<(&'static str, &'static str, String)> {
        let choices = choices || !self.has_one_way();
        let mut sources = if self.stops == Stops::SparseSky {
            vec![
                (
                    "cloud trace sky",
                    "trace_sky",
                    self.trace(SKY_PASS, choices),
                ),
                (
                    "cloud trace surface",
                    "trace_surface",
                    self.trace(SURFACE_PASS, choices),
                ),
            ]
        } else {
            vec![(TRACE, "trace", self.whole_trace())]
        };
        if let Some(requests) = self.light_requests {
            sources.push((FILL, "fill_light_cache", self.fill(requests, choices)));
        }
        sources
    }
}

/// How the programs are made, kept so that a diagnostic can have its own.
pub(super) struct Recipe {
    pub(super) device: DeviceSite,
    pub(super) layout: PipelineInput<wgpu::PipelineLayout>,
    pub(super) shader: Shader,
}

pub(super) struct Programs {
    /// The whole trace, or the sky's part of one whose land keeps what it had.
    pub(super) trace: ComputePipeline,
    /// The pass that keeps or lists each block of land before a sparse sky's trace.
    pub(super) surface: Option<ComputePipeline>,
    /// The local light cache's fill, sharing the trace's bindings.
    pub(super) fill_light: Option<ComputePipeline>,
    /// Whether these programs can change their reader, light and cost arm while they run.
    pub(super) choices: bool,
    recipe: Arc<Recipe>,
}

impl Recipe {
    pub(super) fn make(self: Arc<Self>, choices: bool) -> Programs {
        let mut made = self
            .shader
            .sources(choices)
            .into_iter()
            .map(|(label, entry, source)| {
                let module = self
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some(label),
                        source: wgpu::ShaderSource::Wgsl(source.into()),
                    });
                self.device.compute(&wgpu::ComputePipelineDescriptor {
                    label: Some(label),
                    layout: Some(&self.layout),
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                })
            });
        let trace = made.next().expect("every cloud layer has a trace");
        let surface = (self.shader.stops == Stops::SparseSky)
            .then(|| made.next())
            .flatten();
        let fill_light = made.next();
        drop(made);
        Programs {
            trace,
            surface,
            fill_light,
            choices: choices || !self.shader.has_one_way(),
            recipe: self,
        }
    }
}

impl Programs {
    /// Make the programs that a diagnostic needs, once. They serve every later frame too.
    pub(super) fn allow_choices(&mut self) {
        if !self.choices {
            *self = Arc::clone(&self.recipe).make(true);
        }
    }
}
