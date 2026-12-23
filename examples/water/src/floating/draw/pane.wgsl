// A thin, parallel-sided pane with incoherent internal reflections. The
// opposing face is shaded first. Depth and motion still belong to what is
// visible through the window. Only scene-linear radiance is blended.
@fragment fn pane_fragment(input: FloatingFragment) -> @location(0) vec4<f32> {
    let v=normalize(view.camera_xyz_time.xyz-input.world);
    let n=normalize(input.normal)*input.colour.r;
    let sun=receiver_sun(input.world,n,input.position);
    let cosine=dot(n,v);
    if cosine<=0.0 || pane_clipped(input.world) { discard; }

    let l=light.direction_to_light.xyz;
    let black=vec3(0.0);
    let roughness=wet_local_material(input.body,input.object_position,0.0,black,0.082,1.0).a;
    let direct=receiver_direct(black,0.,roughness,n,l,v,
        sun_irradiance(input.world)*sun.factor,input.world,sun.depth);
    let sky=indirect_radiance(black,0.,roughness,n,v,1.,input.world,input.position);
    let f=0.04+0.96*pow(max(1.-cosine,0.),5.);
    let k=2./(1.+f);
    let opacity=f*k;
    // The destination already carries the air in front of this pane.
    // Replenish just the portion removed by the blend.
    let colour=aerial_colour((direct+sky)*(k/opacity),input.world,input.position);
    return vec4(colour*(opacity*scene_storage_scale()),opacity);
}
