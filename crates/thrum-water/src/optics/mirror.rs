mod history;
mod texture;

use super::{BODY_CAPACITY, OpticsBodies};
use crate::wet_ground::MirrorFilm;
use bytemuck::{Pod, Zeroable};
use history::History;
use thrum_render::wetness::PreparedWetness;

use thrum_render::{
    binding,
    contribution::{EffectAccess, EffectGraph, SceneSurface, SecondaryView},
};

use glam::{DVec3, Mat4, Vec3, Vec4};
use thrum_render::{
    contribution::{
        ContributionFrame, QualityInvalidation, QualityKnob, QualitySettings, SecondaryViewRequest,
        SecondaryViewSlot, ViewAir, ViewClipPlane,
    },
    synthetic::SyntheticView,
};
use thrum_water_model::{Bed, BodyKind, Hollows, Map};

pub(crate) const COUNT: usize = 2;
const PLANE_TOLERANCE: f64 = 1.0;
const HOLLOWS_BAND_HEIGHT: f64 = 0.05;
const VIEW_MARGIN: f32 = 1.25;
const GRID: [u32; 2] = [32, 18];
const RECORD_BYTES: u64 = size_of::<thrum_render::contribution::SecondaryViewRecord>() as u64;
const STATE_BYTES: u64 = size_of::<MirrorInputs>() as u64 + COUNT as u64 * RECORD_BYTES;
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
            governor_steps: None,
        },
        QualityKnob {
            name: "water.mirror_view_extent".into(),
            effect: "Mirror viewport as a percentage of the main extent per axis",
            value: 50,
            range: 25..=50,
            invalidation: QualityInvalidation::None,
            governor_steps: None,
        },
    ])
    .expect("water mirror quality declarations")
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LevelKey {
    body: usize,
    band: usize,
    hollows: bool,
}

#[derive(Clone)]
struct Level {
    key: LevelKey,
    height: f64,
    pixels: u32,
    samples: Vec<f64>,
    has_film: bool,
}

/// Standing water on this frame, in the same label order and at the same
/// interpolated heights as the GPU map and the submitted puddle tiles.
struct HollowReceivers<'a> {
    body: usize,
    hollow: &'a Hollows,
    display: &'a [[u32; 2]],
}

impl HollowReceivers<'_> {
    fn level(&self, label: u32) -> Option<f64> {
        self.display
            .get(label as usize)
            .map(|pair| f64::from(f32::from_bits(pair[0])))
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "finite grid coordinates are checked inside the rectangle before indexing"
    )]
    fn standing_at(&self, point: DVec3) -> Option<f64> {
        let (origin, spacing, [width, height]) = self.hollow.lattice();
        let x = (point.x - origin[0]) / spacing;
        let z = (point.z - origin[1]) / spacing;
        if !(0.0..width as f64).contains(&x) || !(0.0..height as f64).contains(&z) {
            return None;
        }
        let cell = z as usize * width + x as usize;
        let level = self.level(self.hollow.labels()[cell])?;
        (level > self.hollow.heights()[cell]).then_some(level)
    }
}

impl Level {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "world metres at the GPU boundary"
    )]
    fn render_height(&self) -> f32 {
        self.height as f32
    }
}

fn levels(
    map: &Map,
    hollows: &[HollowReceivers<'_>],
    eye_height: f64,
    open_sea: Option<usize>,
    film: Option<&MirrorFilm<'_>>,
) -> Vec<Level> {
    let mut levels: Vec<Level> = Vec::new();
    for (body, declaration) in (0..).map_while(|id| map.body(id).map(|body| (id, body))) {
        if open_sea.is_some_and(|sea| sea != body) {
            continue;
        }
        let height = declaration.level + declaration.stage.value;
        match &declaration.kind {
            BodyKind::Chart(_) => {}
            BodyKind::Hollows(hollow) => {
                let Some(receivers) = hollows.iter().find(|receiver| receiver.body == body) else {
                    continue;
                };
                let mut candidates = Vec::new();
                // Only levels that have a covered cell can take a view.
                let mut covered = vec![false; hollow.hollow_count()];
                for (&height, &label) in hollow.heights().iter().zip(hollow.labels()) {
                    if let Some(wet) = covered.get_mut(label as usize) {
                        *wet |= receivers.level(label).is_some_and(|level| level > height);
                    }
                }
                candidates.extend(receivers.display.iter().enumerate().filter_map(
                    |(label, pair)| {
                        let height = f64::from(f32::from_bits(pair[0]));
                        (covered[label] && height <= eye_height).then_some((height, label, true))
                    },
                ));
                if let Some(film) = film.filter(|film| film.matches(hollow)) {
                    candidates.extend(
                        film.levels()
                            .filter(|&(_, height)| height <= eye_height)
                            .map(|(cell, height)| (height, cell + hollow.hollow_count(), false)),
                    );
                }
                candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let mut begin = 0;
                while let Some(&(height, band, _)) = candidates.get(begin) {
                    let end = begin
                        + candidates[begin..].partition_point(|&(candidate, _, _)| {
                            candidate - height <= HOLLOWS_BAND_HEIGHT
                        });
                    let mut samples: Vec<_> = candidates[begin..end]
                        .iter()
                        .filter(|&&(_, _, standing)| standing)
                        .map(|&(height, _, _)| height)
                        .collect();
                    samples.dedup_by(|a, b| a.to_bits() == b.to_bits());
                    levels.push(Level {
                        key: LevelKey {
                            body,
                            band,
                            hollows: true,
                        },
                        height,
                        pixels: 0,
                        samples,
                        has_film: candidates[begin..end]
                            .iter()
                            .any(|&(_, _, standing)| !standing),
                    });
                    begin = end;
                }
            }
            _ if height <= eye_height
                && !levels.iter().any(|level| {
                    !level.key.hollows && (level.height - height).abs() <= PLANE_TOLERANCE
                }) =>
            {
                levels.push(Level {
                    key: LevelKey {
                        body,
                        band: 0,
                        hollows: false,
                    },
                    height,
                    pixels: 0,
                    samples: vec![height],
                    has_film: false,
                });
            }
            _ => {}
        }
    }
    levels
}

fn select(
    frame: &ContributionFrame,
    map: &Map,
    hollow_display: &[[u32; 2]],
    open_sea: Option<usize>,
    film: Option<&MirrorFilm<'_>>,
    previous: [Option<LevelKey>; COUNT],
    count: usize,
) -> [Option<Level>; COUNT] {
    if count == 0 {
        return std::array::from_fn(|_| None);
    }
    let eye = Vec3::from_array(frame.camera);
    let hollows = hollow_receivers(map, hollow_display);
    let mut levels = levels(map, &hollows, f64::from(eye.y), open_sea, film);
    let world_from_clip = Mat4::from_cols_array_2d(&frame.view_proj).inverse();
    for y in 0..GRID[1] {
        for x in 0..GRID[0] {
            let ndc = |index: u32, count: u32| (index as f32 + 0.5) * 2.0 / count as f32 - 1.0;
            let near = world_from_clip * Vec4::new(ndc(x, GRID[0]), ndc(y, GRID[1]), 1.0, 1.0);
            let ray = near.truncate() / near.w - eye;
            if ray.y.abs() >= f32::EPSILON
                && let Some(first) = first_water(
                    map,
                    &levels,
                    &hollows,
                    open_sea,
                    film,
                    eye.as_dvec3(),
                    ray.as_dvec3(),
                )
            {
                levels[first].pixels += 1;
            }
        }
    }
    choose(&levels, previous, count)
}

fn hollow_receivers<'a>(map: &'a Map, mut display: &'a [[u32; 2]]) -> Vec<HollowReceivers<'a>> {
    (0..)
        .map_while(|body| map.body(body).map(|declaration| (body, declaration)))
        .filter_map(|(body, declaration)| {
            let BodyKind::Hollows(hollow) = &declaration.kind else {
                return None;
            };
            let (current, rest) = display.split_at_checked(hollow.hollow_count())?;
            display = rest;
            Some(HollowReceivers {
                body,
                hollow,
                display: current,
            })
        })
        .collect()
}

fn first_water(
    map: &Map,
    levels: &[Level],
    hollows: &[HollowReceivers<'_>],
    open_sea: Option<usize>,
    film: Option<&MirrorFilm<'_>>,
    eye: DVec3,
    ray: DVec3,
) -> Option<usize> {
    // One point per equal-area screen cell, assigned to its first visible water.
    let mut first = None;
    let mut closest = f64::INFINITY;
    for (index, level) in levels.iter().enumerate() {
        let receiver = level.key.hollows.then(|| {
            hollows
                .iter()
                .find(|entry| entry.body == level.key.body)
                .expect("a band has a hollows body")
        });
        for &height in &level.samples {
            let t = (height - eye.y) / ray.y;
            if t < 1.0 || t >= closest {
                continue;
            }
            let point = eye + t * ray;
            let stands = if let Some(receiver) = receiver {
                receiver
                    .standing_at(point)
                    .is_some_and(|sample| sample.to_bits() == height.to_bits())
            } else {
                map.sample([point.x, point.z]).is_some_and(|sample| {
                    sample.depth > 0.0
                        && open_sea.is_none_or(|sea| sea == sample.body)
                        && !matches!(
                            map.body(sample.body).map(|body| &body.kind),
                            Some(BodyKind::Hollows(_))
                        )
                        && (sample.row.level - height).abs() <= PLANE_TOLERANCE
                })
            };
            if stands {
                first = Some(index);
                closest = t;
            }
        }
        if let Some(film) = film.filter(|_| level.has_film) {
            let t = (level.height - eye.y) / ray.y;
            let point = eye + t * ray;
            if t >= 1.0
                && t < closest
                && film.height(point).is_some_and(|bed| {
                    (0.0..=HOLLOWS_BAND_HEIGHT).contains(&(bed - level.height))
                        && receiver.is_some_and(|receiver| receiver.standing_at(point).is_none())
                })
            {
                first = Some(index);
                closest = t;
            }
        }
    }
    first.filter(|&index| {
        // The contribution's hollows bed replaces the coarse map bed in its
        // rectangle. In particular that coarse bed can sit over a pothole.
        levels[index].key.hollows || !bed_occludes(map.bed(), eye, ray, closest)
    })
}

// Only march the part of the ray inside the authored bed. Sampling twice
// per bed cell also catches the near side of ridges at oblique angles.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clipped bed interval limits the sample count"
)]
fn bed_occludes(bed: &Bed, eye: DVec3, ray: DVec3, hit: f64) -> bool {
    let (origin, spacing, size) = bed.lattice();
    let mut entry: f64 = 1.0;
    let mut exit = hit;
    for (axis, coordinate) in [0, 2].into_iter().enumerate() {
        let low = origin[axis];
        let high = low + spacing * (size[axis] - 1) as f64;
        let start = eye[coordinate];
        let direction = ray[coordinate];
        if direction.abs() <= f64::EPSILON {
            if !(low..=high).contains(&start) {
                return false;
            }
        } else {
            let a = (low - start) / direction;
            let b = (high - start) / direction;
            entry = entry.max(a.min(b));
            exit = exit.min(a.max(b));
        }
    }
    if entry >= exit {
        return false;
    }
    let stride = 0.5 * spacing / ray.x.abs().max(ray.z.abs());
    let steps = ((exit - entry) / stride).ceil().max(1.0) as u32;
    (0..steps).any(|i| {
        let t = (exit - entry).mul_add((f64::from(i) + 0.5) / f64::from(steps), entry);
        let point = eye + ray * t;
        bed.height([point.x, point.z])
            .is_some_and(|height| height > point.y)
    })
}

fn choose(
    levels: &[Level],
    previous: [Option<LevelKey>; COUNT],
    count: usize,
) -> [Option<Level>; COUNT] {
    let mut selected = std::array::from_fn(|_| None);
    for (i, key) in previous.into_iter().take(count).enumerate() {
        selected[i] = levels
            .iter()
            .find(|level| level.pixels > 0 && Some(level.key) == key)
            .cloned();
    }
    for i in 0..count {
        if selected[i].is_none() {
            selected[i] = strongest_unused(levels, &selected);
        }
    }
    if let Some(challenger) = strongest_unused(levels, &selected)
        && let Some((weakest, current)) = selected
            .iter()
            .take(count)
            .enumerate()
            .filter_map(|(i, level)| level.as_ref().map(|level| (i, level)))
            .min_by_key(|(_, level)| level.pixels)
        && 4 * challenger.pixels > 5 * current.pixels
    {
        selected[weakest] = Some(challenger);
    }
    selected
}

fn strongest_unused(levels: &[Level], selected: &[Option<Level>; COUNT]) -> Option<Level> {
    levels
        .iter()
        .rev()
        .filter(|level| {
            level.pixels > 0
                && selected
                    .iter()
                    .flatten()
                    .all(|other| other.key != level.key)
        })
        .max_by_key(|level| level.pixels)
        .cloned()
}

fn request(
    frame: &ContributionFrame,
    level: &Level,
    maximum: [u32; 2],
    extent_percent: u32,
) -> Option<SecondaryViewRequest> {
    let height = level.render_height();
    let [x, y, z] = frame.camera;
    if y < height {
        return None;
    }
    let rows = Mat4::from_cols_array_2d(&frame.view_proj).transpose();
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
    selected: [Option<LevelKey>; COUNT],
    pending: [Option<LevelKey>; COUNT],
    mask: u32,
    eye: Option<[f32; 3]>,
    pending_eye: [f32; 3],
    accepted_draws: [Option<crate::MirrorViewDraw>; COUNT],
    pub(crate) draws: [Option<crate::MirrorViewDraw>; COUNT],
}

impl Mirrors {
    pub(crate) fn new(surface: &SceneSurface<'_>) -> Result<Self, String> {
        let slots: [SecondaryView; COUNT] = surface
            .secondary_views
            .to_vec()
            .try_into()
            .map_err(|_| "missing water mirror slots")?;
        let filter = texture::Filter::new(surface);
        let state = surface.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water mirror levels"),
            size: STATE_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let images = texture::Images::new(&filter, &slots, &state);
        Ok(Self {
            slots,
            filter,
            images,
            state,
            selected: [None; COUNT],
            pending: [None; COUNT],
            mask: 0,
            eye: None,
            pending_eye: [0.0; 3],
            accepted_draws: [None; COUNT],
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
        let [colour, depth] = self.images.views();
        [
            wgpu::BindingResource::TextureView(colour),
            wgpu::BindingResource::TextureView(depth),
            wgpu::BindingResource::Sampler(self.filter.sampler()),
            self.state.as_entire_binding(),
        ]
        .into_iter()
        .zip(FIRST_BINDING..)
        .map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource })
    }

    pub(crate) fn declare(&self, graph: &mut EffectGraph) -> [EffectAccess; 3] {
        self.images.declare(graph, &self.state)
    }

    pub(crate) fn record(
        &mut self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        map: &Map,
        (open_sea, film, hollow_display): (Option<usize>, Option<&PreparedWetness>, &[[u32; 2]]),
        opaque: &OpticsBodies,
        quality: &QualitySettings,
    ) {
        let [count, extent] = quality.knobs() else {
            unreachable!("the mirror declares two controls")
        };
        let previous = if frame.history_reset {
            [None; COUNT]
        } else {
            self.selected
        };
        let select = |film: Option<&MirrorFilm<'_>>| {
            select(
                frame,
                map,
                hollow_display,
                open_sea,
                film,
                previous,
                count.value as usize,
            )
        };
        let selected = if let Some(field) = film {
            field.read_field(|rows, immutable| {
                let ground = MirrorFilm::new(rows, immutable);
                select(ground.as_ref())
            })
        } else {
            select(None)
        };
        self.pending = [None; COUNT];
        self.mask = 0;
        self.draws = [None; COUNT];
        self.pending_eye = frame.camera;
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
            ("water mirror levels".into(), self.state.size()),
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
        let state = self.state.clone();
        let selected = self.selected;
        let eye = self.eye;
        let accepted_draws = self.accepted_draws;
        move |slots| {
            let slots: [SecondaryView; COUNT] = slots.to_vec().try_into().map_err(|_| {
                thrum_render::runtime::FrameError::InvalidState(
                    "missing replacement water mirror slots",
                )
            })?;
            let images = texture::Images::new(&filter, &slots, &state);
            Ok(Self {
                slots,
                filter,
                images,
                state,
                selected,
                pending: [None; COUNT],
                mask: 0,
                eye,
                pending_eye: [0.0; 3],
                accepted_draws,
                draws: [None; COUNT],
            })
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resize_graph(&self, graph: &mut EffectGraph, index: usize) {
        self.images.resize_graph(graph, index);
    }

    pub(crate) fn shader(source: String) -> String {
        source
            + "\n"
            + SecondaryView::record_wgsl()
            + &records()
            + crate::MIRROR_PROJECTION_WGSL
            + crate::MIRROR_SHARP_WGSL
            + include_str!("mirror/lookup.wgsl")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ridge_hides_only_the_water_beyond_it() {
        let bed = Bed::new(
            [0.0, 0.0],
            1.0,
            [5, 2],
            vec![-1.0, -1.0, 3.0, -1.0, -1.0, -1.0, -1.0, 3.0, -1.0, -1.0],
        )
        .expect("ridge across the bed");
        let eye = DVec3::new(-1.0, 1.0, 0.5);
        let direction = DVec3::new(1.0, -0.2, 0.0);
        // The far plane is reached beyond the ridge and the first plane
        // is reached before the slope. An eye over the ridge sees the far plane.
        assert!(bed_occludes(&bed, eye, direction * 0.1, 50.0));
        assert!(!bed_occludes(&bed, eye, direction * 0.1, 17.0));
        assert!(!bed_occludes(
            &bed,
            eye + DVec3::Y * 4.0,
            direction * 0.5,
            10.0
        ));
    }

    #[test]
    fn hollow_bands_rank_the_water_in_the_displayed_frame() {
        use thrum_water_model::{Body, NO_HOLLOW, Profile, Stage};

        let bed = Bed::new([0.0; 2], 8.0, [2; 2], vec![-1.0; 4]).expect("outer bed");
        let hollow = Hollows::new(
            [0.0; 2],
            1.0,
            [7, 1],
            vec![-1.0; 7],
            vec![0, NO_HOLLOW, 1, NO_HOLLOW, 2, NO_HOLLOW, 3],
            vec![0.06, 0.04, 0.14, 0.29],
        )
        .expect("four separated hollows");
        let map = Map::prepare(
            bed,
            vec![Body {
                kind: BodyKind::Hollows(hollow),
                name: "mirror receivers".into(),
                level: 0.0,
                stage: Stage {
                    min: 0.0,
                    max: 0.0,
                    value: 0.0,
                },
                fetch: 1.0,
                gains: [0.0; 4],
            }],
            Profile {
                margin_height: 0.0,
                swash_ratio: 0.0,
            },
        )
        .expect("prepared map");
        let display = [0.02_f32, 0.0, 0.125, 0.25].map(|level| [level.to_bits(); 2]);
        let hollows = hollow_receivers(&map, &display);
        let mut bands = levels(&map, &hollows, 2.0, None, None);
        assert_eq!(
            bands
                .iter()
                .map(|band| band.height.to_bits())
                .collect::<Vec<_>>(),
            [0.0_f64, 0.125, 0.25].map(f64::to_bits),
        );
        assert_eq!(bands[0].samples.len(), 2);

        let eye = DVec3::new(3.5, 2.0, 2.0);
        for (x, height, area) in [
            (0.5, 0.02, 5),
            (2.5, 0.0, 5),
            (4.5, 0.125, 8),
            (6.5, 0.25, 6),
        ] {
            let ray = (DVec3::new(x, height, 0.5) - eye) * 0.5;
            let index = first_water(&map, &bands, &hollows, None, None, eye, ray)
                .expect("visible standing water at the submitted height");
            bands[index].pixels += area;
        }
        let initial = choose(&bands, [None; COUNT], COUNT);
        let ids = |selected: &[Option<Level>; COUNT]| {
            selected
                .each_ref()
                .map(|slot| slot.as_ref().map(|band| band.key.band))
        };
        assert_eq!(ids(&initial), [Some(1), Some(2)]);

        let previous = initial
            .each_ref()
            .map(|slot| slot.as_ref().map(|band| band.key));
        bands[2].pixels = 10;
        assert_eq!(ids(&choose(&bands, previous, COUNT)), [Some(1), Some(2)]);
        bands[2].pixels = 11;
        assert_eq!(ids(&choose(&bands, previous, COUNT)), [Some(1), Some(3)]);
    }

    #[test]
    fn level_keeps_its_slot_through_the_quarter_boundary() {
        let levels = |areas: [u32; 3]| {
            areas
                .into_iter()
                .enumerate()
                .map(|(body, pixels)| Level {
                    key: LevelKey {
                        body,
                        band: 0,
                        hollows: false,
                    },
                    height: body as f64 * 2.0,
                    pixels,
                    samples: Vec::new(),
                    has_film: false,
                })
                .collect::<Vec<_>>()
        };
        let names = |picked: [Option<Level>; COUNT]| picked.map(|level| level.map(|x| x.key.body));
        let initial = choose(&levels([200, 80, 60]), [None; COUNT], COUNT);
        let previous = initial
            .each_ref()
            .map(|level| level.as_ref().map(|x| x.key));
        assert_eq!(names(initial), [Some(0), Some(1)]);
        assert_eq!(
            names(choose(&levels([200, 80, 100]), previous, COUNT)),
            [Some(0), Some(1)]
        );
        assert_eq!(
            names(choose(&levels([200, 80, 101]), previous, COUNT)),
            [Some(0), Some(2)]
        );
        assert_eq!(
            names(choose(&levels([200, 0, 1]), previous, COUNT)),
            [Some(0), Some(2)]
        );
        assert_eq!(
            names(choose(&levels([200, 80, 101]), previous, 1)),
            [Some(0), None]
        );
    }
}
