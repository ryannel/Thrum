fn receiver_sun(point: vec3<f32>, normal: vec3<f32>, clip: vec4<f32>) -> ReceiverSun {
    let path = sun_path(point, light.direction_to_light.xyz);
    let receiver = ShadowReceiver(point, dpdx(point), dpdy(point), normal);
    var input: VertexOutput;
    input.position = clip;
    if !path.submerged {
        return ReceiverSun(sun_visibility(input,receiver) * floating_cloud_factor(point),0.0);
    }
    let visibility = point_sun_visibility(path.exit);
    return ReceiverSun(path.factor * visibility * floating_cloud_factor(point),path.exit.y-point.y);
}
