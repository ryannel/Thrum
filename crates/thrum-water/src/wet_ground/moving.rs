//! A body-local lookup into the stores on a rigid rain receiver. The
//! addresses never move. A committed tick changes the material values
//! and the world transforms used by cooked geometry.
use super::ROW_WIDTH;
use thrum_rain_model::{MovingPatch, MovingReceiver};
use thrum_render::wetness::{PreparedWetness, WetnessProvider};

const SOURCE: &str = include_str!("moving.wgsl");
const DRY: &str = "fn wet_local_material(_body:u32,_p:vec3f,_detail:f32,base:vec3f,roughness:f32,_metalness:f32)->vec4f{return vec4f(base,roughness);}\n";
const HEADER: usize = 4;
const WIDTH: usize = ROW_WIDTH as usize;
const LIMIT: usize = WIDTH * 8192;

type Texel = [f32; 4];

struct Slice {
    first: usize,
    count: usize,
}

/// One material field for the moving surfaces of a scene. Adjacent
/// co-located patches are a main material and an optional detail, e.g.
/// plank and caulk. Both stores retain their own physical area.
pub struct MovingWetness {
    provider: WetnessProvider,
    rows: Vec<Texel>,
    slices: Vec<Slice>,
}

impl MovingWetness {
    /// Build a local index at the chosen spacing in metres. Nearby
    /// surface samples should be no more than twice that distance apart.
    /// Returns none for an empty, nonfinite or oversize field.
    #[must_use]
    pub fn new(bodies: &[MovingReceiver], spacing: f64) -> Option<Self> {
        if bodies.is_empty()
            || bodies.len() >= LIMIT / HEADER
            || !spacing.is_finite()
            || spacing <= 0.
        {
            return None;
        }
        let header = 1 + HEADER * bodies.len();
        let size = bodies
            .iter()
            .try_fold(header, |n, b| n.checked_add(b.patches().len()))?;
        if size > LIMIT {
            return None;
        }
        let mut rows = vec![[0.; 4]; size.div_ceil(WIDTH) * WIDTH];
        rows[0][0] = bodies.len() as f32;
        let mut voxels = Vec::new();
        let mut first = header;
        let mut slices = Vec::new();
        for (i, body) in bodies.iter().enumerate() {
            let at = 1 + i * HEADER;
            let grid = atlas(body.patches(), spacing, first, rows.len(), &mut voxels)?;
            rows[at + 2] = grid[0];
            rows[at + 3] = grid[1];
            let count = body.patches().len();
            slices.push(Slice { first, count });
            first += count;
        }
        voxels.resize(voxels.len().div_ceil(WIDTH) * WIDTH, [0.; 4]);
        let provider = WetnessProvider::new(SOURCE, ROW_WIDTH, rows.clone(), voxels)?;
        provider.publish_state(&rows, false);
        Some(Self {
            provider,
            rows,
            slices,
        })
    }

    /// The field shared by forward materials and custom draws.
    #[must_use]
    pub fn provider(&self) -> WetnessProvider {
        self.provider.clone()
    }

    /// Append to a custom material that calls `wet_local_material`.
    /// The live implementation is already part of the composed field.
    /// Other scenes get the unchanged dry material.
    #[must_use]
    pub fn custom_shader(field: Option<&PreparedWetness>) -> &'static str {
        if field.is_some_and(|field| field.uses(SOURCE)) {
            ""
        } else {
            DRY
        }
    }

    /// Publish all poses and stores together, in preparation order.
    /// A changed topology requires a fresh field.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded material fractions and local poses in GPU units"
    )]
    pub fn publish(&mut self, bodies: &[MovingReceiver]) -> bool {
        if bodies.len() != self.slices.len() {
            return false;
        }
        let mut active = false;
        for (i, (b, s)) in bodies.iter().zip(&self.slices).enumerate() {
            if s.count != b.patches().len() {
                return false;
            }
            let at = 1 + i * HEADER;
            let Some(pose) = b.history().end().and_then(|time| b.pose_at(time)) else {
                self.rows[at][3] = 0.;
                continue;
            };
            let [x, y, z] = pose.position;
            let [a, v, c, w] = pose.rotation;
            self.rows[at] = [x, y, z, 1.].map(|n| n as f32);
            self.rows[at + 1] = [-a, -v, -c, w].map(|n| n as f32);
            for (dst, (p, store)) in self.rows[s.first..s.first + s.count]
                .iter_mut()
                .zip(b.patches().iter().zip(b.stores()))
            {
                let class = b.classes()[p.class];
                let weight = class.porosity * store.fill;
                let film = if class.relief > 0. {
                    (store.surface / class.relief).min(1.)
                } else {
                    0.
                };
                // Where the layer does not absorb colour, its retained
                // water is an adherent film even on vertical glass.
                let gloss = film.max(if class.porosity == 0. {
                    store.fill
                } else {
                    0.5 * weight
                });
                *dst = [weight, class.share, class.film_roughness, gloss].map(|v| v as f32);
                active |= weight > 0. || gloss > 0.;
            }
        }
        self.provider.publish_state(&self.rows, active)
    }
}

// Bake a nearest-surface index once. Penalise separation along the
// normal so the nearby deck cannot compete with a pane on a bulkhead.
// Empty cells outside the skin carry the reserved zero address.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite local cells within the checked texture range"
)]
fn atlas(
    patches: &[MovingPatch],
    spacing: f64,
    first: usize,
    base: usize,
    out: &mut Vec<Texel>,
) -> Option<[Texel; 2]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in patches {
        for k in 0..3 {
            lo[k] = lo[k].min(p.local[k]);
            hi[k] = hi[k].max(p.local[k]);
        }
    }
    let origin = lo.map(|v| v - 3. * spacing);
    let extent = [0, 1, 2].map(|i| ((hi[i] - lo[i]) / spacing).ceil() as usize);
    let [nx, ny, nz] = extent.map(|n| n.saturating_add(7));
    let count = nx.checked_mul(ny)?.checked_mul(nz)?;
    let start = out.len();
    let end = start.checked_add(count)?;
    if end.checked_add(base)? > LIMIT {
        return None;
    }
    let lower = [origin[0], origin[1], origin[2], 1. / spacing].map(|a| a as f32);
    if lower.iter().any(|a| !a.is_finite()) || lower[3] == 0. {
        return None;
    }
    let size = [nx, ny, nz, base + start].map(|n| n as f32);
    let mut distance = vec![5.0625; count];
    out.resize(end, [0.; 4]);
    let mut i = 0;
    while i < patches.len() {
        let p = &patches[i];
        let main = first + i;
        let paired = patches.get(i + 1).is_some_and(|next| {
            next.local.map(f64::to_bits) == p.local.map(f64::to_bits)
                && next.normal.map(f64::to_bits) == p.normal.map(f64::to_bits)
        });
        let detail = main + usize::from(paired);
        i += 1 + usize::from(paired);
        let point = [0, 1, 2].map(|k| (p.local[k] - lo[k]) / spacing + 3.);
        let [a, b, c] = point.map(|v| v.floor() as usize);
        for z in c - 2..=c + 2 {
            for y in b - 2..=b + 2 {
                for x in a - 2..=a + 2 {
                    let delta = [x, y, z].map(|x| x as f64 + 0.5);
                    let d = [0, 1, 2].map(|k| delta[k] - point[k]);
                    let plane = d[0] * p.normal[0] + d[1] * p.normal[1] + d[2] * p.normal[2];
                    let score = d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + 2. * plane * plane;
                    let j = (z * ny + y) * nx + x;
                    if score < distance[j] {
                        out[start + j] = [main as f32, detail as f32, 0., 0.];
                        distance[j] = score;
                    }
                }
            }
        }
    }
    Some([lower, size])
}
