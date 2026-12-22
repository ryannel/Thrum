mod bands;
mod history;
mod texture;
pub(crate) mod visibility;

use super::{BODY_CAPACITY, OpticsBodies};
use crate::wet_ground::MirrorFilm;
use bands::{Bands, LevelKey, Pick};
use bytemuck::{Pod, Zeroable};
use history::History;
use thrum_render::wetness::PreparedWetness;

use thrum_render::{
    binding,
    contribution::{EffectAccess, EffectGraph, SceneSurface, SecondaryView},
};

use glam::{Mat4, Vec3};
use thrum_render::{
    contribution::{
        ContributionFrame, QualityInvalidation, QualityKnob, QualitySettings, SecondaryViewRequest,
        SecondaryViewSlot, ViewAir, ViewClipPlane,
    },
    synthetic::SyntheticView,
};
use thrum_water_model::Map;

pub(crate) const COUNT: usize = 2;
const VIEW_MARGIN: f32 = 1.25;
const RECORD_BYTES: u64 = size_of::<thrum_render::contribution::SecondaryViewRecord>() as u64;
const STATE_BYTES: u64 = size_of::<MirrorInputs>() as u64 + COUNT as u64 * RECORD_BYTES;
fn surface_records(buffered: bool) -> String {
    let base = records();
    if buffered {
        base + "\nstruct MirrorStorage { state: WaterMirrors, depth: array<f32> }\n"
    } else {
        base + "\nstruct MirrorStorage { state: WaterMirrors }\n"
    }
}

fn records() -> String {
    format!("const MIRROR_HULL_CAPACITY: u32 = {BODY_CAPACITY}u;\n")
        + include_str!("mirror/records.wgsl")
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MirrorInputs {
    levels: [f32; 4],
    hollows: [u32; 4],
    history: [History; COUNT],
}

pub(crate) fn slots() -> Vec<SecondaryViewSlot> {
    vec![SecondaryViewSlot::new(0.5).expect("half extent"); COUNT]
}

pub(crate) fn quality() -> QualitySettings {
    QualitySettings::new(vec![
        QualityKnob {
            name: "water.mirror_view_count".into(),
            effect: "Maximum number of active scenery mirrors",
            value: 2,
            range: 0..=2,
            invalidation: QualityInvalidation::None,
            governor_steps: Some([2, 1, 0]),
        },
        QualityKnob {
            name: "water.mirror_view_extent".into(),
            effect: "Mirror viewport as a percentage of the main extent per axis",
            value: 50,
            range: 25..=50,
            invalidation: QualityInvalidation::None,
            governor_steps: Some([50, 37, 25]),
        },
    ])
    .expect("water mirror quality declarations")
}

fn request(
    frame: &ContributionFrame,
    level: &Pick,
    maximum: [u32; 2],
    extent_percent: u32,
) -> Option<SecondaryViewRequest> {
    let height = level.render_height();
    let [x, y, z] = frame.camera;
    if y < height {
        return None;
    }
    let rows = Mat4::from_cols_array_2d(&frame.unjittered_view_proj).transpose();
    let forward = rows.w_axis.truncate().normalize();
    let up_scaled = rows.y_axis.truncate();
    let up = up_scaled - forward * up_scaled.dot(forward);
    let reflect = |v: Vec3| Vec3::new(v.x, -v.y, v.z);
    let eye = Vec3::new(x, 2.0 * height - y, z);
    // Keep an identical projection aspect even when the viewport rounds an odd side.
    let [width, height_pixels] = frame.render_extent;
    let extent = viewport(frame.render_extent, maximum, extent_percent);
    let view = SyntheticView::perspective(
        eye.to_array(),
        (eye + reflect(forward) * 128.0).to_array(),
        reflect(up).normalize().to_array(),
        2.0 * (up.length_recip() * VIEW_MARGIN).atan(),
        width as f32 / height_pixels as f32,
        0.05,
        32_000.0,
    )
    .ok()?;
    let clip = ViewClipPlane::new([0.0, 1.0, 0.0, -height]).ok()?;
    SecondaryViewRequest::new(&view, extent, Some(clip), ViewAir::Plane).ok()
}

fn viewport(render_extent: [u32; 2], maximum: [u32; 2], percent: u32) -> [u32; 2] {
    std::array::from_fn(|i| {
        let pixels = (u64::from(render_extent[i]) * u64::from(percent)).div_ceil(100);
        u32::try_from(pixels)
            .expect("viewport cannot exceed render extent")
            .min(maximum[i])
    })
}

/// Texture binding range shared by the water surface variants.
pub(crate) const FIRST_BINDING: u32 = 42;

pub(crate) struct Mirrors {
    slots: [SecondaryView; COUNT],
    filter: texture::Filter,
    images: texture::Images,
    state: wgpu::Buffer,
    bands: Bands,
    selected: [Option<LevelKey>; COUNT],
    pending: [Option<LevelKey>; COUNT],
    mask: u32,
    eye: Option<[f32; 3]>,
    pending_eye: [f32; 3],
    accepted_draws: [Option<crate::MirrorViewDraw>; COUNT],
    pub(crate) used_visibility: bool,
    pub(crate) draws: [Option<crate::MirrorViewDraw>; COUNT],
}

impl Mirrors {
    pub(crate) fn new(surface: &SceneSurface<'_>, buffered: bool) -> Result<Self, String> {
        let slots: [SecondaryView; COUNT] = surface
            .secondary_views
            .to_vec()
            .try_into()
            .map_err(|_| "missing water mirror slots")?;
        let filter = texture::Filter::new(surface, buffered);
        let state = filter.state(&slots)?;
        let images = texture::Images::new(&filter, &slots, &state);
        Ok(Self {
            slots,
            filter,
            images,
            state,
            bands: Bands::default(),
            selected: [None; COUNT],
            pending: [None; COUNT],
            mask: 0,
            eye: None,
            pending_eye: [0.0; 3],
            accepted_draws: [None; COUNT],
            used_visibility: false,
            draws: [None; COUNT],
        })
    }

    pub(crate) fn layout() -> [wgpu::BindGroupLayoutEntry; 4] {
        let stages = wgpu::ShaderStages::FRAGMENT;
        let sampled = |offset, filterable| {
            binding::texture(
                FIRST_BINDING + offset,
                stages,
                wgpu::TextureSampleType::Float { filterable },
                wgpu::TextureViewDimension::D2Array,
            )
        };
        [
            sampled(0, true),
            sampled(1, false),
            binding::sampler(
                FIRST_BINDING + 2,
                stages,
                wgpu::SamplerBindingType::Filtering,
            ),
            binding::storage(FIRST_BINDING + 3, stages, true, STATE_BYTES),
        ]
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = wgpu::BindGroupEntry<'_>> {
        let (colour, depth) = self.images.views();
        [
            Some(wgpu::BindingResource::TextureView(colour)),
            depth.map(wgpu::BindingResource::TextureView),
            Some(wgpu::BindingResource::Sampler(self.filter.sampler())),
            Some(self.state.as_entire_binding()),
        ]
        .into_iter()
        .zip(FIRST_BINDING..)
        .filter_map(|(resource, binding)| {
            resource.map(|resource| wgpu::BindGroupEntry { binding, resource })
        })
    }

    pub(crate) fn declare(&self, graph: &mut EffectGraph) -> Vec<EffectAccess> {
        self.images.declare(graph, &self.state)
    }

    pub(crate) fn record(
        &mut self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        map: &Map,
        (open_sea, film, hollow_display): (Option<usize>, Option<&PreparedWetness>, &[[u32; 2]]),
        opaque: &OpticsBodies,
        (quality, visibility): (&QualitySettings, &mut visibility::Visibility),
    ) {
        let [count, extent] = quality.knobs() else {
            unreachable!("the mirror declares two controls")
        };
        let previous = if frame.history_reset {
            [None; COUNT]
        } else {
            self.selected
        };
        let sample = visibility.begin(frame);
        let mut select = |film: Option<&MirrorFilm<'_>>| {
            bands::select(
                frame,
                map,
                hollow_display,
                open_sea,
                film,
                (previous, count.value as usize),
                &mut self.bands,
                sample,
            )
        };
        let (selected, competing) = if let Some(field) = film {
            field.read_field(|rows, immutable| {
                let ground = MirrorFilm::new(rows, immutable);
                select(ground.as_ref())
            })
        } else {
            select(None)
        };
        self.used_visibility = competing && sample.is_some();
        if competing {
            visibility.arm(queue, frame);
        }
        self.pending = [None; COUNT];
        self.mask = 0;
        self.draws = [None; COUNT];
        self.pending_eye = frame.camera;
        self.filter.exposure_side = frame.exposure_side;
        // For rotation about a fixed eye, the planar reflection and the water
        // point have the same screen motion. Translation introduces parallax.
        let fixed_eye = !frame.history_reset && self.eye == Some(frame.camera);
        let mut state = MirrorInputs::zeroed();
        for (i, (level, slot)) in selected.into_iter().zip(&self.slots).enumerate() {
            if let Some(level) = level
                && let Some(request) = request(frame, &level, slot.maximum_extent(), extent.value)
            {
                let accepted = slot.request(&request);
                debug_assert!(accepted.is_ok(), "{accepted:?}");
                if accepted.is_ok() {
                    self.pending[i] = Some(level.key);
                    self.mask |= 1 << i;
                    state.levels[i] = level.render_height();
                    state.levels[i + COUNT] = 1.0;
                    state.hollows[i] = u32::from(level.key.hollows);
                    let draw = crate::MirrorViewDraw {
                        level: state.levels[i],
                        extent: viewport(frame.render_extent, slot.maximum_extent(), extent.value),
                    };
                    if fixed_eye
                        && self.accepted_draws[i] == Some(draw)
                        && previous[i] == Some(level.key)
                    {
                        state.history[i] = History::project(frame, opaque, draw.level, draw.extent);
                    }
                    self.draws[i] = Some(draw);
                }
            }
        }
        queue.write_buffer(&self.state, 0, bytemuck::bytes_of(&state));
    }

    pub(crate) fn submitted(&mut self, history_advanced: bool) {
        if history_advanced {
            self.selected = self.pending;
            self.eye = Some(self.pending_eye);
            self.accepted_draws = self.draws;
        }
    }

    pub(crate) fn resource_bytes(&self) -> [(String, u64); 3] {
        let [colour, depth] = self.images.bytes();
        [
            ("water mirror radiance and coverage".into(), colour),
            ("water mirror depth".into(), depth),
            ("water mirror levels".into(), STATE_BYTES),
        ]
    }

    pub(crate) fn active(&self) -> bool {
        self.mask != 0
    }

    pub(crate) fn encode(&self, pass: &mut wgpu::ComputePass<'_>) {
        self.images.encode(&self.filter, self.mask, pass);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resize(
        &self,
    ) -> impl FnOnce(&[SecondaryView]) -> Result<Self, thrum_render::runtime::FrameError> + use<>
    {
        let filter = self.filter.clone();
        let selected = self.selected;
        let eye = self.eye;
        let accepted_draws = self.accepted_draws;
        move |slots| {
            let slots: [SecondaryView; COUNT] = slots.to_vec().try_into().map_err(|_| {
                thrum_render::runtime::FrameError::InvalidState(
                    "missing replacement water mirror slots",
                )
            })?;
            let state = filter
                .state(&slots)
                .map_err(thrum_render::runtime::FrameError::InvalidState)?;
            let images = texture::Images::new(&filter, &slots, &state);
            Ok(Self {
                slots,
                filter,
                images,
                state,
                bands: Bands::default(),
                selected,
                pending: [None; COUNT],
                mask: 0,
                eye,
                pending_eye: [0.0; 3],
                accepted_draws,
                used_visibility: false,
                draws: [None; COUNT],
            })
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resize_graph(&self, graph: &mut EffectGraph, index: usize) {
        self.images.resize_graph(graph, index, &self.state);
    }

    pub(crate) fn pack_depth(entries: &mut Vec<wgpu::BindGroupLayoutEntry>) {
        entries.retain(|entry| entry.binding != FIRST_BINDING + 1);
        let state = entries
            .iter_mut()
            .find(|entry| entry.binding == FIRST_BINDING + 3)
            .expect("mirror records");
        *state = binding::storage(state.binding, wgpu::ShaderStages::FRAGMENT, true, 0);
    }

    pub(crate) fn buffered(entries: &[wgpu::BindGroupLayoutEntry]) -> bool {
        !entries
            .iter()
            .any(|entry| entry.binding == FIRST_BINDING + 1)
    }

    pub(crate) fn shader(source: String, buffered: bool) -> String {
        let source = source
            + "\n"
            + SecondaryView::record_wgsl()
            + &surface_records(buffered)
            + crate::MIRROR_PROJECTION_WGSL;
        let lookup = include_str!("mirror/lookup.wgsl");
        if buffered {
            source
                + include_str!("mirror/buffer_depth.wgsl")
                + include_str!("mirror/sharp.wgsl")
                + lookup
        } else {
            source + include_str!("mirror/texture_depth.wgsl") + crate::MIRROR_SHARP_WGSL + lookup
        }
    }
}
