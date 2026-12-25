use thrum_render::contribution::{QualityInvalidation, QualityKnob, QualitySettings};

use super::Optics;

const REFLECTION_STEPS: u32 = 48;

#[derive(Clone, Copy)]
pub(in crate::optics) struct Budget {
    pub(in crate::optics) optics: Optics,
    pub(in crate::optics) steps: u32,
    pub(in crate::optics) sight_depth: f32,
    pub(in crate::optics) gather_divisor: u32,
}

pub(crate) fn settings() -> QualitySettings {
    let knob = |name: &str, effect, value, range, steps| QualityKnob {
        name: name.into(),
        effect,
        value,
        range,
        invalidation: QualityInvalidation::None,
        governor_steps: steps,
    };
    // The governor leaves alone what a player would see change: how far a shore is reflected and how
    // far down the water is clear.
    QualitySettings::new(vec![
        knob(
            "water.reflection_steps",
            "Coarse scene-reflection march steps",
            REFLECTION_STEPS,
            12..=REFLECTION_STEPS,
            Some([REFLECTION_STEPS, 32, 16]),
        ),
        knob(
            "water.reflection_reach",
            "Percent of the water type's reflection reach",
            100,
            25..=100,
            None,
        ),
        knob(
            "water.reflection_slope_allowance",
            "Percent of the water type's reflective slope angle",
            100,
            25..=100,
            None,
        ),
        knob(
            "water.reflection_mirror_limit",
            "Percent of the water type's mirror roughness cutoff",
            100,
            25..=100,
            None,
        ),
        knob(
            "water.sight_depth",
            "Percent of the water type's transmitted sight depth",
            100,
            25..=100,
            None,
        ),
        knob(
            "water.gather_resolution_divisor",
            "Opaque gather extent divisor per axis",
            1,
            1..=2,
            Some([1, 1, 2]),
        ),
    ])
    .expect("water optics quality declarations")
}

impl Budget {
    pub(super) fn read(mut optics: Optics, quality: Option<&QualitySettings>) -> Self {
        let mut sight_depth = optics.sight_depth();
        let mut steps = REFLECTION_STEPS;
        let mut gather_divisor = 1;
        if let Some(quality) = quality {
            let knobs = quality.knobs();
            let percent = |index: usize| {
                f32::from(u8::try_from(knobs[index].value).expect("percent")) / 100.0
            };
            steps = knobs[0].value;
            optics.reflection_reach *= percent(1);
            optics.slope_allowance *= percent(2);
            optics.mirror_limit *= percent(3);
            sight_depth *= percent(4);
            gather_divisor = knobs[5].value;
        }
        Self {
            optics,
            steps,
            sight_depth,
            gather_divisor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_preserves_authored_optics_and_changes_the_runtime_budgets() {
        let optics = Optics {
            extinction: [0.2, 0.1, 0.05],
            reflection_reach: 108.0,
            slope_allowance: 24.0,
            mirror_limit: 0.125,
            ..Optics::default()
        };
        let mut quality = settings();
        let authored = Budget::read(optics, Some(&quality));
        assert_eq!(authored.steps, REFLECTION_STEPS);
        assert_eq!(authored.gather_divisor, 1);
        assert_eq!(
            authored.optics.reflection_reach.to_bits(),
            optics.reflection_reach.to_bits()
        );
        assert_eq!(
            authored.optics.slope_allowance.to_bits(),
            optics.slope_allowance.to_bits()
        );
        assert_eq!(
            authored.optics.mirror_limit.to_bits(),
            optics.mirror_limit.to_bits()
        );
        assert_eq!(
            authored.sight_depth.to_bits(),
            optics.sight_depth().to_bits()
        );

        for knob in quality.knobs().to_vec() {
            quality
                .set(&knob.name, *knob.range.start())
                .expect("minimum quality value");
        }
        assert_eq!(quality.commit(), QualityInvalidation::None);
        let reduced = Budget::read(optics, Some(&quality));
        assert_eq!(reduced.steps, 12);
        assert_eq!(
            reduced.optics.reflection_reach.to_bits(),
            27.0_f32.to_bits()
        );
        assert_eq!(reduced.optics.slope_allowance.to_bits(), 6.0_f32.to_bits());
        assert_eq!(reduced.optics.mirror_limit.to_bits(), 0.03125_f32.to_bits());
        assert_eq!(
            reduced.sight_depth.to_bits(),
            (optics.sight_depth() * 0.25).to_bits()
        );
        assert_eq!(
            reduced.optics.extinction.map(f32::to_bits),
            optics.extinction.map(f32::to_bits)
        );
        assert_eq!(
            reduced.optics.downwelling.map(f32::to_bits),
            optics.downwelling.map(f32::to_bits)
        );
    }
}
