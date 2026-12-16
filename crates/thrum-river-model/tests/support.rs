//! Shared public-API test support; each target uses a subset of these fixtures.
pub(crate) mod fall;
pub(crate) mod fall_samples;
pub(crate) mod lake;
pub(crate) mod section;
pub(crate) mod valley;

/// The numerical fixtures exercise the solver on small grids. Waiting for
/// several workers on every step can dominate thousands of short steps.
/// The report tests compare complete results with one and eight workers.
pub(crate) fn numerical_profile() -> thrum_river_model::Profile {
    thrum_river_model::Profile {
        threads: 1,
        ..thrum_river_model::Profile::default()
    }
}
