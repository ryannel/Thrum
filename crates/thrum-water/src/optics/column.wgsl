// Viewed from the air, a water column starts at depth zero.
// The source decays down the column at K and along the ray at c.
// A missing bed on a plunging sheet has zero return,
// giving the limit at infinite distance along the same ray.
fn column_scatter(c:vec3<f32>, k:vec3<f32>, downward:f32,
                  viewed:vec3<f32>, downwelling:vec3<f32>) -> vec3<f32> {
    return (c / (c + k * downward)) * (1.0 - viewed * downwelling);
}
