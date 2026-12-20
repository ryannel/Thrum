// Half width in metres and the axial component of the outward normal
// before normalisation. x runs from -1 at the transom to 1 at the bow.
fn hull_section(hull: FoamHull, x: f32) -> vec2<f32> {
    let extent = hull.extent_rate.xy;
    let shape = hull.section;
    if shape.x < 0. {
        let width = extent.y * (1. - x * x * select(0.19, x, x >= 0.));
        let slope = extent.y * select(0.38 * x, 3. * x * x, x >= 0.) / extent.x;
        return vec2(width, slope);
    }
    // Fit each half to its immersed area. Both have a horizontal
    // tangent at the beam. The point and transom retain their widths.
    let x2 = x * x;
    let x4 = x2 * x2;
    let k = select(shape.y, shape.z, x >= 0.);
    let high = k * x4 * x4;
    let taper = extent.y - select(shape.x, 0., x >= 0.);
    let width = extent.y - taper * x2 * ((1. - k) + high);
    let slope = (2. * x * taper / extent.x) * ((1. - k) + 5. * high);
    return vec2(max(0., width), slope);
}
