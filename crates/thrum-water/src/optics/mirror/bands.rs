//! Select mirror views using the area of the first visible receiver in each screen cell.
use super::COUNT;
use crate::map_gpu::BODY_LIMIT;
use crate::wet_ground::{FilmIndex, MirrorFilm};
use glam::{DVec3, Mat4, Vec3, Vec4};
use thrum_render::contribution::ContributionFrame;
use thrum_water_model::{Bed, BodyKind, Hollows, Map};

const PLANE_TOLERANCE: f64 = 1.0;
const HOLLOWS_BAND_HEIGHT: f64 = 0.05;
const GRID: [u32; 2] = [32, 18];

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
    hollow_minima: Option<[Vec<f64>; BODY_LIMIT]>,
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
        let minima = self
            .hollow_minima
            .get_or_insert_with(|| hollow_minima(hollows));
        self.levels = levels(map, hollows, minima, eye, scope, film.zip(index.as_deref()));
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
    minima: &[Vec<f64>; BODY_LIMIT],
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
                        (height > minima[body][label]).then_some((height, label))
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
) -> [Option<Pick>; COUNT] {
    if count == 0 {
        return std::array::from_fn(|_| None);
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
    for level in &mut *levels {
        level.pixels = 0;
    }
    let world_from_clip = Mat4::from_cols_array_2d(&frame.view_proj).inverse();
    for y in 0..GRID[1] {
        for x in 0..GRID[0] {
            let ndc = |index: u32, count: u32| (index as f32 + 0.5) * 2.0 / count as f32 - 1.0;
            let near = world_from_clip * Vec4::new(ndc(x, GRID[0]), ndc(y, GRID[1]), 1.0, 1.0);
            let ray = near.truncate() / near.w - eye;
            if ray.y.abs() >= f32::EPSILON
                && let Some(first) = first_water(
                    map,
                    levels,
                    &hollows,
                    open_sea,
                    film,
                    eye.as_dvec3(),
                    ray.as_dvec3(),
                )
            {
                levels[first].pixels += 1;
            }
        }
    }
    choose(levels, previous, count).map(|level| {
        level.map(|level| Pick {
            key: level.key,
            height: level.height,
        })
    })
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

fn hollow_minima(hollows: &HollowReceivers<'_>) -> [Vec<f64>; BODY_LIMIT] {
    std::array::from_fn(|body| {
        let Some(receiver) = &hollows[body] else {
            return Vec::new();
        };
        let hollow = receiver.hollow;
        let mut minima = vec![f64::INFINITY; hollow.hollow_count()];
        for (&height, &label) in hollow.heights().iter().zip(hollow.labels()) {
            if let Some(minimum) = minima.get_mut(label as usize) {
                *minimum = minimum.min(height);
            }
        }
        minima
    })
}

fn first_water(
    map: &Map,
    levels: &[Level],
    hollows: &HollowReceivers<'_>,
    open_sea: Option<usize>,
    film: Option<&MirrorFilm<'_>>,
    eye: DVec3,
    ray: DVec3,
) -> Option<usize> {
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
                            Some(BodyKind::Hollows(_))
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
        {
            let plane_t = (level.height - eye.y) / ray.y;
            let band_contains =
                |bed: f64| (0.0..=HOLLOWS_BAND_HEIGHT).contains(&(bed - level.height));
            if level.height <= eye.y
                && plane_t >= 1.0
                && let Some(bed) = film
                    .bed(eye + plane_t * ray)
                    .filter(|&bed| band_contains(bed))
            {
                let t = (bed - eye.y) / ray.y;
                let point = eye + t * ray;
                if t >= 1.0
                    && t < closest
                    && film.height(point).is_some_and(band_contains)
                    && receiver.standing_at(point).is_none()
                {
                    first = Some(index);
                    closest = t;
                }
            }
        }
    }
    first.filter(|&index| {
        // The contribution's hollows bed replaces the coarse map bed in its
        // rectangle. In particular that coarse bed can sit over a pothole.
        levels[index].key.hollows || !bed_occludes(map.bed(), eye, ray, closest)
    })
}

// Only march the part of the ray inside the authored bed. Sampling twice
// per bed cell also catches the near side of ridges at oblique angles.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clipped bed interval limits the sample count"
)]
fn bed_occludes(bed: &Bed, eye: DVec3, ray: DVec3, hit: f64) -> bool {
    let (origin, spacing, size) = bed.lattice();
    let mut entry: f64 = 1.0;
    let mut exit = hit;
    for (axis, coordinate) in [0, 2].into_iter().enumerate() {
        let low = origin[axis];
        let high = low + spacing * (size[axis] - 1) as f64;
        let start = eye[coordinate];
        let direction = ray[coordinate];
        if direction.abs() <= f64::EPSILON {
            if !(low..=high).contains(&start) {
                return false;
            }
        } else {
            let a = (low - start) / direction;
            let b = (high - start) / direction;
            entry = entry.max(a.min(b));
            exit = exit.min(a.max(b));
        }
    }
    if entry >= exit {
        return false;
    }
    let stride = 0.5 * spacing / ray.x.abs().max(ray.z.abs());
    let steps = ((exit - entry) / stride).ceil().max(1.0) as u32;
    (0..steps).any(|i| {
        let t = (exit - entry).mul_add((f64::from(i) + 0.5) / f64::from(steps), entry);
        let point = eye + ray * t;
        bed.height([point.x, point.z])
            .is_some_and(|height| height > point.y)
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
            let index = first_water(
                &map,
                &bands.levels,
                &hollows,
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
        assert!(bed_occludes(&bed, eye, direction * 0.1, 50.0));
        assert!(!bed_occludes(&bed, eye, direction * 0.1, 17.0));
        assert!(!bed_occludes(
            &bed,
            eye + DVec3::Y * 4.0,
            direction * 0.5,
            10.0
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
        let mut bands = levels(&map, &hollows, &hollow_minima(&hollows), 2.0, None, None);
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
            let index = first_water(&map, &bands, &hollows, None, None, eye, ray)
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
