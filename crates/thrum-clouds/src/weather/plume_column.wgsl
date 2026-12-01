// Sweep the CPU model's upper sum, with 16 subintervals per baked
// vertical segment. The overlapping plumes contribute their maximum once.
const PLUME_BANDS: u32 = 16u;

struct PlumeSegment {
    range: vec2<f32>,
    profile: vec2<f32>,
}

fn plume_segment(source: PlumeColumn, layer: u32, profile: vec2<f32>) -> PlumeSegment {
    let stride = source.bounds.y / f32(PLUME_INTERVALS);
    let start = fma(f32(layer), stride, source.bounds.x);
    let end = fma(f32(layer + 1u), stride, source.bounds.x);
    let bottom = max(0.0, start);
    return PlumeSegment(vec2(bottom, end), vec2(mix(profile.x, profile.y,
        (bottom - start) / stride), profile.y));
}

fn plume_measure(source: PlumeColumn) -> vec2<f32> {
    var top = 0.0;
    var coverage = 0.0;
    var lower = plume_layer(source, 0u);
    for (var layer = 0u; layer < PLUME_INTERVALS; layer++) {
        let upper = plume_layer(source, layer + 1u);
        if max(lower, upper) > 0.0 {
            let segment = plume_segment(source, layer, vec2(lower, upper));
            let lo = segment.range.x;
            let hi = segment.range.y;
            if hi > lo {
                let slope = (segment.profile.y - segment.profile.x) / (hi - lo);
                let crossing = select(hi, clamp(lo + (segment.profile.x - lo / p.grid.z)
                    / (1.0 / p.grid.z - slope), lo, hi), slope < 0.0);
                let peak = min(segment.profile.x + slope * (crossing - lo), crossing / p.grid.z);
                coverage = max(coverage, peak * source.strength);
                top = hi;
            }
        }
        lower = upper;
    }
    return vec2(top, coverage);
}

struct PlumeEvent {
    end: f32,
    profile: f32,
    lane: u32,
    next_band: u32,
    segment: PlumeSegment,
    strength: f32,
}

fn empty_plume_event(lane: u32) -> PlumeEvent {
    return PlumeEvent(0.0, 0.0, lane, 0u, PlumeSegment(vec2(0.0), vec2(0.0)), 0.0);
}

fn plume_event(column: vec2<f32>, indices: u32, height: f32, cached: PlumeEvent) -> PlumeEvent {
    var event = cached;
    // Keep the decoded segment while sweeping its subintervals. Read the
    // transform and baked profile only on entry to a different segment.
    if height >= event.segment.range.y {
        let lane = event.lane;
        let index = geometry[indices + lane / 4u][lane % 4u];
        let source = plume_column(column, index);
        event.strength = source.strength;
        event.end = NO_EVENT;
        event.profile = 0.0;
        if source.strength == 0.0 { return event; }
        let stride = source.bounds.y / f32(PLUME_INTERVALS);
        let first = u32(clamp(floor((height - source.bounds.x) / stride), 0.0,
            f32(PLUME_INTERVALS)));
        // The inverse transform can round across a segment edge. Check the
        // preceding segment against its actual endpoint before advancing.
        for (var layer = first - min(first, 1u); layer < PLUME_INTERVALS; layer++) {
            if fma(f32(layer + 1u), stride, source.bounds.x) <= height { continue; }
            let profile = vec2(plume_layer(source, layer), plume_layer(source, layer + 1u));
            let segment = plume_segment(source, layer, profile);
            if max(profile.x, profile.y) > 0.0 {
                event.segment = segment;
                event.next_band = 0u;
                break;
            }
        }
        if event.segment.range.y <= height { return event; }
    }
    let segment = event.segment;
    if height < segment.range.x {
        event.end = segment.range.x;
        event.profile = 0.0;
        return event;
    }
    let length = segment.range.y - segment.range.x;
    for (var band = event.next_band; band < PLUME_BANDS; band++) {
        let b = f32(band + 1u) / f32(PLUME_BANDS);
        let end = select(fma(length, b, segment.range.x), segment.range.y, band + 1u == PLUME_BANDS);
        if end > height {
            let a = f32(band) / f32(PLUME_BANDS);
            let peak = max(mix(segment.profile.x, segment.profile.y, a),
                mix(segment.profile.x, segment.profile.y, b));
            event.end = end;
            event.profile = event.strength * min(peak, end / p.grid.z);
            event.next_band = band + 1u;
            return event;
        }
    }
    // The final endpoint is the segment's upper height.
    event.end = segment.range.y;
    event.profile = 0.0;
    return event;
}

fn plume_heap_at(column: vec2<f32>, range: vec2<u32>, deck: vec2<f32>) -> vec4<f32> {
    var top = 0.0;
    var coverage = 0.0;
    var age = 0.0;
    var events: array<PlumeEvent, CHORD_CACHE>;
    var count = 0u;
    var remainder_start = range.y;
    for (var lane = 0u; lane < range.y; lane++) {
        let index = geometry[range.x + lane / 4u][lane % 4u];
        let source = plume_column(column, index);
        if source.strength == 0.0 { continue; }
        let measure = plume_measure(source);
        if measure.x == 0.0 { continue; }
        if count < CHORD_CACHE {
            events[count] = empty_plume_event(lane);
            count += 1u;
        } else {
            remainder_start = min(remainder_start, lane);
        }
        top = max(top, measure.x);
        if measure.y > coverage {
            coverage = measure.y;
            age = source.age;
        }
    }
    // The local-volume recipe obtains heap extinction from its published
    // profiles. Its column consumers use bounds, coverage, age and the deck.
    if !HEAPED_COLUMN_DEPTH { return vec4(top, coverage, age, 0.0); }

    var height = 0.0;
    var area = 0.0;
    var subtotal = 0.0;
    var terms = 0u;
    while height < top {
        var end = top;
        var profile = 0.0;
        for (var i = 0u; i < count; i++) {
            var event = events[i];
            if event.end <= height {
                event = plume_event(column, range.x, height, event);
                events[i] = event;
            }
            end = min(end, event.end);
            profile = max(profile, event.profile);
        }
        for (var lane = remainder_start; lane < range.y; lane++) {
            let event = plume_event(column, range.x, height, empty_plume_event(lane));
            end = min(end, event.end);
            profile = max(profile, event.profile);
        }
        if profile > 0.0 {
            subtotal += excess(height, end, firm(profile), deck);
            terms += 1u;
            if terms == 16u {
                area += subtotal;
                subtotal = 0.0;
                terms = 0u;
            }
        }
        height = end;
    }
    return vec4(top, coverage, age, (area + subtotal) * p.material.z);
}
