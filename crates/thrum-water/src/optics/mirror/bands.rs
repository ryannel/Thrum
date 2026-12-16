//! Select mirror views using the area of the first visible receiver in each screen cell.
use super::{
    COUNT,
    visibility::{GRID, Sample},
};
use crate::map_gpu::BODY_LIMIT;
use crate::wet_ground::{FilmIndex, MirrorFilm};
use glam::{DVec3, Mat4, Vec3, Vec4};
use thrum_render::contribution::ContributionFrame;
use thrum_water_model::{Bed, BodyKind, Hollows, Map};

const PLANE_TOLERANCE: f64 = 1.0;
const HOLLOWS_BAND_HEIGHT: f64 = 0.05;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct LevelKey {
    body: usize,
    band: usize,
    pub(super) hollows: bool,
}

struct Level {
    key: LevelKey,
    height: f64,
    pixels: u32,
    samples: Vec<f64>,
    has_film: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Pick {
    pub(super) key: LevelKey,
    height: f64,
}

#[derive(Default)]
pub(super) struct Bands {
    valid: bool,
    scope: Option<usize>,
    film: Option<Vec<[f32; 4]>>,
    film_index: Option<FilmIndex>,
    hollow_bounds: Option<[HollowBounds; BODY_LIMIT]>,
    heights: Vec<u32>,
    open_levels: Vec<(usize, u64)>,
    levels: Vec<Level>,
}

impl Bands {
    fn prepare(
        &mut self,
        map: &Map,
        hollows: &HollowReceivers<'_>,
        display: &[[u32; 2]],
        eye: f64,
        scope: Option<usize>,
        film: Option<&MirrorFilm<'_>>,
    ) -> bool {
        let open = || {
            (0..)
                .map_while(|body| map.body(body).map(|d| (body, d)))
                .filter_map(|(id, body)| {
                    let height = body.level + body.stage.value;
                    (!matches!(body.kind, BodyKind::Hollows(_) | BodyKind::Chart(_))
                        && height <= eye)
                        .then_some((id, height.to_bits()))
                })
        };
        let rows = film.map(MirrorFilm::membership_rows);
        if self.valid
            && self.scope == scope
            && self.film.as_deref() == rows
            && self
                .heights
                .iter()
                .copied()
                .eq(display.iter().map(|pair| pair[0]))
            && self.open_levels.iter().copied().eq(open())
        {
            return false;
        }
        let index = film.map(|film| {
            self.film_index
                .get_or_insert_with(|| FilmIndex::prepare(film))
        });
        let bounds = self
            .hollow_bounds
            .get_or_insert_with(|| hollow_bounds(hollows));
        self.levels = levels(map, hollows, bounds, eye, scope, film.zip(index.as_deref()));
        self.valid = true;
        self.scope = scope;
        self.heights.clear();
        self.heights.extend(display.iter().map(|pair| pair[0]));
        self.open_levels.clear();
        self.open_levels.extend(open());
        if let Some(rows) = rows {
            let stored = self.film.get_or_insert_with(Vec::new);
            stored.clear();
            stored.extend_from_slice(rows);
        } else {
            self.film = None;
        }
        true
    }
}

/// Standing water on this frame, in the same label order and at the same
/// interpolated heights as the GPU map and the submitted puddle tiles.
type HollowReceivers<'a> = [Option<HollowReceiver<'a>>; BODY_LIMIT];

struct HollowReceiver<'a> {
    hollow: &'a Hollows,
    display: &'a [[u32; 2]],
}

impl HollowReceiver<'_> {
    fn level(&self, label: u32) -> Option<f64> {
        self.display
            .get(label as usize)
            .map(|pair| f64::from(f32::from_bits(pair[0])))
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "finite grid coordinates are checked inside the rectangle before indexing"
    )]
    fn standing_at(&self, point: DVec3) -> Option<f64> {
        let (origin, spacing, [width, height]) = self.hollow.lattice();
        let x = (point.x - origin[0]) / spacing;
        let z = (point.z - origin[1]) / spacing;
        if !(0.0..width as f64).contains(&x) || !(0.0..height as f64).contains(&z) {
            return None;
        }
        let cell = z as usize * width + x as usize;
        let level = self.level(self.hollow.labels()[cell])?;
        (level > self.hollow.heights()[cell]).then_some(level)
    }
}

impl Pick {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "world metres at the GPU boundary"
    )]
    pub(super) fn render_height(&self) -> f32 {
        self.height as f32
    }
}

fn levels(
    map: &Map,
    hollows: &HollowReceivers<'_>,
    bounds: &[HollowBounds; BODY_LIMIT],
    eye_height: f64,
    open_sea: Option<usize>,
    film: Option<(&MirrorFilm<'_>, &FilmIndex)>,
) -> Vec<Level> {
    let mut levels: Vec<Level> = Vec::new();
    for (body, declaration) in (0..).map_while(|id| map.body(id).map(|body| (id, body))) {
        if open_sea.is_some_and(|sea| sea != body) {
            continue;
        }
        let height = declaration.level + declaration.stage.value;
        match &declaration.kind {
            BodyKind::Chart(_) => {}
            BodyKind::Hollows(hollow) => {
                let Some(receivers) = hollows[body].as_ref() else {
                    continue;
                };
                let mut candidates = Vec::new();
                // A level can take a view only if it covers its lowest cell.
                candidates.extend(receivers.display.iter().enumerate().filter_map(
                    |(label, pair)| {
                        let height = f64::from(f32::from_bits(pair[0]));
                        (height > bounds[body].minima[label]).then_some((height, label))
                    },
                ));
                let film = film.filter(|(film, _)| film.matches(hollow));
                candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let mut begin = 0;
                let mut next_film =
                    film.and_then(|(film, index)| index.next(film, f64::NEG_INFINITY));
                loop {
                    let standing = candidates.get(begin).copied();
                    let film_start =
                        next_film.map(|(height, cell)| (height, cell + hollow.hollow_count()));
                    let Some((height, band)) = standing
                        .into_iter()
                        .chain(film_start)
                        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                    else {
                        break;
                    };
                    let upper = height + HOLLOWS_BAND_HEIGHT;
                    let end = begin
                        + candidates[begin..].partition_point(|&(candidate, _)| candidate <= upper);
                    let mut samples: Vec<_> = candidates[begin..end]
                        .iter()
                        .map(|&(height, _)| height)
                        .collect();
                    samples.dedup_by(|a, b| a.to_bits() == b.to_bits());
                    let has_film = next_film.is_some_and(|(bed, _)| bed <= upper);
                    levels.push(Level {
                        key: LevelKey {
                            body,
                            band,
                            hollows: true,
                        },
                        height,
                        pixels: 0,
                        samples,
                        has_film,
                    });
                    begin = end;
                    if has_film {
                        next_film = film.and_then(|(film, index)| index.next(film, upper));
                    }
                }
            }
            _ if height <= eye_height
                && !levels.iter().any(|level| {
                    !level.key.hollows && (level.height - height).abs() <= PLANE_TOLERANCE
                }) =>
            {
                levels.push(Level {
                    key: LevelKey {
                        body,
                        band: 0,
                        hollows: false,
                    },
                    height,
                    pixels: 0,
                    samples: vec![height],
                    has_film: false,
                });
            }
            _ => {}
        }
    }
    levels
}

pub(super) fn select(
    frame: &ContributionFrame,
    map: &Map,
    hollow_display: &[[u32; 2]],
    open_sea: Option<usize>,
    film: Option<&MirrorFilm<'_>>,
    (previous, count): ([Option<LevelKey>; COUNT], usize),
    bands: &mut Bands,
    sample: Option<&Sample>,
) -> ([Option<Pick>; COUNT], bool) {
    if count == 0 {
        return ([None; COUNT], false);
    }
    let eye = Vec3::from_array(frame.camera);
    let hollows = hollow_receivers(map, hollow_display);
    bands.prepare(
        map,
        &hollows,
        hollow_display,
        f64::from(eye.y),
        open_sea,
        film,
    );
    let levels = &mut bands.levels;
    let bounds = bands.hollow_bounds.as_ref().expect("prepared bed bounds");
    for level in &mut *levels {
        level.pixels = 0;
    }
    // Chart planes follow *visible* water, never the authored chart datum. Only
    // permanent levels survive between frames. Keep the allocation for the next grid.
    let permanent = levels.len();
    let charts: [Option<[[f64; 2]; 2]>; BODY_LIMIT] = std::array::from_fn(|id| {
        if open_sea.is_some() || !matches!(map.body(id)?.kind, BodyKind::Chart(_)) {
            return None;
        }
        map.surface_bounds(id)
    });
    let has_chart = charts.iter().any(Option::is_some);
    let sample = sample.filter(|_| permanent > count || has_chart);
    let world_from_clip = sample
        .map_or_else(
            || Mat4::from_cols_array_2d(&frame.view_proj),
            Sample::raster,
        )
        .inverse();
    for y in 0..GRID[1] {
        for x in 0..GRID[0] {
            let ndc = |index: u32, count: u32| (index as f32 + 0.5) * 2.0 / count as f32 - 1.0;
            let [u, v] = sample.map_or_else(
                || [ndc(x, GRID[0]), ndc(y, GRID[1])],
                |sample| sample.ndc(x, y),
            );
            let near = world_from_clip * Vec4::new(u, v, 1.0, 1.0);
            let ray = near.truncate() / near.w - eye;
            if ray.y > -f32::EPSILON {
                continue;
            }
            let origin = eye.as_dvec3();
            let direction = ray.as_dvec3();
            let flat = first_water(
                map,
                &levels[..permanent],
                &hollows,
                bounds,
                open_sea,
                film,
                origin,
                direction,
            );
            let limit = flat.map_or(f64::INFINITY, |(_, t)| t);
            let chart = if has_chart {
                chart::hit(map, &charts, origin, direction, limit)
            } else {
                None
            };
            let (index, hit) = if let Some((id, t, height)) = chart {
                if occluded(map, &hollows, bounds, origin, direction, t) {
                    continue;
                }
                if sample.is_some_and(|sample| sample.hides(x, y, eye, ray, t)) {
                    continue;
                }
                let index = chart::band(levels, id, height, origin.y);
                let plane = &mut levels[index];
                plane.pixels += 1;
                // Keep the key stable for competition. Move a chart's mirror
                // with the observed water, including changes below half a metre.
                // A receiver sharing an open-water plane cannot move that plane.
                if index >= permanent {
                    plane.height += (height - plane.height) / f64::from(plane.pixels);
                }
                continue;
            } else if let Some(hit) = flat {
                hit
            } else {
                continue;
            };
            if !sample.is_some_and(|sample| sample.hides(x, y, eye, ray, hit)) {
                levels[index].pixels += 1;
            }
        }
    }
    let competing = levels.len() > count;
    let picks = choose(levels, previous, count).map(|level| {
        level.map(|level| Pick {
            key: level.key,
            height: level.height,
        })
    });
    levels.truncate(permanent);
    (picks, competing)
}

fn hollow_receivers<'a>(map: &'a Map, mut display: &'a [[u32; 2]]) -> HollowReceivers<'a> {
    std::array::from_fn(|body| {
        let declaration = map.body(body)?;
        let BodyKind::Hollows(hollow) = &declaration.kind else {
            return None;
        };
        let (current, rest) = display.split_at_checked(hollow.hollow_count())?;
        display = rest;
        Some(HollowReceiver {
            hollow,
            display: current,
        })
    })
}

struct HollowBounds {
    minima: Vec<f64>,
    top: f64,
}

fn hollow_bounds(hollows: &HollowReceivers<'_>) -> [HollowBounds; BODY_LIMIT] {
    std::array::from_fn(|body| {
        let Some(receiver) = &hollows[body] else {
            return HollowBounds {
                minima: Vec::new(),
                top: f64::NEG_INFINITY,
            };
        };
        let hollow = receiver.hollow;
        let mut minima = vec![f64::INFINITY; hollow.hollow_count()];
        let mut top = f64::NEG_INFINITY;
        for (&height, &label) in hollow.heights().iter().zip(hollow.labels()) {
            top = top.max(height);
            if let Some(minimum) = minima.get_mut(label as usize) {
                *minimum = minimum.min(height);
            }
        }
        HollowBounds { minima, top }
    })
}

fn first_water(
    map: &Map,
    levels: &[Level],
    hollows: &HollowReceivers<'_>,
    bounds: &[HollowBounds; BODY_LIMIT],
    open_sea: Option<usize>,
    film: Option<&MirrorFilm<'_>>,
    eye: DVec3,
    ray: DVec3,
) -> Option<(usize, f64)> {
    // One point per equal-area screen cell, assigned to its first visible water.
    let mut first = None;
    let mut closest = f64::INFINITY;
    for (index, level) in levels.iter().enumerate() {
        let receiver = level.key.hollows.then(|| {
            hollows[level.key.body]
                .as_ref()
                .expect("a band has a hollows body")
        });
        for &height in &level.samples {
            let t = (height - eye.y) / ray.y;
            if height > eye.y || t < 1.0 || t >= closest {
                continue;
            }
            let point = eye + t * ray;
            let stands = if let Some(receiver) = receiver {
                receiver
                    .standing_at(point)
                    .is_some_and(|sample| sample.to_bits() == height.to_bits())
            } else {
                map.sample([point.x, point.z]).is_some_and(|sample| {
                    sample.depth > 0.0
                        && open_sea.is_none_or(|sea| sea == sample.body)
                        && !matches!(
                            map.body(sample.body).map(|body| &body.kind),
                            Some(BodyKind::Hollows(_) | BodyKind::Chart(_))
                        )
                        && (sample.row.level - height).abs() <= PLANE_TOLERANCE
                })
            };
            if stands {
                first = Some(index);
                closest = t;
            }
        }
        if let Some((film, receiver)) = film
            .zip(receiver)
            .filter(|(film, receiver)| level.has_film && film.matches(receiver.hollow))
            && let Some(t) = film_hit(film, receiver, level.height, eye, ray, closest)
        {
            first = Some(index);
            closest = t;
        }
    }
    let index = first?;
    (!occluded(map, hollows, bounds, eye, ray, closest)).then_some((index, closest))
}

fn occluded(
    map: &Map,
    hollows: &HollowReceivers<'_>,
    bounds: &[HollowBounds; BODY_LIMIT],
    eye: DVec3,
    ray: DVec3,
    closest: f64,
) -> bool {
    // Occlusion belongs to the terrain along the ray, not the body at its
    // end. Inside a hollows rectangle only the fine bed exists. Any bed
    // blocking the closest water also blocks every later intersection.
    let replaced = |point: DVec3| {
        hollows.iter().flatten().any(|r| {
            let (origin, spacing, size) = r.hollow.lattice();
            (0..2).all(|axis| {
                (origin[axis]..origin[axis] + spacing * size[axis] as f64)
                    .contains(&point[axis * 2])
            })
        })
    };
    hollows.iter().zip(bounds).any(|(r, bounds)| {
        r.as_ref()
            .is_some_and(|r| hollows_occlude(r.hollow, bounds.top, eye, ray, closest))
    }) || coarse_occludes(map.bed(), eye, ray, closest, replaced)
}

mod chart;
#[cfg(test)]
mod graded;
fn lattice_interval(
    origin: [f64; 2],
    end: [f64; 2],
    eye: DVec3,
    ray: DVec3,
    entry: f64,
    exit: f64,
) -> Option<(f64, f64)> {
    let (mut entry, mut exit) = (entry, exit);
    for (axis, coordinate) in [0, 2].into_iter().enumerate() {
        let start = eye[coordinate];
        let direction = ray[coordinate];
        if direction == 0.0 {
            if !(origin[axis]..=end[axis]).contains(&start) {
                return None;
            }
        } else {
            let a = (origin[axis] - start) / direction;
            let b = (end[axis] - start) / direction;
            entry = entry.max(a.min(b));
            exit = exit.min(a.max(b));
        }
    }
    (entry < exit).then_some((entry, exit))
}

fn film_hit(
    film: &MirrorFilm<'_>,
    receiver: &HollowReceiver<'_>,
    plane: f64,
    eye: DVec3,
    ray: DVec3,
    closest: f64,
) -> Option<f64> {
    let upper = plane + HOLLOWS_BAND_HEIGHT;
    let clip = (
        ((upper - eye.y) / ray.y).max(1.0),
        ((plane - eye.y) / ray.y).min(closest),
    );
    let mut found = None;
    visit_cells(film.lattice(), eye, ray, clip, |cell, entry, leave| {
        let bed = film.bed(cell);
        let t = (bed - eye.y) / ray.y;
        let point = eye + t * ray;
        if (plane..=upper).contains(&bed)
            && (entry..=leave).contains(&t)
            && t < closest
            && film
                .height(point)
                .is_some_and(|h| h.to_bits() == bed.to_bits())
            && receiver.standing_at(point).is_none()
        {
            found = Some(t);
            true
        } else {
            false
        }
    });
    found
}

fn hollows_occlude(hollow: &Hollows, top: f64, eye: DVec3, ray: DVec3, hit: f64) -> bool {
    // Only the descending part at or below the highest bed can be hidden.
    let entry = ((top - eye.y) / ray.y).max(1.0);
    visit_cells(
        hollow.lattice(),
        eye,
        ray,
        (entry, hit),
        |cell, _, leave| hollow.heights()[cell] > ray.y.mul_add(leave, eye.y) + 1e-6,
    )
}

/// Traverse each crossed cell interval. A point march can skip a ridge
/// where a ray just clips the cell's corner.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clipped cell indices are explicitly constrained to the lattice"
)]
fn visit_cells(
    (origin, spacing, size): ([f64; 2], f64, [usize; 2]),
    eye: DVec3,
    ray: DVec3,
    (entry, exit): (f64, f64),
    mut visit: impl FnMut(usize, f64, f64) -> bool,
) -> bool {
    let end = std::array::from_fn(|i| origin[i] + spacing * size[i] as f64);
    if [0, 2]
        .into_iter()
        .any(|c| ray[c] == 0.0 && eye[c] >= end[c / 2])
    {
        return false;
    }
    let Some((mut entry, exit)) = lattice_interval(origin, end, eye, ray, entry, exit) else {
        return false;
    };
    let start = eye + entry * ray;
    let coordinates = [0, 2];
    let mut at = coordinates.map(|c| {
        let axis = c / 2;
        let offset = (start[c] - origin[axis]) / spacing;
        (if ray[c] < 0.0 {
            offset.ceil() - 1.0
        } else {
            offset.floor()
        })
        .clamp(0.0, (size[axis] - 1) as f64) as usize
    });
    loop {
        let next = coordinates.map(|c| {
            let i = c / 2;
            let edge = (at[i] + usize::from(ray[c] > 0.0)) as f64;
            if ray[c] == 0.0 {
                f64::INFINITY
            } else {
                (edge.mul_add(spacing, origin[i]) - eye[c]) / ray[c]
            }
        });
        let leave = next[0].min(next[1]).min(exit);
        if leave > entry && visit(at[1] * size[0] + at[0], entry, leave) {
            return true;
        }
        if leave >= exit {
            return false;
        }
        entry = entry.max(leave);
        for axis in 0..2 {
            if next[axis] <= leave {
                let step = if ray[coordinates[axis]] > 0.0 { 1 } else { -1 };
                let Some(cell) = at[axis]
                    .checked_add_signed(step)
                    .filter(|&i| i < size[axis])
                else {
                    return false;
                };
                at[axis] = cell;
            }
        }
    }
}

// Only march the part of the ray inside the authored bed. Sampling twice
// per bed cell also catches the near side of ridges at oblique angles.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clipped bed interval limits the sample count"
)]
fn coarse_occludes(
    bed: &Bed,
    eye: DVec3,
    ray: DVec3,
    hit: f64,
    replaced: impl Fn(DVec3) -> bool,
) -> bool {
    let (origin, spacing, size) = bed.lattice();
    let end = std::array::from_fn(|i| origin[i] + spacing * (size[i] - 1) as f64);
    let Some((entry, exit)) = lattice_interval(origin, end, eye, ray, 1.0, hit) else {
        return false;
    };
    let stride = 0.5 * spacing / ray.x.abs().max(ray.z.abs());
    let steps = ((exit - entry) / stride).ceil().max(1.0) as u32;
    (0..steps).any(|i| {
        let t = (exit - entry).mul_add((f64::from(i) + 0.5) / f64::from(steps), entry);
        let point = eye + ray * t;
        bed.height([point.x, point.z])
            .is_some_and(|height| height > point.y)
            && !replaced(point)
    })
}

fn choose(
    levels: &[Level],
    previous: [Option<LevelKey>; COUNT],
    count: usize,
) -> [Option<&Level>; COUNT] {
    let mut selected = std::array::from_fn(|_| None);
    for (i, key) in previous.into_iter().take(count).enumerate() {
        selected[i] = levels
            .iter()
            .find(|level| level.pixels > 0 && Some(level.key) == key);
    }
    for i in 0..count {
        if selected[i].is_none() {
            selected[i] = strongest_unused(levels, &selected);
        }
    }
    if let Some(challenger) = strongest_unused(levels, &selected)
        && let Some((weakest, current)) = selected
            .iter()
            .take(count)
            .enumerate()
            .filter_map(|(i, level)| level.as_ref().map(|level| (i, level)))
            .min_by_key(|(_, level)| level.pixels)
        && 4 * challenger.pixels > 5 * current.pixels
    {
        selected[weakest] = Some(challenger);
    }
    selected
}

fn strongest_unused<'a>(
    levels: &'a [Level],
    selected: &[Option<&Level>; COUNT],
) -> Option<&'a Level> {
    levels
        .iter()
        .rev()
        .filter(|level| {
            level.pixels > 0
                && selected
                    .iter()
                    .flatten()
                    .all(|other| other.key != level.key)
        })
        .max_by_key(|level| level.pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn design_size_bands_keep_their_membership_as_the_view_moves() {
        use thrum_water_model::{Body, NO_HOLLOW, Profile, Stage};

        let bed = Bed::new([0.0; 2], 40.0, [2; 2], vec![-1.0; 4]).expect("outer bed");
        let mut cell_heights: Vec<_> = (0..800 * 800)
            .map(|index| f64::from(index % 800) * 0.00005)
            .collect();
        let mut labels = vec![NO_HOLLOW; cell_heights.len()];
        cell_heights[400 * 800 + 400] = -0.3;
        labels[400 * 800 + 400] = 0;
        let hollow = Hollows::new(
            [0.0; 2],
            0.05,
            [800; 2],
            cell_heights.clone(),
            labels,
            vec![-0.15],
        )
        .expect("one standing cell in a 40 metre yard");
        let map = Map::prepare(
            bed,
            vec![Body {
                kind: BodyKind::Hollows(hollow),
                name: "wet paving".into(),
                level: 0.0,
                stage: Stage {
                    min: 0.0,
                    max: 0.0,
                    value: 0.0,
                },
                fetch: 1.0,
                gains: [0.0; 4],
            }],
            Profile {
                margin_height: 0.0,
                swash_ratio: 0.0,
            },
        )
        .expect("prepared map");
        let (mut rows, mut field) = crate::wet_ground::fixtures::design_size_test_field();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "packed wetness uses GPU metres"
        )]
        for (row, bed) in field.iter_mut().zip(cell_heights) {
            row[0] = bed as f32;
        }
        field[400 * 800 + 400] = [-0.3, 0.0, 0.0, -0.3];
        let display = [[(-0.15_f32).to_bits(); 2]];
        let hollows = hollow_receivers(&map, &display);
        let mut bands = Bands::default();
        let film = MirrorFilm::new(&rows, &field).expect("film lattice");
        let started = std::time::Instant::now();
        assert!(bands.prepare(&map, &hollows, &display, 1.7, None, Some(&film)));
        let prepared = started.elapsed();
        assert_eq!(bands.levels.len(), 2);
        let allocations = (bands.levels.as_ptr(), bands.heights.as_ptr());
        let mut samples = Vec::new();
        for i in 0..17 {
            let eye = DVec3::new(19.0 + f64::from(i) / 8.0, 1.7, 22.0);
            let started = std::time::Instant::now();
            assert!(!bands.prepare(&map, &hollows, &display, eye.y, None, Some(&film)));
            let (index, _) = first_water(
                &map,
                &bands.levels,
                &hollows,
                bands.hollow_bounds.as_ref().expect("prepared bed bounds"),
                None,
                Some(&film),
                eye,
                (DVec3::new(1.0, 0.0, 1.0) - eye) * 0.5,
            )
            .expect("visible film");
            assert_eq!(index, 1);
            samples.push(started.elapsed());
        }
        assert_eq!(allocations, (bands.levels.as_ptr(), bands.heights.as_ptr()));
        samples.sort_unstable();
        eprintln!(
            "640000 cells: prepare {prepared:?}, repeat membership and one ray median {:?}, no rebuilds",
            samples[8]
        );
        let higher = [[(-0.08_f32).to_bits(); 2]];
        let raised = hollow_receivers(&map, &higher);
        assert!(bands.prepare(&map, &raised, &higher, 1.7, None, Some(&film)));
        assert!((bands.levels[0].height + 0.08).abs() < 0.001);
        crate::wet_ground::fixtures::set_open_surface(&mut rows, 0.0);
        let dry = MirrorFilm::new(&rows, &field).expect("retained field after drying");
        assert!(bands.prepare(&map, &raised, &higher, 1.7, None, Some(&dry)));
        assert_eq!(bands.levels.len(), 1);
    }

    #[test]
    fn ridge_hides_only_the_water_beyond_it() {
        let bed = Bed::new(
            [0.0, 0.0],
            1.0,
            [5, 2],
            vec![-1.0, -1.0, 3.0, -1.0, -1.0, -1.0, -1.0, 3.0, -1.0, -1.0],
        )
        .expect("ridge across the bed");
        let eye = DVec3::new(-1.0, 1.0, 0.5);
        let direction = DVec3::new(1.0, -0.2, 0.0);
        // The far plane is reached beyond the ridge and the first plane
        // is reached before the slope. An eye over the ridge sees the far plane.
        assert!(coarse_occludes(&bed, eye, direction * 0.1, 50.0, |_| false));
        assert!(!coarse_occludes(&bed, eye, direction * 0.1, 17.0, |_| {
            false
        }));
        assert!(!coarse_occludes(
            &bed,
            eye + DVec3::Y * 4.0,
            direction * 0.5,
            10.0,
            |_| false,
        ));
    }

    #[test]
    fn a_ray_that_clips_one_corner_still_meets_the_hollows_bed() {
        let hollow = Hollows::new(
            [0.0; 2],
            1.0,
            [3, 3],
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            vec![thrum_water_model::NO_HOLLOW; 9],
            vec![],
        )
        .expect("one-cell ridge");
        // The horizontal ray lies just over the (1,1) corner for only
        // two centimetres. Both travel directions must visit it.
        let left = DVec3::new(0.0, 0.65, 2.02);
        let right = DVec3::new(2.02, 0.65, 0.0);
        let ray = |a, b| (b - a + DVec3::NEG_Y * 0.2) / 3.0;
        assert!(hollows_occlude(&hollow, 1.0, left, ray(left, right), 3.0));
        assert!(hollows_occlude(&hollow, 1.0, right, ray(right, left), 3.0));
        let missed = left - DVec3::Z * 0.04;
        let target = right - DVec3::Z * 0.04;
        assert!(!hollows_occlude(
            &hollow,
            1.0,
            missed,
            ray(missed, target),
            3.0
        ));
    }

    #[test]
    fn hollow_bands_rank_the_water_in_the_displayed_frame() {
        use thrum_water_model::{Body, NO_HOLLOW, Profile, Stage};

        let bed = Bed::new([0.0; 2], 8.0, [2; 2], vec![-1.0; 4]).expect("outer bed");
        let hollow = Hollows::new(
            [0.0; 2],
            1.0,
            [7, 1],
            vec![-1.0; 7],
            vec![0, NO_HOLLOW, 1, NO_HOLLOW, 2, NO_HOLLOW, 3],
            vec![0.06, 0.04, 0.14, 0.29],
        )
        .expect("four separated hollows");
        let map = Map::prepare(
            bed,
            vec![Body {
                kind: BodyKind::Hollows(hollow),
                name: "mirror receivers".into(),
                level: 0.0,
                stage: Stage {
                    min: 0.0,
                    max: 0.0,
                    value: 0.0,
                },
                fetch: 1.0,
                gains: [0.0; 4],
            }],
            Profile {
                margin_height: 0.0,
                swash_ratio: 0.0,
            },
        )
        .expect("prepared map");
        let display = [0.02_f32, 0.0, 0.125, 0.25].map(|level| [level.to_bits(); 2]);
        let hollows = hollow_receivers(&map, &display);
        let bounds = hollow_bounds(&hollows);
        let mut bands = levels(&map, &hollows, &bounds, 2.0, None, None);
        assert_eq!(
            bands
                .iter()
                .map(|band| band.height.to_bits())
                .collect::<Vec<_>>(),
            [0.0_f64, 0.125, 0.25].map(f64::to_bits),
        );
        assert_eq!(bands[0].samples.len(), 2);

        let eye = DVec3::new(3.5, 2.0, 2.0);
        for (x, height, area) in [
            (0.5, 0.02, 5),
            (2.5, 0.0, 5),
            (4.5, 0.125, 8),
            (6.5, 0.25, 6),
        ] {
            let ray = (DVec3::new(x, height, 0.5) - eye) * 0.5;
            let (index, _) = first_water(&map, &bands, &hollows, &bounds, None, None, eye, ray)
                .expect("visible standing water at the submitted height");
            bands[index].pixels += area;
        }
        let initial = choose(&bands, [None; COUNT], COUNT);
        let ids = |selected: &[Option<&Level>; COUNT]| {
            selected
                .each_ref()
                .map(|slot| slot.as_ref().map(|band| band.key.band))
        };
        assert_eq!(ids(&initial), [Some(1), Some(2)]);

        let previous = initial
            .each_ref()
            .map(|slot| slot.as_ref().map(|band| band.key));
        bands[2].pixels = 10;
        assert_eq!(ids(&choose(&bands, previous, COUNT)), [Some(1), Some(2)]);
        bands[2].pixels = 11;
        assert_eq!(ids(&choose(&bands, previous, COUNT)), [Some(1), Some(3)]);
    }

    #[test]
    fn level_keeps_its_slot_through_the_quarter_boundary() {
        let levels = |areas: [u32; 3]| {
            areas
                .into_iter()
                .enumerate()
                .map(|(body, pixels)| Level {
                    key: LevelKey {
                        body,
                        band: 0,
                        hollows: false,
                    },
                    height: body as f64 * 2.0,
                    pixels,
                    samples: Vec::new(),
                    has_film: false,
                })
                .collect::<Vec<_>>()
        };
        let names = |picked: [Option<&Level>; COUNT]| picked.map(|level| level.map(|x| x.key.body));
        let initial_levels = levels([200, 80, 60]);
        let initial = choose(&initial_levels, [None; COUNT], COUNT);
        let previous = initial
            .each_ref()
            .map(|level| level.as_ref().map(|x| x.key));
        assert_eq!(names(initial), [Some(0), Some(1)]);
        assert_eq!(
            names(choose(&levels([200, 80, 100]), previous, COUNT)),
            [Some(0), Some(1)]
        );
        assert_eq!(
            names(choose(&levels([200, 80, 101]), previous, COUNT)),
            [Some(0), Some(2)]
        );
        assert_eq!(
            names(choose(&levels([200, 0, 1]), previous, COUNT)),
            [Some(0), Some(2)]
        );
        assert_eq!(
            names(choose(&levels([200, 80, 101]), previous, 1)),
            [Some(0), None]
        );
    }
}
