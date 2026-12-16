fn floating_colour(input: FloatingFragment) -> vec3<f32> {
    let p = input.world;
    let n = normalize(input.normal);
    let l = light.direction_to_light.xyz;
    let v = normalize(view.camera_xyz_time.xyz - p);
    let path=receiver_sun(p,n,input.position);
    let sun=sun_irradiance(p)*path.factor;
    let q = input.object_position;
    let metal = select(0.0, 0.93, input.colour.r < 0.0);
    let glass = input.colour.b < 0.0;
    var base = abs(input.colour);
    var roughness = select(select(0.34, 0.23, metal > 0.0), 0.094, glass);
    let siding = abs(n.y) < 0.5;
    let coord = select(q.z, q.y, siding);
    let across = coord / 0.109;
    let grain = sin(across * 97.0 + 1.6*sin(q.x * 2.8 + across*3.1));
    let coverage = max(fwidth(across), 0.001);
    if metal == 0.0 && !glass {
        let wood = base.r > 0.19 && base.r < 0.4 && base.r > 2.0 * base.g;
        if wood {
            let seam = abs(fract(across + 0.5) - 0.5);
            let line = 1.0 - smoothstep(0.0, coverage + 0.013, seam);
            base *= (1.0 - 0.65 * line * 0.026/(0.026+coverage))
                * (1.0 + 0.13 * grain * (1.0 - smoothstep(0.014,0.041,coverage)));
            roughness = 0.31;
        }
        let scuff = 0.5 + 0.5 * sin(61.0 * (q.x + q.z) + 1.6 * sin(23.0 * q.x) + 2.7 * sin(31.0 * q.y));
        let wet = 1.0 - smoothstep(0.0, 0.26+0.12*scuff, p.y);
        base *= 1.0-0.24*wet;
        roughness *= 1.0-0.42*wet;
    }
    let direct=receiver_direct(base,metal,roughness,n,l,v,sun,p,path.depth);
    let indirect = indirect_radiance(base, metal, roughness, n, v, 1.0, p, input.position);
    return aerial_colour(direct + indirect, p, input.position) * scene_storage_scale();
}
