//! Harvard Table I preview at the printed equinox 1900.
pub(super) use thrum_render::atmosphere::HARVARD_1908 as HARVARD;

/// This view admits less stellar flux into the camera when it watches a
/// moonless night. The catalogue directions and relative fluxes do not move.
pub(super) static FOREST_NIGHT: [[f32; 4]; HARVARD.len()] = {
    let mut stars = HARVARD;
    let mut i = 0;
    while i < stars.len() {
        stars[i][3] *= 0.22;
        i += 1;
    }
    stars
};
