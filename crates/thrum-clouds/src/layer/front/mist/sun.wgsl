// The last slice meets the front's existing optical-depth plane. Below
// it, integrate only the additional droplets in the shallow local layer.
@group(0) @binding(3) var band_out: texture_storage_3d<rgba16float,write>;
@group(0) @binding(4) var<uniform> window: GroundBandWindow;

@compute @workgroup_size(8,8,1)
fn cast_mist_sun(@builtin(global_invocation_id) id:vec3<u32>){
    let size = textureDimensions(band_out);
    if any(id >= size) { return; }
    let fraction = vec3<f32>(id) / vec3<f32>(size - 1u);
    let xz = mix(window.region.xy, window.region.zw, fraction.xy);
    let surface = ground_surface(xz).x;
    let point = vec3(xz.x, surface + window.top_border.x * fraction.z, xz.y);
    let sky = -log(max(1e-30, cloud_plane_factor(point)));
    var visibility = 1.0;
    var mist = 0.0;
    if detail.x != 0u && cloud_path_supported() && id.z+1u < size.z {
        let dir = cloud_field.path_border.xyz;
        // Start with short steps so a metre of morning mist can attenuate
        // a high Sun. Extend the path with the grazing angle. This local
        // shadow covers at most the width of the band.
        let reach = min(128.0, max(0.0, ground_frame.ground_heights.y - point.y) / max(dir.y, 0.0001));
        var distance = 0.0;
        var step = clamp(0.38 / max(0.25, dir.y),0.38,1.0);
        for (var i = 0u; i < detail.y && distance < reach; i++) {
            let segment = min(step, reach - distance);
            let d = distance + 0.5 * segment;
            let at = point + dir * d;
            let floor = ground_surface(at.xz);
            let disc = max(0.0001, ground_frame.sun_angular_radius * d);
            visibility = min(visibility,smoothstep(-disc,disc,at.y - floor.x));
            mist += segment * ground_extinction(at, floor, false);
            if visibility <= 0.0 { break; }
            distance += segment;
            step *= 1.0 + 5.0/f32(detail.y);
        }
    }
    textureStore(band_out,vec3<i32>(id),vec4(min(65000.0,sky + mist),surface,visibility,min(65000.0,mist)));
}
