//! Scheduling and shader constants for the optional river wave field.
use thrum_render::contribution::{
    ContributionFrame, QualityInvalidation, QualityKnob, QualitySettings,
};
use thrum_water_model::Map;

const PHASE_GRADIENT: [f64; 2] = [0.137, 0.173];
const PHASE_BEND: [f64; 2] = [-0.49, 0.37];
const PHASE_BEND_AMPLITUDE: f64 = 0.14;
pub(super) const UNIFORM_CARRIAGE: &str = concat!(
    include_str!("carriage.wgsl"),
    include_str!("carriage/uniform_renewal.wgsl"),
    include_str!("carriage/tail.wgsl"),
);

pub(super) fn renewal_phase(point: glam::DVec2) -> (f64, glam::DVec2) {
    let gradient = glam::DVec2::from_array(PHASE_GRADIENT);
    let bend = glam::DVec2::from_array(PHASE_BEND);
    let (sin, cos) = point.dot(bend).sin_cos();
    (
        point.dot(gradient) + PHASE_BEND_AMPLITUDE * sin,
        gradient + bend * (PHASE_BEND_AMPLITUDE * cos),
    )
}

pub(super) fn carriage_source(flow: bool) -> std::borrow::Cow<'static, str> {
    if !flow {
        return UNIFORM_CARRIAGE.into();
    }
    let [x, z] = PHASE_GRADIENT;
    let [bx, bz] = PHASE_BEND;
    let phase = format!(
        "const PHASE_GRADIENT = vec2<f32>({x}, {z});\n\
         const PHASE_BEND = vec2<f32>({bx}, {bz});\n\
         const PHASE_BEND_AMPLITUDE: f32 = {PHASE_BEND_AMPLITUDE};\n"
    );
    (phase
        + concat!(
            include_str!("flow/renewal.wgsl"),
            include_str!("carriage.wgsl"),
            include_str!("flow/bounded_renewal.wgsl"),
            include_str!("carriage/tail.wgsl"),
        ))
    .into()
}

pub(super) const DEPTH: &str = "river.depth_refinement";
pub(super) const CADENCE: &str = "river.flow_band_cadence";

#[derive(Clone, Copy)]
enum FieldWrite {
    Held,
    View(f64),
    Capture,
}

/// One change to the production river for an isolated diagnostic replay.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RiverInspection {
    /// Keep the raster intersection instead of running the iterative solve.
    Raster,
    /// Retain the original bank rectangle in the prepared index buffer.
    Rectangle,
}

pub(super) struct Flow {
    pub(super) quality: QualitySettings,
    bounds: Vec<[glam::Vec3; 2]>,
    height: FlowCeiling,
    seen: bool,
    visible: bool,
    next: u64,
    committed: Option<f64>,
    pending: FieldWrite,
    pub(super) inspection: Option<RiverInspection>,
}

impl Flow {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounds use the renderer's f32 world coordinates"
    )]
    pub(super) fn new(map: &Map) -> Self {
        let bounds = (0..crate::map_gpu::BODY_LIMIT)
            .filter_map(|id| {
                let (river, chart) = map.river_of(id)?;
                let chart = &map.river(river)?.charts[chart];
                let [lo, hi] = map.surface_bounds(id)?;
                let (bottom, top) = chart
                    .samples
                    .iter()
                    .flat_map(|sample| &sample.levels)
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), &level| {
                        (low.min(level), high.max(level))
                    });
                Some([
                    glam::Vec3::new(lo[0] as f32, (bottom - 2.0) as f32, lo[1] as f32),
                    glam::Vec3::new(hi[0] as f32, (top + 2.0) as f32, hi[1] as f32),
                ])
            })
            .collect();
        Self {
            quality: QualitySettings::new(vec![
                QualityKnob {
                    name: CADENCE.into(),
                    effect: "Submitted view frames between flow band evaluations",
                    value: 1,
                    range: 1..=4,
                    invalidation: QualityInvalidation::Age,
                    governor_steps: Some([1, 2, 4]),
                },
                QualityKnob {
                    name: DEPTH.into(),
                    effect: "River depth refinement (0 play, 1 full)",
                    value: 1,
                    range: 0..=1,
                    invalidation: QualityInvalidation::ViewHistory,
                    governor_steps: None,
                },
            ])
            .expect("river flow cadence"),
            bounds,
            height: FlowCeiling::new(map),
            seen: false,
            visible: false,
            next: 0,
            committed: None,
            pending: FieldWrite::Held,
            inspection: None,
        }
    }

    pub(super) fn record(
        &mut self,
        frame: &ContributionFrame,
        now: f64,
        invalid: bool,
        enabled: bool,
    ) -> f64 {
        if !enabled {
            self.visible = false;
            self.pending = FieldWrite::Held;
            return now - self.committed.unwrap_or(now);
        }
        let matrix = glam::Mat4::from_cols_array_2d(&frame.view_proj);
        let [x, y, z, w] = std::array::from_fn(|i| matrix.row(i));
        let planes = [w + x, w - x, w + y, w - y, z, w - z];
        self.visible = self.bounds.iter().any(|&[low, high]| {
            !planes.iter().any(|plane| {
                let axis = plane.truncate();
                let maximum = (low * axis).max(high * axis).element_sum();
                let guard = 16.0
                    * f32::EPSILON
                    * (low.abs().max(high.abs()).dot(axis.abs()) + plane.w.abs() + 1.0);
                maximum + plane.w < -guard
            })
        });
        let cadence = u64::from(self.quality.knobs()[0].value);
        self.pending = if frame.time.capture {
            FieldWrite::Capture
        } else if invalid
            || (self.visible
                && (!self.seen || self.committed.is_none() || self.next.is_multiple_of(cadence)))
        {
            FieldWrite::View(now)
        } else {
            FieldWrite::Held
        };
        match self.pending {
            FieldWrite::Held => now - self.committed.unwrap_or(now),
            _ => 0.0,
        }
    }

    pub(super) fn depth(&self) -> crate::quality::RiverDepth {
        if self.quality.knobs()[1].value == 0 {
            crate::quality::RiverDepth::Play
        } else {
            crate::quality::RiverDepth::Full
        }
    }

    pub(super) fn field_age(&self, now: f64) -> f64 {
        match self.pending {
            FieldWrite::Held => now - self.committed.unwrap_or(now),
            _ => 0.,
        }
    }

    pub(super) fn height_bound(&self, age: f64) -> [f64; 2] {
        self.height.at(age)
    }

    pub(super) fn runs(&self) -> bool {
        !matches!(self.pending, FieldWrite::Held)
    }

    pub(super) fn submit(&mut self, advance: bool) {
        match self.pending {
            FieldWrite::Held => {}
            FieldWrite::View(now) => self.committed = Some(now),
            // The capture's scratch write cannot publish a display time.
            FieldWrite::Capture => self.committed = None,
        }
        if advance {
            self.seen = self.visible;
            self.next = self.next.wrapping_add(1);
        }
    }

    pub(super) fn reset(&mut self) {
        self.committed = None;
        self.pending = FieldWrite::Held;
        self.next = 0;
        self.seen = false;
    }

    pub(super) fn needs_query(&self, time: f64) -> bool {
        self.committed
            .is_none_or(|committed| committed.to_bits() != time.to_bits())
    }

    pub(super) fn submit_query(&mut self, time: f64) {
        self.committed = Some(time);
    }
}

pub(super) fn constants(profile: thrum_water_model::FlowBandsProfile, first: u32) -> String {
    let [short, long] = profile.patches;
    let [short_height, long_height] = profile.rms.map(|rms| 4.0 * rms);
    format!(
        "\nconst FLOW_FIRST: i32 = {first};\nconst FLOW_PATCHES = vec2<f32>({short:?}, {long:?});\nconst FLOW_HEIGHTS = vec2<f32>({short_height:?}, {long_height:?});\n"
    ) + include_str!("flow/gains.wgsl")
}

/// The value channel carried to presentation time is h + age * h_t.
/// Currents move the sampling point. The two renewal weights sum to one.
struct FlowCeiling([[f64; 2]; 2]);

impl FlowCeiling {
    fn new(map: &Map) -> Self {
        let Some(bands) = map.flow_bands() else {
            return Self([[0.; 2]; 2]);
        };
        Self(std::array::from_fn(|i| {
            bands.components(i).fold([0.; 2], |[a, b], (wave, omega)| {
                [a + wave.amplitude.abs(), b + (wave.amplitude * omega).abs()]
            })
        }))
    }
    fn at(&self, age: f64) -> [f64; 2] {
        // Spectral packing, inverse transform and half-float mip rounding.
        self.0
            .map(|[h, rate]| 1.025 * (h + age.abs() * rate) + 1.0e-5 * (1.0 + age.abs()))
    }
}
