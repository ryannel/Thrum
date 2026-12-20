// Half width in metres and the axial component of the outward normal
// before normalisation. x runs from -1 at the transom to 1 at the bow.
// The fuller run aft meets the cubic entry with a common tangent.
fn hull_section(extent: vec2<f32>, x: f32) -> vec2<f32> {
    let width = extent.y * (1. - x * x * select(0.19, x, x >= 0.));
    let slope = extent.y * select(0.38 * x, 3. * x * x, x >= 0.) / extent.x;
    return vec2(width, slope);
}
