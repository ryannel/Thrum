use thrum_render::contribution::{QualityInvalidation, QualityKnob, QualitySettings};

pub(super) fn settings() -> QualitySettings {
    QualitySettings::new(vec![
        QualityKnob {
            name: "water.field_cache_levels".into(),
            effect: "Number of long-wave cache levels, doubling reach per level",
            value: thrum_sea::LEVELS,
            range: thrum_sea::MIN_ACTIVE_CACHE_LEVELS..=thrum_sea::LEVELS,
            invalidation: QualityInvalidation::EffectHistory,
            governor_steps: Some([
                thrum_sea::LEVELS,
                thrum_sea::LEVELS - 1,
                thrum_sea::MIN_ACTIVE_CACHE_LEVELS,
            ]),
        },
        cadence(
            "water.field_cache_cadence",
            "Submitted views between long-wave cache evaluations",
        ),
        cadence(
            "water.visual_cascade_cadence",
            "Submitted views between visual-only wind cascade evaluations",
        ),
        QualityKnob {
            name: "water.surface_mesh_density".into(),
            effect: "Outer sea mesh triangle density (1 reduced, 2 full)",
            value: 2,
            range: 1..=2,
            invalidation: QualityInvalidation::ViewHistory,
            // A topology change resets view history. The governor may only reset effect history.
            governor_steps: None,
        },
    ])
    .expect("water wave quality declaration")
}

fn cadence(name: &str, effect: &'static str) -> QualityKnob {
    QualityKnob {
        name: name.into(),
        effect,
        value: 1,
        range: 1..=2,
        invalidation: QualityInvalidation::EffectHistory,
        governor_steps: Some([1, 2, 2]),
    }
}

#[derive(Default)]
pub(super) struct Cadence {
    evaluated: Option<f64>,
    evaluate: bool,
    held: bool,
}

impl Cadence {
    pub(super) fn evaluates(&self) -> bool {
        self.evaluate
    }

    pub(super) fn record(&mut self, cadence: u32, now: f64, refresh: bool) -> (bool, f32) {
        self.evaluate = refresh || cadence == 1 || self.held || self.evaluated.is_none();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "one submitted view of elapsed time in GPU seconds"
        )]
        let age = if self.evaluate {
            0.0
        } else {
            (now - self.evaluated.unwrap_or(now)) as f32
        };
        (self.evaluate, age)
    }

    pub(super) fn submit(&mut self, now: f64, advance: bool) {
        if !advance {
            *self = Self::default();
        } else if self.evaluate {
            self.evaluated = Some(now);
            self.held = false;
        } else {
            self.held = true;
        }
    }
}
