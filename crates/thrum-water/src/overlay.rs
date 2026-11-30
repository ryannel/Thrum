use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

/// A field inspected over the submitted water surface.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum FieldOverlay {
    /// Draw only the ordinary scene.
    #[default]
    Off,
    /// The map's owning body.
    Body,
    /// Depth below the still-water row.
    Depth,
    /// The row's horizontal current.
    Current,
    /// Surface displacement above or below the still-water row.
    Height,
    /// Displacement in the interaction field.
    Interaction,
    /// Filtered slope variance used by the surface.
    SlopeVariance,
    /// Submerged air stored by the foam step.
    FoamAir,
    /// Fresh surface film stored by the foam step.
    FoamFresh,
    /// Aged film stored by the foam step.
    FoamAged,
    /// Film deposited by a hull.
    FoamHull,
    /// Active breaking face of the transformed shore crest.
    Breaking,
}

/// A scene control for an explicitly prepared read-only field overlay.
#[derive(Clone, Default)]
pub struct OverlaySelection(Arc<AtomicU32>);

impl OverlaySelection {
    /// Select the field used at the next view recording.
    pub fn set(&self, field: FieldOverlay) {
        self.0.store(field as u32, Ordering::Relaxed);
    }

    pub(super) fn word(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}
