// Reads how bright the picture is, so the next picture's exposure can follow it as an eye does.
struct EyeStep {
    // Seconds since the last picture, then whether to take the reading at once.
    seconds: f32,
    snap: f32,
    // Stops by which a sky drawn brighter than it is raises the reading.
    lifted: f32,
    padding: f32,
}
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> exposure: ExposureSample;
@group(0) @binding(2) var<uniform> step_: EyeStep;
// What the eye has settled to, and what the resolve held it against (exposure_light.wgsl).
@group(0) @binding(3) var<storage, read_write> eye: Eye;
@group(0) @binding(4) var<uniform> policy: Policy;

const COLUMNS: u32 = 48u;
const ROWS: u32 = 27u;
const BINS: u32 = 72u;
// Two bins a stop from 2^-16 candela a square metre.
const DARKEST: f32 = -16.0;
const BINS_A_STOP: f32 = 2.0;
// The darkest third says nothing, and a few bright points are lamps and glints.
const LOW: f32 = 0.35;
const HIGH: f32 = 0.95;
// Seconds in which an eye goes most of the way to a brighter and to a darker place.
const TO_BRIGHT: f32 = 0.35;
const TO_DARK: f32 = 1.1;

var<workgroup> bins: array<atomic<u32>, BINS>;

// Each invocation reads a column. The picture's encoding waits for the last of them, so one that read
// them all in turn held up the frame for as long as it took.
@compute @workgroup_size(COLUMNS)
fn meter(@builtin(local_invocation_index) x: u32) {
    let extent = vec2<f32>(textureDimensions(picture));
    for (var y = 0u; y < ROWS; y += 1u) {
        let at = (vec2(f32(x), f32(y)) + 0.5) / vec2(f32(COLUMNS), f32(ROWS));
        let light = textureLoad(picture, vec2<i32>(at * extent), 0).rgb;
        let luminance = dot(max(light, vec3(0.0)), REC709_LUMA) / max(exposure.values.x, 1e-20);
        let stop = log2(clamp(luminance, 1e-6, 1e7));
        atomicAdd(&bins[u32(clamp((stop - DARKEST) * BINS_A_STOP, 0.0, f32(BINS - 1u)))], 1u);
    }
    workgroupBarrier();
    if x == 0u { settle(); }
}

fn settle() {
    let total = f32(COLUMNS * ROWS);
    var before = 0.0;
    var sum = 0.0;
    var weight = 0.0;
    for (var bin = 0u; bin < BINS; bin += 1u) {
        let after = before + f32(atomicLoad(&bins[bin])) / total;
        let share = max(0.0, min(after, HIGH) - max(before, LOW));
        sum += share * (DARKEST + (f32(bin) + 0.5) / BINS_A_STOP);
        weight += share;
        before = after;
    }
    // The light that would give a mid-grey picture this luminance.
    let seen = sum / max(weight, 1e-4) + log2(3.14159265 / 0.18);
    if eye.settled == 0.0 || step_.snap != 0.0 {
        let before = eye;
        eye.seen = seen;
        eye.settled = 1.0;
        eye.lifted = step_.lifted;
        expose_now(before);
        return;
    }
    let change = seen - eye.seen;
    let span = select(TO_DARK, TO_BRIGHT, change > 0.0);
    eye.seen += change * (1.0 - exp(-step_.seconds / span));
    eye.lifted = step_.lifted;
}

// A picture after a cut was exposed before anything was seen. Correct the gain it is shown with, so
// that it does not flash. What a covered sky added to the meter's reading stays.
fn expose_now(before: Eye) {
    let mode = policy.mode & (EXPOSURE_FACES_SUN - 1u);
    if mode != EXPOSURE_INCIDENT && mode != EXPOSURE_LOW_LIGHT { return; }
    let bounds = policy.inverse_compensation_min_max;
    let low_light = mode == EXPOSURE_LOW_LIGHT;
    let metered = camera_ev(seen_light(before), bounds.y, low_light).y;
    let added = exposure.values.z - clamp(metered, bounds.z, bounds.w);
    let seen = camera_ev(seen_light(eye), bounds.y, low_light).y;
    let ev = clamp(seen + added, bounds.z, bounds.w);
    exposure.values.y = CAMERA_EXPOSURE_NORMALIZATION * exp2(ev);
    exposure.values.z = ev;
}
