//! The package's integration tests, one module a file, built into one program. Declare a new test file here.
#![recursion_limit = "256"]

mod await_drawn;
mod cooked_view_gpu;
mod drawn_publication;
mod far_instances;
mod ground;
mod mapped_indices;
mod placement_detail;
mod static_scene;
mod texture_profiles;
mod wgsl_records;
mod wood_gpu;

#[cfg(feature = "fault-probe")]
mod cooked_fault_gpu;
mod cooked_texture_quality;
mod error_types;
mod skin_binding;
mod skin_fixture;
mod skinned_motion;
mod skinning_selection;

/// Counts allocations only inside `thrum_test_support::allocations::count`, as the ground reader's
/// held-selection test does; every other test allocates through the system allocator unchanged.
#[global_allocator]
static ALLOCATOR: thrum_test_support::CountingAllocator = thrum_test_support::CountingAllocator;
