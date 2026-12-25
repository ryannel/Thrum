//! What each picture draws of the Sun's maps, without a device.

use super::super::super::SyntheticView;
use super::super::{DepthStore, FitInputs};
use super::*;

const WALK: f32 = 1.5 / 60.0;

fn body(slot: u32, at: Vec3, half: f32) -> InstanceRecord {
    let mut row = InstanceRecord::identity(slot, 0);
    row.current = Mat4::from_translation(at).to_cols_array_2d();
    for (axis, column) in row.current[..3].iter_mut().enumerate() {
        column[axis] = half;
    }
    row.previous = row.current;
    row
}

struct World {
    rows: Vec<InstanceRecord>,
    places: Vec<u32>,
    kept: Kept,
    eye: Vec3,
    ahead: Vec3,
    sun: Vec3,
    /// The matrices the last picture asked for.
    wanted: [Option<Raster>; SHEETS],
    /// Whether the last picture made the air's shadow heights.
    heights: bool,
}

impl World {
    fn new(rows: Vec<InstanceRecord>) -> Self {
        Self {
            places: (0..u32::try_from(rows.len()).unwrap()).collect(),
            kept: Kept::new(&rows, None),
            rows,
            eye: Vec3::new(3.1, 1.7, -2.4),
            ahead: Vec3::NEG_Z,
            sun: Vec3::new(0.35, 0.6, 0.4).normalize(),
            wanted: [None; SHEETS],
            heights: false,
        }
    }

    fn change(&mut self, slot: u32, row: InstanceRecord) {
        let rows = Rows {
            records: &self.rows,
            places: &self.places,
            casters: None,
            two_sided: false,
        };
        self.kept.note(slot, &rows, false);
        self.rows[slot as usize] = row;
        let rows = Rows {
            records: &self.rows,
            places: &self.places,
            casters: None,
            two_sided: false,
        };
        self.kept.follow(slot, &rows);
    }

    fn record(&mut self, contributed: Option<&CasterChanges>) -> [Redraw; SHEETS] {
        let view = SyntheticView::perspective(
            self.eye.to_array(),
            (self.eye + self.ahead).to_array(),
            Vec3::Y.to_array(),
            1.0,
            1.5,
            0.1,
            4000.0,
        )
        .unwrap();
        let fit = FitInputs::new(&view, self.kept.bounds(), self.sun, DepthStore::Held)
            .fit(None)
            .unwrap();
        self.wanted = fit.sheets(true);
        let rows = Rows {
            records: &self.rows,
            places: &self.places,
            casters: None,
            two_sided: false,
        };
        let redraws = self.kept.plan(&self.wanted, &rows, contributed);
        self.heights = self.kept.plan_heights(fit.heights_from(self.sun));
        redraws
    }

    fn picture(&mut self) -> [Redraw; SHEETS] {
        let drawn = self.record(Some(&CasterChanges::default()));
        self.kept.submitted();
        drawn
    }
}

fn drawn(redraws: &[Redraw; SHEETS]) -> usize {
    redraws.iter().filter(|&&r| r != Redraw::Keep).count()
}

/// Every cascade and the height map. Nothing here stands in water.
const DRAWN: usize = SHEETS - 1;

#[test]
fn sun_maps_kept_a_still_scene_is_drawn_once_however_the_camera_turns() {
    let mut world = World::new(vec![body(0, Vec3::ZERO, 1.0)]);
    let first = world.picture();
    assert_eq!(first[..DRAWN], [Redraw::Whole; DRAWN]);
    assert_eq!(first[REFRACTED], Redraw::Keep);
    for step in 0..60 {
        let turn = step as f32 * 0.1;
        world.ahead = Vec3::new(turn.sin(), 0.3 * turn.cos(), turn.cos());
        assert_eq!(world.picture(), [Redraw::Keep; SHEETS], "turned by {turn}");
    }
}

#[test]
fn sun_maps_kept_a_walk_draws_few_maps_and_never_many_at_once() {
    const PICTURES: usize = 1200;
    let mut world = World::new(vec![body(0, Vec3::ZERO, 1.0)]);
    world.picture();
    let (mut total, mut most) = (0, 0);
    for _ in 0..PICTURES {
        world.eye += Vec3::new(0.8, 0.0, -0.6) * WALK;
        let maps = drawn(&world.picture());
        total += maps;
        most = most.max(maps);
    }
    assert!(total * 10 < PICTURES, "{total} maps in {PICTURES} pictures");
    assert!(most <= 2, "{most} maps in one picture");
}

#[test]
fn sun_maps_kept_a_place_is_drawn_the_same_however_the_camera_came_there() {
    let mut world = World::new(vec![body(0, Vec3::ZERO, 1.0)]);
    world.picture();
    let home = (
        world.eye,
        world.wanted.map(|raster| raster.map(|r| r.matrix)),
    );
    for step in 1..200 {
        world.eye = home.0 + Vec3::new(3.0, 0.2, 1.0) * step as f32;
        world.picture();
    }
    world.eye = home.0;
    let back = world.picture();
    assert_eq!(world.wanted.map(|raster| raster.map(|r| r.matrix)), home.1);
    assert_eq!(back[0], Redraw::Whole, "the near map was elsewhere");
}

#[test]
fn sun_maps_kept_a_moving_sun_steps_one_map_at_a_time() {
    const PICTURES: usize = 600;
    let mut world = World::new(vec![body(0, Vec3::ZERO, 1.0)]);
    world.picture();
    let (mut total, mut most) = (0, 0);
    // A day in twenty minutes, at 60 pictures a second.
    let turn = std::f32::consts::TAU / (20.0 * 60.0 * 60.0);
    for step in 0..PICTURES {
        let angle = 0.7 + turn * step as f32;
        world.sun = Vec3::new(angle.cos(), angle.sin() * 0.9, 0.3).normalize();
        let maps = drawn(&world.picture());
        total += maps;
        most = most.max(maps);
        for raster in world.wanted.iter().take(MAPS - 1).flatten() {
            let along = raster.matrix.row(2).truncate().normalize();
            assert!(along.cross(world.sun).length() < 2.5e-4);
        }
    }
    assert!(total < PICTURES * 6, "{total} maps in {PICTURES} pictures");
    assert!(most < DRAWN, "{most} maps in one picture");
}

/// Follow what each map holds of a body and check that no picture shows it off by a texel's quarter.
#[test]
fn sun_maps_kept_no_map_lags_a_body_by_a_quarter_of_its_texel() {
    for speed in [0.002, 0.03, 0.4] {
        let mut world = World::new(vec![body(0, Vec3::ZERO, 0.4), body(1, Vec3::X * 5.0, 1.0)]);
        world.picture();
        let mut held = [Vec3::ZERO; SHEETS];
        let mut drawings = [0_u32; SHEETS];
        for step in 1..400 {
            let at = Vec3::new(0.6, 0.0, 0.8) * speed * step as f32;
            world.change(0, body(0, at, 0.4));
            let redraws = world.picture();
            for (sheet, redraw) in redraws.into_iter().enumerate().take(DRAWN) {
                let raster = world.wanted[sheet].unwrap();
                if let Some(patch) = redraw.patch() {
                    for centre in [held[sheet], at] {
                        let needed = raster.patch_of(centre - 0.4, centre + 0.4);
                        let missed = patch.union(needed).share() - patch.share();
                        assert!(missed < 1e-7, "sheet {sheet} step {step}: {missed}");
                    }
                    held[sheet] = at;
                    drawings[sheet] += 1;
                }
                // A map that is too coarse for the body, or that it has left, never draws it.
                let drawn =
                    0.8 >= raster.least_width && !raster.patch_of(at - 0.4, at + 0.4).is_empty();
                let off = held[sheet].distance(at) / raster.texel;
                assert!(off < 0.25 || !drawn, "sheet {sheet}: {off}");
            }
        }
        assert!(
            speed > 0.01 || drawings.windows(2).take(6).all(|pair| pair[0] >= pair[1]),
            "a coarser map follows less often: {drawings:?}"
        );
    }
}

#[test]
fn sun_maps_kept_a_body_between_ticks_moves_with_every_picture() {
    let mut row = body(0, Vec3::ZERO, 1.0);
    let mut world = World::new(vec![row]);
    world.kept.present(0.0);
    world.picture();
    row.current[3][0] = 0.4;
    world.change(0, row);
    // The new row shows the old place until the moment moves on.
    assert_eq!(drawn(&world.picture()), 0);
    for alpha in [0.25, 0.5, 0.75, 1.0] {
        world.kept.present(alpha);
        assert!(matches!(world.picture()[0], Redraw::Part(_)), "at {alpha}");
        assert_eq!(drawn(&world.picture()), 0, "the same moment again");
    }
    // Come to rest, it draws nothing more.
    row.previous = row.current;
    world.change(0, row);
    for alpha in [0.0, 0.5, 1.0] {
        world.kept.present(alpha);
        assert_eq!(drawn(&world.picture()), 0);
    }
}

#[test]
fn sun_maps_kept_coming_going_and_other_shapes_redraw_every_map_that_shows_them() {
    let row = body(0, Vec3::ZERO, 60.0);
    let mut world = World::new(vec![row]);
    world.picture();
    let mut gone = row;
    gone.deactivate();
    for next in [gone, row] {
        world.change(0, next);
        assert_eq!(drawn(&world.picture()), DRAWN);
        assert_eq!(drawn(&world.picture()), 0);
    }
    let rows = Rows {
        records: &world.rows,
        places: &world.places,
        casters: None,
        two_sided: false,
    };
    world.kept.note(0, &rows, true);
    assert_eq!(drawn(&world.picture()), DRAWN, "its mesh has new geometry");
    // The same row again changes nothing.
    world.change(0, row);
    assert_eq!(drawn(&world.picture()), 0);
}

#[test]
fn sun_maps_kept_a_discarded_recording_leaves_what_it_drew_unknown() {
    let mut world = World::new(vec![body(0, Vec3::ZERO, 0.4)]);
    world.picture();
    world.change(0, body(0, Vec3::X * 0.2, 0.4));
    let lost = world.record(Some(&CasterChanges::default()));
    assert!(matches!(lost[0], Redraw::Part(_)));
    let again = world.picture();
    for sheet in 0..DRAWN {
        let whole = lost[sheet] != Redraw::Keep;
        assert_eq!(again[sheet] == Redraw::Whole, whole, "sheet {sheet}");
    }
    assert_eq!(drawn(&world.picture()), 0);
    world.kept.forget();
    assert_eq!(drawn(&world.picture()), DRAWN);
}

#[test]
fn sun_maps_kept_the_air_reads_its_shadow_heights_again_when_they_changed() {
    let mut world = World::new(vec![body(0, Vec3::ZERO, 4.0), body(1, Vec3::X * 9.0, 9.0)]);
    let mut made = |change: &dyn Fn(&mut World)| {
        change(&mut world);
        world.picture();
        world.heights
    };
    assert!(made(&|_| ()));
    assert!(!made(&|world| world.ahead = Vec3::X));
    // Too little for the coarse height map to show, and then enough.
    assert!(!made(&|world| world.change(0, body(0, Vec3::X, 4.0))));
    assert!(made(&|world| world.change(0, body(0, Vec3::X * 12.0, 4.0))));
    assert!(!made(&|_| ()));
    assert!(made(
        &|world| world.sun = Vec3::new(0.35, 0.61, 0.4).normalize()
    ));
    assert!(!made(&|_| ()));
    // A recording nobody submitted may have made them of another Sun.
    assert!(made(&|world| {
        let sun = world.sun;
        world.sun = Vec3::Y;
        world.record(Some(&CasterChanges::default()));
        world.sun = sun;
    }));
    assert!(!made(&|_| ()));
}

#[test]
fn sun_maps_kept_a_contribution_answers_for_its_own_casters() {
    let mut world = World::new(vec![body(0, Vec3::ZERO, 1.0)]);
    world.picture();
    let bounds = ShadowBounds::new([4.0, 0.0, 4.0], [5.0, 2.0, 5.0]).unwrap();
    let mut moved = CasterChanges::default();
    moved.moved(bounds, 0.05);
    let redraws = world.record(Some(&moved));
    world.kept.submitted();
    assert!(matches!(redraws[0], Redraw::Part(_)));
    assert_eq!(
        redraws[MAPS - 1],
        Redraw::Keep,
        "far less than the height map's texel"
    );
    let mut replaced = CasterChanges::default();
    replaced.replaced(bounds);
    let redraws = world.record(Some(&replaced));
    world.kept.submitted();
    assert_eq!(drawn(&redraws), DRAWN);
    assert!(
        redraws[..DRAWN]
            .iter()
            .all(|&redraw| redraw != Redraw::Whole)
    );
    // Another level of detail is no hurry, and the maps do not all take it up in one picture.
    let mut detail = CasterChanges::default();
    detail.other_detail(bounds);
    assert_eq!(drawn(&world.record(Some(&detail))), 0);
    world.kept.submitted();
    let waits: Vec<_> = (0..40).map(|_| drawn(&world.picture())).collect();
    assert_eq!(waits.iter().sum::<usize>(), DRAWN, "{waits:?}");
    assert!(waits.iter().all(|&maps| maps <= 1), "{waits:?}");
    // One that cannot say is drawn whole now and in the next picture.
    let mut unknown = CasterChanges::default();
    unknown.everything();
    let redraws = world.record(Some(&unknown));
    world.kept.submitted();
    for (sheet, redraw) in redraws.into_iter().enumerate().take(DRAWN) {
        let passes = matches!(redraw, Redraw::Passing(_));
        assert_eq!(passes, sheet != HEIGHT_LAYER, "{redraw:?}");
    }
    assert_eq!(drawn(&world.picture()), DRAWN);
    assert_eq!(drawn(&world.picture()), 0);
    // Nor can one that is gone.
    let redraws = world.record(None);
    assert_eq!(redraws[..DRAWN], [Redraw::Whole; DRAWN]);
}

#[test]
fn sun_maps_kept_only_maps_that_outlast_the_wind_are_kept_whole() {
    let mut world = World::new(vec![body(0, Vec3::ZERO, 1.0)]);
    world.picture();
    let woods = ShadowBounds::new([-3000.0, 0.0, -3000.0], [3000.0, 9.0, 3000.0]).unwrap();
    let mut wind = CasterChanges::default();
    wind.swayed(woods, 0.005);
    let blow = |world: &mut World| {
        let redraws = world.record(Some(&wind));
        world.kept.submitted();
        redraws
    };
    let texel = |world: &World, sheet: usize| world.wanted[sheet].unwrap().texel;
    let mut drawings = [0_u32; SHEETS];
    for picture in 0..40 {
        let redraws = blow(&mut world);
        for (sheet, redraw) in redraws.into_iter().enumerate().take(DRAWN) {
            let lasts = VISIBLE_TEXELS * texel(&world, sheet) / 0.005;
            let passes = matches!(redraw, Redraw::Passing(_));
            assert!(!passes || lasts <= LASTS_PICTURES, "{sheet}");
            drawings[sheet] += u32::from(redraw != Redraw::Keep);
        }
        let Redraw::Passing(read) = redraws[0] else {
            panic!("picture {picture}: {:?}", redraws[0]);
        };
        assert!((0.78..0.80).contains(&read.share()), "{read:?}");
    }
    assert!(drawings[HEIGHT_LAYER] <= 1, "{drawings:?}");
    assert!(
        drawings[..HEIGHT_LAYER]
            .windows(2)
            .all(|pair| pair[0] >= pair[1]),
        "{drawings:?}"
    );
    // The wind drops: what was drawn for one picture is drawn for good, once.
    let calm = world.picture();
    assert_eq!(calm[0], Redraw::Whole);
    assert_eq!(world.picture(), [Redraw::Keep; SHEETS]);
    // A bush in the wind is a patch of the map, which is kept.
    let bush = ShadowBounds::new([4.0, 0.0, 0.0], [5.0, 1.0, 1.0]).unwrap();
    let mut breath = CasterChanges::default();
    breath.swayed(bush, 0.05);
    assert!(matches!(world.record(Some(&breath))[0], Redraw::Part(_)));
}

#[test]
fn sun_maps_kept_a_patch_is_whole_texels_from_the_top_left() {
    let patch = Patch {
        low: [-0.999, 0.5],
        high: [-0.99, 0.9999],
    }
    .to_texels(1024);
    let [x, y, width, height] = patch.texels(1024);
    assert_eq!([x, y], [0, 0]);
    assert_eq!([width, height], [6, 256]);
    assert_eq!(patch.to_texels(1024), patch);
    assert_eq!(Patch::WHOLE.texels(2304), [0, 0, 2304, 2304]);
}

#[test]
fn sun_maps_kept_a_row_that_stops_and_starts_is_followed_once() {
    let at = |x: f32| body(0, Vec3::X * x, 1.0);
    let mut world = World::new(vec![at(0.0)]);
    world.picture();
    for step in 1..5 {
        let mut row = at(step as f32);
        row.previous = at(step as f32 - 1.0).current;
        world.change(0, row);
        world.change(0, at(step as f32));
        assert_eq!(world.kept.moving, [0], "nothing was drawn between them");
    }
    world.picture();
    assert!(world.kept.moving.is_empty(), "it stands");
}

/// The same numbers in every run, spread evenly from zero to one.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32
    }

    fn one_in(&mut self, times: f32) -> bool {
        self.roll() * times < 1.0
    }

    fn within(&mut self, [x, y, z]: [f32; 3]) -> Vec3 {
        Vec3::from([x, y, z].map(|reach| (self.roll() * 2.0 - 1.0) * reach))
    }

    fn body(&mut self, slot: u32) -> InstanceRecord {
        let at = self.within([30.0, 10.0, 30.0]);
        body(slot, at, 0.1 + self.roll().powi(4) * 8.0)
    }

    /// What a tick does to a body: often nothing, a step of any length from a tenth of a
    /// millimetre up, now and then a jump, and at times it goes or comes back.
    fn tick(&mut self, slot: u32, row: &InstanceRecord) -> InstanceRecord {
        let mut next = *row;
        next.previous = next.current;
        let what = self.roll();
        let mut step = Vec3::ZERO;
        if what < 0.3 {
            let far = 10.0_f32.powf(self.roll() * 5.0 - 3.5);
            step = self.within([far; 3]);
        } else if what < 0.32 {
            return self.body(slot);
        } else if what < 0.36 {
            if !row.is_active() {
                return self.body(slot);
            }
            next.deactivate();
        }
        for (axis, by) in step.to_array().into_iter().enumerate() {
            next.current[3][axis] += by;
        }
        next
    }
}

/// Where a picture shows a body and how far it reaches to each side, or that it shows none.
type Shown = Option<(Vec3, f32)>;

fn shown(row: &InstanceRecord, alpha: f32) -> Shown {
    row.is_active().then(|| {
        let model = Mat4::from_cols_array_2d(&row.presented(alpha));
        (model.w_axis.truncate(), model.x_axis.truncate().length())
    })
}

/// Bodies of all sizes creep, jump, stop, come and go under a camera that walks and cuts and a Sun
/// that turns, and one recording in twenty is lost. Whatever a map was last drawn with is what the
/// scene shows now, to a quarter of the map's texel.
#[test]
fn sun_maps_kept_every_map_shows_every_body_where_it_is() {
    const BODIES: u32 = 12;
    for seed in 1..9_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut world = World::new((0..BODIES).map(|slot| dice.body(slot)).collect());
        // The bodies that each map holds. A map nobody drew holds nothing that is known.
        let mut held: [Option<Vec<Shown>>; SHEETS] = std::array::from_fn(|_| None);
        let mut alpha = 1.0;
        for step in 0..300 {
            if dice.one_in(2.5) {
                alpha = dice.roll();
                for slot in 0..BODIES {
                    let row = world.rows[slot as usize];
                    world.change(slot, dice.tick(slot, &row));
                }
            } else {
                alpha = (alpha + dice.roll() * 0.3).min(1.0);
            }
            world.kept.present(alpha);
            world.eye += dice.within([0.1, 0.03, 0.1]);
            if dice.one_in(100.0) {
                world.eye = dice.within([60.0, 2.0, 60.0]);
            }
            if dice.one_in(20.0) {
                world.sun = (world.sun + dice.within([3e-4, 0.0, 3e-4])).normalize();
            }
            let redraws = world.record(Some(&CasterChanges::default()));
            let lost = dice.one_in(20.0);
            let now: Vec<_> = world.rows.iter().map(|row| shown(row, alpha)).collect();
            for (sheet, redraw) in redraws.into_iter().enumerate().take(DRAWN) {
                let at = format!("seed {seed}, step {step}, sheet {sheet}, {redraw:?}");
                let raster = world.wanted[sheet].unwrap();
                let place = |body: Shown| {
                    body.filter(|(_, half)| half * 2.0 >= raster.least_width)
                        .map_or(Patch::EMPTY, |(at, half)| {
                            raster.patch_of(at - half, at + half)
                        })
                };
                match redraw {
                    Redraw::Keep => {}
                    Redraw::Whole | Redraw::Passing(_) => held[sheet] = Some(now.clone()),
                    Redraw::Part(patch) => {
                        for (was, now) in held[sheet].iter_mut().flatten().zip(&now) {
                            let needed = place(*was).union(place(*now));
                            if patch.union(needed).share() - patch.share() < 1e-6 {
                                *was = *now;
                            }
                        }
                    }
                }
                let map = held[sheet].as_ref().expect("a map that was drawn is read");
                for (slot, (was, now)) in map.iter().zip(&now).enumerate() {
                    let off = match (*was, *now) {
                        _ if place(*was).union(place(*now)).is_empty() => 0.0,
                        (Some((was, _)), Some((now, _))) => was.distance(now) / raster.texel,
                        _ => f32::INFINITY,
                    };
                    assert!(off < 0.25, "body {slot} is {off} texels off: {at}");
                }
                if lost && redraw != Redraw::Keep {
                    held[sheet] = None;
                }
            }
            if !lost {
                world.kept.submitted();
            }
        }
    }
}
