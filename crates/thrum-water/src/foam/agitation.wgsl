// Short-wave slopes for aerated water. A standing wave with independent
// quadrature amplitudes has stationary variance as the phase advances.
// foam_grain supplies the height derivatives, so there is no preferred
// travel direction and no grid of regularly spaced crests.
fn agitated_band(p:vec2<f32>,omega:f32)->vec2<f32> {
    let a=foam_grain(p).yz;
    let b=foam_grain(p+vec2(23.6,-71.1)).yz;
    return a*cos(omega*water.carriage.w)+b*sin(omega*water.carriage.w);
}

// xy is resolved slope, z is unresolved variance on EACH tangent axis.
// With smoothstep interpolation the derivative variance of unit-range
// white noise is 2 * (6/5) * (26/35) / 12 = 26/175. The height variance
// is (26/35)^2 / 12. Their ratio gives rms angular wavenumber 2.542 per
// cell in two dimensions. Rotate the three octaves independently.
fn foam_agitation(p:vec2<f32>,current:vec2<f32>,size:f32,energy:f32)->vec3<f32>{
    let rotation=mat2x2(vec2(0.8,0.6),vec2(-0.6,0.8));
    let reading=carried_points(p,current,water.carriage.xy);
    var axes=rotation;
    var result=vec3(0.);
    // Representative wavelengths 33, 17 and 8 cm below the two-cell
    // wavelength of the near whitewater grid. Use gravity and surface tension in SI units.
    for(var i=0u;i<3u;i++){
        let f=vec3(7.6,14.7,30.2)[i];
        let k=f*2.542;
        let omega=sqrt(k*(9.81+0.0000728*k*k));
        let retain=1.-smoothstep(0.6,3.14159265,k*size);
        let power=energy*vec3(0.49,0.32,0.19)[i];
        // Variance, not amplitude, adds under filtering.
        result.z+=power*(1.-retain*retain);
        if retain>0. {
            var g=agitated_band((axes*reading.first)*f,omega);
            if any(current!=vec2(0.)){
                let b=agitated_band((axes*reading.second)*f,omega);
                let w=reading.weight;
                // Normalize the two carried readings once they cease
                // to overlap. At zero speed the readings coincide.
                let apart=smoothstep(0.,2.,length(reading.first-reading.second)*f);
                g=mix(b,g,w)*inverseSqrt(1.-2.*w*(1.-w)*apart);
            }
            result=vec3(result.xy+(transpose(axes)*g)*sqrt(power*175./26.)*retain,result.z);
        }
        axes=rotation*axes;
    }
    return result;
}
