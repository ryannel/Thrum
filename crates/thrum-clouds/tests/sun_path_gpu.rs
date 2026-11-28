//! Sun-path conformance and far-value reduction on mac-metal.
use crate::support;

#[test]
#[cfg(target_os = "macos")]
fn coarse_sun_paths_match_the_cpu_reference() {
    support::conformance("coarse_sun_paths_match_the_cpu_reference", false);
}

#[test]
#[cfg(target_os = "macos")]
fn sun_path_is_continuous_across_the_floor_and_border() {
    support::sun_continuity("sun_path_is_continuous_across_the_floor_and_border", false);
}
