//! MetalFX history and motion qualification.
#[cfg(target_os = "macos")]
mod metalfx_mirror_fixture;
#[cfg(target_os = "macos")]
mod metalfx_motion_fixture;
#[cfg(target_os = "macos")]
mod metalfx_reset_fixture;

thrum_test_support::macos_gpu_test! {
    fn acquisition_and_submission_reset_native_history() {
        metalfx_reset_fixture::acquisition_and_submission_reset_native_history();
    }
}

thrum_test_support::macos_gpu_test! {
    fn device_replacement_resets_native_history() {
        metalfx_reset_fixture::device_replacement_resets_native_history();
    }
}

thrum_test_support::macos_gpu_test! {
    fn metalfx_motion_and_jitter_signs_match_translating_edges() {
        metalfx_motion_fixture::metalfx_motion_and_jitter_signs_match_translating_edges();
    }
}

thrum_test_support::macos_gpu_test! {
    fn still_edges_are_smooth_and_stay_still() {
        metalfx_motion_fixture::still_edges_are_smooth_and_stay_still();
    }
}

thrum_test_support::macos_gpu_test! {
    fn a_made_up_picture_lies_between_two_that_are_drawn() {
        metalfx_motion_fixture::a_made_up_picture_lies_between_two_that_are_drawn();
    }
}

thrum_test_support::macos_gpu_test! {
    fn brushed_metal_keeps_its_light_beside_what_it_mirrors() {
        metalfx_mirror_fixture::brushed_metal_keeps_its_light_beside_what_it_mirrors();
    }
}
