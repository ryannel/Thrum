    let cloudy = reflection_is_cloudy();
    if all(group == vec3(0u)) && lane == 0u {
        publish_reflection_encoding(mip, cloudy);
    }

    var radiance=vec4(0.0);
    var weight=0.0;
    if inside {
        for(var sample=local_id.x;sample<span.y;sample+=4u) {
            let prepared=prefilter_samples[span.x+sample];
            let local=prepared.xyz;
            if prepared.w<=0.0 { continue; }
            let direction=tangent*local.x+bitangent*local.y+normal*local.z;
