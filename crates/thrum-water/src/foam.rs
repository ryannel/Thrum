//! Transported whitewater. The scene supplies the wind and hull work; the
//! water map and wave field supply the other births and the transport support.
mod gpu;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

pub(crate) use gpu::Foam;
/// Active foam cells along each axis of a level at the full foam level size.
pub(crate) const LEVEL_SIDE: u32 = gpu::SIDE;

#[derive(Clone, Copy)]
pub(super) struct Budget {
    pub(super) side: u32,
    pub(super) cadence: u64,
}

impl Budget {
    pub(super) fn read(quality: &thrum_render::contribution::QualitySettings) -> Self {
        let knobs = quality.knobs();
        Self {
            side: knobs[0].value,
            cadence: u64::from(knobs[1].value),
        }
    }
}

pub(super) fn quality() -> thrum_render::contribution::QualitySettings {
    use thrum_render::contribution::{QualityInvalidation, QualityKnob, QualitySettings};

    QualitySettings::new(vec![
        QualityKnob {
            name: "water.foam_level_size".into(),
            effect: "Active foam cells along each axis of both levels",
            value: gpu::SIDE,
            range: 128..=gpu::SIDE,
            invalidation: QualityInvalidation::EffectHistory,
            // At 128 cells the fine level ends 16 m away, and the coarse one shows straight edges.
            governor_steps: Some([gpu::SIDE, 192, 192]),
        },
        QualityKnob {
            name: "water.foam_cadence".into(),
            effect: "Committed ticks between transported foam evaluations",
            value: 1,
            range: 1..=2,
            invalidation: QualityInvalidation::Age,
            governor_steps: Some([1, 2, 2]),
        },
    ])
    .expect("foam quality declaration")
}

/// Bounded whitewater birth rate per watt per square metre of chart loss.
pub const CHART_LOSS_BIRTH_RATE: f32 = 0.0011;

/// Start and end of the river water type's breaking transition, in W/m².
pub const CHART_LOSS_BREAKING: [f32; 2] = [24.0, 40.0];

#[derive(Clone)]
pub(crate) struct Whitewater {
    pub(super) input: Input,
    pub(super) wind: [f32; 2],
    pub(super) jacobian_variance: [f32; 4],
    pub(super) long_bounds: [f32; 4],
}

/// A hull in contact with the water at a committed tick.
#[derive(Clone, Copy, Debug)]
pub struct Hull {
    /// World x/z in metres.
    pub place: [f32; 2],
    /// Unit forward vector in world x/z.
    pub forward: [f32; 2],
    /// Half-length and half-beam in metres.
    pub extent: [f32; 2],
    /// World x/z velocity in metres per second.
    pub velocity: [f32; 2],
    /// Dissipated horizontal drag power in watts.
    pub drag_power: f32,
}

/// A single submerged propeller at the middle of the transom.
/// The jet model takes the propeller radius as a quarter of the half-beam.
#[derive(Clone, Copy, Debug)]
pub struct Propeller {
    /// Force the motor applied to the hull this tick, in world x/z newtons.
    pub thrust: [f32; 2],
    /// Positive distance from the local waterline to the hub in metres.
    pub depth: f32,
}

/// An immersed footprint for a powered hull. Keep supplying it while the hub
/// is briefly dry, so the water thrown at the bow carries on. The dimensions on the hull
/// are half the length between its ends and its widest immersed half-beam.
#[derive(Clone, Copy, Debug)]
pub struct Waterline {
    /// Half width across the transom in metres.
    pub transom: f32,
    /// Full areas in m² behind and ahead of the midpoint, in that order.
    pub areas: [f32; 2],
    /// Signed angular speed about world +Y in radians per second.
    pub yaw: f32,
}

impl Waterline {
    // At normalized distance x from the middle, subtract a fraction of
    // the total narrowing: (1-k) x² + k x¹⁰. Solve k by integrating each
    // half. Clamp to the monotone family. The centre has a common tangent.
    pub(crate) fn parameters(self, [length, beam]: [f32; 2]) -> Option<[f32; 4]> {
        if !(0.0..=beam).contains(&self.transom)
            || !self.yaw.is_finite()
            || !self.areas.into_iter().all(|v| v.is_finite() && v > 0.)
        {
            return None;
        }
        let fit = |area: f32, end: f32| {
            let taper = beam - end;
            if taper <= 0. {
                return 0.;
            }
            let missing = (beam - 0.5 * area / length) / taper;
            ((1. / 3. - missing) * (33. / 8.)).clamp(0., 1.)
        };
        Some([
            self.transom,
            fit(self.areas[0], self.transom),
            fit(self.areas[1], 0.),
            self.yaw,
        ])
    }
}

/// One committed hull, optionally with a measured footprint and a shaft.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// Kinematics and dissipation at the footprint's midpoint.
    pub hull: Hull,
    /// A submerged drive, if any.
    pub propeller: Option<Propeller>,
    /// A measured waterplane. An absent or invalid one uses the standard hull.
    pub waterline: Option<Waterline>,
}

/// The latest authored hull input. A missing page supplies no births.
#[derive(Clone, Default)]
pub struct Input(Arc<Mutex<(u64, Vec<Contact>)>>, Arc<AtomicBool>);
impl Input {
    /// Switch births from chart loss off or on. Existing foam continues to age and travel.
    pub fn set_chart_loss_births(&self, enabled: bool) {
        self.1.store(!enabled, Ordering::Relaxed);
    }

    pub(crate) fn chart_loss_births(&self) -> bool {
        !self.1.load(Ordering::Relaxed)
    }

    /// Replace the hull input for a tick.
    /// # Panics
    /// Panics if another thread poisoned the hull input lock.
    pub fn post(&self, tick: u64, hulls: impl IntoIterator<Item = Hull>) {
        self.post_with_propellers(tick, hulls.into_iter().map(|hull| (hull, None)));
    }

    /// Replace the tick's contacts, including driven hulls. Zero thrust, a
    /// dry hub or invalid drive data leaves only the ordinary hull sources.
    /// # Panics
    /// Panics if another thread poisoned the hull input lock.
    pub fn post_with_propellers(
        &self,
        tick: u64,
        hulls: impl IntoIterator<Item = (Hull, Option<Propeller>)>,
    ) {
        self.post_contacts(
            tick,
            hulls.into_iter().map(|(hull, propeller)| Contact {
                hull,
                propeller,
                waterline: None,
            }),
        );
    }

    /// Replace the tick's contacts, including waterplane areas and angular velocities.
    /// # Panics
    /// Panics if another thread poisoned the hull input lock.
    pub fn post_contacts(&self, tick: u64, hulls: impl IntoIterator<Item = Contact>) {
        let mut page = self.0.lock().expect("foam input");
        page.0 = tick;
        page.1.clear();
        page.1.extend(
            hulls
                .into_iter()
                .filter(|contact| {
                    let body = contact.hull;
                    body.place
                        .into_iter()
                        .chain(body.velocity)
                        .chain(body.forward)
                        .all(f32::is_finite)
                        && body.extent.into_iter().all(|v| v.is_finite() && v > 0.0)
                        && body.drag_power.is_finite()
                        && body.drag_power >= 0.0
                })
                .take(gpu::HULL_LIMIT)
                .map(|contact| Contact {
                    propeller: contact.propeller.filter(|p| {
                        let [x, z] = p.thrust;
                        let force_squared = x * x + z * z;
                        p.depth.is_finite() && p.depth > 0.0 && force_squared.is_normal()
                    }),
                    ..contact
                }),
        );
    }
}

/// Diagnostic facts about the last submitted foam state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    /// Previous and current endpoint ticks.
    pub ticks: [u64; 2],
    /// Cumulative ticks omitted beyond the catch-up bound.
    pub dropped_ticks: u64,
    /// Impacts exceeding the 16-event whitewater budget between transport steps.
    pub dropped_impacts: u64,
    /// Number of full resets.
    pub resets: u64,
}

/// Submitted endpoint buffer and world placement for numerical diagnostics.
#[derive(Clone, Debug)]
pub struct Witness {
    /// Two banks of two row-major planes of RGBA f32 stocks.
    pub buffer: wgpu::Buffer,
    /// Source parcels for the latest step in the previous endpoint's windows.
    /// The second four-lane word holds shift x/z, diffusion and shore birth rate.
    /// Use only when the endpoint ticks differ.
    pub parcels: wgpu::Buffer,
    /// Allocated row stride and plane side, in cells.
    pub side: u32,
    /// Active square within each plane, measured from its origin.
    pub active_side: u32,
    /// Cell spacing in metres, finest first.
    pub spacing: [f32; 2],
    /// World-space origin of each plane in endpoint and level order.
    pub origins: [[[f32; 2]; 2]; 2],
    /// Buffer bank holding each endpoint.
    pub banks: [usize; 2],
    /// Submitted clock.
    pub report: Report,
}

/// Opt-in tap for submitted foam diagnostics.
#[derive(Clone, Default)]
pub struct Tap(pub(super) Arc<Mutex<Option<Witness>>>);
impl Tap {
    /// Last submitted resource, if any.
    /// # Panics
    /// Panics if another thread poisoned the diagnostic lock.
    pub fn latest(&self) -> Option<Witness> {
        self.0.lock().expect("foam witness").clone()
    }
}
