// Between entry and exit, unresolved front slopes spread the ray.
// Project its width onto the opposite material chart. Use the same
// wind realization as the visible surface at that rest label. An
// overhang can put three different labels at one world XZ.
fn exit_wind(h:Hollow,wall:Wall,ray:vec3<f32>,world:vec3<f32>,gains:vec3<f32>,
        pixel:f32,fan:f32,tail:f32,average:f32)->vec4<f32> {
    let q=h.point+section_point(h,ray)*(wall.travel/h.cell);
    let fallback=vec4(wall.normal,average);
    if !inside_chart(q) {return fallback;}
    let labels=cavity_labels(vec3<u32>(q));
    let s=cavity_interpolate(h,q,labels)*water.cavity[1].w;
    let n=wall.normal;
    let along=vec3(-h.axis.y,0.,h.axis.x);
    let across=(s.xyz-dot(n,s.xyz)*n)/h.cell;
    let lateral=along-dot(n,along)*n;
    let stretch=dot(across,across);
    // A label discontinuity inside a mixed cell is unresolved.
    // Return its power to the statistical lobe at the cut locus.
    if stretch>=16. {return fallback;}
    let hit=world+ray*wall.travel;
    let rest=hit.xz+h.axis*(s.w-dot(h.axis,hit.xz-water.cavity[0].xz));
    let travel=length(view.camera_xyz_time.xyz-world);
    let image=pixel*(1.+wall.travel/max(0.01,travel));
    let width=sqrt(image*image+12.*fan*wall.travel*wall.travel);
    let span=width*sqrt(max(1.,stretch))/max(0.10,dot(n,ray));
    let x=vec2(span,0.);
    let z=vec2(0.,span);
    var tilt=vec2(0.);
    var residual=tail;
    for(var band=0u;band<3u;band++) {
        let scale=water.lengths[band];
        let first=filtered_layer(cascades,periodic,rest/scale,x/scale,z/scale,i32(band*5u));
        let m=resolved_wind(first,band,x,z,scale);
        let variance=max(0.,m.second.x+m.second.z-dot(m.slope,m.slope));
        residual+=0.5*variance*gains[band]*gains[band];
        tilt+=gains[band]*m.slope;
    }
    let gradient=across*dot(tilt,h.axis)+lateral*dot(tilt,along.xz);
    let power=0.5*(stretch+dot(lateral,lateral))*residual;
    let keep=1.-smoothstep(4.,16.,stretch);
    return vec4(normalize(n-keep*gradient),mix(average,power,keep));
}
