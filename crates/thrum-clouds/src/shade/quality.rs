use super::{Error, QualityInvalidation, QualityKnob, QualitySettings, Shade};
use std::ops::RangeInclusive;

pub(super) const WEATHER: &str = "cloud weather map cadence";
pub(super) const SUN: [&str; 3] = [
    "cloud near Sun path cadence",
    "cloud middle Sun path cadence",
    "cloud far Sun path cadence",
];
pub(super) const REFRESH: &str = "cloud refresh exponent";
pub(super) const LIGHT: &str = "cloud local light samples";
pub(super) const READER: &str = "cloud heaped density reader";
pub(super) const ATTRIBUTION: &str = "cloud cost attribution";
pub(super) const LOCAL_LIGHT: &str = "cloud local light";
/// Weather seconds before the local light cache refreshes unchanged light.
pub(super) const LOCAL_LIGHT_AGE: &str = "cloud local light age";
/// Multi-scale billow detail and wispy edge breakup (0 legacy control, 1 default).
pub(super) const BILLOW_DETAIL: &str = "cloud billow detail";
/// Ticks each reader holds when the diagnostic selection alternates them.
const ALTERNATE_TICKS: u64 = 120;
const SCALE: &str = "cloud layer scale";
const STEP: &str = "cloud trace step length";
const CAP: &str = "cloud trace sample cap";
pub(super) const OVERLAY: &str = "cloud sky overlay cadence";
const GROUND_BAND: &str = "cloud ground band cadence";
const MEDIUM: &str = "cloud medium coefficients cadence";
const PLACED: &str = "cloud placed range";

fn knob(
    name: &str,
    effect: &'static str,
    value: u32,
    range: RangeInclusive<u32>,
    invalidation: QualityInvalidation,
) -> QualityKnob {
    QualityKnob {
        name: name.into(),
        effect,
        value,
        range,
        invalidation,
        governor_steps: None,
    }
}

pub(super) fn base(coarse_levels: bool) -> Result<QualitySettings, Error> {
    let age = |name| {
        knob(
            name,
            "Maximum row age as percent of the profile",
            100,
            50..=200,
            QualityInvalidation::Age,
        )
    };
    // The formation walk is a diagnostic selection for comparison with the
    // coarse levels, never a governor step.
    let reader = coarse_levels.then(|| {
        knob(
            READER,
            "Distant heaped density: 0 coarse levels, 1 formation walk, 2 alternating every 120 ticks",
            0,
            0..=2,
            QualityInvalidation::None,
        )
    });
    // The tap path is the local light cache's diagnostic selection, never a
    // governor step.
    let local_light = coarse_levels.then(|| {
        knob(
            LOCAL_LIGHT,
            "Valley local light: 0 the local light cache, 1 the local light taps, 2 alternating every 120 ticks",
            0,
            0..=2,
            QualityInvalidation::None,
        )
    });
    // The refresh age trades the fill's steady cost against how long light
    // may lag a sky that changes without a new key. The governor leaves it alone.
    let local_light_age = coarse_levels.then(|| {
        knob(
            LOCAL_LIGHT_AGE,
            "Weather seconds before the local light cache refreshes unchanged light",
            4,
            1..=16,
            QualityInvalidation::None,
        )
    });
    // The in-run cost attribution is a diagnostic too (`attribution.rs`).
    let attribution = coarse_levels.then(|| {
        knob(
            ATTRIBUTION,
            "Diagnostic: 1 switches one cloud source off at a time, 60 ticks each; 2 does so with land traced every frame; 3 removes one more of the sky march's sources every 120 ticks",
            0,
            0..=3,
            QualityInvalidation::None,
        )
    });
    let billow_detail = coarse_levels.then(|| {
        knob(
            BILLOW_DETAIL,
            "Multi-scale billow relief and wispy edge breakup: 0 legacy control, 1 default",
            1,
            0..=1,
            QualityInvalidation::None,
        )
    });
    settings(
        std::iter::once(age(WEATHER))
            .chain(SUN.map(age))
            .chain(reader)
            .chain(local_light)
            .chain(local_light_age)
            .chain(attribution)
            .chain(billow_detail)
            .collect(),
    )
}

pub(super) fn scale(ground: bool) -> QualityKnob {
    let (effect, range) = if ground {
        (
            "Ground traces a stop for each scene render pixel",
            100..=100,
        )
    } else {
        ("Percent of prepared layer width and height", 50..=100)
    };
    knob(
        SCALE,
        effect,
        100,
        range,
        QualityInvalidation::EffectHistory,
    )
}

pub(super) fn sky(profile: crate::SkyProfile, ground: bool) -> [QualityKnob; 6] {
    let reset = QualityInvalidation::EffectHistory;
    [
        knob(
            REFRESH,
            "Refresh every cloud texel within 4^value frames",
            profile.refresh_stride.trailing_zeros(),
            0..=2,
            reset,
        ),
        knob(
            LIGHT,
            "Samples used for each cloud local light",
            profile.light_samples,
            0..=3,
            reset,
        ),
        scale(ground),
        knob(
            STEP,
            "Minimum march step as percent of the profile",
            100,
            50..=200,
            reset,
        ),
        knob(
            CAP,
            "Maximum samples per visible ray",
            crate::layer::MAX_TRACE_SAMPLES,
            256..=1024,
            reset,
        ),
        knob(
            OVERLAY,
            "Submissions per full refresh of the sky overlay",
            crate::layer::DEFAULT_OVERLAY_SLICES,
            1..=16,
            QualityInvalidation::Age,
        ),
    ]
}

pub(super) fn ground_cadence() -> [QualityKnob; 2] {
    let cadence = |name, max| {
        knob(
            name,
            "Maximum submissions between whole-output refreshes",
            1,
            1..=max,
            QualityInvalidation::Age,
        )
    };
    [cadence(GROUND_BAND, 4), cadence(MEDIUM, 2)]
}

pub(super) fn placed() -> QualityKnob {
    knob(
        PLACED,
        "Percent of the authored placed range",
        100,
        25..=100,
        QualityInvalidation::EffectHistory,
    )
}

pub(super) fn settings(knobs: Vec<QualityKnob>) -> Result<QualitySettings, Error> {
    QualitySettings::new(knobs).map_err(|_| Error::Unsupported("cloud quality declaration"))
}

impl Shade {
    pub(super) fn configure_ground_quality(&mut self) {
        let fixed_scale = self.sky.is_some().then(|| scale(true));
        self.configure_quality(ground_cadence().into_iter().chain(fixed_scale))
            .expect("validated Ground cadence and scale declarations");
    }

    pub(super) fn configure_quality(
        &mut self,
        replacements: impl IntoIterator<Item = QualityKnob>,
    ) -> Result<(), Error> {
        let mut knobs = self.quality.knobs().to_vec();
        for replacement in replacements {
            if let Some(knob) = knobs.iter_mut().find(|knob| knob.name == replacement.name) {
                *knob = replacement;
            } else {
                knobs.push(replacement);
            }
        }
        self.quality = settings(knobs)?;
        Ok(())
    }

    /// Select the distant heaped density reader from its knob.
    pub(super) fn apply_reader(&mut self) {
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let reader = self
            .quality
            .knobs()
            .iter()
            .find(|knob| knob.name == READER)
            .map(|knob| knob.value);
        gpu.weather.volume.set_reader(match reader {
            None | Some(0) => crate::HeapedReader::CoarseLevels,
            Some(1) => crate::HeapedReader::FormationWalk,
            Some(_) => crate::HeapedReader::Alternate(ALTERNATE_TICKS),
        });
    }

    /// Select the valley's local light and its refresh age from their knobs.
    pub(super) fn apply_local_light(&mut self) {
        let value = |name| {
            self.quality
                .knobs()
                .iter()
                .find(|knob| knob.name == name)
                .map(|knob| knob.value)
        };
        let (selection, age) = (value(LOCAL_LIGHT), value(LOCAL_LIGHT_AGE));
        if let Some(layer) = self.gpu.as_mut().and_then(|gpu| gpu.sky.as_mut()) {
            layer.set_local_light(
                match selection {
                    None | Some(0) => crate::LocalLight::Cache,
                    Some(1) => crate::LocalLight::Taps,
                    Some(_) => {
                        crate::LocalLight::Alternate(crate::layer::light_cache::ALTERNATE_TICKS)
                    }
                },
                f64::from(age.unwrap_or(4)),
            );
        }
    }

    /// Select WP52's multi-scale billow detail and wispy edge correction.
    pub(super) fn apply_billow_detail(&mut self) {
        let detail = self
            .quality
            .knobs()
            .iter()
            .find(|knob| knob.name == BILLOW_DETAIL)
            .map(|knob| knob.value);
        if let Some((layer, enabled)) = self
            .gpu
            .as_mut()
            .and_then(|gpu| gpu.sky.as_mut())
            .zip(detail)
        {
            layer.set_billow_detail(if enabled != 0 {
                crate::layer::BillowDetail::Enabled
            } else {
                crate::layer::BillowDetail::Disabled
            });
        }
    }

    pub(super) fn apply_quality(&mut self) {
        self.apply_reader();
        self.apply_local_light();
        self.apply_billow_detail();
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let value = |name| {
            self.quality
                .knobs()
                .iter()
                .find(|knob| knob.name == name)
                .map(|knob| knob.value)
        };
        let required = |name| value(name).expect("prepared capability declares this knob");
        let fraction = |name| f64::from(required(name)) / 100.0;
        gpu.weather
            .set_maximum_age(self.config.weather.maximum_age * fraction(WEATHER));
        gpu.sun.set_maximum_ages(std::array::from_fn(|i| {
            self.config.sun.levels[i].maximum_age * fraction(SUN[i])
        }));
        if let Some((gpu_shapes, profile)) = gpu.shapes.as_mut().zip(self.shapes.as_ref()) {
            let range = profile.range.map(|distance| distance * fraction(PLACED));
            if gpu_shapes.set_range(range) {
                gpu.sun.invalidate();
                if let Some(layer) = &mut gpu.sky {
                    layer.invalidate();
                }
            }
        }
        if let Some(ground) = &mut gpu.ground {
            ground.band_cadence.set_period(required(GROUND_BAND));
            ground.medium_cadence.set_period(required(MEDIUM));
        }
        if let Some((layer, profile)) = gpu.sky.as_mut().zip(self.sky) {
            layer.set_quality(crate::layer::Quality {
                stride: 1 << required(REFRESH),
                light_samples: required(LIGHT),
                layer_percent: required(SCALE),
                step: profile.step
                    * f32::from(u16::try_from(required(STEP)).expect("bounded percentage"))
                    / 100.0,
                cap: required(CAP),
            });
            layer.set_overlay_cadence(required(OVERLAY));
        }
    }
}
