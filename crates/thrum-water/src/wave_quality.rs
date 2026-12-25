use thrum_render::contribution::{QualityInvalidation, QualityKnob, QualitySettings};
use thrum_water_model::Map;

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
            invalidation: QualityInvalidation::EffectHistory,
            governor_steps: Some([2, 1, 1]),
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

/// Which wave fields some water of the map raises: the swell and the three bands of wind waves. A
/// field that all of it holds flat is not evaluated.
#[derive(Default)]
pub(super) struct Raised([bool; 4]);

impl Raised {
    /// Take this view's gains, or every field for water without a map. Says whether a field that
    /// was flat is raised, and so has to be evaluated for this view whatever its cadence.
    pub(super) fn record(&mut self, map: Option<&Map>) -> bool {
        let before = self.0;
        self.0 = map.map_or([true; 4], |map| {
            let bodies = (0..).map_while(|index| map.body(index));
            bodies.fold([false; 4], |raised, body| {
                std::array::from_fn(|field| raised[field] || body.gains[field] > 0.0)
            })
        });
        self.0
            .iter()
            .zip(before)
            .any(|(now, before)| *now && !before)
    }

    pub(super) fn swell(&self) -> bool {
        self.0[0]
    }

    pub(super) fn wind(&self, evaluated: [bool; 3]) -> [bool; 3] {
        std::array::from_fn(|band| evaluated[band] && self.0[band + 1])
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
