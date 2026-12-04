// SPDX-License-Identifier: Apache-2.0
// Copyright 2024 The Khronos Group, Inc.
//
// Adapted from PBR_Neutral/pbrNeutral.glsl in KhronosGroup/ToneMapping:
// https://github.com/KhronosGroup/ToneMapping/blob/180b1a7bddec33f73fe41712a2963cc3ad8e5547/PBR_Neutral/pbrNeutral.glsl
// Source SHA-256: 087a1542c8d12d2d0fb89f570057e4e8365cc04eee5bff76c6e365cfa69f3734
// Per-file licence: .reuse/dep5 at the same revision, retrieved 2026-11-06.
// The Apache-2.0 licence is retained in LICENSE-APACHE-2.0.txt beside this file.
//
// Changes: retain only highlight compression/desaturation; remove the material
// shadow/Fresnel offset; translate to WGSL and reciprocal-peak arithmetic to
// avoid exposed RGB overflow. This is not the standard PBR Neutral operator.
// Input: nonnegative finite pre-exposed Rec.709 RGB, A=p*inverse_camera_gain.
// Output: display-linear Rec.709 RGB relative to SDR display white, in [0,headroom].
fn detailed_sdr_peak(q: f32) -> f32 {
    // Keep the 0.76 knee and its unit slope. The reciprocal shoulder approaches
    // 0.90, reserving the last tenth of display-linear white for very high radiance.
    let base = 0.90 - (0.14 * 0.14) * q / (1.0 - 0.62 * q);
    // The top ramp allocates several encoded steps to the range around +17
    // stops. Test q before taking the log so most pixels don't pay for it.
    if q >= exp2(-16.68) {
        return base;
    }
    let stops = -log2(max(q, exp2(-17.22)));
    return base + 0.10 * smoothstep(16.68, 17.22, stops);
}

fn neutral_highlights(stored: vec3<f32>, storage_inverse_gain: f32, headroom: f32, edr: bool) -> vec3<f32> {
    let maximum = max(stored.r, max(stored.g, stored.b));
    if maximum == 0.0 {
        return vec3(0.0);
    }
    // Branch before dividing A by a possibly tiny maximum. On this branch
    // stored/A is bounded by the knee; the shoulder's q is then bounded too.
    if storage_inverse_gain >= maximum / 0.76 {
        return stored / storage_inverse_gain;
    }
    let chromaticity = stored / maximum;
    let q = storage_inverse_gain / maximum;
    // Preserve the SDR operation order through quantization to 8-bit sRGB.
    let peak = 1.0 - (0.24 * 0.24) * q / (1.0 - 0.52 * q);
    let retained_colour = q / (0.15 * (1.0 - peak * q) + q);
    var sdr = mix(vec3(peak), chromaticity * peak, retained_colour);
    if SDR_HIGHLIGHT_DETAIL && headroom < 2.0 {
        // The detailed shoulder is shared by SDR and H=1. Fade only its
        // difference from the legacy base, so H=2 and above retain WP22 exactly.
        let detailed_peak = detailed_sdr_peak(q);
        let detailed = mix(vec3(detailed_peak), chromaticity * detailed_peak, retained_colour);
        sdr = mix(detailed, sdr, smoothstep(1.0, 2.0, headroom));
    }
    if edr && headroom > 1.0 && q < 1.0 {
        // Stops above SDR white, in reciprocal form to avoid exposed RGB overflow.
        // Give ordinary highlights and bright scatter most of the lift within
        // the first few stops. Save the rest for the long roll-off from +5 to +23.
        // Both ramps have zero slope at their own endpoints.
        let stops = -log2(max(q, 1.0 / 8388608.0));
        let progress = 0.60 * smoothstep(0.0, 2.6, stops)
            + 0.40 * smoothstep(5.0, 23.0, stops);
        let lift = (headroom - 1.0) * progress;
        // Carry some colour in the lift itself. At the limit all channels tend
        // to headroom, with no channel turning down on a fixed-colour ramp.
        let colour = 0.85 * (1.0 - progress);
        return sdr + lift * mix(vec3(1.0), chromaticity, colour);
    }
    return sdr;
}
