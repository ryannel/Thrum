struct Params {
    integers: vec4<u32>,
    rows: vec4<u32>,
    generation: vec4<u32>,
    regions: vec4<u32>,
    lattice_time: vec4<u32>,
    grid: vec4<f32>,
    deck: vec4<f32>,
    material: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var columns: texture_storage_2d_array<rgba32float,write>;
@group(0) @binding(2) var optical: texture_storage_2d_array<rgba32float,write>;
@group(0) @binding(3) var identities: texture_storage_2d_array<rgba32uint,write>;
@group(0) @binding(4) var<storage,read> axes: array<vec2<u32>>;
@group(0) @binding(5) var<storage,read> geometry: array<vec4<u32>>;

struct ColumnPayload {
    column: vec4<u32>,
    depth: vec4<u32>,
    bounds: vec4<u32>,
    material: vec4<u32>,
    identity: vec4<u32>,
};

fn hash(i: u32, j: u32, g: u32, stream: u32) -> u32 {
    var x = i * 0x9e3779b1u + j * 0x85ebca77u + g * 0xc2b2ae3du +
        (stream + 131u * p.integers.w) * 0x27d4eb2fu;
    x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
    x = (x ^ (x >> 12u)) * 0x297a2d39u;
    return x ^ (x >> 15u);
}

fn unit_smooth(value: f32) -> f32 {
    let v = clamp(value, 0.0, 1.0);
    return v * v * (3.0 - 2.0 * v);
}

fn noise(index: vec3<u32>, fraction: vec3<f32>, stream: u32) -> f32 {
    let f = vec3(unit_smooth(fraction.x), unit_smooth(fraction.y), unit_smooth(fraction.z));
    var sum = 0.0;
    for (var x = 0u; x <= 1u; x++) {
        for (var y = 0u; y <= 1u; y++) {
            for (var z = 0u; z <= 1u; z++) {
                let w = mix(1.0 - f, f, vec3<f32>(vec3(x, y, z)));
                let random = f32(hash(index.x + x, index.y + y, index.z + z, stream)) / 4294967296.0;
                sum += w.x * w.y * w.z * random;
            }
        }
    }
    return sum;
}

// The integer lattice is kept separate from the local fraction even after a
// long drift, including for the broader deck noise.
fn deck_at(site: vec2<u32>, fraction: vec2<f32>) -> vec2<f32> {
    if p.deck.y == 0.0 || p.grid.w == 0.0 { return vec2(0.0); }
    let quarter_site = bitcast<vec2<u32>>(bitcast<vec2<i32>>(site) >> vec2(2u));
    let quarter_fraction = (vec2<f32>(site & vec2(3u)) + fraction) * 0.25;
    let n = noise(vec3(quarter_site, p.lattice_time.y),
                  vec3(quarter_fraction, bitcast<f32>(p.lattice_time.w)), 20u);
    let filling = unit_smooth((p.grid.w - 0.45) / 0.55);
    let gaps = 6.2 * p.deck.y * p.deck.y * p.deck.y * filling * (1.0 - filling);
    var opening = n;
    if gaps > 0.0 {
        opening += gaps * (noise(vec3(site, p.lattice_time.x),
                                 vec3(fraction, bitcast<f32>(p.lattice_time.z)), 21u) - 0.5);
    }
    // Keep the regional opening in the committed column, so the view, Sun
    // and headless readers see the same broad gaps in intermediate weather.
    let broken = select(0.0, 4.0 * p.deck.y * (1.0 - p.deck.y), HEAPED_PLUMES);
    let threshold = 1.0 - 1.3 * filling + PLUME_DECK_OPENING * broken;
    let coverage = p.deck.y * (1.0 - PLUME_DECK_RETREAT * broken)
        * unit_smooth((opening - threshold) / 0.2);
    return vec2(p.deck.z * pow(coverage, 0.7) * (0.6 + 0.4 * n), coverage);
}

// Two Gauss points integrate the cubic on either deck fade exactly.
fn fade_integral(lo: f32, hi: f32, depth: f32) -> f32 {
    if hi <= lo { return 0.0; }
    let middle = 0.5 * (lo + hi);
    let offset = (hi - lo) * 0.28867513459;
    return (0.5 * (hi - lo)) *
        (unit_smooth((middle - offset) / depth) + unit_smooth((middle + offset) / depth));
}

fn deck_integral(bottom: f32, top: f32, depth: f32) -> f32 {
    let rise = depth * p.material.x;
    let fall = depth * p.material.y;
    let shoulder = depth - fall;
    return fade_integral(max(bottom, 0.0), min(top, rise), rise) +
        max(min(top, shoulder) - max(bottom, rise), 0.0) +
        fade_integral(max(depth - top, 0.0), min(depth - bottom, fall), fall);
}

fn excess(bottom: f32, top: f32, profile: f32, deck: vec2<f32>) -> f32 {
    let area = profile * (top - bottom);
    if deck.y == 0.0 || bottom >= deck.x || top <= 0.0 { return area; }
    if profile < deck.y {
        let inverse = 0.5 - sin(asin(1.0 - 2.0 * profile / deck.y) / 3.0);
        let lo = max(bottom, deck.x * p.material.x * inverse);
        let hi = min(top, deck.x * (1.0 - p.material.y * inverse));
        if hi > lo {
            return max(0.0, profile * (lo - bottom) -
                deck.y * deck_integral(bottom, lo, deck.x)) +
                max(0.0, profile * (top - hi) - deck.y * deck_integral(hi, top, deck.x));
        }
    }
    return max(0.0, area - deck.y * deck_integral(bottom, top, deck.x));
}

struct Chord {
    range: vec2<f32>,
    peak: f32,
    centre: f32,
    horizontal: f32,
    radius: f32,
    strength: f32,
    age: f32,
};

fn chord_at(column: vec2<f32>, lane: u32, indices: u32) -> Chord {
    let index = geometry[indices + lane / 4u][lane % 4u];
    let transform = geometry[index];
    let attributes = geometry[index + 1u];
    let sphere = bitcast<vec4<f32>>(transform);
    let source = bitcast<vec2<f32>>(attributes.xy);
    let whole = vec2<i32>(floor(column)) - bitcast<vec2<i32>>(transform.xz);
    let fraction = vec2<i32>(round(fract(column) * 65536.0)) - vec2<i32>(attributes.zw);
    var delta = vec2<f32>(whole) + vec2<f32>(fraction) / 65536.0;
    if all(abs(whole) < vec2(32767)) {
        delta = vec2<f32>(whole * 65536 + fraction) / 65536.0;
    }
    let horizontal = dot(delta, delta);
    let squared = sphere.w * sphere.w - horizontal;
    if squared <= 0.0 { return Chord(vec2(0.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0); }
    let centre = sphere.y;
    let half = sqrt(squared);
    let range = vec2(max(centre - half, 0.0), centre + half);
    let radial = squared / (sphere.w + sqrt(horizontal));
    var peak = centre;
    if radial > centre {
        peak = (half - centre) * (half + centre) / (2.0 * (sphere.w - centre));
    }
    return Chord(range, peak, centre, horizontal, sphere.w, source.x, source.y);
}

fn chord_profile(chord: Chord, height: f32) -> f32 {
    let dy = height - chord.centre;
    let distance = chord.horizontal + dy * dy;
    let radial = (chord.radius * chord.radius - distance) / (chord.radius + sqrt(distance));
    return chord.strength * clamp(min(radial, height) / p.grid.z, 0.0, 1.0);
}

fn endpoint(chord: Chord, band: f32) -> f32 {
    return fma(chord.range.y - chord.range.x, band / 32.0, chord.range.x);
}

const CHORD_CACHE: u32 = 24u;
const BANDS: u32 = 32u;
const NO_EVENT: f32 = 3.402823e38;

struct Event {
    end: f32,
    profile: f32,
    next_band: u32,
    lane: u32,
};

fn chord_band(chord: Chord, height: f32, start: u32) -> Event {
    if height < chord.range.x { return Event(chord.range.x, 0.0, 0u, 0u); }
    // Find the first endpoint strictly above height. Scanning from the
    // cached index keeps coincident endpoints in order without rounding a
    // reconstructed band index from their floating-point heights.
    var band = start;
    for (; band < BANDS; band++) {
        let end = endpoint(chord, f32(band + 1u));
        if end > height {
            let first = endpoint(chord, f32(band));
            let profile = chord_profile(chord, clamp(chord.peak, first, end));
            return Event(end, profile, band + 1u, 0u);
        }
    }
    return Event(NO_EVENT, 0.0, BANDS, 0u);
}

fn uncached_band(chord: Chord, height: f32) -> Event {
    if height < chord.range.x { return Event(chord.range.x, 0.0, 0u, 0u); }
    var lo = 0u;
    var hi = BANDS;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        if endpoint(chord, f32(mid + 1u)) <= height {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return chord_band(chord, height, lo);
}

fn firm(profile: f32) -> f32 {
    let estimate = exp2(0.6 * log2(profile));
    if profile < 1e-10 { return estimate; }
    // Refine the portable f32 approximation against f^5 = profile^3.
    let square = estimate * estimate;
    let cubed = profile * profile * profile;
    return estimate + 0.2 * (cubed / (square * square) - estimate);
}

// Sweep the same 32 bands per clipped chord as the CPU reference. Overlaps
// contribute the largest upper profile once, then only its excess over deck.
fn heap_at(column: vec2<f32>, range: vec2<u32>, deck: vec2<f32>) -> vec4<f32> {
    var top = 0.0;
    var coverage = 0.0;
    var age = 0.0;
    var height = NO_EVENT;
    var events: array<Event, CHORD_CACHE>;
    var count = 0u;
    var remainder_start = range.y;
    for (var lane = 0u; lane < range.y; lane++) {
        let chord = chord_at(column, lane, range.x);
        if chord.range.y <= chord.range.x { continue; }
        if count < CHORD_CACHE {
            events[count] = Event(chord.range.x, 0.0, 0u, lane);
            count += 1u;
        } else {
            remainder_start = min(remainder_start, lane);
        }
        top = max(top, chord.range.y);
        height = min(height, chord.range.x);
        let profile = chord_profile(chord, chord.peak);
        if profile > coverage {
            coverage = profile;
            age = chord.age;
        }
    }
    var area = 0.0;
    var subtotal = 0.0;
    var terms = 0u;
    while height < top {
        var end = top;
        var profile = 0.0;
        for (var i = 0u; i < count; i++) {
            var event = events[i];
            if event.end <= height {
                let lane = event.lane;
                event = chord_band(chord_at(column, lane, range.x), height, event.next_band);
                event.lane = lane;
                events[i] = event;
            }
            end = min(end, event.end);
            profile = max(profile, event.profile);
        }
        for (var lane = remainder_start; lane < range.y; lane++) {
            let chord = chord_at(column, lane, range.x);
            if chord.range.y <= height || chord.range.y <= chord.range.x { continue; }
            let event = uncached_band(chord, height);
            end = min(end, event.end);
            profile = max(profile, event.profile);
        }
        if profile > 0.0 {
            subtotal += excess(height, end, firm(profile), deck);
            terms += 1u;
            if terms == 16u {
                // Sum short groups first so a tall, densely overlapping
                // column does not round every contribution at full depth.
                area += subtotal;
                subtotal = 0.0;
                terms = 0u;
            }
        }
        height = end;
    }
    return vec4(top, coverage, age, (area + subtotal) * p.material.z);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= p.rows.z || id.y >= p.rows.y { return; }
    let row = (p.rows.x + id.y) % p.rows.z;
    let horizontal = axes[id.x];
    let vertical = axes[p.rows.z + row];
    let site = vec2(horizontal.x, vertical.x);
    let fraction = bitcast<vec2<f32>>(vec2(horizontal.y, vertical.y));
    var generation_mask = 0u;
    for (var di = -1; di <= 1; di++) {
        for (var dj = -1; dj <= 1; dj++) {
            let i = site.x + u32(di);
            let j = site.y + u32(dj);
            if p.generation.x < hash(i, j, 0u, 1u) {
                generation_mask |= 1u << u32((di + 1) * 3 + dj + 1);
            }
        }
    }
    let second = id.y >= p.regions.w;
    let strip_y = id.y - select(0u, p.regions.w, second);
    let offset = select(p.regions.x, p.regions.y, second);
    let column = (vec2<f32>(vec2(id.x, strip_y)) + 0.5) * p.grid.x;
    let deck = deck_at(site, fraction);
    var heap = vec4(0.0);
    if p.regions.z != 0u {
        let bin = vec2<u32>(floor(column / p.grid.y));
        let range = geometry[offset + bin.x + bin.y * p.regions.z].xy;
        if HEAPED_PLUMES {
            heap = plume_heap_at(column, range, deck);
        } else {
            heap = heap_at(column, range, deck);
        }
    }
    let q = vec2<i32>(i32(id.x), i32(row));
    let layer = i32(p.rows.w);
    let deck_tau = deck.x * deck.y * p.material.z * (1.0 - 0.5 * (p.material.x + p.material.y));
    let top = p.deck.x + max(deck.x, heap.x);
    let generation = p.integers.z - u32(p.generation.x < hash(site.x, site.y, 0u, 1u));
    let payload = ColumnPayload(
        bitcast<vec4<u32>>(vec4(p.deck.x, top, max(deck.y, heap.y), p.deck.w)),
        bitcast<vec4<u32>>(vec4(heap.z, deck_tau + heap.w, p.material.xy)),
        bitcast<vec4<u32>>(vec4(deck, p.deck.x + heap.x, heap.w)),
        bitcast<vec4<u32>>(vec4(p.material.z, p.deck.y, 0.0, 0.0)),
        vec4(site, generation, generation_mask),
    );
    if !column_changed(q, payload) { return; }
    textureStore(columns, q, layer, bitcast<vec4<f32>>(payload.column));
    textureStore(optical, q, layer, bitcast<vec4<f32>>(payload.depth));
    textureStore(optical, q, layer + i32(p.generation.y), bitcast<vec4<f32>>(payload.bounds));
    textureStore(optical, q, layer + 2 * i32(p.generation.y), bitcast<vec4<f32>>(payload.material));
    textureStore(identities, q, layer, payload.identity);
}
