@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(4) var near_path:texture_2d_array<f32>;
@group(0) @binding(5) var middle_path:texture_2d_array<f32>;
@group(0) @binding(6) var far_path:texture_2d_array<f32>;
@group(0) @binding(7) var ground_field:texture_storage_2d<rgba16float,write>;
// The light that the ground field let through when it was last written.
@group(0) @binding(9) var<storage,read_write> held:array<f32>;
struct Mapping {region:vec4<f32>,plane_drift:vec4<f32>,path_border:vec4<f32>,far_value:vec4<f32>,near:vec4<f32>,middle:vec4<f32>};
@group(0) @binding(8) var<storage,read_write> mapping:Mapping;

fn bilinear(field:texture_2d_array<f32>,coordinate:vec2<f32>,level:i32)->vec4<f32> {
    let dimensions=vec2<i32>(textureDimensions(field));
    let q=coordinate-0.5;let lo=vec2<i32>(floor(q));let f=fract(q);
    let a=textureLoad(field,clamp(lo,vec2<i32>(0),dimensions-1),level,0);
    let b=textureLoad(field,clamp(lo+vec2<i32>(1,0),vec2<i32>(0),dimensions-1),level,0);
    let c=textureLoad(field,clamp(lo+vec2<i32>(0,1),vec2<i32>(0),dimensions-1),level,0);
    let d=textureLoad(field,clamp(lo+vec2<i32>(1,1),vec2<i32>(0),dimensions-1),level,0);
    return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
}
fn ground_tau(field:texture_2d_array<f32>,point:vec2<f32>,level:u32)->f32 {
    let m=p.weather[level];let coordinate=(point-m.xy)/m.z;
    return bilinear(field,coordinate,i32(u32(m.w)/4u-1u)).w;
}
@compute @workgroup_size(8,8)
fn ground(@builtin(global_invocation_id) id:vec3<u32>) {
    if any(id.xy>=vec2<u32>(u32(p.origin.w))) {return;}
    let half=u32(p.origin.w)/2u;let tile=id.xy/half;let local=id.xy%half;
    if all(tile==vec2<u32>(1u)) {textureStore(ground_field,vec2<i32>(id.xy),vec4<f32>(0.0));return;}
    let level=select(tile.x,2u,tile.y==1u);let m=p.weather[level];
    let point=m.xy+(vec2<f32>(local)+0.5)*m.z*p.physical.x/f32(half);
    var tau=0.0;
    if level==0u {tau=ground_tau(near_path,point,0u);}else if level==1u {tau=ground_tau(middle_path,point,1u);}else{tau=ground_tau(far_path,point,2u);}
    // A turning sky moves in steps. The light goes from one to the next over the frames between them.
    let slot=id.y*u32(p.origin.w)+id.x;let share=p.physical.y;
    var light=exp(-tau);
    if share<1.0 {light=mix(held[slot],light,share);tau=-log(max(light,1e-30));}
    held[slot]=light;
    textureStore(ground_field,vec2<i32>(id.xy),vec4<f32>(tau,0.0,0.0,0.0));
}
var<workgroup> sums:array<f32,256>;
@compute @workgroup_size(256)
fn far(@builtin(local_invocation_index) lane:u32) {
    let size=textureDimensions(far_path);let layers=textureNumLayers(far_path);
    var sum=0.0;
    for(var i=lane;i<size.x*size.y;i+=256u) {sum+=exp(-textureLoad(far_path,vec2<i32>(i32(i%size.x),i32(i/size.x)),i32(layers)-1,0).w);}
    sums[lane]=sum;workgroupBarrier();
    for(var step=128u;step>0u;step/=2u) {if lane<step {sums[lane]+=sums[lane+step];}workgroupBarrier();}
    if lane==0u {mapping.far_value.x=-log(max(1e-30,sums[0]/f32(size.x*size.y)));}
}
