    let mapping=atmosphere.sky_mapping;
    let elevation=asin(clamp(direction.y,-1.0,1.0));
    var vertical: f32;
    if direction.y>=mapping.x {
        if direction.y==mapping.x { vertical=SKY_UPPER_EDGE/SKY_ROWS; }
        else if direction.y>=1.0 { vertical=(SKY_ROWS-0.5)/SKY_ROWS; }
        else {
            let q=sqrt(clamp((elevation-mapping.y)/mapping.z,0.0,1.0));
            vertical=(SKY_UPPER_EDGE+SKY_HALF_INTERVALS*q)/SKY_ROWS;
        }
    } else {
        if direction.y<=-1.0 { vertical=0.5/SKY_ROWS; }
        else {
            let q=sqrt(clamp((mapping.y-elevation)/mapping.w,0.0,1.0));
            vertical=(SKY_GROUND_EDGE-SKY_HALF_INTERVALS*q)/SKY_ROWS;
        }
    }
    return vec2(azimuth/(2.0*PI)+0.5,vertical);
}
struct SkyViewRay {
    direction: vec3<f32>,
    distance: f32,
    terminal_ground: u32,
}
fn sky_view_ray(uv: vec2<f32>, row: u32) -> SkyViewRay {
    let angles=sky_angles(uv);
    let azimuth=angles.x+sun_azimuth(atmosphere.sun_lux.xyz);
    let h=atmosphere.camera_altitude.w;
    let ground=row<SKY_HALF_ROWS;
    let horizon=row==SKY_HALF_ROWS-1u || row==SKY_HALF_ROWS;
    var mu=sin(angles.y);
    if row==0u { mu=-1.0; }
    else if row==SKY_ZENITH_ROW { mu=1.0; }
    else if horizon { mu=atmosphere.sky_mapping.x; }
    let radial=sqrt(max(0.0,1.0-mu*mu));
    let direction=vec3(radial*cos(azimuth),mu,radial*sin(azimuth));
    var distance=top_distance(h,mu);
    if ground {
        if horizon {
            // The ground-side tangent ends at the planet, even when a rounded
            // classifier would call it sky. At h=0 this valid segment is zero.
            distance=sqrt(max(0.0,h*(2.0*R+h)));
        } else {
            // This row's side is known from its construction. Do not classify
            // it again from a rounded direction cosine.
            let b=(R+h)*mu;
            let c=h*(2.0*R+h);
            distance=c/max(0.001,-b+sqrt(max(0.0,b*b-c)));
        }
    }
    return SkyViewRay(direction,distance,select(0u,1u,ground));
}
