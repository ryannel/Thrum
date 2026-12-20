// The column is read beneath the receiver. The ladder is read at the
// corresponding point on the surface along the mean refracted Sun ray.
fn sun_path(point: vec3<f32>, toward_sun: vec3<f32>) -> SunPathSample {
    let slope = water_mean_sun_slope(toward_sun);
    let ray_plane = point.xz + point.y * slope;
    let footprint = max(length(dpdx(ray_plane)), length(dpdy(ray_plane)));
    let window = sun_path_mapping.window;
    let outside = sun_path_mapping.outside_column;
    let column = caustic_column(point.xz, sun_path_mapping.column_bounds, outside, sun_path_columns);
    if column.w == 0.0 { return SunPathSample(point, 1.0, false); }
    let path = caustic_path(
        point, toward_sun, column.x, window, sun_path_mapping.quality.x, sun_path_columns,
    );
    if path.depth <= 0.0 { return SunPathSample(point, 1.0, false); }

    // A sleeping irradiance field has unit gain. The bed stays
    // submerged as the last rays graze the surface and at night.
    if window.w == 0.0 { return SunPathSample(path.exit, 1.0, true); }
    let focused = caustic_field_at(
        path, footprint, window, sun_path_field, sun_path_sampler, sun_path_mapping.quality.y,
    );
    let border = caustic_border(point.xz, window);
    let beam = water_sun_beam(toward_sun, vec3(0.0, 1.0, 0.0));
    let rate = outside.y / max(-beam.y, 0.05);
    let gain = 1.0 + border * exp(-rate * path.depth) * (focused - 1.0);
    return SunPathSample(path.exit, gain, true);
}
