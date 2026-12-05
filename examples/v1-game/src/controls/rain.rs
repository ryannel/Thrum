#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
use thrum_controls::ControlError;
use thrum_controls::{Controls, Slider, Toggle};

/// Live rain edits held over the next fixed simulation interval.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RainEdits {
    /// Whether this prepared rain selection emits new drops.
    pub enabled: Option<bool>,
    /// New rainfall in millimetres per hour.
    pub rate: Option<f32>,
    /// New drying rate in millimetres per hour.
    pub drying: Option<f32>,
}

impl RainEdits {
    pub(crate) fn apply(&mut self, edits: Self) {
        self.enabled = edits.enabled.or(self.enabled);
        self.rate = edits.rate.or(self.rate);
        self.drying = edits.drying.or(self.drying);
    }
}

pub(super) struct RainControls {
    enabled: Toggle,
    rate: Slider,
    drying: Slider,
    initial: [u64; 3],
    settled: [u64; 3],
}

impl RainControls {
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn declare(model: &mut Controls) -> Result<Self, ControlError> {
        let enabled = model.toggle("rain.enabled", "Rain", true)?;
        let rate = model
            .slider("rain.rate", "Rain (mm/h)", 0.0..=100.0)
            .default(60.0)
            .step(1.0)
            .add()?;
        let drying = model
            .slider("rain.drying", "Drying (mm/h)", 0.0..=100.0)
            .default(0.0)
            .step(1.0)
            .add()?;
        let initial = [enabled.id(), rate.id(), drying.id()].map(|id| model.revision_of(id));
        Ok(Self {
            enabled,
            rate,
            drying,
            initial,
            settled: initial,
        })
    }

    pub(super) fn take_edits(&mut self, model: &Controls) -> RainEdits {
        let edits = self.edits_since(model, self.settled);
        self.settled = self.revisions(model);
        edits
    }

    pub(super) fn replay(&self, model: &Controls) -> RainEdits {
        self.edits_since(model, self.initial)
    }

    fn revisions(&self, model: &Controls) -> [u64; 3] {
        [self.enabled.id(), self.rate.id(), self.drying.id()].map(|id| model.revision_of(id))
    }

    fn edits_since(&self, model: &Controls, [enable, rate, drying]: [u64; 3]) -> RainEdits {
        let [enable_now, rate_now, drying_now] = self.revisions(model);
        let enabled = (enable_now > enable).then(|| model.is_on(self.enabled));
        RainEdits {
            enabled,
            rate: (rate_now > rate || enabled == Some(true)).then(|| model.get(self.rate)),
            drying: (drying_now > drying).then(|| model.get(self.drying)),
        }
    }
}
