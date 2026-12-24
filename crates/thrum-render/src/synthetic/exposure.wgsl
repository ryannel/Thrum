// Flat horizontal incident meter: C=250 lux at ISO100. Camera normalization
// e=2^-EV100/1.2 follows Filament's physically based camera convention.
@group(0) @binding(0) var<uniform> policy: Policy;
@group(0) @binding(1) var<uniform> directional: DirectionalLight;
@group(0) @binding(4) var<uniform> environment_light: EnvironmentLight;
@group(0) @binding(2) var<uniform> serials: Serials;
// The light the picture itself shows (synthetic/camera_eye.wgsl), or zero with no eye. This writes
// the light that the reading is held against.
@group(0) @binding(6) var<storage,read_write> eye: Eye;
@group(0) @binding(3) var<storage,read_write> result: ExposureSample;
const FLOOR: u32 = 1u;
const CLAMP: u32 = 2u;
const NOT_METERED: u32 = 4u;
const INVALID: u32 = 8u;
// Informational SH risk on fixed normal probes; not a pixel-clamp count.
const SKY_SH_NEGATIVE_PROBE: u32 = 16u;
fn finite(value: f32) -> bool {
    return (bitcast<u32>(value) & 0x7f800000u) != 0x7f800000u;
}
fn valid_rgb(value: vec3<f32>) -> bool {
    return all(value >= vec3(0.0)) && finite(value.x) && finite(value.y) && finite(value.z);
}
@compute @workgroup_size(1)
fn resolve() {
    let parameters = policy.inverse_compensation_min_max;
    var inverse = parameters.x; // Fixed mode preserves the CPU reciprocal bits.
    var ev = log2(inverse / CAMERA_EXPOSURE_NORMALIZATION);
    var lux = 0.0;
    var flags = NOT_METERED;
    var storage_scale = abs(policy.pre_exposure);
    let meter = policy.mode & (EXPOSURE_FACES_SUN - 1u);
    if meter == EXPOSURE_INCIDENT || meter == EXPOSURE_LOW_LIGHT {
        flags = INVALID | NOT_METERED;
        if policy.atmosphere != 0u && finite(directional.direction_to_light.y)
            && valid_rgb(directional.irradiance.rgb) && valid_rgb(environment_light.horizontal_irradiance.rgb) {
            // The share of the Sun that the metered surface catches.
            var caught = max(directional.direction_to_light.y, 0.0);
            if (policy.mode & EXPOSURE_FACES_SUN) != 0u && directional.direction_to_light.y < 0.5 {
                // Flat ground catches little of a low Sun that walls and faces catch whole.
                // Metering half of it keeps those within a stop of the ground meter.
                caught = 0.5;
            }
            var incident = environment_light.horizontal_irradiance.rgb + directional.irradiance.rgb * caught * incident_sun_factor();
            if any(policy.medium_factor != vec3(1.0)) {
                incident *= policy.medium_factor;
            }
            let measured = dot(incident, REC709_LUMA);
            if finite(measured) && measured >= 0.0 {
                lux = measured;
                eye.ground_lux = measured;
                eye.covered = 0.0;
                let levels = camera_ev(seen_light(eye), parameters.y, meter == EXPOSURE_LOW_LIGHT);
                let storage_ev = clamp(levels.x, parameters.z, parameters.w);
                let storage_inverse = CAMERA_EXPOSURE_NORMALIZATION * exp2(storage_ev);
                storage_scale = clamp(0.25 / storage_inverse, policy.meter_storage_floor, 64.0);
                let raw_ev = levels.y;
