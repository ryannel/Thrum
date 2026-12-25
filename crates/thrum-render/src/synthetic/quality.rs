//! The quality controls of the parts of a prepared scene that keep settings of their own.

use super::PreparedSynthetic;
use crate::contribution::{QualityError, QualityKnob, QualitySettings};

impl PreparedSynthetic {
    pub(crate) fn lamp_quality(&self) -> &[QualityKnob] {
        self.lamp_shadows
            .as_ref()
            .map_or(&[], |lamps| lamps.settings.knobs())
    }

    pub(crate) fn probe_quality(&self) -> &[QualityKnob] {
        self.probe_volume
            .as_ref()
            .map_or(&[], |probes| probes.settings.knobs())
    }

    pub(crate) fn reflection_quality(&self) -> &[QualityKnob] {
        self.screen_reflection
            .as_ref()
            .map_or(&[], |reflection| reflection.settings.knobs())
    }

    pub(crate) fn hit_radiance_quality(&self) -> &[QualityKnob] {
        self.hit_radiance
            .as_ref()
            .map_or(&[], |hits| hits.settings.knobs())
    }

    /// The settings of those four. A change of one of them resets no history.
    fn part_settings(&mut self) -> impl Iterator<Item = &mut QualitySettings> {
        [
            self.lamp_shadows.as_mut().map(|lamps| &mut lamps.settings),
            (self.probe_volume.as_mut()).map(|probes| &mut probes.settings),
            (self.screen_reflection.as_mut()).map(|reflection| &mut reflection.settings),
            self.hit_radiance.as_mut().map(|hits| &mut hits.settings),
        ]
        .into_iter()
        .flatten()
    }

    /// Stage a value for the control of this name, if one of those parts has it.
    pub(crate) fn set_part_quality(
        &mut self,
        name: &str,
        value: u32,
    ) -> Option<Result<(), QualityError>> {
        self.part_settings()
            .find(|settings| settings.knobs().iter().any(|knob| knob.name == name))
            .map(|settings| settings.set(name, value))
    }

    pub(crate) fn commit_part_qualities(&mut self) {
        for settings in self.part_settings() {
            settings.commit();
        }
    }
}
