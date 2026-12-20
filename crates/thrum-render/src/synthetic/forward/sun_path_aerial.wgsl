fn sun_path_aerial(c: vec3<f32>, p: vec3<f32>, clip: vec4<f32>, submerged: bool) -> vec3<f32> {
    if submerged {
        let sample = aerial_sample(length(p - aerial_frame.camera_altitude.xyz), aerial_uv(clip));
        return composite_aerial(sample, c, sample.scatter.rgb);
    }
    return aerial_colour(c, p, clip);
}
