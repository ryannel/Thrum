fn receiver_at(point: vec3<f32>, _normal: vec3<f32>, _clip: vec4<f32>, hold_depth: f32) -> ReceiverSun {
    let path = sun_path(point, light.direction_to_light.xyz);
    if hold_depth>=0. {return ReceiverSun(floating_cloud_factor(point),hold_depth);}
    return ReceiverSun(path.factor*floating_cloud_factor(point),select(0.0,path.exit.y-point.y,path.submerged));
}
