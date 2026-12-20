//! Prepared map products and the shared camera-independent WGSL sampler.
use crate::WaterError;
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;
use thrum_render::binding;
use thrum_render::contribution::EffectTime;
use thrum_water_model::{BodyKind, Gauge, Map};
use wgpu::util::DeviceExt;

mod bounded_track;
mod candidates;
mod current_track;
mod hollows;
mod rivers;
mod sills;
use bounded_track::{BoundedTrack, uniform_current};
use current_track::CurrentTrack;
use hollows::HollowsGpu;
use sills::SillOrder;

struct SharedTrack {
    layer: u32,
    track: BoundedTrack,
    sampled: bool,
}

pub(crate) struct WaveTracks {
    records: [[f32; 4]; BODY_LIMIT],
    groups: [usize; BODY_LIMIT],
    bounded: [Option<SharedTrack>; BODY_LIMIT],
    parallel: [Option<CurrentTrack>; BODY_LIMIT],
}

impl WaveTracks {
    pub(crate) fn query_track(
        &self,
        body: usize,
        point: [f64; 2],
        current: [f64; 2],
        map: &Map,
    ) -> ([f64; 4], [[f64; 4]; 2]) {
        self.query_track_with_current(body, point, current, map, |point| {
            map.supported_row(body, point).current
        })
    }

    fn query_track_with_current(
        &self,
        body: usize,
        point: [f64; 2],
        current: [f64; 2],
        map: &Map,
        current_at: impl Fn([f64; 2]) -> [f64; 2],
    ) -> ([f64; 4], [[f64; 4]; 2]) {
        let bed = map.bed();
        let track = self.at(body, point, current, bed);
        if track[3] == 0.0 {
            return (track, [[0.0; 4]; 2]);
        }
        // A symmetric difference also defines the derivative at cell creases.
        // Keep the interval large enough to resolve f32 track samples.
        let step = bed.lattice().1 / 128.0;
        let mut current_gradient = [0.0; 4];
        let mut track_gradient = [0.0; 4];
        for axis in 0..2 {
            let mut lo = point;
            let mut hi = point;
            lo[axis] -= step;
            hi[axis] += step;
            let a = current_at(lo);
            let b = current_at(hi);
            let before = self.at(body, lo, a, bed);
            let after = self.at(body, hi, b, bed);
            let second = if track[3] > 0.0 { 2 } else { 1 };
            for (component, index) in [0, second].into_iter().enumerate() {
                current_gradient[2 * axis + component] =
                    (b[component] - a[component]) / (2.0 * step);
                track_gradient[2 * axis + component] =
                    (after[index] - before[index]) / (2.0 * step);
            }
        }
        (track, [current_gradient, track_gradient])
    }

    fn new(map: &Map) -> Self {
        // A fully joined row can be drawn by either chart. Connected charts
        // share the same carriage even when their authored currents differ.
        let mut groups = std::array::from_fn(|id| id);
        for id in 0..BODY_LIMIT {
            if let Some(BodyKind::Chart(chart)) = map.body(id).map(|body| &body.kind) {
                for end in chart.ends.iter().filter(|end| !end.is_brink()) {
                    if matches!(
                        map.body(end.body).map(|body| &body.kind),
                        Some(BodyKind::Chart(_))
                    ) {
                        let from = groups[id];
                        let to = groups[end.body];
                        for group in &mut groups {
                            if *group == from {
                                *group = to;
                            }
                        }
                    }
                }
            }
        }
        Self {
            records: [[0.0; 4]; BODY_LIMIT],
            groups,
            bounded: std::array::from_fn(|_| None),
            parallel: std::array::from_fn(|_| None),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "prepared chart records use GPU metres"
    )]
    fn prepare(
        &mut self,
        map: &Map,
        id: usize,
        chart: &thrum_water_model::Chart,
        layers: &mut u32,
    ) -> [f32; 4] {
        let group = self.groups[id];
        let linked = self
            .groups
            .iter()
            .enumerate()
            .any(|(member, &value)| member != id && value == group);
        let changing = map.flow_bands().is_some()
            && river_samples(map, id)
                .iter()
                .skip(1)
                .any(|sample| sample.currents != chart.currents);
        if !linked
            && !changing
            && let Some(track) = CurrentTrack::prepare(chart, map.bed())
        {
            let record = [
                track.reference as f32,
                if track.axis == 0 { 1.0 } else { 2.0 },
                0.0,
                0.0,
            ];
            self.parallel[id] = Some(track);
            *layers += 1;
            return record;
        }
        if !linked
            && !changing
            && chart.ends.iter().all(thrum_water_model::End::is_brink)
            && uniform_current(chart)
        {
            return [0.0; 4];
        }
        let shared = self.bounded[group].get_or_insert_with(|| {
            let charts = self
                .groups
                .iter()
                .enumerate()
                .filter(|&(_, &value)| value == group)
                .filter_map(|(member, _)| match &map.body(member)?.kind {
                    BodyKind::Chart(chart) => Some((member, chart)),
                    _ => None,
                });
            let (_, spacing, size) = map.bed().lattice();
            let layer = *layers;
            *layers += 1;
            // Joined charts must agree on carriage at their ends. Keep the
            // steady reference for any track shared with a one-sample chart.
            let sampled = charts.clone().all(|(member, _)| sampled_river(map, member));
            let authored: Vec<_> = charts.clone().map(|(_, chart)| chart).collect();
            let mut track = BoundedTrack::prepare(&authored, size, spacing);
            if map.flow_bands().is_some() {
                let samples: Vec<_> = charts
                    .map(|(member, _)| river_samples(map, member))
                    .filter(|samples| !samples.is_empty())
                    .collect();
                if !samples.is_empty() {
                    track.bound_entire_current(&samples, size, spacing);
                }
            }
            SharedTrack {
                layer,
                track,
                sampled,
            }
        });
        // The bounded record's y component selects its reference rule.
        [
            shared.layer as f32,
            f32::from(shared.sampled),
            shared.track.period_limit,
            -1.0,
        ]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped chart lattice in GPU metres"
    )]
    pub(crate) fn at(
        &self,
        body: usize,
        world: [f64; 2],
        current: [f64; 2],
        bed: &thrum_water_model::Bed,
    ) -> [f64; 4] {
        let mut record = self.records[body].map(f64::from);
        if let Some(shared) = &self.bounded[self.groups[body]] {
            if shared.sampled {
                record[..2]
                    .copy_from_slice(&shared.track.sampled_river_reference(world, current, bed));
                return record;
            }
            let sample = shared.track.sample(world, bed);
            for axis in 0..2 {
                let authored = f64::from(sample[2 + axis]);
                let scale =
                    (authored * current[axis] / (authored * authored).max(1e-12)).clamp(0.0, 1.0);
                record[axis] = f64::from(sample[axis]) * scale;
            }
            return record;
        }
        let Some(track) = &self.parallel[body] else {
            return record;
        };
        let (origin, spacing, size) = bed.lattice();
        let axis = track.axis;
        let grid = ((world[axis] - origin[axis]) / spacing).clamp(
            0.0,
            f64::from(u32::try_from(size[axis] - 1).expect("GPU lattice")),
        );
        let first = (grid.floor() as usize).min(size[axis] - 2);
        let next = first + 1;
        let [coordinate, speed] = track.at(first);
        let [next_coordinate, next_speed] = track.at(next);
        let alpha = grid - f64::from(u32::try_from(first).expect("GPU lattice"));
        let delta = next_coordinate - coordinate;
        let coordinate = delta.mul_add(alpha, coordinate);
        let speed = (next_speed - speed).mul_add(alpha, speed);
        let blend = (current[axis].abs() / speed).clamp(0.0, 1.0);
        [
            coordinate,
            track.reference,
            blend,
            if axis == 0 { 1.0 } else { 2.0 },
        ]
    }
}

fn river_samples(map: &Map, body: usize) -> &[thrum_water_model::FlowSample] {
    map.river_of(body)
        .and_then(|(river, chart)| Some(map.river(river)?.charts.get(chart)?.samples.as_slice()))
        .unwrap_or_default()
}

pub(super) fn sampled_river(map: &Map, body: usize) -> bool {
    map.river_of(body).is_some_and(|(river, _)| {
        map.flow_bands().is_some() || map.river(river).is_some_and(|river| river.gauges.len() > 1)
    })
}

/// Choose the carriage shader for charts that can have different currents
/// in the same interaction window at a supported gauge.
pub(super) fn varying_river_current(map: &Map) -> bool {
    let bed = map.bed().heights();
    let key = |current: [f64; 2]| current.map(|part| if part == 0.0 { 0 } else { part.to_bits() });
    (0..BODY_LIMIT).any(|body| {
        let Some(declaration) = map.body(body) else {
            return false;
        };
        let BodyKind::Chart(chart) = &declaration.kind else {
            return false;
        };
        if !sampled_river(map, body) {
            return false;
        }
        let (river, chart_index) = map.river_of(body).expect("sampled chart");
        let authored = &map.river(river).expect("sampled river").charts[chart_index];
        let mut first_join_current = None;
        let joins = || chart.ends.iter().filter(|end| !end.is_brink());
        let joined = joins().next().is_some();
        for (index, sample) in authored.samples.iter().enumerate() {
            let mut currents = sample
                .currents
                .iter()
                .copied()
                .zip(&sample.levels)
                .zip(bed.iter().zip(&chart.footprint))
                .filter_map(|((current, level), (ground, inside))| {
                    (*inside && level > ground).then_some(current)
                })
                .map(key);
            if let Some(current) = currents.next()
                && (currents.any(|other| other != current)
                    || joined && *first_join_current.get_or_insert(current) != current)
            {
                return true;
            }
            if let Some(lower) = index.checked_sub(1)
                && authored.wetting[lower]
                    .iter()
                    .zip(&sample.currents)
                    .any(|(wetting, current)| wetting.is_some() && key(*current) != [0; 2])
            {
                return true;
            }
        }
        let Some(current) = first_join_current else {
            return false;
        };
        joins().any(|end| {
            let receiver = map.body(end.body).expect("prepared chart end");
            let BodyKind::Chart(chart) = &receiver.kind else {
                return current != [0; 2];
            };
            let differs = |currents: &[[f64; 2]]| {
                currents
                    .iter()
                    .zip(&chart.footprint)
                    .any(|(other, inside)| *inside && key(*other) != current)
            };
            differs(&chart.currents)
                || river_samples(map, end.body)
                    .iter()
                    .any(|sample| differs(&sample.currents))
        })
    })
}

pub(super) fn river_receivers(map: &Map) -> [bool; BODY_LIMIT] {
    let mut receivers = [false; BODY_LIMIT];
    for (body, declaration) in
        (0..BODY_LIMIT).map_while(|body| map.body(body).map(|declaration| (body, declaration)))
    {
        if let BodyKind::Chart(chart) = &declaration.kind
            && sampled_river(map, body)
        {
            for end in chart.ends.iter().filter(|end| !end.is_brink()) {
                receivers[end.body] = true;
            }
        }
    }
    receivers
}

pub(crate) const BODY_LIMIT: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BodyRecord {
    level: [f32; 4],
    gains: [f32; 4],
    layers: [u32; 4],
    ends: [[f32; 4]; 2],
    joins: [[f32; 4]; 2],
    // A bounded track stores its layer, sampled-reference flag, period limit and mode.
    track: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MapRecord {
    origin_spacing_margin: [f32; 4],
    size_count_sea: [u32; 4],
    swash: [f32; 4],
    bodies: [BodyRecord; BODY_LIMIT],
}

/// Only immutable declarations authorize the short lookup. The live gauge,
/// river switch, wetting and support still come from the displayed map.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum IsolatedFlow {
    Single,
    Gauged,
}
impl IsolatedFlow {
    fn prepare(map: &Map) -> Option<Self> {
        if map.body(1).is_some() || map.flow_bands().is_none() {
            return None;
        }
        let BodyKind::Chart(chart) = &map.body(0)?.kind else {
            return None;
        };
        if !chart.ends.is_empty() || !map.brink_banks(0).is_empty() {
            return None;
        }
        let (river, _) = map.river_of(0)?;
        Some(if map.river(river)?.gauges.len() == 1 {
            Self::Single
        } else {
            Self::Gauged
        })
    }

    pub(super) fn pixel(self) -> String {
        let field = match self {
            Self::Single => include_str!("map_gpu/single_stage.wgsl"),
            Self::Gauged => include_str!("map_gpu/gauged_stage.wgsl"),
        };
        field.to_owned() + include_str!("map_gpu/isolated_pixel.wgsl")
    }
}

// A prepared upload can be abandoned. The column texture still needs the
// new map on the next attempt, even if its buffers are already up to date.
enum ColumnState {
    Submitted,
    Pending,
}

/// Bed lattice and body records belonging to one device.
pub struct MapGpu {
    pub(crate) texture: wgpu::Texture,
    pub(crate) info: wgpu::Buffer,
    revision: Option<u64>,
    columns: ColumnState,
    uploaded_stages: Stages,
    sampled_map: Option<Map>,
    // Retaining the last immutable support arrays makes pointer identity
    // safe across rollbacks, even when two maps share a revision number.
    uploaded_support: Option<Arc<Map>>,
    submitted_support: Option<Arc<Map>>,
    recorded: Option<StageEndpoints>,
    submitted: Option<StageEndpoints>,
    previous_levels: Option<[f32; BODY_LIMIT]>,
    record: MapRecord,
    tracks: Arc<WaveTracks>,
    support: Vec<[f32; 4]>,
    sills: [Option<SillOrder>; BODY_LIMIT],
    candidates: Option<candidates::Candidates>,
    hollows: Option<HollowsGpu>,
    rivers: [Option<rivers::ChartLayers>; BODY_LIMIT],
    flow: bool,
    flow_layers: [[u32; 4]; BODY_LIMIT],
    brink_banks: bool,
    sea_receives_river: bool,
    isolated_flow: Option<IsolatedFlow>,
}

#[derive(Clone, Copy)]
struct StageEndpoints {
    time: EffectTime,
    from: Stages,
    to: Stages,
}

impl StageEndpoints {
    fn record(time: EffectTime, current: &Stages, previous: Option<&Self>) -> Self {
        let Some(previous) =
            previous.filter(|p| p.time.epoch == time.epoch && p.time.timeline == time.timeline)
        else {
            return Self {
                time,
                from: *current,
                to: *current,
            };
        };
        if previous.time.tick == time.tick {
            // Resampling a tick keeps its endpoints, even if new edits arrived.
            return Self { time, ..*previous };
        }
        let from = if previous.time.tick.checked_add(1) == Some(time.tick) {
            previous.to
        } else {
            *current
        };
        Self {
            time,
            from,
            to: *current,
        }
    }

    fn stages(&self) -> Stages {
        let alpha = f64::from(self.time.alpha);
        if alpha >= 1.0 || self.from.same(&self.to) {
            return self.to;
        }
        Stages {
            bodies: std::array::from_fn(|id| {
                let from = self.from.bodies[id];
                (self.to.bodies[id] - from).mul_add(alpha, from)
            }),
            gauges: std::array::from_fn(|id| {
                let to = self.to.gauges[id]?;
                let from = self.from.gauges[id].unwrap_or(to);
                Some((to - from).mul_add(alpha, from))
            }),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Stages {
    bodies: [f64; BODY_LIMIT],
    gauges: [Option<f64>; BODY_LIMIT],
}

impl Stages {
    fn same(&self, other: &Self) -> bool {
        self.bodies.map(f64::to_bits) == other.bodies.map(f64::to_bits)
            && self.gauges.map(|v| v.map(f64::to_bits)) == other.gauges.map(|v| v.map(f64::to_bits))
    }
}

fn stages(map: &Map) -> Stages {
    Stages {
        bodies: std::array::from_fn(|id| map.body(id).map_or(0.0, |body| body.stage.value)),
        gauges: std::array::from_fn(|id| match map.river(id)?.gauge {
            Gauge::Stage(_) => Some(map.gauge(id)),
            _ => None,
        }),
    }
}

/// A live map is already sampled. Otherwise hold the two submitted tick
/// endpoints during resampling, even across a discarded preparation.
struct FrameStages {
    recorded: StageEndpoints,
    displayed: Stages,
    sample: Option<Map>,
}

impl FrameStages {
    fn resolve(
        map: &Map,
        time: EffectTime,
        live: bool,
        previous: Option<&StageEndpoints>,
        submitted: Option<&Map>,
    ) -> Self {
        let authored = stages(map);
        let recorded = StageEndpoints::record(time, &authored, if live { None } else { previous });
        let displayed = recorded.stages();
        let held = !recorded.to.same(&authored);
        let sample = (held || !authored.same(&displayed)).then(|| {
            let source = if held { submitted.unwrap_or(map) } else { map };
            let count = (0..BODY_LIMIT)
                .take_while(|&id| source.body(id).is_some())
                .count();
            source
                .display_stages(&displayed.bodies[..count], &displayed.gauges)
                .expect("bounded tick stages")
        });
        Self {
            recorded,
            displayed,
            sample,
        }
    }

    fn map<'a>(&'a self, map: &'a Map) -> &'a Map {
        self.sample.as_ref().unwrap_or(map)
    }
}

/// WGSL declarations and sampling functions, with map resources in group 3.
pub fn declarations() -> String {
    declarations_at(3)
}

/// Map shader declarations with the specified resource group.
pub fn declarations_at(group: u32) -> String {
    map_source(
        group,
        false,
        ChartSource::Steady,
        false,
        BankSource::Ordinary,
    )
}

#[derive(Clone, Copy)]
enum BankSource {
    Ordinary,
    Brink,
}

#[derive(Clone, Copy)]
enum ChartSource {
    Independent,
    Steady,
    River,
}

fn map_source(
    group: u32,
    hollows: bool,
    charts: ChartSource,
    flow: bool,
    bank: BankSource,
) -> String {
    let rivers = matches!(charts, ChartSource::River);
    let sample_hollows = if hollows {
        "    let local = hollows_sample(point);\n    if local.has_bed { return local; }\n"
    } else {
        ""
    };
    // The steady specialization keeps its original source and texture layout.
    let (chart_cell, river_source) = if rivers {
        (
            "river_chart_cell(cell, k, body)",
            include_str!("map_gpu/rivers.wgsl"),
        )
    } else {
        (
            "textureLoad(bed_map, cell.corners[k], i32(body.layers.z), 0)",
            "",
        )
    };
    let cell_coordinates = if rivers {
        include_str!("map_gpu/river_cell_coordinates.wgsl")
    } else {
        include_str!("map_gpu/steady_cell_coordinates.wgsl")
    };
    let chart_join = match charts {
        ChartSource::Independent => "row",
        ChartSource::Steady => "chart_row(point, body, row, rows)",
        ChartSource::River => "river_chart_row(point, body, row, rows)",
    };
    let (before, after) = include_str!("map_gpu/chart_body_join.wgsl")
        .split_once("chart_row(point, body, row, rows)")
        .expect("map body join call");
    let (contains, sample_chart, brink_source) = match bank {
        BankSource::Ordinary => (
            include_str!("map_gpu/chart_contains.wgsl"),
            include_str!("map_gpu/map_sample_chart.wgsl"),
            "",
        ),
        BankSource::Brink => (
            include_str!("map_gpu/brink_chart_contains.wgsl"),
            include_str!("map_gpu/brink_sample_chart.wgsl"),
            include_str!("map_gpu/brink_bank.wgsl"),
        ),
    };
    let map_sample = include_str!("map_sample.wgsl");
    let (map_head, map_tail) = map_sample
        .split_once("        // Bounded wave reference.\n")
        .expect("bounded wave reference");
    let steady_reference = include_str!("map_gpu/steady_wave_reference.wgsl");
    let wave_reference = if rivers {
        format!(
            "        if record.track.y != 0.0 {{\n{}        }}\n{steady_reference}",
            include_str!("map_gpu/river_wave_reference.wgsl"),
        )
    } else {
        steady_reference.to_owned()
    };
    let skip_disabled_river = if flow {
        "        if map.flow_layers[0].z == 0u && (map.flow_layers[id].x != 0u || body.joins[0].w > 0.0) { continue; }\n"
    } else {
        ""
    };
    let source = format!(
        "const BODY_LIMIT = {BODY_LIMIT}u;\nconst MAP_CANDIDATES = {rivers};\nconst WATER_MAP_GROUP = {group}u;\n{}{cell_coordinates}{}            let raw = {chart_cell};\n{before}{chart_join}{after}\n{contains}\n{}{sample_hollows}{}{skip_disabled_river}{sample_chart}{map_head}{wave_reference}{map_tail}\n{}{river_source}",
        include_str!("map_gpu/body_record.wgsl").to_owned()
            + if flow {
                include_str!("map_gpu/flow_record.wgsl")
            } else {
                include_str!("map_gpu/map_record.wgsl")
            }
            + include_str!("bed_reaches.wgsl")
            + include_str!("map.wgsl"),
        include_str!("map_gpu/map_cell_body.wgsl"),
        include_str!("map_gpu/chart_tail.wgsl"),
        include_str!("map_gpu/map_sample_begin.wgsl"),
        include_str!("gains.wgsl"),
    );
    if hollows {
        source + include_str!("map_gpu/hollows.wgsl") + brink_source
    } else {
        source + brink_source
    }
}

/// Map entries within the water resource group.
pub fn bindings(visibility: wgpu::ShaderStages) -> [wgpu::BindGroupLayoutEntry; 2] {
    [
        binding::texture(
            5,
            visibility,
            wgpu::TextureSampleType::Float { filterable: false },
            wgpu::TextureViewDimension::D2Array,
        ),
        binding::uniform(6, visibility, size_of::<MapRecord>() as u64),
    ]
}

impl MapGpu {
    pub(crate) fn bindings(
        &self,
        visibility: wgpu::ShaderStages,
    ) -> [wgpu::BindGroupLayoutEntry; 2] {
        let [bed, _] = bindings(visibility);
        [bed, binding::uniform(6, visibility, self.info.size())]
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "map lattice and rows use GPU metres"
    )]
    /// Upload the bed, rows and prepared connectivity.
    /// # Errors
    /// Refuses unsupported body kinds and maps outside the device limits.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, map: &Map) -> Result<Self, WaterError> {
        use WaterError::UnsupportedMap;
        let limits = device.limits();
        let (origin, spacing, size) = map.bed().lattice();
        let mut record = MapRecord::zeroed();
        record.origin_spacing_margin = [
            origin[0] as f32,
            origin[1] as f32,
            spacing as f32,
            map.profile().margin_height as f32,
        ];
        let width = u32::try_from(size[0]).map_err(|_| UnsupportedMap("water map width"))?;
        let height = u32::try_from(size[1]).map_err(|_| UnsupportedMap("water map height"))?;
        record.size_count_sea = [width, height, 0, u32::MAX];
        record.swash[0] = map.profile().swash_ratio as f32;
        let flow = map.flow_bands().is_some();
        let mut flow_layers = [[0_u32; 4]; BODY_LIMIT];
        let mut layers = 1;
        if map.body(BODY_LIMIT).is_some() {
            return Err(UnsupportedMap("water map body limit exceeded"));
        }
        if width.max(height) > limits.max_texture_dimension_2d {
            return Err(UnsupportedMap("water map exceeds the device lattice limit"));
        }
        let mut tracks = WaveTracks::new(map);
        let mut rivers = std::array::from_fn(|_| None);
        for (id, destination) in record.bodies.iter_mut().enumerate() {
            let Some(body) = map.body(id) else { break };
            record.size_count_sea[2] += 1;
            if !matches!(&body.kind, BodyKind::Hollows(_)) {
                destination.layers[1] = layers;
                layers += 1;
            }
            match &body.kind {
                BodyKind::Sea => record.size_count_sea[3] = id as u32,
                BodyKind::Basin { .. } => destination.layers[0] = 1,
                BodyKind::Hollows(_) => destination.layers[0] = 3,
                BodyKind::Chart(chart) => {
                    destination.layers[0] = 2;
                    destination.layers[2] = layers;
                    layers += 2;
                    destination.track = tracks.prepare(map, id, chart, &mut layers);
                    rivers[id] = rivers::ChartLayers::prepare(
                        map,
                        id,
                        &mut layers,
                        limits.max_texture_array_layers,
                    )?;
                    if flow
                        && let Some(river) =
                            map.river_of(id).and_then(|(river, _)| map.river(river))
                    {
                        flow_layers[id][0] = layers;
                        layers += u32::try_from(river.gauges.len())
                            .map_err(|_| UnsupportedMap("river samples exceed map layer limit"))?;
                    }
                    for (n, end) in chart.ends.iter().filter(|end| !end.is_brink()).enumerate() {
                        let segment = destination
                            .ends
                            .get_mut(n)
                            .ok_or(UnsupportedMap("water chart end limit exceeded"))?;
                        *segment = [
                            end.segment[0][0] as f32,
                            end.segment[0][1] as f32,
                            end.segment[1][0] as f32,
                            end.segment[1][1] as f32,
                        ];
                        // A stage-controlled receiver can drown the prepared
                        // head gradient upstream of its physical edge.
                        let variable_mouth = end.mouth
                            && rivers[id].is_some()
                            && map
                                .body(end.body)
                                .is_some_and(|body| body.stage.min < body.stage.max);
                        destination.joins[n] = [
                            end.body as f32,
                            end.length as f32,
                            f32::from(end.mouth) + f32::from(variable_mouth),
                            0.0,
                        ];
                        destination.layers[3] += 1;
                    }
                }
            }
        }
        if layers > limits.max_texture_array_layers
            || (size_of::<MapRecord>() + if flow { size_of_val(&flow_layers) } else { 0 }) as u64
                > limits.max_uniform_buffer_binding_size
            || record.origin_spacing_margin.iter().any(|n| !n.is_finite())
            || record.origin_spacing_margin[2] <= 0.0
            || !record.swash[0].is_finite()
        {
            return Err(UnsupportedMap(
                "water map exceeds the device or f32 lattice limits",
            ));
        }
        let hollows = HollowsGpu::new(device, map)?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water map lattice"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let texels = map.bed().heights().len();
        let mut support = vec![[0.0; 4]; texels];
        for (pixel, &height) in support.iter_mut().zip(map.bed().heights()) {
            pixel[0] = height as f32;
        }
        write_layer(queue, &texture, 0, &support);
        for (id, body) in record
            .bodies
            .iter()
            .enumerate()
            .take(record.size_count_sea[2] as usize)
        {
            if let Some(BodyKind::Chart(chart)) = map.body(id).map(|b| &b.kind) {
                let banks = map.brink_banks(id);
                for (i, pixel) in support.iter_mut().enumerate() {
                    *pixel = [
                        chart.levels[i] as f32,
                        chart.currents[i][0] as f32,
                        chart.currents[i][1] as f32,
                        if banks.binary_search(&i).is_ok() {
                            -1.0
                        } else {
                            f32::from(chart.footprint[i])
                        },
                    ];
                }
                write_layer(queue, &texture, body.layers[2], &support);
                if let Some(samples) = &rivers[id] {
                    samples.write(queue, &texture, map, &mut support);
                }
                if flow_layers[id][0] != 0 {
                    rivers::write_flow(queue, &texture, map, id, flow_layers[id][0], &mut support);
                }
                if let Some(track) = &tracks.parallel[id] {
                    for (i, pixel) in support.iter_mut().enumerate() {
                        let section = if track.axis == 0 {
                            i % size[0]
                        } else {
                            i / size[0]
                        };
                        let [coordinate, speed] = track.at(section);
                        *pixel = [coordinate as f32, speed as f32, 0.0, 0.0];
                    }
                    write_layer(queue, &texture, body.layers[2] + 2, &support);
                }
            }
        }
        for shared in tracks.bounded.iter().flatten() {
            write_layer(queue, &texture, shared.layer, shared.track.cells());
        }
        let info = map_buffer(device, map, &record, flow.then_some(&mut flow_layers));
        tracks.records = record.bodies.map(|body| body.track);
        let mut gpu = Self {
            texture,
            info,
            revision: None,
            columns: ColumnState::Pending,
            uploaded_stages: Stages::default(),
            sampled_map: None,
            uploaded_support: None,
            submitted_support: None,
            recorded: None,
            submitted: None,
            previous_levels: None,
            record,
            tracks: Arc::new(tracks),
            support,
            sills: std::array::from_fn(|id| map.basin_sills(id).map(SillOrder::new)),
            candidates: (flow || rivers.iter().any(Option::is_some))
                .then(|| candidates::Candidates::new(map)),
            hollows,
            rivers,
            flow,
            flow_layers,
            brink_banks: (0..record.size_count_sea[2] as usize)
                .any(|id| !map.brink_banks(id).is_empty()),
            isolated_flow: IsolatedFlow::prepare(map),
            sea_receives_river: river_receivers(map)
                .get(record.size_count_sea[3] as usize)
                .copied()
                .unwrap_or(false),
        };
        let authored = stages(map);
        gpu.upload(queue, map, &authored);
        if let Some(hollows) = &mut gpu.hollows {
            hollows.record(queue, map, None);
            hollows.commit();
        }
        Ok(gpu)
    }

    pub(super) fn isolated_flow(&self) -> Option<IsolatedFlow> {
        self.isolated_flow
    }

    /// Map shader declarations specialized to the products that were prepared.
    pub fn source(&self, group: u32) -> String {
        let charts = if self.has_rivers() {
            ChartSource::River
        } else {
            ChartSource::Steady
        };
        self.source_for(group, charts)
    }

    /// The prepared graph fixes chart joins for its lifetime. Without
    /// any, map_body never reads an earlier row. Leave the call out of
    /// the shader so the compiler can drop the 16 per-invocation rows.
    /// Keep public declarations and probes on the general implementation.
    pub(super) fn sampling_source(&self, group: u32) -> String {
        if self.has_rivers() || self.record.bodies.iter().any(|b| b.layers[3] != 0) {
            self.source(group)
        } else {
            self.source_for(group, ChartSource::Independent)
        }
    }

    fn source_for(&self, group: u32, charts: ChartSource) -> String {
        let bank = if self.brink_banks {
            BankSource::Brink
        } else {
            BankSource::Ordinary
        };
        let source = map_source(group, self.hollows.is_some(), charts, self.flow, bank);
        if self.flow {
            source + include_str!("map_gpu/flow.wgsl")
        } else {
            source
        }
    }

    pub(super) fn may_cover(&self, slot: u32, lo: [f32; 2], hi: [f32; 2]) -> bool {
        let Some(candidates) = &self.candidates else {
            return true;
        };
        let sea = slot == 0;
        let id = if sea {
            self.record.size_count_sea[3]
        } else {
            slot - 1
        };
        if id >= self.record.size_count_sea[2] {
            return true;
        }
        candidates.coverage.overlaps(id, lo, hi, sea)
    }

    pub(super) fn sea_only(&self) -> bool {
        self.record.size_count_sea[2] == 1 && self.record.size_count_sea[3] == 0
    }

    pub(crate) fn has_rivers(&self) -> bool {
        self.flow || self.rivers.iter().any(Option::is_some)
    }

    pub(super) fn has_sea_mouth(&self) -> bool {
        // Join targets are nonnegative body indices encoded in the shader record.
        let sea = f64::from(self.record.size_count_sea[3]).to_bits();
        self.record.bodies.iter().any(|body| {
            body.layers[0] == 2
                && body
                    .joins
                    .iter()
                    .any(|join| join[2] > 0.0 && f64::from(join[0]).to_bits() == sea)
        })
    }

    pub(super) fn sea_receives_river(&self) -> bool {
        self.sea_receives_river
    }

    /// The receiving body and the river fraction of its wave-phase transition.
    /// The prepared end order and reach match `river_surface_motion`.
    pub(crate) fn query_receiver(
        &self,
        body: usize,
        point: [f32; 2],
    ) -> Option<(usize, f32, [f32; 2])> {
        self.rivers[body].as_ref()?;
        let record = &self.record.bodies[body];
        let spacing = self.record.origin_spacing_margin[2];
        for (&[x, z, end_x, end_z], &[receiver, length, kind, _]) in record
            .ends
            .iter()
            .zip(&record.joins)
            .take(record.layers[3] as usize)
        {
            if kind <= 1.0 {
                continue;
            }
            let delta = glam::vec2(end_x - x, end_z - z);
            let offset = glam::Vec2::from_array(point) - glam::vec2(x, z);
            let radial =
                offset - delta * (offset.dot(delta) / delta.length_squared()).clamp(0.0, 1.0);
            let distance = radial.length();
            let inner = 2.0 * spacing;
            let outer = (6.0 * spacing).max(length);
            if distance >= outer {
                continue;
            }
            let t = ((distance - inner) / (outer - inner)).max(0.0);
            let weight = t * t * (3.0 - 2.0 * t);
            let slope = 6.0 * t * (1.0 - t) / (outer - inner);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "validated body index packed into the GPU join record"
            )]
            let id = receiver as usize;
            return Some((id, weight, (radial.normalize_or_zero() * slope).to_array()));
        }
        None
    }

    pub(crate) fn hollows_bindings(
        &self,
        visibility: wgpu::ShaderStages,
    ) -> Option<wgpu::BindGroupLayoutEntry> {
        self.hollows.as_ref().map(|h| h.binding(visibility))
    }

    /// The additional map entry when a scene declares a hollows body.
    pub fn hollows_entry(&self) -> Option<wgpu::BindGroupEntry<'_>> {
        self.hollows.as_ref().map(HollowsGpu::entry)
    }

    pub(crate) fn hollow_levels(&self) -> &[[u32; 2]] {
        self.hollows.as_ref().map_or(&[], HollowsGpu::display)
    }

    pub(crate) fn hollows_bytes(&self) -> Option<u64> {
        self.hollows.as_ref().map(HollowsGpu::bytes)
    }

    pub(crate) fn wave_tracks(&self) -> Arc<WaveTracks> {
        Arc::clone(&self.tracks)
    }

    /// Track and spatial derivatives for the sparse body queries. Differentiate
    /// the same joined row used for the centre, without changing its owner.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "chart derivatives use GPU metres"
    )]
    pub(crate) fn query_track(
        &self,
        body: usize,
        point: [f64; 2],
        current: [f64; 2],
        map: &Map,
        current_at: impl Fn([f64; 2]) -> [f64; 2],
    ) -> ([f32; 4], [[f32; 4]; 2]) {
        let (track, gradients) = self
            .tracks
            .query_track_with_current(body, point, current, map, current_at);
        (
            track.map(|v| v as f32),
            gradients.map(|row| row.map(|v| v as f32)),
        )
    }

    /// View over the map's layers, using explicit array dimensionality.
    pub fn view(&self) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    }

    /// Map resources within the water group. Supply a texture view from [Self::view].
    pub fn entries<'a>(&'a self, view: &'a wgpu::TextureView) -> [wgpu::BindGroupEntry<'a>; 2] {
        [
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: self.info.as_entire_binding(),
            },
        ]
    }

    pub(crate) fn record<'a>(
        &'a mut self,
        queue: &wgpu::Queue,
        map: &'a Map,
        time: EffectTime,
        stages_sampled: bool,
    ) -> (&'a Map, &'a [[u32; 2]], bool) {
        let frame = FrameStages::resolve(
            map,
            time,
            stages_sampled,
            self.submitted.as_ref(),
            self.submitted_support.as_deref(),
        );
        self.upload(queue, frame.map(map), &frame.displayed);
        self.sampled_map = frame.sample;
        if let Some(hollows) = &mut self.hollows
            && hollows.record(queue, map, Some(time))
        {
            self.columns = ColumnState::Pending;
        }
        self.recorded = Some(frame.recorded);
        (
            self.sampled_map.as_ref().unwrap_or(map),
            self.hollow_levels(),
            matches!(self.columns, ColumnState::Pending),
        )
    }

    pub(crate) fn record_query(&mut self, queue: &wgpu::Queue, map: &Map, frame: &Self) {
        let authored = stages(map);
        let displayed = frame
            .submitted
            .map_or(authored, |endpoint| endpoint.stages());
        // The committed query has its own exact tick map. It never uses
        // a presentation approximation of the banks.
        let sample = (!authored.same(&displayed)).then(|| {
            let count = self.record.size_count_sea[2] as usize;
            map.sample_stages_and_gauges(&displayed.bodies[..count], &displayed.gauges)
                .expect("bounded committed stages")
        });
        self.upload(queue, sample.as_ref().unwrap_or(map), &displayed);
        if let (Some(hollows), Some(from)) = (&mut self.hollows, &frame.hollows) {
            hollows.copy_display(queue, from);
        }
    }

    pub(crate) fn commit(&mut self) {
        self.columns = ColumnState::Submitted;
        self.submitted = self.recorded;
        self.submitted_support.clone_from(&self.uploaded_support);
        self.previous_levels = Some(self.record.bodies.map(|b| b.level[0] + b.level[1]));
        if let Some(hollows) = &mut self.hollows {
            hollows.commit();
        }
    }

    /// Update the continuous map bound to a custom sampler. The map must
    /// be the same prepared bed and topology as in [Self::new]. Returns a
    /// bit for each body whose support layers were written. A moving level
    /// can update the small record alone between ticks.
    ///
    /// # Errors
    /// Rejects a different bed, number of bodies or river registration.
    pub fn write_display(&mut self, queue: &wgpu::Queue, map: &Map) -> Result<u16, WaterError> {
        let count = self.record.size_count_sea[2] as usize;
        if self.uploaded_support.as_ref().is_none_or(|old| {
            !std::ptr::eq(old.bed(), map.bed())
                || map.body(count).is_some()
                || (0..count).any(|i| map.body(i).is_none() || map.river_of(i) != old.river_of(i))
        }) {
            return Err(WaterError::UnsupportedMap(
                "map display requires the prepared topology",
            ));
        }
        Ok(self.upload(queue, map, &stages(map)))
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "prepared water rows are read in GPU metres"
    )]
    fn upload(&mut self, queue: &wgpu::Queue, map: &Map, displayed: &Stages) -> u16 {
        let revision = map.spatial_revision();
        let gains_changed = (0..self.record.size_count_sea[2] as usize).any(|id| {
            let record = &self.record.bodies[id];
            record.layers[0] != 3
                && map.body(id).is_some_and(|body| {
                    body.gains.map(|gain| (gain as f32).to_bits()) != record.gains.map(f32::to_bits)
                })
        });
        let mut dirty = 0u16;
        for id in 0..self.record.size_count_sea[2] as usize {
            if self
                .uploaded_support
                .as_ref()
                .is_none_or(|last| !std::ptr::eq(last.support_origins(id), map.support_origins(id)))
            {
                dirty |= 1 << id;
            }
        }
        let changed = dirty != 0
            || gains_changed
            || self.revision != Some(revision)
            || !self.uploaded_stages.same(displayed);
        let mut layers = 0;
        let mut write = changed;
        // Updating the previous motion level alone leaves the bed unchanged.
        if changed {
            self.columns = ColumnState::Pending;
        }
        for id in 0..self.record.size_count_sea[2] as usize {
            let body = map.body(id).expect("prepared body");
            let record = &mut self.record.bodies[id];
            if record.layers[0] == 3 {
                continue;
            }
            let chart = record.layers[0] == 2;
            let level = [body.level as f32, body.stage.value as f32];
            let spatial = dirty & (1 << id) != 0 || chart && gains_changed;
            if changed {
                record.level[..2].copy_from_slice(&level);
                record.gains = body.gains.map(|g| g as f32);
                if let Some(order) = &self.sills[id] {
                    record.level[3] = order.cut(body.level + body.stage.value);
                }
                if let Some(samples) = &self.rivers[id] {
                    let (layer, weight) = samples.interval(map);
                    record.level[3] = samples.first() as f32;
                    record.joins[0][3] = layer as f32;
                    record.joins[1][3] = weight;
                }
            }
            if spatial {
                layers |= 1 << id;
                let origins = map.support_origins(id);
                let sills = map.basin_sills(id);
                for (index, (pixel, origin)) in self.support.iter_mut().zip(origins).enumerate() {
                    if let (Some(sills), Some(order)) = (sills, &self.sills[id]) {
                        // A strict comparison of ranks keeps connectivity at a
                        // distant sill even when two heights round to one f32.
                        *pixel = [
                            order.cut(sills[index]),
                            1.0,
                            0.0,
                            f32::from(u8::from(origin.is_some())),
                        ];
                        continue;
                    }
                    *pixel = origin.map_or([0.0; 4], |i| {
                        if chart {
                            let row = map.origin_row(id, i);
                            [
                                row.level as f32,
                                row.current[0] as f32,
                                row.current[1] as f32,
                                1.0,
                            ]
                        } else {
                            [0.0, 0.0, 0.0, 1.0]
                        }
                    });
                }
                write_layer(queue, &self.texture, record.layers[1], &self.support);
                if chart {
                    // Body gains vary along joined ends only. In an
                    // isolated reach, do not mix the whole chart twice.
                    let uniform = matches!(&body.kind,BodyKind::Chart(c) if c.ends.iter().all(thrum_water_model::End::is_brink));
                    for (pixel, origin) in self.support.iter_mut().zip(origins) {
                        *pixel = origin.map_or([0.0; 4], |i| {
                            if uniform {
                                record.gains
                            } else {
                                map.origin_row(id, i).gains.map(|g| g as f32)
                            }
                        });
                    }
                    write_layer(queue, &self.texture, record.layers[2] + 1, &self.support);
                }
            }
            let old = self
                .previous_levels
                .map_or(record.level[0] + record.level[1], |p| p[id]);
            write |= record.level[2].to_bits() != old.to_bits();
            record.level[2] = old;
        }
        if dirty != 0
            && let Some(candidates) = &mut self.candidates
            && candidates.update(map)
        {
            write_layer(queue, &self.texture, 0, candidates.bed());
        }
        if write {
            queue.write_buffer(&self.info, 0, bytemuck::bytes_of(&self.record));
        }
        if self.flow {
            let desired_flow = u32::from(map.flow_bands_enabled() && map.rivers_enabled());
            let desired_rivers = u32::from(map.rivers_enabled());
            if self.flow_layers[0][1] != desired_flow || self.flow_layers[0][2] != desired_rivers {
                if self.flow_layers[0][2] != desired_rivers {
                    self.columns = ColumnState::Pending;
                }
                self.flow_layers[0][1] = desired_flow;
                self.flow_layers[0][2] = desired_rivers;
                queue.write_buffer(
                    &self.info,
                    size_of::<MapRecord>() as u64,
                    bytemuck::bytes_of(&self.flow_layers),
                );
            }
        }
        self.revision = Some(revision);
        self.uploaded_stages = *displayed;
        if dirty != 0 || gains_changed {
            self.uploaded_support = Some(Arc::new(map.clone()));
        }
        layers
    }
}

fn write_layer(queue: &wgpu::Queue, texture: &wgpu::Texture, layer: u32, data: &[[f32; 4]]) {
    let mut size = texture.size();
    size.depth_or_array_layers = 1;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        bytemuck::cast_slice(data),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
}

fn map_buffer(
    device: &wgpu::Device,
    map: &Map,
    record: &MapRecord,
    flow: Option<&mut [[u32; 4]; BODY_LIMIT]>,
) -> wgpu::Buffer {
    let mut info_bytes = bytemuck::bytes_of(record).to_vec();
    if let Some(flow_layers) = flow {
        flow_layers[0][1] = u32::from(map.flow_bands_enabled() && map.rivers_enabled());
        flow_layers[0][2] = u32::from(map.rivers_enabled());
        info_bytes.extend_from_slice(bytemuck::bytes_of(flow_layers));
    }
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("water map records"),
        contents: &info_bytes,
        usage: wgpu::BufferUsages::UNIFORM
            | wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::{EffectTime, FrameStages, Map, stages};
    pub(crate) fn live_upload_map(map: &Map, time: EffectTime) {
        let frame = FrameStages::resolve(map, time, true, None, None);
        assert!(std::ptr::eq(frame.map(map), map));
        assert!(frame.displayed.same(&stages(map)));
    }
}
