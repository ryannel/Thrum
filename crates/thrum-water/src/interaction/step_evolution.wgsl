    let fine = level == 2u;
    let band = select(short, 1.0 - short, level == 1u);
    let divider_fine = TAU / FINE_DIVIDER_METRES;
    let short_fine = smoothstep(0.8 * divider_fine, 1.2 * divider_fine, magnitude);
    let share = select(
        band,
        select(band - short_fine, short_fine, fine),
        (step.level & FINE_SPLIT) != 0u && level != 1u
    );
    // Taper the Nyquist bins; fractional translations of unpaired bins
    // otherwise make a real pressure or a real state complex.
    let nyquist = 1.0 - smoothstep(2.7, 3.14159265, max(abs(grid_k.x), abs(grid_k.y)));
    // tanh has rounded to 1 above this argument. Keep it away from
    // implementations that evaluate the hyperbolic ratio using exp(2x).
    let dispersion = magnitude * select(tanh(min(magnitude * step.depth, 9.0)), 1.0, step.depth == 0.0);
    let restoring = WATER_GRAVITY + select(0.0, CAPILLARY_COEFFICIENT * magnitude * magnitude, fine);
    let omega = sqrt(restoring * dispersion);
    let angle = step.seconds * omega;
    let cosine = cos(angle);
    var sinc = step.seconds;
    if omega > 0.0 {
        sinc = sin(angle) / omega;
    }
    let travel = -dot(k, step.current) * step.seconds;
    var radiation=vec4(0.0);
    var impulse=vec2(0.0);
    if share > 0.0 && magnitude > 0.0 && step.source_count > 0u {
        if step.forcing.x == 2u {
            // The producer and these consumers have the same frequency
            // split. No reader can visit a bin skipped by the producer.
            impulse=work.projected[index];
            var remaining=step.forcing.y;
            while remaining != 0u {
                let age=firstLeadingBit(remaining);
                remaining &= ~(1u << age);
                let plane=work.projected[(age+1u)*AREA+index];
                radiation += response(f32(age),plane,travel,omega,restoring,angle);
            }
        } else {
            // Patches arrive in tick order. Keep only the current age's
            // pressure in registers, even after an eight-tick hitch.
            var last=-1.0;
            var plane=vec2(0.0);
            for (var i = 0u; i < step.source_count; i++) {
                let source = patches[step.source_first + i];
                let across = vec2(-source.axis.y, source.axis.x);
                let local_k = vec2(dot(k, source.axis), dot(k, across));
                let q = local_k * source.footprint;
                let phase = -dot(grid_k, source.place);
                let rotation = vec2(cos(phase), sin(phase));
                if source.spread > 0.0 {
                    if last != source.age {
                        if last>=0.0 {
                            if step.forcing.x==1u { work.projected[(u32(last)+1u)*AREA+index]=plane; }
                            radiation += response(last,plane,travel,omega,restoring,angle);
                        }
                        plane=vec2(0.0);
                        last=source.age;
                    }
                    // Unit area rectangle convolved with a tent.
                    let a = abs(vec4(q, local_k * (0.5 * source.spread)));
                    let f = select(sin(a) / max(a, vec4(1e-5)), vec4(1.0), a < vec4(1e-5));
                    let shape = f.x * f.y * f.z * f.z * f.w * f.w;
                    plane += (source.impulse*shape)*rotation;
                } else {
                    let strength = -source.impulse * exp(-0.5 * dot(q, q));
                    if source.couple != 0u {
                        // One Gaussian at +sigma minus the one at -sigma.
                        // Their phase difference is -2i sin(k_parallel sigma).
                        impulse += (2.0 * strength * sin(q.x)) * vec2(rotation.y, -rotation.x);
                    } else {
                        impulse += strength * rotation;
                    }
                }
            }
            if last >= 0.0 {
                if step.forcing.x==1u { work.projected[(u32(last)+1u)*AREA+index]=plane; }
                radiation += response(last,plane,travel,omega,restoring,angle);
            }
            if step.forcing.x==1u { work.projected[index]=impulse; }
        }
        radiation *= share * nyquist / (WATER_DENSITY * step.metres * step.metres);
        impulse *= 0.5 * share * nyquist / (WATER_DENSITY * step.metres * step.metres);
    }
    let start = work.fft[AREA + index];
    let h = start.xy;
    let p = start.zw + impulse;
    let state = vec4(cosine * h + dispersion * sinc * p, cosine * p - restoring * sinc * h);
    work.fft[index] = rotate(state, vec2(cos(travel), sin(travel))) + vec4(0.0, 0.0, impulse) + radiation;
}

@compute @workgroup_size(64)
fn blend_depth(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    let cell = cells[step.cell_base + index];
    if cell.region != step.region {
        return;
    }
    let at = vec2(index % WAKE_SIDE, index / WAKE_SIDE);
    let edge = min(at, vec2(WAKE_SIDE - 1u) - at);
    let border = smoothstep(0.0, f32(WAKE_SIDE) / 8.0, f32(min(edge.x, edge.y)));
    let shore = select(1.0, cell.blend * cell.blend, cell.low == REST_DEPTH);
    let decay = pow(border * shore * 0.997, step.ticks) * exp(-cell.shore_loss * step.seconds);
    var weight = 0.0;
    if cell.low == step.depth_index {
        weight += 1.0 - cell.blend;
    }
    if cell.high == step.depth_index {
        weight += cell.blend;
    }
