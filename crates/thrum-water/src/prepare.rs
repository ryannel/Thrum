mod carried;
pub(crate) mod hollow_tiles;
mod mesh;
mod portable;
use super::river_work;
pub(super) mod support;
pub(super) use carried::Carried;
#[cfg(not(target_arch = "wasm32"))]
mod mirror_bindings;
#[cfg(not(target_arch = "wasm32"))]
use mirror_bindings::Bindings;

use super::{
    Profile, RAIN_STREAKS_PASS, SURFACE_PASS,
    caustics::{Caustics, shafts},
    falls,
    foam::{self, Foam},
    interaction::{self, Interaction},
    map_gpu::{self, MapGpu},
    optics::{self, Gather, mirror::Mirrors},
    overlay::depth::Depth,
    query::{self, QueryMailbox, Readback},
    rain::Rain,
    surf::{SurfGpu, cache::Cache},
    underwater::{
        cut_gpu::{self, Cut},
        history::History,
    },
};
use std::ops::Range;
use thrum_render::binding;
use thrum_render::{
    atmosphere::EnvironmentProducts,
    contribution::{AfterOpaqueKind, AfterOpaquePass, EffectCadence, EffectGraph, SceneSurface},
    runtime::DeviceSite,
};

const WET_GROUND_BINDING: u32 = 26;

pub(crate) const SEA_RING_HALF_WIDTH: i32 = 32;
// A joined chart uses the same half-metre lattice as the sea throughout
// the near view. This keeps the two displaced triangulations coincident
// where the draw switches at the drowned edge.
pub(crate) const TIDAL_RING_HALF_WIDTHS: [i32; 4] = [184, 104, 64, 40];
pub(crate) const SURF_FINE_RING_HALF_WIDTH: i32 = 64;
pub(crate) const SURF_HALF_METRE_RING_HALF_WIDTH: i32 = 240;
// Low retains the full quarter-metre mesh within 16 m. Its half-metre ring
// meets the metre grid at 40 m, reusing the centre of the same allocation.
pub(crate) const REDUCED_SURF_HALF_WIDTH: i32 = 80;
pub(crate) const SURF_METRE_RING_HALF_WIDTH: i32 = 128;
pub(crate) const SURF_TWO_METRE_RING_HALF_WIDTH: i32 = 72;
pub(crate) const SURF_FOUR_METRE_RING_HALF_WIDTH: i32 = 40;
pub(crate) const SURF_EIGHT_METRE_RING_HALF_WIDTH: i32 = 40;

pub(super) struct Prepared {
    pub(super) caustics: Option<Caustics>,
    pub(super) shafts: Option<shafts::Shafts>,
    pub(super) ambient: Option<thrum_sea::Ambient>,
    pub(super) ambient_passes: usize,
    pub(super) wave_history: Option<super::wave_history::WaveHistory>,
    pub(super) rain: Option<Rain>,
    pub(super) query: Option<Readback>,
    pub(super) interaction: Option<Interaction>,
    pub(super) foam: Option<Foam>,
    pub(super) sheet: Option<falls::Sheet>,
    pub(super) plunges: Option<falls::Plunges>,
    pub(super) environment: EnvironmentProducts,
    pub(super) gather: Option<Gather>,
    pub(super) mirrors: Option<Mirrors>,
    pub(super) mirror_visibility: Option<optics::mirror::visibility::Visibility>,
    #[cfg(not(target_arch = "wasm32"))]
    surface_bindings: Option<Bindings>,
    #[cfg(not(target_arch = "wasm32"))]
    overlay_bindings: Option<Bindings>,
    #[cfg(not(target_arch = "wasm32"))]
    film_mirror_bindings: Option<Bindings>,
    pub(super) pipeline: wgpu::RenderPipeline,
    pub(super) river_pipeline: Option<wgpu::RenderPipeline>,
    pub(super) film: Option<wgpu::RenderPipeline>,
    pub(super) film_group: Option<wgpu::BindGroup>,
    overlay: Option<wgpu::RenderPipeline>,
    overlay_inputs: Option<wgpu::BindGroup>,
    pub(super) overlay_depth: Option<Depth>,
    pub(super) query_markers: Option<super::overlay::QueryMarkers>,
    spray: Option<wgpu::RenderPipeline>,
    rain_streaks: Option<wgpu::RenderPipeline>,
    rain_streaks_group: Option<wgpu::BindGroup>,
    pub(super) surface_sampled_textures: Option<usize>,
    pub(super) wet_ground: Option<thrum_render::wetness::PreparedWetness>,
    standing_film: bool,
    pub(super) underwater: Option<UnderwaterPipelines>,
    pub(super) parameters: wgpu::Buffer,
    pub(super) group: wgpu::BindGroup,
    pattern: Option<Pattern>,
    pub(super) mesh: wgpu::Buffer,
    pub(super) vertices: u32,
    pub(super) rest_mesh: Option<super::underwater::RestMesh>,
    pub(super) lens_cut: Option<Cut>,
    pub(super) lens_history: Option<History>,
    pub(super) queue: wgpu::Queue,
    pub(super) map: Option<MapGpu>,
    pub(super) surf: Option<SurfGpu>,
    pub(super) surf_cache: Option<Cache>,
    pub(super) bodies: Vec<(String, u32)>,
    pub(super) indices: Option<wgpu::Buffer>,
    pub(super) draws: Vec<WaterDraw>,
    pub(super) surface_indices: [usize; 2],
    pub(super) river_work: Option<wgpu::Buffer>,
    // Encoding borrows the contribution immutably. Only publish this
    // scalar with the matching successful submission.
    pub(super) recorded_indices: std::sync::atomic::AtomicUsize,
    pub(super) hollow_tiles: Option<hollow_tiles::HollowTiles>,
}
pub(super) struct UnderwaterPipelines {
    pub(super) surface: wgpu::RenderPipeline,
    pub(super) river: Option<wgpu::RenderPipeline>,
    pub(super) through_lens: wgpu::RenderPipeline,
    pub(super) lens_medium: wgpu::RenderPipeline,
}

struct SurfacePipelines {
    sampled_textures: Option<usize>,
    sheet: wgpu::RenderPipeline,
    river: Option<wgpu::RenderPipeline>,
    film: Option<wgpu::RenderPipeline>,
    overlay: Option<wgpu::RenderPipeline>,
    spray: Option<wgpu::RenderPipeline>,
    rain_streaks: Option<wgpu::RenderPipeline>,
    underwater: Option<UnderwaterPipelines>,
    lens_shader: Option<thrum_render::runtime::PipelineInput<wgpu::ShaderModule>>,
    caustics: Option<Caustics>,
}

struct Pattern {
    device: DeviceSite,
    layout: wgpu::BindGroupLayout,
    samplers: FieldSamplers,
    shaft_image: Option<shafts::Image>,
    bound: Option<(u64, wgpu::BindGroup)>,
    submitted: Option<u64>,
}
fn declaration(gather: bool) -> AfterOpaquePass {
    AfterOpaquePass {
        name: SURFACE_PASS.into(),
        kind: AfterOpaqueKind::Render,
        cadence: EffectCadence::EveryFrame,
        accesses: Vec::new(),
        depth: false,
        write_depth: true,
        refraction: false,
        images: if gather {
            optics::sampled(0)
        } else {
            thrum_render::contribution::AfterOpaqueImages::None
        },
    }
}
fn film_declaration(standing_water: bool) -> AfterOpaquePass {
    AfterOpaquePass {
        name: "shore film".into(),
        depth: true,
        write_depth: false,
        images: if standing_water {
            optics::sampled(0)
        } else {
            thrum_render::contribution::AfterOpaqueImages::None
        },
        ..declaration(false)
    }
}
fn overlay_declaration() -> AfterOpaquePass {
    AfterOpaquePass {
        name: "water field overlay".into(),
        kind: AfterOpaqueKind::PreTone,
        write_depth: false,
        ..declaration(false)
    }
}
fn spray_declaration() -> AfterOpaquePass {
    AfterOpaquePass {
        name: "water crest spray".into(),
        depth: true,
        write_depth: false,
        ..declaration(false)
    }
}
fn rain_streaks_declaration() -> AfterOpaquePass {
    AfterOpaquePass {
        name: RAIN_STREAKS_PASS.into(),
        cadence: EffectCadence::Skippable,
        depth: true,
        write_depth: false,
        ..declaration(false)
    }
}
impl Prepared {
    fn surface_index(&self) -> usize {
        self.before_lens_history_index()
            + usize::from(self.shafts.is_some())
            + 2 * usize::from(self.lens_history.is_some())
    }

    fn before_lens_history_index(&self) -> usize {
        self.gather_index()
            + usize::from(self.gather.is_some())
            + usize::from(self.film.is_some())
            + usize::from(self.lens_cut.is_some())
    }

    pub(super) fn lens_resolve_index(&self) -> Option<usize> {
        self.lens_history
            .as_ref()
            .map(|_| self.before_lens_history_index())
    }

    pub(super) fn lens_compare_index(&self) -> Option<usize> {
        self.lens_history.as_ref().map(|_| self.surface_index() - 1)
    }

    pub(super) fn spray_index(&self) -> Option<usize> {
        self.spray.as_ref().map(|_| self.surface_index() + 1)
    }

    pub(super) fn rain_streaks_index(&self) -> Option<usize> {
        self.rain_streaks
            .as_ref()
            .map(|_| self.surface_index() + usize::from(self.spray.is_some()) + 1)
    }

    pub(super) fn overlay_depth_index(&self) -> Option<usize> {
        self.overlay_depth
            .as_ref()
            .map(|_| self.diagnostics_index())
    }

    pub(super) fn overlay_index(&self) -> Option<usize> {
        self.overlay
            .as_ref()
            .map(|_| self.diagnostics_index() + usize::from(self.overlay_depth.is_some()))
    }

    fn diagnostics_index(&self) -> usize {
        self.surface_index()
            + usize::from(self.spray.is_some())
            + usize::from(self.rain_streaks.is_some())
            + 1
    }

    pub(super) fn draw_spray(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &thrum_render::contribution::ContributionFrame,
        crest: bool,
    ) {
        let foam = self.foam.as_ref().expect("prepared spray");
        if !crest && !foam.contact_visible() {
            return;
        }
        let pipeline = self.spray.as_ref().expect("prepared spray pass");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(
            2,
            self.environment
                .group(frame.exposure_side)
                .expect("exposure side"),
            &[],
        );
        pass.set_bind_group(3, self.render_group(), &[]);
        if crest {
            let (vertices, instances) = foam.spray_draw();
            pass.draw(0..vertices, 0..instances);
        }
        foam.draw_contact(pass);
    }

    pub(super) fn draw_rain_streaks(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &thrum_render::contribution::ContributionFrame,
    ) {
        let pipeline = self
            .rain_streaks
            .as_ref()
            .expect("prepared rain streaks pass");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(
            2,
            self.environment
                .group(frame.exposure_side)
                .expect("exposure side"),
            &[],
        );
        pass.set_bind_group(
            3,
            self.rain_streaks_group
                .as_ref()
                .unwrap_or_else(|| self.render_group()),
            &[],
        );
        pass.draw(0..6, 0..Rain::STREAK_COUNT);
    }

    pub(super) fn draw_overlay(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &thrum_render::contribution::ContributionFrame,
        reduced: bool,
        displacement: [f32; 2],
    ) {
        let Some((pipeline, indices)) = self.overlay.as_ref().zip(self.indices.as_ref()) else {
            return;
        };
        pass.set_pipeline(pipeline);
        if let Some(inputs) = &self.overlay_inputs {
            pass.set_bind_group(1, inputs, &[]);
        }
        pass.set_bind_group(
            2,
            self.environment
                .group(frame.exposure_side)
                .expect("exposure side"),
            &[],
        );
        pass.set_bind_group(3, self.render_group(), &[]);
        pass.set_vertex_buffer(0, self.mesh.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        for draw in &self.draws {
            let triangles = draw.indices(reduced);
            if !triangles.is_empty() && draw.visible(frame, displacement) {
                pass.draw_indexed(triangles, 0, 0..1);
            }
        }
    }
    pub(super) fn film_reader(&self) -> Option<optics::BodyBounds> {
        self.wet_ground
            .as_ref()
            .filter(|_| self.standing_film)
            .and_then(super::wet_ground::film_bounds)
    }

    pub(super) fn render_group(&self) -> &wgpu::BindGroup {
        self.pattern
            .as_ref()
            .and_then(|pattern| pattern.bound.as_ref())
            .map_or(&self.group, |(_, group)| group)
    }

    pub(super) fn record_pattern(
        &mut self,
        lease: &thrum_asset_gpu::ProductLease,
        generation: u64,
    ) -> bool {
        let Some(pattern) = &mut self.pattern else {
            return false;
        };
        let offer = lease.offered();
        let product = offer
            .as_ref()
            .and_then(|set| set.products.first())
            .filter(|product| product.device_generation == generation);
        let serial = product.map(|product| product.serial);
        if pattern.bound.as_ref().map(|(serial, _)| *serial) != serial {
            pattern.bound = product.map(|product| {
                let view = self.map.as_ref().map(MapGpu::view);
                let mut entries = field_entries(
                    &self.parameters,
                    self.ambient.as_ref().map(thrum_sea::Ambient::surface_views),
                    Some(&pattern.samplers),
                    self.map.as_ref().zip(view.as_ref()),
                    self.interaction.as_ref(),
                );
                if let Some(rain) = &self.rain {
                    entries.extend(rain.entries());
                }
                entries.extend(self.foam.as_ref().expect("foam pattern").sample_entries());
                entries.push(pattern_entry(&product.view));
                if let Some(cache) = &self.surf_cache {
                    entries.push(cache.surface_entry());
                }
                if let Some(gather) = &self.gather {
                    entries.push(optics::entry(&gather.buffer));
                }
                if let Some(wet) = &self.wet_ground {
                    entries.push(wet.entry(WET_GROUND_BINDING));
                }
                if let Some(cut) = &self.lens_cut {
                    entries.extend(cut.render_entries(&self.mesh));
                }
                if let Some(image) = &pattern.shaft_image {
                    entries.push(image.read_entry());
                }
                if let Some(interaction) = &self.interaction {
                    entries.extend(interaction.history_entries());
                }
                if let Some(history) = &self.wave_history {
                    entries.extend(history.entries());
                }
                if let Some(history) = &self.lens_history {
                    entries.extend(history.entries());
                }
                if let Some(work) = &self.river_work {
                    entries.push(river_work::entry(work));
                }
                if let Some(mirrors) = &self.mirrors {
                    entries.extend(mirrors.entries());
                }
                (
                    product.serial,
                    pattern
                        .device
                        .create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("water field with foam pattern"),
                            layout: &pattern.layout,
                            entries: &entries,
                        }),
                )
            });
        }
        serial != pattern.submitted
    }

    pub(super) fn submit_pattern(&mut self) -> (Option<u64>, bool) {
        self.pattern.as_mut().map_or((None, false), |pattern| {
            let serial = pattern.bound.as_ref().map(|(serial, _)| *serial);
            let changed = serial != pattern.submitted;
            pattern.submitted = serial;
            (serial, changed)
        })
    }

    pub(super) fn surf_cache_index(&self) -> usize {
        self.ambient_passes + usize::from(self.interaction.is_some())
    }

    pub(super) fn rain_offset(&self) -> usize {
        self.surf_cache_index()
            + usize::from(self.surf_cache.is_some())
            + usize::from(self.foam.is_some())
    }

    pub(super) fn shaft_index(&self) -> Option<usize> {
        self.shafts
            .as_ref()
            .map(|_| self.before_lens_history_index() + usize::from(self.lens_history.is_some()))
    }

    pub(super) fn mirror_index(&self) -> Option<usize> {
        self.mirrors.as_ref().map(|_| 0)
    }

    pub(super) fn mirror_visibility_index(&self) -> Option<usize> {
        self.mirror_visibility
            .as_ref()
            .map(|_| usize::from(self.mirrors.is_some()))
    }

    pub(super) fn sheet_offset(&self) -> usize {
        usize::from(self.mirrors.is_some()) + usize::from(self.mirror_visibility.is_some())
    }

    pub(super) fn gather_index(&self) -> usize {
        self.sheet_offset() + 2 * usize::from(self.sheet.is_some())
    }

    pub(super) fn graph(&self) -> EffectGraph {
        let mut graph = self
            .ambient
            .as_ref()
            .map_or_else(EffectGraph::default, thrum_sea::Ambient::graph);
        graph.late_sun_visibility = self
            .map
            .as_ref()
            .is_some_and(|map| map.hollows_entry().is_some() || map.has_rivers());
        let wake = self
            .interaction
            .as_ref()
            .map(|interaction| interaction.declare(&mut graph));
        if self.query.is_some() {
            Readback::declare(self.ambient.as_ref(), &mut graph, wake.clone());
        }
        let surface_gather = self.gather.as_ref().is_some_and(|gather| gather.surface);
        let mut surface = declaration(surface_gather);
        let gather_index = self.gather_index();
        if surface_gather {
            surface.images = optics::sampled(gather_index);
        }
        surface.accesses = self
            .ambient
            .as_ref()
            .map_or_else(Vec::new, thrum_sea::Ambient::filtered_accesses);
        surface.accesses.extend(wake.clone());
        let caustic_reads = self.caustics.as_ref().map(|_| surface.accesses.clone());
        let surf_cache = self
            .surf_cache
            .as_ref()
            .map(|cache| cache.declare(&mut graph));
        let foam_read = self
            .foam
            .as_ref()
            .map(|foam| foam.declare(&mut graph, surface.accesses.clone()));
        surface.accesses.extend(foam_read.clone());
        if let Some(rain) = &self.rain {
            surface.accesses.extend(rain.bands.declare(&mut graph));
        }
        graph.opaque_reads.clear();
        let caustic_field = self
            .caustics
            .as_ref()
            .zip(caustic_reads.as_ref())
            .and_then(|(caustics, reads)| caustics.declare(&mut graph, reads));
        if let Some(mirrors) = &self.mirrors {
            surface.accesses.extend(mirrors.declare(&mut graph));
        }
        // The mirror filter only reads secondary views. Sample main opaque
        // depth before the sheet or the water surface can write to it.
        if let Some(visibility) = &self.mirror_visibility {
            visibility.declare(&mut graph);
        }
        if self.sheet.is_some() {
            let mut sheet = falls::declaration(false);
            sheet.accesses.extend(wake);
            sheet.accesses.extend(foam_read);
            let mut translucent = falls::declaration(true);
            translucent.accesses.clone_from(&sheet.accesses);
            graph.after_opaque.extend([sheet, translucent]);
        }
        if self.gather.is_some() {
            graph.after_opaque.push(optics::declaration());
        }
        if self.film.is_some() {
            let mut film = film_declaration(self.standing_film);
            if self.standing_film {
                film.images = optics::sampled(gather_index);
            }
            film.accesses.clone_from(&surface.accesses);
            graph.after_opaque.push(film);
        }
        surface.accesses.extend(surf_cache);
        if let Some(cut) = &self.lens_cut {
            use thrum_render::{
                contribution::EffectAccess,
                graph::{AccessKind, ResourceDescriptor, ResourceScope},
            };
            let buffer = cut.output();
            let resource = graph.resources.len();
            graph.resources.push((
                ResourceDescriptor::Buffer {
                    bytes: buffer.size(),
                    usage: buffer.usage(),
                },
                ResourceScope::Persistent {
                    owner: 0x6c65_6e73,
                    epoch: 0,
                    initialized: true,
                },
            ));
            let read = EffectAccess {
                resource,
                range: 0..buffer.size(),
                kind: AccessKind::StorageRead,
                view: None,
                history: None,
            };
            let mut pass = Cut::declaration();
            pass.accesses.clone_from(&surface.accesses);
            pass.accesses.push(EffectAccess {
                kind: AccessKind::StorageWrite,
                ..read.clone()
            });
            // Its roster index follows the gather, before either water draw.
            graph
                .after_opaque
                .insert(gather_index + usize::from(self.gather.is_some()), pass);
            surface.accesses.push(read);
        }
        let lens_coverage = self
            .lens_history
            .as_ref()
            .map(|history| history.declare(&mut graph, &surface.accesses));
        if let Some((shafts, field)) = self.shafts.as_ref().zip(caustic_field) {
            let read = shafts.declare(&mut graph, field, &surface.accesses, gather_index);
            surface.accesses.push(read);
        }
        if let Some(read) = lens_coverage {
            let mut reject = History::compare_pass();
            reject.accesses.push(read.clone());
            graph.after_opaque.push(reject);
            surface.accesses.push(read);
        }
        let surface_accesses = surface.accesses.clone();
        if let Some(work) = &self.river_work {
            surface.accesses.push(river_work::declare(work, &mut graph));
        }
        graph.after_opaque.push(surface);
        if self.spray.is_some() {
            let mut spray = spray_declaration();
            spray.accesses.clone_from(&surface_accesses);
            graph.after_opaque.push(spray);
        }
        if self.rain_streaks.is_some() {
            let mut streaks = rain_streaks_declaration();
            streaks.accesses.clone_from(&surface_accesses);
            graph.after_opaque.push(streaks);
        }
        if self.overlay.is_some() {
            let mut overlay = overlay_declaration();
            overlay.accesses = surface_accesses;
            if let Some(depth) = &self.overlay_depth {
                overlay.accesses.push(depth.declare(&mut graph));
            }
            graph.after_opaque.push(overlay);
        }
        graph
    }
}
#[expect(
    clippy::too_many_lines,
    reason = "one preparation transaction for shared water resources and pipelines"
)]
pub(super) fn new(
    surface: &SceneSurface<'_>,
    (profile, caustic_projection): (Profile, super::CausticProjection),
    map: &thrum_water_model::Map,
    mapped: bool,
    long_components: usize,
    (live_waves, static_crests, chart_reach): (bool, bool, Option<f32>),
    field_overlay: Option<&super::OverlaySelection>,
    mailbox: Option<QueryMailbox>,
    interaction: Option<interaction::Mailbox>,
    previous_interaction: Option<interaction::Report>,
    whitewater: Option<(foam::Whitewater, foam::Report)>,
    (measure_surf_work, lens_tap, measure_river_work): (bool, Option<&super::LensTap>, bool),
    (falls, gather_tap): (Option<&falls::Falls>, Option<&optics::GatherTap>),
    (thrown_water, carried, lent_pattern): (bool, Option<Carried>, bool),
) -> Result<Prepared, String> {
    let device = surface.device;
    let carried = carried.unwrap_or_default();
    let map_gpu = carried::map(carried.map, surface, mapped.then_some(map))?;
    let surf = carried::surf(carried.surf, surface, map, mapped && !profile.omit_waves)?;
    let tidal_grid = mapped && map.surf_profile().is_none() && has_tidal_join(map);
    let overlay_depth = field_overlay.and_then(|_| Depth::new(surface));
    let overlay_surf = surf.as_ref().filter(|_| field_overlay.is_some());
    #[cfg(not(target_arch = "wasm32"))]
    let mut overlay_bindings = None;
    let overlay_inputs = (overlay_surf.is_some() || overlay_depth.is_some()).then(|| {
        let mut bindings = Vec::new();
        let mut entries = Vec::new();
        if let Some(surf) = overlay_surf {
            bindings.extend_from_slice(&SurfGpu::layout(0, wgpu::ShaderStages::FRAGMENT)[..3]);
            entries.extend_from_slice(&surf.entries(0)[..3]);
        }
        if let Some(depth) = &overlay_depth {
            bindings.push(Depth::layout());
            entries.push(depth.entry());
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water overlay inputs"),
            entries: &bindings,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water overlay inputs"),
            layout: &layout,
            entries: &entries,
        });
        #[cfg(not(target_arch = "wasm32"))]
        if overlay_depth.is_some() {
            overlay_bindings = Some(Bindings::new(device, &layout, &entries));
        }
        (layout, group)
    });
    let mut geometry = surface_mesh(
        mapped.then_some(map),
        tidal_grid,
        surf.is_some(),
        profile.underwater,
        chart_reach.filter(|_| surf.is_none() && !live_waves && !static_crests),
    );
    geometry.prepare_spans();
    let count = u32::try_from(geometry.vertices.len()).map_err(|e| e.to_string())?;
    let (mesh, indices) = geometry.upload(device, surf.is_some() || profile.underwater)?;
    let surf_cache = surf
        .as_ref()
        .map(|surf| {
            let section = profile
                .optics
                .and_then(|_| map.surf_profile()?.section.breaker());
            Cache::new(
                (device, surface.queue),
                map_gpu.as_ref().expect("mapped surf"),
                (surf, section),
                &mesh,
                count,
                (whitewater.is_some() || field_overlay.is_some())
                    .then(|| (map.bed().lattice().2, whitewater.is_some())),
                measure_surf_work,
            )
        })
        .transpose()
        .map_err(|error| error.to_string())?;
    let flow_profile = (mapped && !profile.omit_waves)
        .then(|| map.flow_bands())
        .flatten();
    let ambient = if profile.omit_waves {
        None
    } else if let Some(ambient) = carried.ambient {
        Some(ambient)
    } else {
        Some(
            if let Some(flow) = flow_profile {
                thrum_sea::Ambient::with_flow_bands(
                    device,
                    surface.queue,
                    profile.waves,
                    map.rain().is_some(),
                    flow,
                )
            } else if map.rain().is_some() {
                thrum_sea::Ambient::with_rain(device, profile.waves)
            } else if live_waves {
                thrum_sea::Ambient::with_live_forcing(device, profile.waves)
            } else {
                thrum_sea::Ambient::new(device, profile.waves)
            }
            .map_err(|error| error.to_string())?,
        )
    };
    let ambient_passes = ambient
        .as_ref()
        .map_or(0, |ambient| ambient.graph().passes.len());
    let flow = flow_profile
        .zip(
            ambient
                .as_ref()
                .and_then(thrum_sea::Ambient::flow_first_layer),
        )
        .map(|(flow, first)| (flow.profile(), first));
    let wind_samplers = (ambient.is_some() || whitewater.is_some())
        .then(|| field_samplers(surface, 0.0, ambient.is_some()));
    let rain = map
        .rain()
        .zip(ambient.as_ref())
        .map(|(model, ambient)| {
            Rain::new(
                device,
                surface.queue,
                model,
                ambient.filtered_texture(0).expect("cascade array"),
                wind_samplers
                    .as_ref()
                    .expect("wind samplers")
                    .periodic
                    .clone(),
            )
        })
        .transpose()?;
    let interaction = carried.interaction.or_else(|| {
        interaction.map(|mailbox| {
            Interaction::new(
                device,
                mailbox,
                previous_interaction.unwrap_or_default(),
                map_gpu.as_ref().is_some_and(MapGpu::has_rivers)
                    && map_gpu::varying_river_current(map),
            )
        })
    });
    let marker_capacity = mailbox
        .as_ref()
        .filter(|_| field_overlay.is_some())
        .map(QueryMailbox::marker_capacity)
        .filter(|&count| count > 0);
    let query = if let Some(query) = carried.query {
        Some(query)
    } else if let Some(mailbox) = mailbox {
        mailbox.set_rain_tracks(map_gpu.as_ref());
        let rivers = map_gpu.as_ref().is_some_and(MapGpu::has_rivers);
        query::validate(
            profile.query.expect("enabled query limits"),
            &surface.limits,
            surf.is_some(),
            interaction.is_some(),
            rivers,
            flow,
        )?;
        let query_map = surf
            .as_ref()
            .map(|surf| MapGpu::new(device, surface.queue, map).map(|map| (map, surf)))
            .transpose()
            .map_err(|error| error.to_string())?;
        Some(Readback::new(
            device,
            ambient.as_ref(),
            mailbox,
            interaction.as_ref(),
            query_map,
            long_components,
            map.body(1).is_none(),
            rivers,
            flow,
        ))
    } else {
        None
    };
    let plunge_capacity = falls.map(|config| {
        config
            .records
            .iter()
            .map(|(_, record)| record.segment_capacity())
            .sum::<usize>()
    });
    let projection = surface
        .wetness
        .filter(|wet| wet.uses(super::wet_ground::SOURCE));
    let standing_film = !profile.omit_standing_film
        && mapped
        && projection.is_some()
        && map_gpu
            .as_ref()
            .is_some_and(|map| map.hollows_entry().is_some());
    let wet_ground = projection.filter(|_| standing_film || mapped && whitewater.is_some());
    let gathers = profile.optics.is_some() || standing_film;
    let parameters = carried::parameters(carried.parameters, device);
    let mut entries: Vec<_> = (0..5)
        .filter(|&binding| {
            binding == 0 || ambient.is_some() || binding == 3 && whitewater.is_some()
        })
        .map(|binding| {
            let visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
            if binding == 0 {
                binding::uniform(binding, visibility, 0)
            } else if binding <= 2 {
                binding::texture(
                    binding,
                    visibility,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2Array,
                )
            } else {
                binding::sampler(binding, visibility, wgpu::SamplerBindingType::Filtering)
            }
        })
        .collect();
    if mapped {
        let stages = wgpu::ShaderStages::VERTEX_FRAGMENT;
        entries.extend(map_gpu.as_ref().expect("mapped water").bindings(stages));
        entries.extend(
            map_gpu
                .as_ref()
                .and_then(|map| map.hollows_bindings(stages)),
        );
    }
    if interaction.is_some() {
        entries.extend(Interaction::sample_layout(
            7,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
        ));
    }
    let map_view = map_gpu.as_ref().filter(|_| mapped).map(MapGpu::view);
    let mut bindings = field_entries(
        &parameters,
        ambient.as_ref().map(thrum_sea::Ambient::filtered_views),
        wind_samplers.as_ref(),
        map_gpu.as_ref().zip(map_view.as_ref()),
        interaction.as_ref(),
    );
    let spray = thrown_water;
    let mut carried_foam = carried.foam;
    let foam = if carried_foam
        .as_ref()
        .is_some_and(|foam| foam.has_spray() == spray)
    {
        carried_foam
    } else {
        whitewater.map(|(settings, report)| {
            if flow.is_some() {
                bindings[1].resource = wgpu::BindingResource::TextureView(
                    ambient.as_ref().expect("flow bands").query_view(),
                );
            }
            let mut foam = Foam::new(
                device,
                settings,
                report,
                &entries,
                &bindings,
                interaction.is_some(),
                surf.as_ref(),
                map_gpu.as_ref(),
                flow,
                plunge_capacity,
                ambient.is_some(),
                spray,
                carried_foam.as_ref(),
            );
            if let Some(previous) = carried_foam.take() {
                foam.inherit_stocks(previous);
            }
            foam
        })
    };
    let shared_samplers = rain
        .as_ref()
        .map(|_| field_samplers(surface, f32::from(thrum_sea::rain::WIND_BASE_MIP), true));
    let samplers = shared_samplers.as_ref().or(wind_samplers.as_ref());
    if rain.is_some() || flow.is_some() {
        bindings[1].resource = wgpu::BindingResource::TextureView(
            &ambient.as_ref().expect("wave arrays").surface_views()[0],
        );
        bindings[3].resource =
            wgpu::BindingResource::Sampler(&samplers.expect("wave samplers").periodic);
    }
    let fallback = foam.as_ref().map(|_| fallback_pattern(device));
    if let (Some(foam), Some(fallback)) = (&foam, &fallback) {
        entries.extend(Foam::sample_layout().map(|mut entry| {
            if live_waves || static_crests || spray {
                entry.visibility |= wgpu::ShaderStages::VERTEX;
            }
            entry
        }));
        entries.push(binding::texture(
            12,
            wgpu::ShaderStages::FRAGMENT,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2,
        ));
        bindings.extend(foam.sample_entries());
        bindings.push(pattern_entry(fallback));
    }
    if let Some(cache) = &surf_cache {
        entries.push(cache.surface_binding());
        bindings.push(cache.surface_entry());
    }
    if gathers {
        entries.push(optics::uniform(wgpu::ShaderStages::FRAGMENT));
    }
    let separate_film = standing_film && foam.is_none();
    if let Some(wet) = wet_ground.filter(|_| !separate_film) {
        entries.push(thrum_render::wetness::PreparedWetness::layout(
            WET_GROUND_BINDING,
        ));
        bindings.push(wet.entry(WET_GROUND_BINDING));
    }
    if let Some(rain) = &rain {
        entries.extend(Rain::bindings());
        bindings.extend(rain.entries());
    }
    let lens_buffers = geometry
        .rest_mesh
        .as_ref()
        .map(|rest| cut_gpu::Buffers::new(device, rest, mesh.size()))
        .transpose()?;
    if let Some(buffers) = &lens_buffers {
        entries.extend(cut_gpu::Buffers::render_bindings());
        bindings.extend(buffers.render_entries(&mesh));
    }
    let lens_history = lens_buffers
        .as_ref()
        .map(|_| History::new(surface, lens_tap));
    if let Some(history) = &lens_history {
        entries.extend(History::layout());
        bindings.extend(history.entries());
    }
    let shaft_image = (profile.shafts
        && profile.caustics
        && profile.underwater
        && surface.sun_path.is_some()
        && gathers)
        .then(|| shafts::Image::new(device));
    if let Some(image) = &shaft_image {
        entries.push(shafts::Image::read_layout());
        bindings.push(image.read_entry());
    }
    if let Some(interaction) = &interaction {
        entries.extend(Interaction::history_layout());
        bindings.extend(interaction.history_entries());
    }
    let wave_history = ambient
        .as_ref()
        .map(|ambient| super::wave_history::WaveHistory::new(device, ambient, rain.is_some()));
    if let Some(history) = &wave_history {
        entries.extend(super::wave_history::WaveHistory::layout());
        bindings.extend(history.entries());
    }
    if profile.scene_mirror {
        entries.extend(Mirrors::layout());
    }
    // The surface reads the Ground band unless its own bindings with the band's exceed a
    // per-stage limit, as the mapped surface's do on WebGPU's portable limits.
    let environment = surface
        .environment_products_for_receiver(&[&[&declaration(gathers).input_entries(), &entries]])
        .ok_or("water needs the scene's physical environment")?;
    // A mapped river with local disturbances, caustics and both mirror planes can
    // use one more sampled texture than WebGPU provides. Store the same f32 depth
    // samples after the existing mirror records. The colour array gives the layer stride.
    let mut lens_entries = None;
    let mirrors = if profile.scene_mirror {
        let inputs = declaration(gathers).input_entries();
        let counts = binding::StageBindings::count(
            [
                surface.view_entries,
                environment.layout_entries(),
                &inputs,
                &entries,
            ],
            wgpu::ShaderStages::FRAGMENT,
        );
        let buffered =
            counts.sampled_textures > surface.limits.max_sampled_textures_per_shader_stage;
        if buffered {
            Mirrors::pack_depth(&mut entries);
        }
        let fits = |entries: &[wgpu::BindGroupLayoutEntry]| {
            binding::StageBindings::fit_every_stage(
                &[
                    surface.view_entries,
                    environment.layout_entries(),
                    &inputs,
                    entries,
                ],
                &surface.limits,
            )
        };
        let can_repack = mapped
            && lens_buffers.is_some()
            && profile.optics.is_some()
            && rain.is_none()
            && !standing_film;
        if !fits(&entries) && can_repack {
            // Lens geometry is consumed in separate compute pipelines.
            // Its three fragment slots can read existing draw records
            // as storage on a receiver with both cloud charts bound.
            if !lent_pattern && foam.is_some() {
                entries.retain(|entry| entry.binding != 12);
                bindings.retain(|entry| entry.binding != 12);
            }
            lens_entries = Some(entries.clone());
            portable::draw_layout(&mut entries, fits);
        }
        if !fits(&entries) {
            return Err(
                "water mirror exceeds the device's binding budget after packing depth".into(),
            );
        }
        Some(Mirrors::new(surface, buffered)?)
    } else {
        None
    };
    if let Some(mirrors) = &mirrors {
        bindings.extend(mirrors.entries());
    }
    // A mandatory layout change can leave exactly a texture and
    // uniform free for Ground. Ask the same receiver policy about
    // the final layout before assembling the surface and lens code.
    let environment = if lens_entries.is_some() && environment.reads_ground_band() == Some(false) {
        surface
            .environment_products_for_receiver(&[&[
                &declaration(gathers).input_entries(),
                &entries,
            ]])
            .ok_or("water needs the scene's physical environment")?
    } else {
        environment
    };
    let query_markers = marker_capacity
        .map(|count| super::overlay::QueryMarkers::new(surface, &environment, count));
    let library = receiver_environment(&environment);
    let gather = gathers.then(|| {
        Gather::new(
            surface,
            &environment,
            profile.optics.unwrap_or_default(),
            &library,
            profile.underwater,
            (profile.optics.is_some(), falls.is_some()),
            gather_tap,
        )
    });
    if let Some(gather) = &gather {
        bindings.push(optics::entry(&gather.buffer));
    }
    let sheet = falls
        .map(|config| {
            falls::Sheet::new(
                surface,
                &environment,
                &library,
                config,
                interaction.as_ref(),
                foam.as_ref(),
            )
        })
        .transpose()?;
    let river_work = measure_river_work
        .then(|| river_work::make(surface))
        .transpose()?;
    if let Some(buffer) = &river_work {
        entries.push(river_work::layout(buffer));
        bindings.push(river_work::entry(buffer));
        if !binding::StageBindings::fit_every_stage(
            &[
                surface.view_entries,
                environment.layout_entries(),
                &declaration(gathers).input_entries(),
                &entries,
            ],
            &surface.limits,
        ) {
            return Err("river work needs one spare fragment storage binding".into());
        }
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water field"),
        entries: &entries,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("water field"),
        layout: &layout,
        entries: &bindings,
    });
    // The standing film reads the shared rain slopes, its ground field and
    // reflection. Omitting surface-only textures keeps both draws portable.
    let film_resources = wet_ground.filter(|_| separate_film).map(|wet| {
        let used = |binding| {
            matches!(binding, 1 | 14 | 19..=21)
                || (optics::mirror::FIRST_BINDING..river_work::BINDING).contains(&binding)
        };
        let mut layout_entries: Vec<_> = entries
            .iter()
            .filter(|entry| used(entry.binding))
            .copied()
            .collect();
        layout_entries.push(thrum_render::wetness::PreparedWetness::layout(
            WET_GROUND_BINDING,
        ));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("standing film field"),
            entries: &layout_entries,
        });
        let mut bindings: Vec<_> = bindings
            .iter()
            .filter(|entry| used(entry.binding))
            .cloned()
            .collect();
        bindings.push(wet.entry(WET_GROUND_BINDING));
        (layout.into_raw(), bindings)
    });
    let film_group = film_resources.as_ref().map(|(layout, entries)| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("standing film field"),
            layout,
            entries,
        })
    });
    let rain_streaks_resources = (profile.rain_streaks && rain.is_some())
        .then(|| Rain::streak_resources(device, &entries, &bindings));
    let first_caustic = profile.caustics.then(|| {
        ambient_passes
            + usize::from(interaction.is_some())
            + usize::from(surf_cache.is_some())
            + usize::from(foam.is_some())
            + rain.as_ref().map_or(0, |_| thrum_sea::rain::PASS_COUNT)
    });
    let pipelines = surface_pipelines(
        surface,
        (&layout, &entries, &bindings),
        &environment,
        &library,
        map_gpu.as_ref(),
        interaction.as_ref(),
        foam.as_ref(),
        gather.as_ref(),
        surf_cache.as_ref(),
        map.surf_profile()
            .is_some_and(|s| s.section.breaker().is_some()),
        has_shore(map),
        tidal_grid,
        match (ambient.is_some(), rain.is_some()) {
            (_, true) => SurfaceWaves::RainAndWind,
            (true, false) => SurfaceWaves::Wind,
            (false, false) => SurfaceWaves::Still,
        },
        flow,
        falls,
        (
            wet_ground,
            standing_film,
            film_resources.as_ref().map(|(layout, _)| layout),
        ),
        first_caustic,
        (profile.optics, shaft_image.is_some(), caustic_projection),
        (
            field_overlay.is_some(),
            overlay_inputs.as_ref().map(|(layout, _)| &**layout),
            overlay_surf.is_some(),
            overlay_depth.is_some(),
            foam.as_ref().is_some_and(Foam::has_spray),
            rain_streaks_resources.as_ref().map(|(layout, _)| layout),
        ),
    )?;
    let lens_entries = lens_entries.as_deref().unwrap_or(&entries);
    let lens_cut = lens_buffers
        .as_ref()
        .zip(pipelines.lens_shader.as_ref())
        .zip(lens_history.as_ref())
        .map(|((buffers, shader), history)| {
            Cut::new(
                surface,
                shader,
                buffers.clone(),
                lens_entries,
                &bindings,
                history,
            )
        });
    let shafts = shaft_image
        .as_ref()
        .zip(pipelines.lens_shader.as_ref())
        .zip(gather.as_ref())
        .zip(surface.sun_path)
        .map(|(((image, shader), gather), field)| {
            shafts::Shafts::new(
                surface,
                shader,
                image,
                &environment,
                gather.buffer(),
                (lens_entries, &bindings),
                field,
            )
        });
    #[cfg(not(target_arch = "wasm32"))]
    let surface_bindings = (mirrors.is_some() || lens_history.is_some())
        .then(|| Bindings::new(device, &layout, &bindings));
    #[cfg(not(target_arch = "wasm32"))]
    let film_mirror_bindings = film_resources
        .as_ref()
        .map(|(layout, entries)| Bindings::new(device, layout, entries));
    let pattern = foam
        .as_ref()
        .filter(|_| entries.iter().any(|e| e.binding == 12))
        .map(|_| Pattern {
            device: device.clone(),
            layout: layout.into_raw(),
            samplers: samplers.expect("foam sampler").clone(),
            shaft_image,
            bound: None,
            submitted: None,
        });
    let surface_indices = [false, true].map(|reduced| {
        geometry
            .draws
            .iter()
            .map(|draw| draw.indices(reduced).len())
            .sum()
    });
    Ok(Prepared {
        caustics: pipelines.caustics,
        shafts,
        ambient,
        ambient_passes,
        wave_history,
        rain,
        query,
        plunges: (falls.is_some() && (foam.is_some() || interaction.is_some()))
            .then(Default::default),
        sheet,
        interaction,
        foam,
        environment,
        gather,
        mirror_visibility: mirrors
            .as_ref()
            .map(|_| optics::mirror::visibility::Visibility::new(surface)),
        mirrors,
        #[cfg(not(target_arch = "wasm32"))]
        surface_bindings,
        #[cfg(not(target_arch = "wasm32"))]
        overlay_bindings,
        #[cfg(not(target_arch = "wasm32"))]
        film_mirror_bindings,
        film_group,
        pipeline: pipelines.sheet,
        river_pipeline: pipelines.river,
        film: pipelines.film,
        overlay: pipelines.overlay,
        overlay_inputs: overlay_inputs.map(|(_, group)| group),
        overlay_depth,
        query_markers,
        spray: pipelines.spray,
        rain_streaks: pipelines.rain_streaks,
        rain_streaks_group: rain_streaks_resources.map(|(_, group)| group),
        surface_sampled_textures: pipelines.sampled_textures,
        wet_ground: wet_ground.cloned(),
        standing_film,
        underwater: pipelines.underwater,
        parameters,
        group,
        pattern,
        mesh,
        vertices: count,
        rest_mesh: geometry.rest_mesh,
        lens_cut,
        lens_history,
        queue: surface.queue.clone(),
        map: map_gpu,
        surf,
        surf_cache,
        bodies: geometry.bodies,
        draws: geometry.draws,
        surface_indices,
        river_work,
        recorded_indices: std::sync::atomic::AtomicUsize::new(0),
        hollow_tiles: hollow_tiles::HollowTiles::new(device, geometry.hollow_tiles)?,
        indices,
    })
}

fn has_shore(map: &thrum_water_model::Map) -> bool {
    map.body(1).is_some()
        || map.body(0).is_some_and(|body| {
            !matches!(body.kind, thrum_water_model::BodyKind::Sea)
                || map
                    .bed()
                    .heights()
                    .iter()
                    .any(|bed| *bed >= body.level + body.stage.min - map.profile().margin_height)
        })
}

#[derive(Clone)]
struct FieldSamplers {
    periodic: wgpu::Sampler,
    bounded: Option<wgpu::Sampler>,
}

fn field_samplers(surface: &SceneSurface<'_>, wind_min_mip: f32, waves: bool) -> FieldSamplers {
    let device = surface.device;
    let sampler = |mode, lod_min_clamp| {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("water anisotropic field"),
            address_mode_u: mode,
            address_mode_v: mode,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            lod_min_clamp,
            anisotropy_clamp: if surface
                .downlevel
                .is_some_and(|flags| flags.contains(wgpu::DownlevelFlags::ANISOTROPIC_FILTERING))
            {
                16
            } else {
                1
            },
            ..Default::default()
        })
    };
    FieldSamplers {
        periodic: sampler(wgpu::AddressMode::Repeat, wind_min_mip),
        bounded: waves.then(|| sampler(wgpu::AddressMode::ClampToEdge, 0.0)),
    }
}

fn field_entries<'a>(
    parameters: &'a wgpu::Buffer,
    views: Option<&'a [wgpu::TextureView; 2]>,
    samplers: Option<&'a FieldSamplers>,
    map: Option<(&'a MapGpu, &'a wgpu::TextureView)>,
    interaction: Option<&'a Interaction>,
) -> Vec<wgpu::BindGroupEntry<'a>> {
    use wgpu::BindingResource::{Sampler, TextureView};
    let mut bindings = vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: parameters.as_entire_binding(),
    }];
    if let Some(views) = views {
        bindings.extend(
            (1..=2)
                .zip(views)
                .map(|(binding, view)| wgpu::BindGroupEntry {
                    binding,
                    resource: TextureView(view),
                }),
        );
    }
    if let Some(samplers) = samplers {
        bindings.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: Sampler(&samplers.periodic),
        });
        if let Some(bounded) = &samplers.bounded {
            bindings.push(wgpu::BindGroupEntry {
                binding: 4,
                resource: Sampler(bounded),
            });
        }
    }
    if let Some((map, view)) = map {
        bindings.extend(map.entries(view));
        bindings.extend(map.hollows_entry());
    }
    if let Some(interaction) = interaction {
        bindings.extend(interaction.sample_entries(7));
    }
    bindings
}

fn fallback_pattern(device: &DeviceSite) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("absent foam pattern"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn pattern_entry(view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding: 12,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

const UNUSED_UNDERSIDE: &str = "
    fn river_submerged(_pixel: vec2<i32>) -> bool {return false;}
    fn water_underside(input: VertexOut, n: vec3<f32>, v: vec3<f32>, variance: f32, foam: f32) -> vec4<f32> { return vec4(0.0); }
    fn previous_lens_clip(world: vec3<f32>) -> vec3<f32> { return vec3(0.0); }
    fn switched_lens_medium(pixel: vec2<u32>, before: vec3<f32>) -> bool { return false; }
";

#[derive(Clone, Copy)]
enum SurfaceWaves {
    Still,
    Wind,
    RainAndWind,
}

impl SurfaceWaves {
    fn shader_settings(self, flow: bool) -> String {
        let Self::RainAndWind = self else {
            return "\nconst WIND_BASE_MIP = 0;\n".into();
        };
        format!(
            "\nconst WIND_BASE_MIP = {};\nconst RAIN_FIRST_LAYER = {}u;\nconst RAIN_SHARED_LAYERS = {}u;\n{}{}",
            thrum_sea::rain::WIND_BASE_MIP,
            thrum_sea::rain::FIRST_LAYER,
            thrum_sea::rain::SHARED_LAYERS + if flow { 10 } else { 0 },
            super::RAIN_GAIN_WGSL,
            include_str!("rain.wgsl"),
        )
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "draw variants share shader assembly and layout"
)]
fn surface_pipelines(
    surface: &SceneSurface<'_>,
    (layout, entries, bindings): (
        &wgpu::BindGroupLayout,
        &[wgpu::BindGroupLayoutEntry],
        &[wgpu::BindGroupEntry<'_>],
    ),
    environment: &EnvironmentProducts,
    library: &str,
    map: Option<&MapGpu>,
    interaction: Option<&Interaction>,
    foam: Option<&Foam>,
    gather: Option<&Gather>,
    cache: Option<&Cache>,
    plunging: bool,
    shore: bool,
    tidal_grid: bool,
    waves: SurfaceWaves,
    flow: Option<(thrum_water_model::FlowBandsProfile, u32)>,
    falls: Option<&falls::Falls>,
    (wet_ground, standing_film, film_layout): (
        Option<&thrum_render::wetness::PreparedWetness>,
        bool,
        Option<&wgpu::BindGroupLayout>,
    ),
    first_caustic: Option<usize>,
    (caustic_optics, shafts, projection): (Option<optics::Optics>, bool, super::CausticProjection),
    (field_overlay, overlay_inputs, overlay_shore, overlay_depth, spray, rain_streaks_layout): (
        bool,
        Option<&wgpu::BindGroupLayout>,
        bool,
        bool,
        bool,
        Option<&wgpu::BindGroupLayout>,
    ),
) -> Result<SurfacePipelines, String> {
    use std::fmt::Write;

    let under = gather.is_some_and(|gather| gather.underwater);
    let surface_gather = gather.filter(|gather| gather.surface);
    let mirror = entries
        .iter()
        .any(|entry| entry.binding == optics::mirror::FIRST_BINDING);
    let pattern = entries.iter().any(|e| e.binding == 12);
    let assemble = |optics, track_history| {
        let mut source = format!(
            "const PLUNGING_SURF: bool = {plunging};\nconst HOLLOW_MIRROR_ENABLED: bool = {mirror};\n"
        );
        source.push_str(&shader_source(
            surface,
            library,
            map,
            interaction.is_some(),
            foam,
            optics,
            (waves, track_history, pattern),
            flow.is_some(),
            falls,
        ));
        if mirror {
            Mirrors::shader(source, Mirrors::buffered(entries))
        } else {
            source
                + "\nfn mirror_slot(_level: f32, _hollows: bool) -> i32 { return -1; }\n\
                fn mirror_band_weight(_slot: i32, _level: f32) -> f32 { return 0.0; }\n\
                fn mirror_surface_weight(_slot: i32, _level: f32, _hollows: bool) -> f32 { return 0.0; }\n\
                fn mirror_reactivity(_slot: i32, _pixel: vec2<f32>, _height: f32, _slope: f32, _foam: f32, fallback: f32) -> f32 { return fallback; }\n\
                fn mirror_light(_slot: i32, _world: vec3<f32>, _n: vec3<f32>, _covariance: vec3<f32>, _depth: f32, _minimum_band_lod: f32) -> vec4<f32> { return vec4(0.0); }\n"
        }
    };
    let mut suffix = Cache::source(cache, tidal_grid);
    suffix.push_str(
        &surface_gather
            .map_or(optics::OpticsPaths::default(), Gather::paths)
            .shader(),
    );
    suffix.push_str(&waves.shader_settings(flow.is_some()));
    let rain = matches!(waves, SurfaceWaves::RainAndWind);
    let has_rivers = map.is_some_and(MapGpu::has_rivers);
    if has_rivers {
        let sea_receives_river = map.is_some_and(MapGpu::sea_receives_river);
        writeln!(
            &mut suffix,
            "\nconst SEA_RECEIVES_RIVER: bool = {sea_receives_river};"
        )
        .expect("write shader source");
        suffix.push_str(concat!(
            include_str!("map_gpu/river_carriage.wgsl"),
            include_str!("map_gpu/river_surface_waves.wgsl"),
            include_str!("map_gpu/river_surface_depth.wgsl"),
        ));
        suffix.push_str(if matches!(waves, SurfaceWaves::Still) {
            "fn river_swell(_point: vec2<f32>, _spacing: f32, _row: SurfaceRow) -> f32 { return 0.0; }\n"
        } else {
            include_str!("map_gpu/river_swell.wgsl")
        });
        suffix.push_str(if flow.is_some() {
            include_str!("flow/river_column.wgsl")
        } else {
            include_str!("map_gpu/river_column.wgsl")
        });
        river_work::source(
            &mut suffix,
            flow.is_some(),
            entries
                .iter()
                .any(|entry| entry.binding == river_work::BINDING),
        );
        suffix.push_str(if rain {
            "\nfn river_rain_height(point: vec2<f32>, spacing: f32, row: SurfaceRow, motion: CascadeMotion) -> f32 {
                return rain_geometry(point, spacing, row, motion).x;
            }"
        } else {
            "\nfn river_rain_height(_point: vec2<f32>, _spacing: f32, _row: SurfaceRow, _motion: CascadeMotion) -> f32 {
                return 0.0;
            }"
        });
    }
    if let Some((profile, first)) = flow {
        suffix.push_str(&crate::flow::constants(profile, first));
        suffix.push_str(include_str!("flow/surface.wgsl"));
    }
    let optics = if surface_gather.is_some() {
        ShaderOptics::Surface
    } else {
        ShaderOptics::Disabled
    };
    // A folded wind sheet on Metal can get a different neighbour's fragment
    // values in its derivative quad. A plunging sheet supplies its own
    // oriented material tangents. Use those on both backends so adjacent
    // triangles do not give foam and capillary waves different footprints.
    let projected_footprint = plunging
        || (surface.device.adapter_info().backend == wgpu::Backend::Metal
            && !matches!(waves, SurfaceWaves::Still)
            && cache.is_none());
    writeln!(
        &mut suffix,
        "\nconst PROJECTED_WATER_FOOTPRINT: bool = {projected_footprint};"
    )
    .expect("write footprint variant");
    suffix.push_str(if has_rivers {
        "\nfn footprint_motion(point: vec2<f32>, row: SurfaceRow) -> CascadeMotion { return river_surface_motion(point, row); }\n\
        fn footprint_has_joins(row: SurfaceRow) -> bool { return map.bodies[row.body].joins[0].w != 0.0; }"
    } else {
        "\nfn footprint_motion(point: vec2<f32>, row: SurfaceRow) -> CascadeMotion { return cascade_motion(point, row.current, row.track, water.carriage.w, water.carriage.y); }\n\
        fn footprint_has_joins(_row: SurfaceRow) -> bool { return false; }"
    });
    suffix.push_str(if mirror && map.is_some_and(MapGpu::has_sea_mouth) {
        include_str!("optics/mouth.wgsl")
    } else {
        "\nfn mouth_reflection_weight(_slot: u32, _point: vec2<f32>) -> f32 { return 0.0; }"
    });
    let source = portable::draw_shader(assemble(optics, true) + &suffix, entries);
    let module = |source: String| {
        surface
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(SURFACE_PASS),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
    };
    let sheet = SurfaceDraw::Sheet {
        mapped: map.is_some(),
        gather: surface_gather.is_some(),
    };
    let river = SurfaceDraw::River {
        gather: surface_gather.is_some(),
    };
    let ordinary_source = source.clone() + UNUSED_UNDERSIDE;
    let caustics = first_caustic
        .map(|index| {
            Caustics::new(
                surface,
                &ordinary_source,
                (layout, entries, bindings),
                index,
                (map.is_some(), map.and_then(MapGpu::isolated_flow).is_some()),
                (caustic_optics, projection),
            )
        })
        .transpose()?;
    #[cfg(not(target_arch = "wasm32"))]
    let sampled_textures = rain.then(|| sampled_textures(&ordinary_source, "water_fragment"));
    #[cfg(target_arch = "wasm32")]
    let sampled_textures = None;
    let ordinary = module(ordinary_source);
    let pipeline = create_pipeline(surface, layout, environment, &ordinary, sheet);
    let river_pipeline =
        has_rivers.then(|| create_pipeline(surface, layout, environment, &ordinary, river));
    let diagnostic = |suffix: &str, draw| {
        let shader = module(source.clone() + UNUSED_UNDERSIDE + suffix);
        create_pipeline(surface, layout, environment, &shader, draw)
    };
    let overlay = field_overlay.then(|| {
        let visibility = if overlay_depth {
            include_str!("overlay/visibility.wgsl")
        } else {
            "fn overlay_visibility(_world: vec3<f32>) -> f32 { return 1.0; }"
        };
        diagnostic(
            &overlay_source(waves, foam.is_some(), has_rivers, overlay_shore, visibility),
            SurfaceDraw::Overlay {
                inputs: overlay_inputs,
            },
        )
    });
    let spray = spray.then(|| {
        let medium = if under {
            include_str!("underwater/lens_input.wgsl")
        } else {
            "fn water_at_lens(_pixel: vec2<i32>) -> bool {return false;}"
        };
        diagnostic(
            &(medium.to_owned() + include_str!("crest_spray.wgsl")),
            SurfaceDraw::Spray,
        )
    });
    let rain_streaks = rain_streaks_layout.map(|streak_layout| {
        let shader = module(source.clone() + UNUSED_UNDERSIDE + include_str!("rain_streaks.wgsl"));
        create_pipeline(
            surface,
            streak_layout,
            environment,
            &shader,
            SurfaceDraw::RainStreaks,
        )
    });
    let film = if let Some(wet) = wet_ground.filter(|_| standing_film || foam.is_some() && shore) {
        let shader = if standing_film {
            let film_source = if surface_gather.is_some() {
                source.clone()
            } else {
                assemble(ShaderOptics::Film, false) + &suffix
            };
            compose_rain_film(film_source, wet, foam.is_some(), rain)
        } else {
            compose_shore_support(&source, wet)
        };
        let shader = module(shader + UNUSED_UNDERSIDE);
        Some(create_pipeline(
            surface,
            film_layout.unwrap_or(layout),
            environment,
            &shader,
            SurfaceDraw::Film {
                standing_water: standing_film,
            },
        ))
    } else {
        (foam.is_some() && shore).then(|| {
            create_pipeline(
                surface,
                layout,
                environment,
                &ordinary,
                SurfaceDraw::Film {
                    standing_water: false,
                },
            )
        })
    };
    let lens_source = || {
        let sheet = if has_rivers {
            include_str!("underwater/river_sheet.wgsl")
        } else {
            include_str!("underwater/rest_sheet.wgsl")
        };
        let lens = if shafts {
            shafts::shader()
        } else {
            include_str!("caustics/no_shafts.wgsl")
        };
        // A raster triangle's maximum is at a vertex. An analytic river
        // refinement can raise the cut between vertices.
        let ceiling = format!(
            "const LENS_PLUNGING = {plunging};\nconst USE_LENS_CEILING: bool = {};\nconst FACE_LIMIT: u32 = {}u;\n",
            !has_rivers,
            cut_gpu::FACES
        );
        let plume = if plunging && foam.is_some() {
            concat!(
                include_str!("underwater/bubbles.wgsl"),
                include_str!("underwater/aeration.wgsl")
            )
        } else {
            "fn entrained_path(clear:vec3<f32>, _i:vec3<f32>, _ray:vec3<f32>, _d:f32, _eye:LensPoint, _b:f32)->vec3<f32>{return clear;}\n"
        };
        ceiling
            + plume
            + include_str!("underwater/cut_gpu.wgsl")
            + sheet
            + include_str!("underwater.wgsl")
            + include_str!("underwater/lens_input.wgsl")
            + include_str!("underwater/history.wgsl")
            + lens
    };
    let lens_source = under.then(lens_source);
    let lens_shader = lens_source
        .as_ref()
        .map(|lens| module(assemble(optics, false) + &suffix + lens));
    let shader = lens_source.map(|lens| module(source + &lens));
    let underwater = shader.as_ref().map(|shader| UnderwaterPipelines {
        surface: create_pipeline(surface, layout, environment, shader, sheet),
        river: has_rivers.then(|| create_pipeline(surface, layout, environment, shader, river)),
        through_lens: create_pipeline(surface, layout, environment, shader, SurfaceDraw::Lens),
        lens_medium: create_pipeline(
            surface,
            layout,
            environment,
            shader,
            SurfaceDraw::LensMedium,
        ),
    });
    Ok(SurfacePipelines {
        sampled_textures,
        sheet: pipeline,
        river: river_pipeline,
        film,
        overlay,
        spray,
        rain_streaks,
        underwater,
        lens_shader,
        caustics,
    })
}

#[derive(Clone, Copy)]
enum ShaderOptics {
    Disabled,
    Surface,
    Film,
}

fn overlay_source(
    waves: SurfaceWaves,
    foam: bool,
    rivers: bool,
    shore: bool,
    visibility: &str,
) -> String {
    let variance = if matches!(waves, SurfaceWaves::Still) {
        "fn overlay_variance(_input: VertexOut) -> f32 { return 0.0; }".into()
    } else {
        let motion = if rivers {
            "    let motion = river_surface_motion(input.rest, row);\n"
        } else {
            "    let motion = cascade_motion(input.rest, row.current, row.track, water.carriage.w, water.carriage.y);\n"
        };
        format!(
            "fn overlay_variance(input: VertexOut) -> f32 {{\n
            // The overlay shades the original raster triangle, like the ordinary sheet.
            let project_footprint = true;
            {}
            let row = surface_pixel(input.rest, input.body);
            {motion}{}
            return max(0.0, covariance.x + covariance.z);\n}}",
            include_str!("surface_fragment_derivatives.wgsl"),
            include_str!("surface_shading.wgsl")
        )
    };
    let stocks = if foam {
        "fn overlay_stocks(point: vec2<f32>, current: vec2<f32>) -> vec4<f32> {
            let drift = current + 0.027 * foam_settings.time_wind.zw;
            return foam_at(point, vec4(0.0), drift).stocks;
        }"
    } else {
        "fn overlay_stocks(_point: vec2<f32>, _current: vec2<f32>) -> vec4<f32> { return vec4(0.0); }"
    };
    let shore = if shore {
        SurfGpu::transform_source(1, 0) + include_str!("overlay_shore.wgsl")
    } else {
        "fn overlay_shore(_input: VertexOut) -> vec4<f32> { return vec4(0.0); }".into()
    };
    format!(
        "{variance}\n{stocks}\n{shore}\n{visibility}\n{}",
        include_str!("overlay.wgsl")
    )
}

fn shader_source(
    surface: &SceneSurface<'_>,
    library: &str,
    map: Option<&MapGpu>,
    wake: bool,
    foam: Option<&Foam>,
    optics: ShaderOptics,
    (waves, track_history, pattern): (SurfaceWaves, bool, bool),
    flow: bool,
    falls: Option<&falls::Falls>,
) -> String {
    let gather = matches!(optics, ShaderOptics::Surface);
    let rain = matches!(waves, SurfaceWaves::RainAndWind);
    let waves = !matches!(waves, SurfaceWaves::Still);
    let sun = if surface.sun_optical_depth {
        "fn water_sun(point: vec3<f32>) -> vec3<f32> { return sun_irradiance(point) * cloud_factor(point); }"
    } else {
        "fn water_sun(point: vec3<f32>) -> vec3<f32> { return sun_irradiance(point); }"
    };
    let has_hollows = map.is_some_and(|map| map.hollows_entry().is_some());
    let has_rivers = map.is_some_and(MapGpu::has_rivers);
    let sun_visibility = surface
        .point_sun_visibility_shader(has_hollows || has_rivers || surface.sun_path.is_some());
    // The opt-out composition reproduces the existing surface source byte for byte.
    let (rain_geometry, rain_normal) = if rain {
        (
            include_str!("rain_geometry_sum.wgsl"),
            include_str!("rain_normal_sum.wgsl"),
        )
    } else {
        ("", "")
    };
    let vertex_route = if has_hollows {
        "    if vertex.z < 0.0 { return hollows_vertex(vertex, body); }\n"
    } else {
        ""
    };
    let (varying, vertex_output, fragment_entry, fragment_row) = if has_rivers {
        (
            "    @location(1) rest:vec2<f32>, @location(2) river:vec2<f32>,\n",
            "vec2(row.level,vertex.z)",
            include_str!("map_gpu/river_fragment_entry.wgsl"),
            "    var row=source;\n",
        )
    } else {
        (
            "    @location(1) rest:vec2<f32>, @location(2) velocity:vec3<f32>,\n",
            "f.velocity.xyz",
            "@fragment fn water_fragment(input:VertexOut, @builtin(front_facing) faces_camera:bool)->Output {\n    let project_footprint = true;\n",
            "    var row=surface_pixel(input.rest,input.body);\n",
        )
    };
    format!(
        "{}\n{sun}\n{sun_visibility}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        library,
        super::VIEW_RECORDS,
        include_str!("fresnel.wgsl"),
        if rain {
            if flow {
                concat!(include_str!("sampling_weights.wgsl"),
                    include_str!("flow/sampling_wind.wgsl"), include_str!("sampling_shared.wgsl"))
            } else {
                concat!(include_str!("sampling_weights.wgsl"),
                    include_str!("sampling_wind.wgsl"), include_str!("sampling_shared.wgsl"))
            }
        } else {
            concat!(
                include_str!("sampling_weights.wgsl"),
                include_str!("sampling.wgsl")
            )
        },
        concat!(include_str!("field.wgsl"), include_str!("surface/footprint.wgsl")),
        Interaction::sample_source(3, 7, 8, wake) + Interaction::history_source(wake && track_history),
        crate::flow::carriage_source(flow).into_owned()
            + include_str!("surface/field_math.wgsl")
            + &if waves {
                let motion = if has_rivers {
                    "    let motion = river_surface_motion(point, row);\n"
                } else {
                    "    let motion = cascade_motion(point, row.current, row.track, water.carriage.w, water.carriage.y);\n"
                };
                include_str!("surface.wgsl").to_owned() + motion
                    + include_str!("surface_cascades.wgsl")
                    + rain_geometry
                    + if flow { include_str!("flow/geometry.wgsl") } else { "" }
                    + "    return f;\n}\n"
            } else {
                include_str!("surface/still.wgsl").into()
            }
            + if waves && track_history {
                include_str!("wave_history.wgsl")
            } else {
                "fn accepted_displacement(_point: vec2<f32>, _spacing: f32, _row: SurfaceRow, _short_only: bool) -> vec3<f32> { return vec3(0.0); }"
            }
            + include_str!("surface_vertex.wgsl")
            + if has_rivers { "    body: u32,\n" } else { "" }
            + if flow { "    flow_gains: vec2<f32>,\n" } else { "" }
            + "}\n"
            + include_str!("crest_map.wgsl")
            + include_str!("crest.wgsl")
            + "struct VertexOut {\n    "
            // Mixed maps draw the same geometry through regular and refined
            // entry points. Keep their raster positions invariant on Metal.
            + if has_rivers { "@invariant " } else { "" }
            + include_str!("surface_vertex_output.wgsl")
            + varying
            + include_str!("surface_vertex_entry.wgsl")
            + vertex_route
            + include_str!("surface_vertex_geometry.wgsl")
            + "    return VertexOut(clip,world,rest,"
            + vertex_output
            + include_str!("surface_vertex_return.wgsl")
            + include_str!("surface/glitter.wgsl")
            + include_str!("foam/reflectance.wgsl")
            + include_str!("surface/cavity.wgsl")
            + if waves { include_str!("surface/exit_wind.wgsl") } else {
                "fn exit_wind(_h:Hollow,w:Wall,_ray:vec3<f32>,_world:vec3<f32>,_g:vec3<f32>,_p:f32,_f:f32,_tail:f32,a:f32)->vec4<f32>{return vec4(w.normal,a);}\n"
            }
            + include_str!("surface_fragment.wgsl")
            + fragment_entry
            + include_str!("surface_fragment_derivatives.wgsl")
            + fragment_row
            + if has_hollows && gather {
                include_str!("map_gpu/hollows_contact.wgsl")
            } else {
                "    let hollow_surface = false;\n"
            }
            + if has_rivers {
                "    let motion = river_surface_motion(input.rest, row);\n"
            } else {
                "    let motion = cascade_motion(input.rest, row.current, row.track, water.carriage.w, water.carriage.y);\n"
            }
            + if waves { include_str!("surface_shading.wgsl") }
                else { include_str!("surface/still_shading.wgsl") }
            + rain_normal
            + if flow { include_str!("flow/normal.wgsl") } else { "" }
            + include_str!("surface_lighting.wgsl")
            + if flow { include_str!("foam/river_contact.wgsl") } else { "" }
            + include_str!("surface/radiance.wgsl")
            + if falls.is_some() && gather { include_str!("falls/pool_light.wgsl") } else { "" }
            + if has_hollows && gather {
                include_str!("map_gpu/hollows_transport.wgsl")
            } else {
                ""
            }
            + include_str!("surface_atmosphere.wgsl")
            + if has_hollows && gather {
                include_str!("map_gpu/hollows_composite.wgsl")
            } else {
                ""
            }
            + include_str!("surface_composite.wgsl"),
        match optics {
            ShaderOptics::Surface if falls.is_some() => FALL_OPTICAL_PATHS,
            ShaderOptics::Surface | ShaderOptics::Film => OPTICAL_PATHS,
            ShaderOptics::Disabled => include_str!("optics/disabled.wgsl"),
        },
        map.map_or_else(
            || include_str!("open_surface.wgsl").to_owned(),
            |map| {
                let mut source = map.source(3)
                    + include_str!("mapped_surface.wgsl")
                    + if flow { include_str!("flow/surface_row.wgsl") } else { include_str!("map_gpu/surface_row.wgsl") }
                    + "        owned, swash, loss, loss_without_long, row.water.yz, map_wave_track(point, body, row.water.yz)"
                    + if flow { ", body, limit_flow(raw_flow, depth, swash));\n" } else if has_rivers { ", body);\n" } else { ");\n" }
                    + include_str!("mapped_surface_geometry.wgsl");
                if has_hollows {
                    let motion = if rain {
                        include_str!("map_gpu/hollows_rain_motion.wgsl")
                    } else {
                        include_str!("map_gpu/hollows_motion.wgsl")
                    };
                    source.push_str(include_str!("map_gpu/hollows_surface.wgsl"));
                    source.push_str(motion);
                    source.push_str(include_str!("map_gpu/hollows_surface_pixel.wgsl"));
                } else if let Some(kind)=map.isolated_flow().filter(|_|flow){
                    source.push_str(&kind.pixel());
                } else {
                    source.push_str(include_str!("mapped_surface_pixel.wgsl"));
                }
                source
            },
        ),
        if let Some(foam) = foam {
            let lace = if flow {
                let receiver = falls.map_or_else(String::new, |falls| {
                    format!("    let fall_receiver_mask = {}u;\n", falls.receiver_mask)
                        + include_str!("falls/receiver_lace.wgsl")
                });
                format!("    var lace: f32;\n{receiver}{}", include_str!("foam/river_lace.wgsl"))
            } else {
                include_str!("foam/lace.wgsl").into()
            };
            foam.sample_source() + if pattern {include_str!("foam/appearance_bindings.wgsl")} else {include_str!("foam/procedural.wgsl")}
                + concat!(include_str!("foam/noise.wgsl"), include_str!("foam/appearance.wgsl"))
                + &lace
                + include_str!("foam/film.wgsl")
                + if flow { include_str!("foam/river_appearance.wgsl") } else { "" }
        } else {
            // The surf helpers are parsed even when the fragment skips foam.
            concat!(include_str!("foam/noise.wgsl"), "const FOAM_ENABLED: bool = false;
             fn opposing_foam(_p:vec3<f32>, _level:f32)->vec3<f32> {return vec3(0.);}
             fn foam_surface(_p: vec3<f32>, _rest: vec2<f32>, _material:vec3<f32>, _r: SurfaceRow, _dx: vec2<f32>, _dy: vec2<f32>, _d: f32,
                 _face: f32, _incline: f32, _folded: bool, _distant: f32, _grain:ptr<function,vec2<f32>>) -> vec4<f32> { return vec4(0.0); }")
                .into()
        },
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn sampled_textures(source: &str, entry: &str) -> usize {
    use wgpu::naga;
    let module = naga::front::wgsl::parse_str(source).expect("water WGSL");
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("validate water surface");
    let index = module
        .entry_points
        .iter()
        .position(|point| point.name == entry)
        .expect("water surface entry");
    module
        .global_variables
        .iter()
        .filter(|(handle, global)| {
            matches!(
                module.types[global.ty].inner,
                naga::TypeInner::Image {
                    class: naga::ImageClass::Sampled { .. } | naga::ImageClass::Depth { .. },
                    ..
                }
            ) && !info.get_entry_point(index)[*handle].is_empty()
        })
        .count()
}

// Keep the shared optics stages in order so the ordinary source is
// byte-for-byte identical to the existing shader.
const OPTICAL_PATHS: &str = concat!(
    include_str!("optics/regions.wgsl"),
    include_str!("optics/paths.wgsl"),
    "\n",
    include_str!("optics/trace.wgsl"),
    "\n",
    include_str!("optics/reflection.wgsl"),
    "\n",
    include_str!("optics/surface_paths.wgsl"),
);

const FALL_OPTICAL_PATHS: &str = concat!(
    include_str!("optics/regions.wgsl"),
    include_str!("optics/paths.wgsl"),
    "\n",
    include_str!("falls/trace.wgsl"),
    "\n",
    include_str!("optics/reflection.wgsl"),
    "\n",
    include_str!("falls/surface_paths.wgsl"),
    include_str!("falls/reflect.wgsl"),
);

fn lend_shore_support(source: &str) -> String {
    const SUPPORT: &str = "let reach = 0.175 * row.swash;
    let above = row.bed - row.level;
    let fade_start = 0.0;";
    let (before, after) = source.split_once(SUPPORT).expect("shore film support");
    format!(
        "{before}let wet_shore_row = film_wet_shore(ground, answer.body, answer.body == map.size_count_sea.w);
    let has_wet_shore = wet_shore_row.w > 0.0;
    let level = select(row.level, wet_shore_row.x, has_wet_shore);
    let reach = select(0.175 * row.swash, wet_shore_edge(wet_shore_row) - level, has_wet_shore);
    let above = select(row.bed, ground.y, has_wet_shore) - level;
    // Keep the basin sheen visible across its support, then feather the rim.
    let fade_start = select(0.0, 0.85 * reach, wet_shore_row.w == 2.0);{after}"
    )
}

fn compose_shore_support(source: &str, wet: &thrum_render::wetness::PreparedWetness) -> String {
    lend_shore_support(source) + &mapped_film_wetness(wet, false)
}

fn mapped_film_wetness(
    wet: &thrum_render::wetness::PreparedWetness,
    shared_canopy: bool,
) -> String {
    // The map source has already declared the shared bed reach test.
    let source = wet.shader(3, WET_GROUND_BINDING);
    let (binding, body) = source
        .split_once(crate::wet_ground::BED_REACHES)
        .expect("known ground wetness source");
    let body = if shared_canopy {
        body.strip_prefix(super::canopy::COLUMNS_WGSL)
            .expect("known canopy source")
    } else {
        body
    };
    binding.to_owned() + body
}

fn compose_rain_film(
    mut source: String,
    wet: &thrum_render::wetness::PreparedWetness,
    shore: bool,
    rain: bool,
) -> String {
    use std::fmt::Write;

    const SHORE_FILM: &str = include_str!("foam/film.wgsl");
    const VERTEX: &str = "@vertex fn film_vertex(";
    const SHORE: &str = "    let footprint = length(ground - view.camera_xyz_time.xyz)";
    const STANDING_WATER: &str = "    let standing_ground = film_world(pixel.xy, depth);
    let normal = film_normal(pixel.xy, standing_ground);
    let wet = ground_wetness_footprint(standing_ground, normal, film_footprint(standing_ground, normal));
    if wet.hollows_ground {
        if wet.cover <= 0.0 { discard; }
        return standing_film(pixel.xy, standing_ground, normal, wet);
    }
";
    if shore {
        let at = source.find(SHORE).expect("shore film support");
        source.insert_str(at, STANDING_WATER);
        source = lend_shore_support(&source);
    } else {
        let (_, film) = SHORE_FILM.split_once(VERTEX).expect("film entry point");
        let (header, _) = film.split_once(SHORE).expect("film support");
        source.push_str("\n@group(1) @binding(0) var shore_depth: texture_depth_2d;\n");
        source.push_str(VERTEX);
        source.push_str(header);
        source.push_str(STANDING_WATER);
        source.push_str("    discard;\n    return Output(vec4(0.0), vec2(0.0), 0.0);\n}\n");
    }
    source.push_str(&mapped_film_wetness(wet, rain));
    writeln!(
        source,
        "const FILM_REFLECTION_REACH: f32 = {};",
        optics::FILM_REFLECTION_REACH
    )
    .expect("film reflection reach");
    source.push_str(include_str!("wet_film.wgsl"));
    source.push_str(if rain {
        include_str!("wet_film_rings.wgsl")
    } else {
        "fn film_rings(_ground: vec3<f32>, _n: vec3<f32>, _footprint: f32) -> vec2<f32> { return vec2(0.0); }"
    });
    source
}

#[derive(Clone, Copy)]
enum SurfaceDraw<'a> {
    Sheet {
        mapped: bool,
        gather: bool,
    },
    River {
        gather: bool,
    },
    Film {
        standing_water: bool,
    },
    Overlay {
        inputs: Option<&'a wgpu::BindGroupLayout>,
    },
    Spray,
    RainStreaks,
    Lens,
    LensMedium,
}

fn create_pipeline(
    surface: &SceneSurface<'_>,
    layout: &wgpu::BindGroupLayout,
    environment: &EnvironmentProducts,
    shader: &wgpu::ShaderModule,
    draw: SurfaceDraw<'_>,
) -> wgpu::RenderPipeline {
    let device = surface.device;
    let (pass, vertex, fragment) = match draw {
        SurfaceDraw::Sheet { gather, .. } => {
            (declaration(gather), "water_vertex", "water_fragment")
        }
        SurfaceDraw::River { gather } => (declaration(gather), "water_vertex", "river_fragment"),
        SurfaceDraw::Film { standing_water } => (
            film_declaration(standing_water),
            "film_vertex",
            "film_fragment",
        ),
        SurfaceDraw::Overlay { .. } => (
            overlay_declaration(),
            "water_overlay_vertex",
            "water_field_overlay",
        ),
        SurfaceDraw::Spray => (spray_declaration(), "spray_vertex", "spray_fragment"),
        SurfaceDraw::RainStreaks => (
            rain_streaks_declaration(),
            "rain_streak_vertex",
            "rain_streak_fragment",
        ),
        SurfaceDraw::Lens => (
            declaration(true),
            "lens_image_vertex",
            "underwater_fragment",
        ),
        SurfaceDraw::LensMedium => (
            History::compare_pass(),
            "underwater_vertex",
            "lens_medium_fragment",
        ),
    };
    let film = matches!(draw, SurfaceDraw::Film { .. });
    let overlay = matches!(draw, SurfaceDraw::Overlay { .. });
    let spray = matches!(draw, SurfaceDraw::Spray | SurfaceDraw::RainStreaks);
    let underwater = matches!(draw, SurfaceDraw::Lens);
    let lens_medium = matches!(draw, SurfaceDraw::LensMedium);
    let mapped = matches!(
        draw,
        SurfaceDraw::Sheet { mapped: true, .. }
            | SurfaceDraw::River { .. }
            | SurfaceDraw::Film { .. }
    );
    let name = if underwater {
        super::underwater::DRAW
    } else {
        &pass.name
    };
    let inputs = pass.input_layout(device);
    let inputs = match draw {
        SurfaceDraw::Overlay {
            inputs: Some(overlay_inputs),
        } => overlay_inputs,
        _ => &inputs,
    };
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(name),
        bind_group_layouts: &[
            Some(surface.view_layout),
            Some(inputs),
            Some(&environment.layout),
            Some(layout),
        ],
        immediate_size: 0,
    });
    let targets: Vec<_> = surface
        .color_formats
        .iter()
        .enumerate()
        .take(if overlay {
            1
        } else {
            surface.color_formats.len()
        })
        .map(|(i, f)| {
            Some(wgpu::ColorTargetState {
                format: *f,
                blend: match i {
                    0 if mapped || underwater || overlay || spray => {
                        Some(wgpu::BlendState::ALPHA_BLENDING)
                    }
                    2 if film || underwater || spray || lens_medium => {
                        let max = wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Max,
                        };
                        Some(wgpu::BlendState {
                            color: max,
                            alpha: max,
                        })
                    }
                    _ => None,
                },
                write_mask: if (film || underwater || spray) && i == 1 || lens_medium && i < 2 {
                    wgpu::ColorWrites::empty()
                } else {
                    wgpu::ColorWrites::ALL
                },
            })
        })
        .collect();
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some(name),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: if underwater {
                // One instance, the two counters already published by the
                // lens displacement pass. No vertex-stage storage slot.
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Uint32x2,
                        offset: 0,
                        shader_location: 0,
                    }],
                })]
            } else if film || spray || lens_medium {
                &[]
            } else {
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 0,
                        shader_location: 0,
                    }],
                })]
            },
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: (!film && !overlay && !spray && !lens_medium).then_some(
            wgpu::DepthStencilState {
                format: surface.depth_format,
                depth_write_enabled: Some(!underwater),
                depth_compare: Some(if underwater {
                    wgpu::CompareFunction::Always
                } else {
                    wgpu::CompareFunction::GreaterEqual
                }),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            },
        ),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) struct WaterDraw {
    slot: u32,
    spans: [Vec<support::Span>; 2],
    indices: Range<u32>,
    reduced_indices: Option<Range<u32>>,
    pub(super) river: bool,
    pub(super) is_river_body: bool,
    offshore: Option<OffshoreRing>,
}

struct OffshoreRing {
    radius: f32,
    levels: [f32; 2],
    bed: [[f32; 2]; 2],
}

impl WaterDraw {
    pub(super) fn indices(&self, reduced: bool) -> Range<u32> {
        if reduced && let Some(indices) = &self.reduced_indices {
            return indices.clone();
        }
        self.indices.clone()
    }

    pub(super) fn visible(
        &self,
        frame: &thrum_render::contribution::ContributionFrame,
        waves: [f32; 2],
    ) -> bool {
        let Some(sea) = &self.offshore else {
            return true;
        };
        let [x, _, z] = frame.camera;
        let centre = [x.floor(), z.floor()];
        // Every node in the ring must be outside the prepared bed. On
        // the bed, the surf sheet has additional displacement and swash.
        if !(0..2).any(|axis| {
            centre[axis] + sea.radius < sea.bed[0][axis]
                || centre[axis] - sea.radius > sea.bed[1][axis]
        }) {
            return true;
        }
        let radius = sea.radius + waves[0];
        let lo = glam::Vec3::new(
            centre[0] - radius,
            sea.levels[0] - waves[1],
            centre[1] - radius,
        );
        let hi = glam::Vec3::new(
            centre[0] + radius,
            sea.levels[1] + waves[1],
            centre[1] + radius,
        );
        let matrix = glam::Mat4::from_cols_array_2d(&frame.view_proj);
        let [x, y, _, w] = std::array::from_fn(|row| matrix.row(row));
        // The horizon shader clamps z. Reject only outside the raster's
        // horizontal and vertical planes, using the frame's jittered view.
        ![w + x, w - x, w + y, w - y].iter().any(|plane| {
            let axis = plane.truncate();
            let high = (lo * axis).max(hi * axis).element_sum();
            let guard = 16.0
                * f32::EPSILON
                * (lo.abs().max(hi.abs()).dot(axis.abs()) + plane.w.abs() + 1.0);
            high + plane.w < -guard
        })
    }
}

#[derive(Default)]
struct Geometry {
    vertices: Vec<[f32; 4]>,
    indices: Vec<u32>,
    reduced_indices: Vec<u32>,
    bodies: Vec<(String, u32)>,
    draws: Vec<WaterDraw>,
    hollow_tiles: Vec<hollow_tiles::Rectangle>,
    rest_mesh: Option<super::underwater::RestMesh>,
}

fn has_tidal_join(map: &thrum_water_model::Map) -> bool {
    use thrum_water_model::BodyKind;
    (0..map_gpu::BODY_LIMIT)
        .map_while(|body| map.body(body))
        .any(|body| {
            matches!(&body.kind, BodyKind::Chart(chart)
            if chart.ends.iter().any(|end| end.mouth && map.body(end.body).is_some_and(|joined|
                matches!(joined.kind, BodyKind::Sea))))
        })
}

/// The raster and the lens must use the same rounded outermost vertices.
#[expect(
    clippy::cast_possible_truncation,
    reason = "mesh indices and GPU metres"
)]
pub(super) fn inland_grid([min, max]: [[f64; 2]; 2]) -> ([i32; 2], [i32; 2], f32) {
    let span = (max[0] - min[0]).max(max[1] - min[1]);
    let spacing = 0.5_f32.max((span / 1024.0) as f32);
    let start = min.map(|x| (x / f64::from(spacing)).floor() as i32);
    let end = max.map(|x| (x / f64::from(spacing)).ceil() as i32);
    (start, end, spacing)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "GPU vertices and at most 16 body slots"
)]
fn surface_mesh(
    map: Option<&thrum_water_model::Map>,
    tidal_grid: bool,
    surf: bool,
    retain_rest_mesh: bool,
    chart_reach: Option<f32>,
) -> Geometry {
    let mut geometry = Geometry {
        rest_mesh: retain_rest_mesh.then(super::underwater::RestMesh::default),
        ..Geometry::default()
    };
    let Some(map) = map else {
        for level in 0..17 {
            geometry.sea_ring(
                level,
                SEA_RING_HALF_WIDTH,
                if level == 0 {
                    0
                } else {
                    SEA_RING_HALF_WIDTH / 2
                },
                false,
                false,
                None,
            );
        }
        geometry.join_indices();
        return geometry;
    };
    for (body, receiver) in map_gpu::river_receivers(map).into_iter().enumerate() {
        let Some(declaration) = map.body(body) else {
            break;
        };
        let first = geometry.vertices.len() as u32;
        if matches!(declaration.kind, thrum_water_model::BodyKind::Sea) {
            let (origin, step, extent) = map.bed().lattice();
            let upper: [f64; 2] =
                std::array::from_fn(|a| origin[a] + (extent[a] - 1) as f64 * step);
            let bed = [origin, upper].map(|p| p.map(|v| v as f32));
            let levels = [declaration.stage.min, declaration.stage.max]
                .map(|offset| (declaration.level + offset) as f32);
            let mut previous_half_width = 0;
            let first_level = i32::from(tidal_grid);
            for level in first_level..17 {
                let half_width = match (surf, level) {
                    (true, 0) => SURF_FINE_RING_HALF_WIDTH,
                    (true, 1) => SURF_HALF_METRE_RING_HALF_WIDTH,
                    (true, 2) => SURF_METRE_RING_HALF_WIDTH,
                    (true, 3) => SURF_TWO_METRE_RING_HALF_WIDTH,
                    (true, 4) => SURF_FOUR_METRE_RING_HALF_WIDTH,
                    // Keep the mesh transition apart from the coarse foam window's edge.
                    (true, 5) => SURF_EIGHT_METRE_RING_HALF_WIDTH,
                    _ if tidal_grid => TIDAL_RING_HALF_WIDTHS
                        .get(usize::try_from(level - first_level).expect("tidal ring"))
                        .copied()
                        .unwrap_or(SEA_RING_HALF_WIDTH),
                    _ => SEA_RING_HALF_WIDTH,
                };
                let spacing = 0.25 * 2.0_f32.powi(level);
                let radius = half_width as f32 * spacing;
                geometry.sea_ring(
                    level,
                    half_width,
                    previous_half_width / 2,
                    surf,
                    receiver && level <= 3,
                    (radius < 524_288.0).then_some(OffshoreRing {
                        radius,
                        levels,
                        bed,
                    }),
                );
                previous_half_width = half_width;
            }
        } else if let thrum_water_model::BodyKind::Hollows(hollows) = &declaration.kind {
            geometry
                .hollow_tiles
                .push(hollow_tiles::Rectangle::new(first, hollows));
            geometry.hollows(hollows, (body + 1) as f32);
        } else if let Some([min, max]) = map.surface_bounds(body) {
            // Tile fine enough for geometry in the near view; shading filters
            // the unresolved part of each layer separately.
            let (start, end, spacing) = inland_grid([min, max]);
            let first_index = geometry.indices.len() as u32;
            geometry.grid(start, end, spacing, (body + 1) as f32, 0, surf);
            if let Some(reach) = chart_reach {
                geometry.compact_chart(map, body, first_index as usize, reach);
            }
            geometry.draws.push(WaterDraw {
                slot: body as u32 + 1,
                spans: Default::default(),
                indices: first_index..geometry.indices.len() as u32,
                reduced_indices: None,
                river: map_gpu::sampled_river(map, body) || receiver,
                is_river_body: map.river_of(body).is_some(),
                offshore: None,
            });
        }
        geometry.bodies.push((
            declaration.name.clone(),
            geometry.vertices.len() as u32 - first,
        ));
    }
    geometry.join_indices();
    geometry
}

// Water receivers share the view at 0, pass inputs at 1 and the bound
// atmosphere products at 2.
pub(super) fn receiver_environment(environment: &EnvironmentProducts) -> String {
    environment.shader_source.replace("@group(0)", "@group(2)")
}
