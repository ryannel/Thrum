//! LIGHTING WP3: thin translucent closure for leaves, cloth, paper and sails.
//!
//! A thin surface adds a diffuse transmission lobe on its far side (`-n`) while
//! scaling its near-side diffuse term by `1 - transmission`, so the surface never
//! returns more light than it receives and reduces to the metallic-roughness
//! closure at `transmission = 0`. Specular is unchanged.
//!
//! Both the CPU evaluator (for WP3.1 conservation and reduction guards and GPU
//! ratio checks) and the idempotent WGSL composition live here.

use std::f32::consts::PI;

use glam::Vec3;

/// Receiver offset toward the Sun (in metres) for the far-side Sun visibility
/// query, so a thin card does not shadow its own back while still receiving
/// shadows from another card behind it.
pub const TRANSLUCENT_SUN_OFFSET_M: f32 = 0.02;

/// Minimum perceptual roughness matching `atmosphere/brdf.wgsl`.
const GGX_MIN_ROUGHNESS: f32 = 0.045;

/// Surface parameters evaluated by the thin translucent closure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThinTranslucentSurface {
    /// Linear base colour in [0, 1].
    pub base: [f32; 3],
    /// Metalness in [0, 1].
    pub metalness: f32,
    /// Perceptual roughness in [0, 1].
    pub roughness: f32,
    /// Transmission amount in [0, 1]. Zero reduces to the first closure.
    pub transmission: f32,
    /// Linear transmission colour in [0, 1].
    pub transmission_colour: [f32; 3],
}

impl Default for ThinTranslucentSurface {
    fn default() -> Self {
        Self {
            base: [1.0; 3],
            metalness: 0.0,
            roughness: 0.5,
            transmission: 0.0,
            transmission_colour: [1.0; 3],
        }
    }
}

fn ggx_alpha(roughness: f32) -> f32 {
    let r = roughness.max(GGX_MIN_ROUGHNESS);
    r * r
}

/// Metallic-roughness direct BRDF (the first closure), matching `direct_brdf` in `synthetic.wgsl`.
#[must_use]
pub fn metallic_roughness_direct(
    base: [f32; 3],
    metalness: f32,
    roughness: f32,
    normal: Vec3,
    to_light: Vec3,
    to_view: Vec3,
    irradiance: Vec3,
) -> Vec3 {
    let ci = normal.dot(to_light).clamp(0.0, 1.0);
    let co = normal.dot(to_view).clamp(0.0, 1.0);
    if ci <= 0.0 || co <= 0.0 {
        return Vec3::ZERO;
    }
    let hv = to_light + to_view;
    let h = if hv.length_squared() > 1e-6 {
        hv.normalize()
    } else {
        to_view
    };
    let fresnel_power = (1.0 - to_view.dot(h)).clamp(0.0, 1.0).powi(5);
    let ch = normal.dot(h).clamp(0.0, 1.0);
    let alpha = ggx_alpha(roughness);
    let a2 = alpha * alpha;
    let d_base = (1.0 - ch * ch) + ch * ch * a2;
    let d = a2 / (PI * d_base * d_base);
    let base_v = Vec3::from(base);
    let f0 = Vec3::splat(0.04).lerp(base_v, metalness);
    let fresnel = f0 + (Vec3::ONE - f0) * fresnel_power;
    let cosine_scale = ci.max(co);
    let ci_scaled = ci / cosine_scale;
    let co_scaled = co / cosine_scale;
    let smith_denominator = 2.0
        * (ci_scaled * (a2 + (1.0 - a2) * co * co).sqrt()
            + co_scaled * (a2 + (1.0 - a2) * ci * ci).sqrt());
    let specular_cosine = d * fresnel * ci_scaled / smith_denominator;
    let diffuse = (1.0 - metalness) * (Vec3::ONE - fresnel) * base_v / PI;
    (diffuse * ci + specular_cosine) * irradiance
}

/// Thin translucent direct BRDF (near side and far side), matching `direct_brdf_translucent`
/// in WGSL.
///
/// `normal` is the visible face normal (`dot(normal, to_view) > 0`). Light arriving on the
/// near side (`dot(normal, to_light) > 0`) reflects specular unchanged and diffuse scaled by
/// `1 - transmission`. Light arriving on the far side (`dot(-normal, to_light) > 0`) transmits
/// diffusely scaled by `transmission * (1 - metalness) * (1 - F_far) * transmission_colour * base / pi`.
#[must_use]
pub fn direct_radiance(
    surface: &ThinTranslucentSurface,
    normal: Vec3,
    to_light: Vec3,
    to_view: Vec3,
    irradiance: Vec3,
) -> Vec3 {
    let co = normal.dot(to_view).clamp(0.0, 1.0);
    if co <= 0.0 {
        return Vec3::ZERO;
    }
    let t = surface.transmission.clamp(0.0, 1.0);
    let ci = normal.dot(to_light);
    let base_v = Vec3::from(surface.base);
    if ci > 0.0 {
        let hv = to_light + to_view;
        let h = if hv.length_squared() > 1e-6 {
            hv.normalize()
        } else {
            to_view
        };
        let fresnel_power = (1.0 - to_view.dot(h)).clamp(0.0, 1.0).powi(5);
        let ch = normal.dot(h).clamp(0.0, 1.0);
        let alpha = ggx_alpha(surface.roughness);
        let a2 = alpha * alpha;
        let d_base = (1.0 - ch * ch) + ch * ch * a2;
        let d = a2 / (PI * d_base * d_base);
        let f0 = Vec3::splat(0.04).lerp(base_v, surface.metalness);
        let fresnel = f0 + (Vec3::ONE - f0) * fresnel_power;
        let cosine_scale = ci.max(co);
        let ci_scaled = ci / cosine_scale;
        let co_scaled = co / cosine_scale;
        let smith_denominator = 2.0
            * (ci_scaled * (a2 + (1.0 - a2) * co * co).sqrt()
                + co_scaled * (a2 + (1.0 - a2) * ci * ci).sqrt());
        let specular_cosine = d * fresnel * ci_scaled / smith_denominator;
        let diffuse = (1.0 - t) * (1.0 - surface.metalness) * (Vec3::ONE - fresnel) * base_v / PI;
        return (diffuse * ci + specular_cosine) * irradiance;
    }
    let ci_far = -ci;
    if t <= 0.0 || ci_far <= 0.0 {
        return Vec3::ZERO;
    }
    let f0 = Vec3::splat(0.04).lerp(base_v, surface.metalness);
    let fresnel_far = f0 + (Vec3::ONE - f0) * (1.0 - ci_far).clamp(0.0, 1.0).powi(5);
    let tc = Vec3::from(surface.transmission_colour);
    t * (1.0 - surface.metalness) * (Vec3::ONE - fresnel_far) * tc * base_v / PI
        * ci_far
        * irradiance
}

/// Thin translucent indirect diffuse contribution (near side at `n` and far side at `-n`),
/// matching the WGSL indirect evaluation.
#[must_use]
pub fn indirect_diffuse_radiance(
    surface: &ThinTranslucentSurface,
    ao: f32,
    ess: Vec3,
    near_irradiance: Vec3,
    far_irradiance: Vec3,
) -> Vec3 {
    let t = surface.transmission.clamp(0.0, 1.0);
    let base_v = Vec3::from(surface.base);
    let tc = Vec3::from(surface.transmission_colour);
    let scale = ao * (1.0 - surface.metalness) * base_v * (Vec3::ONE - ess) / PI;
    let near = (1.0 - t) * scale * near_irradiance;
    let far = if t > 0.0 {
        t * tc * scale * far_irradiance
    } else {
        Vec3::ZERO
    };
    near + far
}

const DIRECT_BRDF_TRANSLUCENT_WGSL: &str = "\
const TRANSLUCENT_SUN_OFFSET_M: f32 = 0.02;
fn direct_brdf_translucent(base: vec3<f32>, metalness: f32, roughness: f32, n: vec3<f32>,
                           l: vec3<f32>, v: vec3<f32>, irradiance: vec3<f32>, h: vec3<f32>,
                           fresnel_power: f32, transmission: vec4<f32>) -> vec3<f32> {
    let co = clamp(dot(n, v), 0.0, 1.0);
    if co <= 0.0 { return vec3(0.0); }
    let t = clamp(transmission.w, 0.0, 1.0);
    let ci = dot(n, l);
    if ci > 0.0 {
        let ch = clamp(dot(n, h), 0.0, 1.0);
        let alpha = ggx_alpha(roughness);
        let a2 = alpha * alpha;
        let d_base = (1.0 - ch * ch) + ch * ch * a2;
        let d = a2 / (3.14159265359 * d_base * d_base);
        let f0 = mix(vec3(0.04), base, metalness);
        let fresnel = f0 + (vec3(1.0) - f0) * fresnel_power;
        let cosine_scale = max(ci, co);
        let ci_scaled = ci / cosine_scale;
        let co_scaled = co / cosine_scale;
        let smith_denominator = 2.0 * (ci_scaled * sqrt(a2 + (1.0 - a2) * co * co) + co_scaled * sqrt(a2 + (1.0 - a2) * ci * ci));
        let specular_cosine = d * fresnel * ci_scaled / smith_denominator;
        let diffuse = (1.0 - t) * (1.0 - metalness) * (vec3(1.0) - fresnel) * base / 3.14159265359;
        return (diffuse * ci + specular_cosine) * irradiance;
    }
    let ci_far = -ci;
    if t <= 0.0 || ci_far <= 0.0 { return vec3(0.0); }
    let f0 = mix(vec3(0.04), base, metalness);
    let fresnel_far = f0 + (vec3(1.0) - f0) * pow(clamp(1.0 - ci_far, 0.0, 1.0), 5.0);
    return t * (1.0 - metalness) * (vec3(1.0) - fresnel_far) * transmission.rgb * base / 3.14159265359 * ci_far * irradiance;
}
";

fn splice_all(source: &str, needle: &str, replacement: &str) -> String {
    let parts: Vec<&str> = source.split(needle).collect();
    parts.join(replacement)
}

fn splice_once(source: &str, needle: &str, replacement: &str, label: &str) -> String {
    let (head, tail) = source
        .split_once(needle)
        .unwrap_or_else(|| panic!("translucent composition requires {label}"));
    assert!(
        !tail.contains(needle),
        "translucent composition expected exactly one {label}"
    );
    format!("{head}{replacement}{tail}")
}

/// Compose the thin translucent closure into a prepared forward shader source.
///
/// Idempotent: calling this on a shader that already includes the closure returns it
/// unchanged. Preserves the exact signatures of `opaque_radiance`, `indirect_radiance`
/// and `direct_brdf` for external callers (such as water shaders), and composes no text
/// into scenes that do not call this function.
///
/// # Panics
/// Panics if `source` is not a composed scene forward shader containing `local_radiance`,
/// `indirect_radiance`, `opaque_radiance`, an indirect diffuse term and the material Sun block.
#[must_use]
pub fn compose_translucent(mut source: String) -> String {
    if source.contains("fn direct_brdf_translucent(") {
        return source;
    }

    let has_shadows = source.contains("sun_visibility(input,receiver)");
    let has_cloud = source.contains("*cloud_factor(input.world_position)");

    // 1. Insert `direct_brdf_translucent` right before `fn local_radiance(`.
    let local_pos = source
        .find("fn local_radiance(")
        .expect("translucent composition requires local_radiance");
    source.insert_str(local_pos, DIRECT_BRDF_TRANSLUCENT_WGSL);

    // 2. Extend `local_radiance` to accept `transmission: vec4<f32>` and shade both sides
    //    through `direct_brdf_translucent` in the same cluster loop.
    if source.contains("screen_position: vec4<f32>, geometric_normal: vec3<f32>)") {
        source = splice_once(
            &source,
            "screen_position: vec4<f32>, geometric_normal: vec3<f32>)",
            "screen_position: vec4<f32>, geometric_normal: vec3<f32>, transmission: vec4<f32>)",
            "traced local_radiance signature",
        );
        source = splice_once(
            &source,
            "        if dot(n,l) > 0.0 && distance_squared > 1e-12 {\n            if lamp_rays < lamp_shadow_quality.ray_limit {\n                lamp_rays += 1u;\n                if lamp_blocked(world_position, geometric_normal, source.position_radius.xyz) { continue; }",
            "        let lamp_near = dot(n,l) > 0.0;\n        let lamp_far = transmission.w > 0.0 && dot(-n,l) > 0.0;\n        if (lamp_near || lamp_far) && distance_squared > 1e-12 {\n            if lamp_rays < lamp_shadow_quality.ray_limit {\n                lamp_rays += 1u;\n                let lamp_normal = select(-geometric_normal, geometric_normal, lamp_near);\n                if lamp_blocked(world_position, lamp_normal, source.position_radius.xyz) { continue; }",
            "traced lamp shadow branch",
        );
    } else {
        source = splice_once(
            &source,
            "n: vec3<f32>, v: vec3<f32>, world_position: vec3<f32>, screen_position: vec4<f32>)",
            "n: vec3<f32>, v: vec3<f32>, world_position: vec3<f32>, screen_position: vec4<f32>, transmission: vec4<f32>)",
            "local_radiance signature",
        );
    }
    source = splice_once(
        &source,
        "sum += direct_brdf(base,metalness,roughness,n,l,v,irradiance,h,fresnel_power);",
        "sum += direct_brdf_translucent(base,metalness,roughness,n,l,v,irradiance,h,fresnel_power,transmission);",
        "local_radiance direct_brdf call",
    );

    // 3. Keep `indirect_radiance` with its 8 parameters by forwarding to
    //    `indirect_radiance_translucent`, and extend `ambient_indirect` with `transmission`.
    let indirect_sig = "fn indirect_radiance(base: vec3<f32>, metalness: f32, roughness: f32,\n                     n: vec3<f32>, v: vec3<f32>, ao: f32,\n                     world_position: vec3<f32>, pixel_position: vec4<f32>) -> vec3<f32> {";
    let indirect_wrapped = "fn indirect_radiance(base: vec3<f32>, metalness: f32, roughness: f32,\n                     n: vec3<f32>, v: vec3<f32>, ao: f32,\n                     world_position: vec3<f32>, pixel_position: vec4<f32>) -> vec3<f32> {\n    return indirect_radiance_translucent(base,metalness,roughness,n,v,ao,world_position,pixel_position,vec4(1.0,1.0,1.0,0.0));\n}\nfn indirect_radiance_translucent(base: vec3<f32>, metalness: f32, roughness: f32,\n                     n: vec3<f32>, v: vec3<f32>, ao: f32,\n                     world_position: vec3<f32>, pixel_position: vec4<f32>, transmission: vec4<f32>) -> vec3<f32> {";
    source = splice_once(&source, indirect_sig, indirect_wrapped, "indirect_radiance");

    let ambient_sig = "fn ambient_indirect(base: vec3<f32>, metalness: f32, roughness: f32,\n                     n: vec3<f32>, v: vec3<f32>, ao: f32,\n                     world_position: vec3<f32>, pixel_position: vec4<f32>, traced: f32) -> AmbientResponse {";
    if source.contains(ambient_sig) {
        source = splice_once(
            &source,
            ambient_sig,
            "fn ambient_indirect(base: vec3<f32>, metalness: f32, roughness: f32,\n                     n: vec3<f32>, v: vec3<f32>, ao: f32,\n                     world_position: vec3<f32>, pixel_position: vec4<f32>, traced: f32, transmission: vec4<f32>) -> AmbientResponse {",
            "ambient_indirect signature",
        );
        source = splice_all(
            &source,
            "let unoccluded = indirect_radiance(base,metalness,roughness,n,v,ao,world_position,pixel_position);",
            "let unoccluded = indirect_radiance_translucent(base,metalness,roughness,n,v,ao,world_position,pixel_position,transmission);",
        );
    }

    // 4. Update the diffuse term in every environment evaluation (clear, overlay, probes, plain)
    //    so near-side diffuse scales by (1 - t) and far-side reads `ambient_irradiance(-n, ...)`.
    let env_plain = "return ao*(1.0-metalness)*base*ambient_irradiance(n,world_position,pixel_position)/3.14159265359;";
    let env_plain_rep = "let translucent_t=clamp(transmission.w,0.0,1.0);\n    var diffuse=(1.0-translucent_t)*ao*(1.0-metalness)*base*ambient_irradiance(n,world_position,pixel_position)/3.14159265359;\n    if translucent_t>0.0 {\n        diffuse+=translucent_t*transmission.rgb*ao*(1.0-metalness)*base*ambient_irradiance(-n,world_position,pixel_position)/3.14159265359;\n    }\n    return diffuse;";
    let env_std = "    let diffuse=ao*(1.0-metalness)*base*(vec3(1.0)-ess)*ambient_irradiance(n,world_position,pixel_position)/3.14159265359;";
    let env_std_rep = "    let translucent_t=clamp(transmission.w,0.0,1.0);\n    var diffuse=(1.0-translucent_t)*ao*(1.0-metalness)*base*(vec3(1.0)-ess)*ambient_irradiance(n,world_position,pixel_position)/3.14159265359;\n    if translucent_t>0.0 {\n        diffuse+=translucent_t*transmission.rgb*ao*(1.0-metalness)*base*(vec3(1.0)-ess)*ambient_irradiance(-n,world_position,pixel_position)/3.14159265359;\n    }";
    let env_probes =
        "    let diffuse=ao*(1.0-metalness)*base*(vec3(1.0)-ess)*far_field_probe/3.14159265359;";
    let env_probes_rep = "    let translucent_t=clamp(transmission.w,0.0,1.0);\n    var diffuse=(1.0-translucent_t)*ao*(1.0-metalness)*base*(vec3(1.0)-ess)*far_field_probe/3.14159265359;\n    if translucent_t>0.0 {\n        diffuse+=translucent_t*transmission.rgb*ao*(1.0-metalness)*base*(vec3(1.0)-ess)*ambient_irradiance(-n,world_position,pixel_position)/3.14159265359;\n    }";
    let mut env_replaced = 0usize;
    if source.contains(env_plain) {
        env_replaced += source.matches(env_plain).count();
        source = splice_all(&source, env_plain, env_plain_rep);
    }
    if source.contains(env_std) {
        env_replaced += source.matches(env_std).count();
        source = splice_all(&source, env_std, env_std_rep);
    }
    if source.contains(env_probes) {
        env_replaced += source.matches(env_probes).count();
        source = splice_all(&source, env_probes, env_probes_rep);
    }
    assert!(
        env_replaced > 0,
        "translucent composition found no indirect diffuse term"
    );

    // 5. Keep `opaque_radiance` with its 10 parameters by delegating to
    //    `opaque_radiance_translucent`.
    let opaque_sig = "fn opaque_radiance(input: VertexOutput, surface_base: vec3<f32>, metalness: f32, roughness: f32,\n                   n: vec3<f32>, v: vec3<f32>, surface_ao: f32, sun: vec3<f32>,\n                   emission: vec3<f32>, submerged: bool) -> vec4<f32> {";
    let opaque_wrapped = "fn opaque_radiance(input: VertexOutput, surface_base: vec3<f32>, metalness: f32, roughness: f32,\n                   n: vec3<f32>, v: vec3<f32>, surface_ao: f32, sun: vec3<f32>,\n                   emission: vec3<f32>, submerged: bool) -> vec4<f32> {\n    return opaque_radiance_translucent(input, surface_base, metalness, roughness, n, v, surface_ao, sun, emission, submerged, vec4(1.0, 1.0, 1.0, 0.0));\n}\nfn opaque_radiance_translucent(input: VertexOutput, surface_base: vec3<f32>, metalness: f32, roughness: f32,\n                   n: vec3<f32>, v: vec3<f32>, surface_ao: f32, sun: vec3<f32>,\n                   emission: vec3<f32>, submerged: bool, transmission: vec4<f32>) -> vec4<f32> {";
    source = splice_once(&source, opaque_sig, opaque_wrapped, "opaque_radiance");

    // Update calls inside `opaque_radiance_translucent`.
    source = splice_all(
        &source,
        "let indirect = indirect_radiance(surface_base,metalness,roughness,n,v,surface_ao,input.world_position,input.position)",
        "let indirect = indirect_radiance_translucent(surface_base,metalness,roughness,n,v,surface_ao,input.world_position,input.position,transmission)",
    );
    source = splice_all(
        &source,
        "let response = ambient_indirect(surface_base,metalness,roughness,n,v,surface_ao,input.world_position,input.position,contact);",
        "let response = ambient_indirect(surface_base,metalness,roughness,n,v,surface_ao,input.world_position,input.position,contact,transmission);",
    );
    source = splice_all(
        &source,
        " + screen_bounce_light(input, surface_base, metalness, surface_ao)",
        " + (1.0 - clamp(transmission.w, 0.0, 1.0)) * screen_bounce_light(input, surface_base, metalness, surface_ao)",
    );

    if source.contains(
        "local_radiance(surface_base,metalness,roughness,n,v,input.world_position,input.position,normalize(input.normal))",
    ) {
        source = splice_once(
            &source,
            "local_radiance(surface_base,metalness,roughness,n,v,input.world_position,input.position,normalize(input.normal))",
            "local_radiance(surface_base,metalness,roughness,n,v,input.world_position,input.position,normalize(input.normal),transmission)",
            "traced local_radiance call",
        );
    } else {
        source = splice_once(
            &source,
            "local_radiance(surface_base,metalness,roughness,n,v,input.world_position,input.position)",
            "local_radiance(surface_base,metalness,roughness,n,v,input.world_position,input.position,transmission)",
            "local_radiance call",
        );
    }

    // 6. Update `material_lighting.wgsl`'s Sun evaluation and call `opaque_radiance_translucent`.
    let sun_irradiance_expr = if has_cloud {
        "sun_irradiance(input.world_position)*sun_factor*cloud_factor(input.world_position)"
    } else {
        "sun_irradiance(input.world_position)*sun_factor"
    };
    let old_sun_block = format!(
        "    let sun = direct_brdf(surface_base,metalness,roughness,n,\n            light.direction_to_light.xyz,v,{sun_irradiance_expr},h,fresnel_power);\n    return opaque_radiance(input, surface_base, metalness, roughness, n, v, surface_ao,\n        sun, material.emissive_cutoff.rgb*emissive.rgb, submerged);"
    );
    let far_vis = if has_shadows {
        "        if shadowed && !submerged {\n            let far_receiver = ShadowReceiver(\n                receiver.position + light.direction_to_light.xyz * TRANSLUCENT_SUN_OFFSET_M,\n                receiver.dx,\n                receiver.dy,\n                -n,\n            );\n            effective_sun_factor = sun_visibility(input, far_receiver);\n        }\n"
    } else {
        ""
    };
    let effective_irr = if has_cloud {
        "sun_irradiance(input.world_position)*effective_sun_factor*cloud_factor(input.world_position)"
    } else {
        "sun_irradiance(input.world_position)*effective_sun_factor"
    };
    let new_sun_block = format!(
        "    let surface_transmission = material.transmission;\n    var effective_sun_factor = sun_factor;\n    if surface_transmission.w > 0.0 && dot(-n, light.direction_to_light.xyz) > 0.0 {{\n{far_vis}    }}\n    let sun = direct_brdf_translucent(surface_base,metalness,roughness,n,\n            light.direction_to_light.xyz,v,{effective_irr},h,fresnel_power,surface_transmission);\n    return opaque_radiance_translucent(input, surface_base, metalness, roughness, n, v, surface_ao,\n        sun, material.emissive_cutoff.rgb*emissive.rgb, submerged, surface_transmission);"
    );
    splice_once(
        &source,
        &old_sun_block,
        &new_sun_block,
        "material_lighting Sun block",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numerically integrate the hemispherical-directional reflectance (near side) plus
    /// transmittance (far side) for light arriving from `to_light` (unit incident flux).
    /// Returns `(total_returned, diffuse_plus_transmitted)`.
    fn returned_energy(surface: &ThinTranslucentSurface, theta_i: f32) -> (Vec3, Vec3) {
        let n = Vec3::Y;
        let to_light_near = Vec3::new(theta_i.sin(), theta_i.cos(), 0.0).normalize();
        // Same light arriving from the far side when observed from `+n`:
        let to_light_far = Vec3::new(theta_i.sin(), -theta_i.cos(), 0.0).normalize();
        // Incident irradiance E such that incident flux per unit area E * cos(theta_i) = 1.
        let irradiance = Vec3::splat(1.0 / theta_i.cos());

        let n_theta = 48_usize;
        let n_phi = 32_usize;
        let d_theta = (0.5 * PI) / (n_theta as f32);
        let d_phi = (2.0 * PI) / (n_phi as f32);

        let mut near_sum = Vec3::ZERO;
        let mut far_sum = Vec3::ZERO;
        let mut near_diffuse_sum = Vec3::ZERO;
        let specular_only = ThinTranslucentSurface {
            base: [0.0; 3],
            ..*surface
        };
        for it in 0..n_theta {
            let theta_o = (it as f32 + 0.5) * d_theta;
            let cos_o = theta_o.cos();
            let sin_o = theta_o.sin();
            let solid = sin_o * d_theta * d_phi;
            for ip in 0..n_phi {
                let phi = (ip as f32 + 0.5) * d_phi;
                let to_view = Vec3::new(sin_o * phi.cos(), cos_o, sin_o * phi.sin());
                // Outgoing flux per unit area: L_o * cos_o * d_omega
                let near = direct_radiance(surface, n, to_light_near, to_view, irradiance);
                let spec = direct_radiance(&specular_only, n, to_light_near, to_view, irradiance);
                near_sum += near * (cos_o * solid);
                near_diffuse_sum += (near - spec).max(Vec3::ZERO) * (cos_o * solid);
                far_sum += direct_radiance(surface, n, to_light_far, to_view, irradiance)
                    * (cos_o * solid);
            }
        }
        (near_sum + far_sum, near_diffuse_sum + far_sum)
    }

    #[test]
    fn translucent_closure_conserves_light_over_parameter_sweep() {
        let transmissions = [0.0, 0.25, 0.5, 0.75, 1.0];
        let colours = [[1.0, 1.0, 1.0], [0.45, 0.9, 0.2], [0.95, 0.35, 0.15]];
        let roughnesses = [0.05, 0.25, 0.5, 0.85, 1.0];
        let metalnesses = [0.0, 0.5, 1.0];
        let angles_deg = [5.0_f32, 25.0, 45.0, 65.0, 82.0];

        for &roughness in &roughnesses {
            for &metalness in &metalnesses {
                let first_closure = ThinTranslucentSurface {
                    base: [1.0, 1.0, 1.0],
                    metalness,
                    roughness,
                    transmission: 0.0,
                    transmission_colour: [1.0, 1.0, 1.0],
                };
                for &deg in &angles_deg {
                    let (first_total, _) = returned_energy(&first_closure, deg.to_radians());
                    for &transmission in &transmissions {
                        for &transmission_colour in &colours {
                            let surface = ThinTranslucentSurface {
                                base: [1.0, 1.0, 1.0],
                                metalness,
                                roughness,
                                transmission,
                                transmission_colour,
                            };
                            let (total, diffuse_both_sides) =
                                returned_energy(&surface, deg.to_radians());
                            for c in 0..3 {
                                // Diffuse reflectance + diffuse transmittance never exceeds 1.
                                assert!(
                                    diffuse_both_sides[c] >= 0.0
                                        && diffuse_both_sides[c] <= 1.0 + 1e-3,
                                    "diffuse conservation violated: t={transmission}, tc={transmission_colour:?}, \
                                     r={roughness}, m={metalness}, deg={deg}, diffuse={diffuse_both_sides:?}"
                                );
                                // Adding transmission never exceeds the first closure's energy.
                                assert!(
                                    total[c] >= 0.0 && total[c] <= first_total[c] + 1e-3,
                                    "total exceeded first closure: t={transmission}, tc={transmission_colour:?}, \
                                     r={roughness}, m={metalness}, deg={deg}, total={total:?}, first={first_total:?}"
                                );
                                // Pure transmission + specular conserves light <= 1.
                                if (transmission - 1.0).abs() < 1e-6 {
                                    assert!(
                                        total[c] <= 1.0 + 2e-2,
                                        "pure transmission conservation violated: tc={transmission_colour:?}, \
                                         r={roughness}, m={metalness}, deg={deg}, total={total:?}"
                                    );
                                }
                            }
                        }
                    }
                }
                // White furnace indirect conservation: E_near = E_far = pi, L_env = 1.
                for &transmission in &transmissions {
                    for &transmission_colour in &colours {
                        let surface = ThinTranslucentSurface {
                            base: [1.0, 1.0, 1.0],
                            metalness,
                            roughness,
                            transmission,
                            transmission_colour,
                        };
                        for ess_val in [0.04_f32, 0.25, 0.6, 0.95] {
                            let ess = Vec3::splat(ess_val);
                            let diffuse = indirect_diffuse_radiance(
                                &surface,
                                1.0,
                                ess,
                                Vec3::splat(PI),
                                Vec3::splat(PI),
                            );
                            let total = diffuse + ess;
                            for c in 0..3 {
                                assert!(
                                    total[c] >= 0.0 && total[c] <= 1.0 + 1e-6,
                                    "indirect conservation violated: t={transmission}, tc={transmission_colour:?}, \
                                     m={metalness}, ess={ess_val}, total={total:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn translucent_closure_reduces_to_metallic_roughness_at_zero_transmission() {
        let n = Vec3::Y;
        let bases = [[0.8, 0.2, 0.1], [0.3, 0.7, 0.25], [1.0, 1.0, 1.0]];
        let roughnesses = [0.05, 0.4, 0.95];
        let metalnesses = [0.0, 0.4, 1.0];
        let views = [
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.5, 0.8, 0.3).normalize(),
            Vec3::new(-0.7, 0.2, 0.6).normalize(),
        ];
        let lights = [
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.4, 0.7, -0.5).normalize(),
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::new(-0.3, -0.8, 0.4).normalize(),
        ];
        let irr = Vec3::new(12.0, 10.5, 8.2);

        for &base in &bases {
            for &roughness in &roughnesses {
                for &metalness in &metalnesses {
                    let surface = ThinTranslucentSurface {
                        base,
                        metalness,
                        roughness,
                        transmission: 0.0,
                        transmission_colour: [0.6, 0.9, 0.3],
                    };
                    for &v in &views {
                        for &l in &lights {
                            let first =
                                metallic_roughness_direct(base, metalness, roughness, n, l, v, irr);
                            let second = direct_radiance(&surface, n, l, v, irr);
                            assert!(
                                (first - second).abs().max_element() <= 1e-6,
                                "zero transmission diverged: first={first:?}, second={second:?}"
                            );
                        }
                    }
                    let ess = Vec3::new(0.1, 0.12, 0.15);
                    let near_irr = Vec3::new(5.0, 6.0, 7.0);
                    let far_irr = Vec3::new(15.0, 12.0, 9.0);
                    let expected =
                        0.8 * (1.0 - metalness) * Vec3::from(base) * (Vec3::ONE - ess) * near_irr
                            / PI;
                    let actual = indirect_diffuse_radiance(&surface, 0.8, ess, near_irr, far_irr);
                    assert!((expected - actual).abs().max_element() <= 1e-6);
                }
            }
        }
    }

    #[test]
    fn translucent_closure_far_side_scales_with_transmission_and_colour() {
        let n = Vec3::Y;
        let v = Vec3::new(0.2, 0.95, 0.1).normalize();
        let l = Vec3::new(-0.3, -0.9, 0.2).normalize();
        let irr = Vec3::new(10.0, 9.0, 8.0);
        let base = [0.4, 0.8, 0.25];
        let tc = [0.9, 0.7, 0.3];

        let unit = ThinTranslucentSurface {
            base: [1.0; 3],
            metalness: 0.0,
            roughness: 0.6,
            transmission: 1.0,
            transmission_colour: [1.0; 3],
        };
        let unit_direct = direct_radiance(&unit, n, l, v, irr);
        assert!(unit_direct.min_element() > 0.0);

        for t in [0.1_f32, 0.25, 0.5, 0.85, 1.0] {
            let s = ThinTranslucentSurface {
                base,
                metalness: 0.0,
                roughness: 0.6,
                transmission: t,
                transmission_colour: tc,
            };
            let direct = direct_radiance(&s, n, l, v, irr);
            let expected = unit_direct * t * Vec3::from(tc) * Vec3::from(base);
            assert!(
                (direct - expected).abs().max_element() <= 1e-5,
                "direct far side mismatch at t={t}: got {direct:?}, expected {expected:?}"
            );

            let far_irr = Vec3::new(4.0, 5.0, 6.0);
            let ess = Vec3::splat(0.08);
            let indirect = indirect_diffuse_radiance(&s, 1.0, ess, Vec3::ZERO, far_irr);
            let expected_ind =
                t * Vec3::from(tc) * Vec3::from(base) * (Vec3::ONE - ess) * far_irr / PI;
            assert!(
                (indirect - expected_ind).abs().max_element() <= 1e-6,
                "indirect far side mismatch at t={t}: got {indirect:?}, expected {expected_ind:?}"
            );
        }
    }

    #[test]
    fn translucent_closure_wgsl_composes_and_validates_across_variants() {
        use crate::atmosphere::overlay::Lighting;
        use crate::capabilities::{AmbientOcclusionMethod, SunShadowMethod};
        use crate::shaders::{AtmosphereVariant, CloudVariant, SceneVariant};
        use crate::synthetic::scene_source::{MappedSunFilter, SunShadows, main_source};

        let cases = [
            (
                AtmosphereVariant::Absent,
                Lighting::Clear,
                SunShadows::Disabled,
                None,
                false,
                false,
                false,
            ),
            (
                AtmosphereVariant::Clear,
                Lighting::Clear,
                SunShadows::Enabled,
                None,
                false,
                false,
                false,
            ),
            (
                AtmosphereVariant::Clear,
                Lighting::Clear,
                SunShadows::Enabled,
                Some(AmbientOcclusionMethod::ScreenSpace),
                true,
                false,
                false,
            ),
            (
                AtmosphereVariant::Clear,
                Lighting::Clear,
                SunShadows::Enabled,
                Some(AmbientOcclusionMethod::ScreenSpace),
                true,
                true,
                false,
            ),
            (
                AtmosphereVariant::Clear,
                Lighting::OverlayAndHaze,
                SunShadows::Enabled,
                Some(AmbientOcclusionMethod::Traced),
                false,
                true,
                true,
            ),
        ];

        for (atmosphere, lighting, shadows, occlusion, bounce, probes, traced_lamps) in cases {
            let base = SceneVariant {
                lighting,
                atmosphere,
                cloud: CloudVariant::Absent,
                charts: crate::atmosphere::overlay::ChartBindings::Uniform,
                wetness: None,
                sun_path: None,
                shadows,
                mapped_sun: MappedSunFilter::WideGather,
                sun: SunShadowMethod::Maps,
                traced_lamps,
                soft_sun: false,
                occlusion,
                bounce,
                probes,
                translucent: false,
                reflections: false,
            };
            let off_source = main_source(base);
            assert!(
                !off_source.contains("direct_brdf_translucent"),
                "translucent=false must compose no closure text"
            );

            let on_source = main_source(SceneVariant {
                translucent: true,
                ..base
            });
            assert!(on_source.contains("fn direct_brdf_translucent("));
            assert_eq!(
                compose_translucent(on_source.clone()),
                on_source,
                "compose_translucent must be idempotent"
            );
            // Preserves external signatures for water shaders.
            assert!(on_source.contains(
                "fn opaque_radiance(input: VertexOutput, surface_base: vec3<f32>, metalness: f32, roughness: f32,"
            ));
            assert!(
                on_source.contains(
                    "fn indirect_radiance(base: vec3<f32>, metalness: f32, roughness: f32,"
                )
            );

            let module = wgpu::naga::front::wgsl::parse_str(&on_source)
                .unwrap_or_else(|err| panic!("parse failed: {}", err.emit_to_string(&on_source)));
            wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|err| panic!("validation failed: {err:?}"));
        }
    }
}
