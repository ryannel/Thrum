//! The dense flythrough field: Frustum and Occlusion camera culling must each
//! match the Direct oracle byte for byte along the scripted path, through snap
//! turns, cuts, near-plane crossings and drifting props, for the sprite field
//! and for the mixed-mesh field (M1's every-tick oracle target). Set
//! `THRUM_FIELD_FULL_PATH=1` to compare every tick through the first cut, and
//! `THRUM_FIELD_SEQUENCE=<dir>` to write each culled mode's frames within 40
//! ticks of each event, under `<dir>/<mode>/`, for motion review.
//! Run it with `--release`: a debug build of the sprite-field case covers only
//! the first turn, and the mixed-mesh cases each render their own span.
#![cfg(all(feature = "proving", not(target_arch = "wasm32")))]

mod field_fly;

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn field_culling_matches_direct_along_the_flythrough() {
    field_fly::fly(
        "field_culling_matches_direct_along_the_flythrough",
        false,
        true,
    );
}

// The mixed-mesh field's Direct, Frustum and Occlusion hosts, each culled host
// held to Direct, along ticks 1 to 1,930 through the first cut. The path is cut
// into the cases below so that each fits one GPU hold: Direct draws every slot
// of the dense field, about a second a frame. Together they make every
// assertion of the uncut `mixed_mesh_occlusion_matches_bucket_direct_through_first_cut`
// and so of the frustum-only flythrough it replaced; `field_fly::MIXED_SPANS`
// says which ticks each case renders and checks the cut when it builds.

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_0001_to_0200() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_0001_to_0200",
        0,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_0201_to_0360() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_0201_to_0360",
        1,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_0361_to_0560() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_0361_to_0560",
        2,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_0561_to_0760() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_0561_to_0760",
        3,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_0761_to_0960() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_0761_to_0960",
        4,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_0961_to_1160() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_0961_to_1160",
        5,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_1161_to_1360() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_1161_to_1360",
        6,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_1361_to_1560() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_1361_to_1560",
        7,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_1561_to_1760() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_1561_to_1760",
        8,
    );
}

#[test]
#[ignore = "long: `./dev long-tests` runs it on main, from .config/long-tests.txt"]
fn mixed_mesh_occlusion_matches_bucket_direct_ticks_1761_to_1930() {
    field_fly::fly_mixed(
        "mixed_mesh_occlusion_matches_bucket_direct_ticks_1761_to_1930",
        9,
    );
}
