fn receiver_at(point: vec3<f32>, normal: vec3<f32>, clip: vec4<f32>, hold_depth: f32) -> ReceiverSun {
    let path = sun_path(point, light.direction_to_light.xyz);
    let receiver = ShadowReceiver(point, dpdx(point), dpdy(point), normal);
    var input: VertexOutput;
    input.position = clip;
    if hold_depth>0. {
        let exit=water_sun_exit(point,point.y+hold_depth,light.direction_to_light.xyz);
        return ReceiverSun(submerged_sun_visibility(receiver.position, exit, receiver.dx, receiver.dy)*floating_cloud_factor(point),hold_depth);
    }
    if hold_depth==0. || !path.submerged {
        return ReceiverSun(sun_visibility(input,receiver) * floating_cloud_factor(point),0.0);
    }
    let visibility = submerged_sun_visibility(receiver.position, path.exit, receiver.dx, receiver.dy);
    return ReceiverSun(path.factor * visibility * floating_cloud_factor(point),path.exit.y-point.y);
}
