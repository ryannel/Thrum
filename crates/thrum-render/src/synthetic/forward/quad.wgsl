// Work that the four pixels of a quad divide between them. A graphics chip shades pixels in blocks of
// two by two, always of one triangle, and gives the slope of any value across a block. A slope is the
// difference between two neighbours, so with it each pixel can add up, or take over, what the others
// found. Light that changes little between two pixels is then found once for four of them.
//
// Every pixel of a quad has to come by here, so nothing that a single pixel decides may stand round a
// call: a neighbour that stayed away gives a slope of nothing in particular.

// Which pixel of its quad this is: 1 in the right column, and 1 in the lower row.
var<private> quad_place: vec2<f32> = vec2<f32>(0.0);
// Whether the quad divides its work. Where its pixels lie too far apart each does its own.
var<private> quad_shares: bool = false;

fn quad_enter(pixel: vec4<f32>) {
    quad_place = vec2<f32>(vec2<u32>(pixel.xy) & vec2<u32>(1u));
}

fn quad_number() -> u32 {
    return u32(quad_place.x) + 2u * u32(quad_place.y);
}

fn quad_sum(value: vec4<f32>) -> vec4<f32> {
    let row = 2.0 * value + (1.0 - 2.0 * quad_place.x) * dpdxFine(value);
    return 2.0 * row + (1.0 - 2.0 * quad_place.y) * dpdyFine(row);
}

// The upper left pixel's whole numbers. The slopes of whole numbers below 2^24 are exact, so the four
// pixels go on with the very same place, and never disagree about where a search leads.
fn quad_first(whole: vec3<f32>) -> vec3<f32> {
    let row = whole - quad_place.x * dpdxFine(whole);
    return row - quad_place.y * dpdyFine(row);
}

// Whether any pixel of the quad says so.
fn quad_any(says: bool) -> bool {
    return quad_sum(vec4<f32>(select(0.0, 1.0, says))).x > 0.5;
}

// How finely a shared place is kept, in steps to the metre, and a shared direction, in steps to its length.
const QUAD_STEPS: f32 = 1024.0;
const QUAD_TURNS: f32 = 32767.0;
// How many metres a pixel may lie from the middle of its quad. Where a wall meets a roof the middle lies past
// the end of the wall, and it has to stay within the thickness of the roof: above that is daylight.
const QUAD_APART: f32 = 0.1;

// Whether the four places lie close enough together to be one, seen from the eye. A pixel past the edge of
// a triangle that is seen from the side can lie anywhere, even nowhere.
fn quad_is_close(from_eye: vec3<f32>, middle: vec3<f32>) -> bool {
    let away = length(from_eye);
    return !quad_any(!(distance(middle, from_eye) < QUAD_APART && away < 8000.0));
}

struct QuadSurface {
    position: vec3<f32>,
    normal: vec3<f32>,
}

// The middle of the quad's surface if its pixels lie close together, or this pixel's own.
fn quad_surface(position: vec3<f32>, normal: vec3<f32>, eye: vec3<f32>, pixel: vec4<f32>) -> QuadSurface {
    quad_enter(pixel);
    let from_eye = position - eye;
    let middle = quad_sum(vec4<f32>(from_eye, 0.0)).xyz * 0.25;
    let facing = quad_sum(vec4<f32>(normal, 0.0)).xyz;
    quad_shares = quad_is_close(from_eye, middle) && !quad_any(!(length(facing) > 2.0));
    let place = quad_first(round(middle * QUAD_STEPS)) / QUAD_STEPS;
    let turned = quad_first(round(normalize(facing) * QUAD_TURNS));
    if quad_shares {
        return QuadSurface(eye + place, normalize(turned));
    }
    return QuadSurface(position, normal);
}
