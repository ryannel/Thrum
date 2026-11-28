//! Both cloud products on Metal with WebGPU's default limits.
use crate::support;

#[test]
#[cfg(target_os = "macos")]
fn weather_and_sun_path_work_with_default_limits() {
    support::conformance("weather_and_sun_path_work_with_default_limits", true);
}

#[test]
#[cfg(target_os = "macos")]
fn sun_path_is_continuous_with_default_limits() {
    support::sun_continuity("sun_path_is_continuous_with_default_limits", true);
}
