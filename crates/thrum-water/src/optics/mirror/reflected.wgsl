// The medium provides extinction (1/m) and ambient source per metre.
// The view volume has lit its reflected kernel with the same shadows
// as the direct view, before filtering across any occluder edges.
// Walk only the reflected segment.
// Fade by the overlap of the two views at the edge of the volume.
@group(3) @binding(9) var mirror_medium:texture_2d_array<f32>;
@group(3) @binding(10) var mirror_sun:texture_2d_array<f32>;

fn mirror_air(pixel:vec2<f32>, depth:f32, source:vec4<f32>)->vec4<f32>{
    if source_view.options.y <= 0.0 || !ground_reflected_sun(-source_view.clip_plane.w) { return source; }
    let camera=source_view.camera.xyz;
    let above=-source_view.clip_plane.w-camera.y;
    if above <= 0.0 { return source; }
    let ndc=(pixel/source_view.extent.xy)*vec2(2.0,-2.0)+vec2(-1.0,1.0);
    let far=source_view.inverse_view_proj*vec4(ndc,0.0,1.0);
    let ray=normalize(far.xyz-camera*far.w);
    if ray.y <= 0.0 { return source; }
    let start=above/ray.y;
    let reach=128.0;
    if start >= reach {return source;}
    var stop=reach;
    if depth > 0.0 {
        let hit=source_view.inverse_view_proj*vec4(ndc,depth,1.0);
        stop=min(reach,length(hit.xyz/hit.w-camera)-start);
        if stop <= 0.0 {return source;}
    }

    let p=camera+start*ray;
    let incident=p-view.camera_xyz_time.xyz;
    let b=dot(incident,ray);
    let c=max(0.0,dot(incident,incident)-b*b);
    let first=view.view_proj*vec4(p,1.0);
    let delta=view.view_proj*vec4(ray,0.0);
    let grid=textureNumLayers(mirror_medium);
    let stride=grid/textureNumLayers(mirror_sun);
    let size=vec2<f32>(textureDimensions(mirror_medium));
    let irradiance=sun_irradiance(p);
    var total=vec3(0.0);
    var through=1.0;
    var at=0.0;
    // The projected radius satisfies r²=(t+b)²+c. Partial cells stop
    // at the actual receiver. A wide reflection may leave the main view.
    var layer=u32(volume_grid_coordinate(start,2u*grid));
    var inward=b<0.0;
    for (var i=0u;i<2u*grid && layer<grid;i++){
        // Steep reflections initially approach the eye. Visit the
        // inner shells in reverse, then turn within the closest one.
        if inward {
            let inner=volume_grid_distance(layer,2u*grid);
            inward=inner*inner>c;
        }
        let r=volume_grid_distance(select(layer+1u,layer,inward),2u*grid);
        let span=sqrt(max(0.0,r*r-c));
        let end=clamp(select(span,-span,inward)-b,at,stop);
        let middle=(at+end)*0.5;
        let clip=first+delta*middle;
        if clip.w<=0.0 {break;}
        let uv=clip.xy/clip.w*vec2(0.5,-0.5)+0.5;
        let edge=min(uv,1.0-uv)*size;
        let support=smoothstep(0.0,1.0,min(edge.x,edge.y));
        if support==0.0 {break;}
        let mist=textureSampleLevel(mirror_medium,aerial_sampler,uv,i32(layer),0.0);
        if mist.x>0.0 {
            let loss=1.0-exp(-mist.x*(end-at)*support);
            let kernel=textureSampleLevel(mirror_sun,aerial_sampler,uv,i32(layer/stride),0.0).a;
            let lit=irradiance*kernel+vec3(mist.z);
            total+=lit*(through*loss/mist.x);
            through*=1.0-loss;
        }
        layer=select(layer+1u,layer-1u,inward);
        at=end;
        if end>=stop || through<0.0001 {break;}
    }
    // The slot already integrated the clear air on this short path.
    // Approximate the local medium as foreground. Its source already
    // includes Sun-path attenuation and caster visibility.
    let edge=1.0-smoothstep(0.875*reach,reach,start);
    let fill=vec4(total*environment_storage_scale(),1.0-through)*edge;
    let result=source*(1.0-fill.a)+fill;
    return vec4(min(result.rgb,vec3(65504.0)),result.a);
}
