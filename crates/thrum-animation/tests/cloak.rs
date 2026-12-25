//! The cloak of the third-person template's hero, cooked from its glTF and worn through a course of
//! starts, stops and turns.
#![expect(
    clippy::cast_possible_truncation,
    reason = "places within a few metres, and counts of a small mesh"
)]
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use glam::{Mat4, Vec3};
use thrum_animation::cloth::{Garment, Stands, Went, Worn, put, went};
use thrum_animation::{Body, Locomotion, Pose, Published, Support};
use thrum_asset::animation::{ClothLevel, ClothRig, LocomotionSet, Skeleton, Skin};
use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};

const DT: f32 = 1.0 / 60.0;

pub(crate) struct Person {
    pub(crate) gaits: Locomotion,
    skeleton: Skeleton,
    /// The product that has it.
    joints: Vec<u8>,
    skin: Skin,
    cloak: Arc<Garment>,
}

pub(crate) static PERSON: LazyLock<Person> = LazyLock::new(|| {
    let scratch = std::env::temp_dir().join(format!("thrum-anim-cloak-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&scratch));
    let source = scratch.join("assets");
    std::fs::create_dir_all(&source).expect("an asset folder");
    let person = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/thrum-cli/templates/3d/assets/person.glb");
    std::fs::copy(person, source.join("person.glb")).expect("the person");
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: scratch.join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("a cooker");
    let report = cooker.cook_all().expect("a cook");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let store = AssetStore::new(scratch.join("store"));
    let head = store.read_head().expect("a head").expect("a cook");
    let manifest = store.load_manifest(&head).expect("a manifest");
    let product = |part: &str| {
        let name = format!("person#{part}");
        let entry = manifest.resolve(&name, &[Profile::Portable]).expect(part);
        store.map(&entry.product).expect(part)
    };
    let joints = product("skeleton").to_vec();
    let skeleton = Skeleton::open(product("skeleton")).expect("a skeleton");
    let skin = Skin::open(product("skin")).expect("a skin");
    let set = LocomotionSet::open(product("figure")).expect("gaits");
    let rig = ClothRig::open(product("cloth.Cloak")).expect("a cloak");
    drop(std::fs::remove_dir_all(&scratch));
    Person {
        gaits: Locomotion::new(Arc::new(set), &skeleton).expect("gaits for it"),
        cloak: Arc::new(Garment::new(rig, &skeleton, &skin).expect("its own cloak")),
        skeleton,
        joints,
        skin,
    }
});

/// Somebody who goes as a rule moves a character: up to its speed at 25 m/s², turning to its way.
struct Hero {
    body: Body,
    cloak: Worn,
    pose: Pose,
    at: Vec3,
    velocity: Vec3,
    /// The way it faces, about the up axis.
    heading: f32,
    front: f32,
    on_floor: bool,
}

impl Hero {
    fn new(at: Vec3) -> Self {
        let person = &*PERSON;
        let forward = person.gaits.forward();
        let front = -(-forward.x).atan2(-forward.z);
        let place = Published::new(at, 0.0).supported(Support::Ground);
        let base = Mat4::from_rotation_y(front);
        let mut hero = Self {
            body: Body::new(&person.gaits, 1, base, DT, 0, place),
            cloak: Worn::new(&person.cloak, 1.0).expect("nets"),
            pose: Pose::default(),
            at,
            velocity: Vec3::ZERO,
            heading: 0.0,
            front,
            on_floor: true,
        };
        hero.start();
        hero
    }

    fn turned(&self) -> Mat4 {
        Mat4::from_rotation_y(self.heading + self.front)
    }

    fn start(&mut self) {
        self.body.pose(&PERSON.gaits, 1.0, &mut self.pose);
        let stands = Stands {
            joints: &self.pose.model,
            turned: self.turned(),
            floor: Some(0.0),
        };
        let playing = &PERSON.gaits.set().loops()[self.body.playing()];
        let share = self.velocity.length() / playing.own_speed().max(0.1);
        self.cloak
            .start((playing.name(), share), [stands; 2], self.velocity * DT, DT);
    }

    /// One tick towards a velocity over the ground.
    fn go(&mut self, want: Vec3) {
        let change = want - self.velocity.with_y(0.0);
        let flat = self.velocity.with_y(0.0) + change.clamp_length_max(25.0 * DT);
        self.velocity = flat.with_y(self.velocity.y);
        let last = self.heading;
        if want.length() > 0.1 {
            let to = (-want.x).atan2(-want.z);
            let off = (to - self.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            let most = 2.0 * std::f32::consts::TAU * DT;
            self.heading += (off * 0.35).clamp(-most, most);
        }
        if !self.on_floor {
            self.velocity.y -= 20.0 * DT;
        }
        let from = self.at;
        self.at += self.velocity * DT;
        if self.at.y <= 0.0 {
            (self.at.y, self.velocity.y, self.on_floor) = (0.0, 0.0, true);
        }
        let support = if self.on_floor {
            Support::Ground
        } else {
            Support::Air
        };
        let place = Published::new(self.at, self.heading).supported(support);
        self.body.advance(&PERSON.gaits, place);
        self.body.pose(&PERSON.gaits, 1.0, &mut self.pose);
        let stands = Stands {
            joints: &self.pose.model,
            turned: self.turned(),
            floor: self.on_floor.then_some(0.0),
        };
        let went = went(self.at - from, self.heading - last, DT);
        self.cloak.step(went, stands, Vec3::ZERO, DT);
    }

    fn jump(&mut self) {
        (self.velocity.y, self.on_floor) = (7.0, false);
    }

    /// The body's vertices about where it stands, each with the way it faces, and the cloak's
    /// triangles.
    fn drawn(&mut self) -> (Vec<(Vec3, Vec3)>, Vec<[Vec3; 3]>) {
        let (skin, rig) = (&PERSON.skin, PERSON.cloak.rig());
        let turned = self.turned();
        let binds = PERSON.skeleton.joints();
        let palette: Vec<_> = self
            .pose
            .model
            .iter()
            .zip(binds)
            .map(|(joint, bind)| turned * *joint * Mat4::from_cols_array_2d(&bind.inverse_bind))
            .collect();
        let mut frames = Vec::new();
        self.cloak.frames(1.0, &mut frames);
        let cloth = ClothRig::drawn(skin, rig.submeshes()).expect("its submeshes");
        let mut places = vec![None; skin.vertices().len()];
        for (&vertex, share) in cloth.iter().zip(rig.shares(ClothLevel::Full)) {
            let rest = Vec3::from(skin.vertices()[vertex as usize].position);
            let ways = share.points.iter().zip(share.weights);
            places[vertex as usize] = Some(
                ways.map(|(&point, weight)| {
                    frames[usize::from(point)].transform_point3(rest) * f32::from(weight)
                        / f32::from(u16::MAX)
                })
                .sum::<Vec3>(),
            );
        }
        let sheet = rig.submeshes().iter().flat_map(|&submesh| {
            let part = skin.submeshes()[submesh as usize];
            let first = part.index_offset as usize;
            skin.indices()[first..first + part.index_count as usize]
                .as_chunks::<3>()
                .0
        });
        let sheet = sheet.map(|face| face.map(|corner| places[corner as usize].expect("cloth")));
        let sheet = sheet.collect();
        let body = skin.vertices().iter().zip(&places);
        let body = body
            .filter(|(_, cloth)| cloth.is_none())
            .map(|(vertex, _)| {
                let ways = || vertex.joints.iter().zip(vertex.weights);
                let place = Vec3::from(vertex.position);
                let normal = Vec3::from(vertex.normal);
                let at =
                    ways().map(|(&joint, by)| palette[joint as usize].transform_point3(place) * by);
                let to = ways()
                    .map(|(&joint, by)| palette[joint as usize].transform_vector3(normal) * by);
                (at.sum(), to.sum::<Vec3>().normalize_or_zero())
            });
        (body.collect(), sheet)
    }

    /// The body's vertices that show through the cloak, which lies within 4 cm under the skin there,
    /// and how far under.
    fn through(&mut self) -> (usize, f32) {
        let (body, sheet) = self.drawn();
        // The triangles by height, as only those near a vertex can lie under it.
        let shelf = |at: f32| (at * SHELVES).floor();
        let mut shelves = BTreeMap::<i32, Vec<[Vec3; 3]>>::new();
        for face in sheet {
            let low = shelf(face.iter().map(|at| at.y).fold(f32::INFINITY, f32::min) - 0.04);
            let high = shelf(face.iter().map(|at| at.y).fold(-f32::INFINITY, f32::max) + 0.04);
            for shelf in low as i32..=high as i32 {
                shelves.entry(shelf).or_default().push(face);
            }
        }
        let (mut count, mut worst) = (0, 0.0_f32);
        for (at, faces) in body {
            let near = shelves.get(&(shelf(at.y) as i32)).into_iter().flatten();
            let under = near.filter_map(|&[a, b, c]| {
                let (e1, e2, way) = (b - a, c - a, -faces);
                let h = way.cross(e2);
                let det = e1.dot(h);
                if a.distance_squared(at) > 0.03 || det.abs() < 1e-12 {
                    return None;
                }
                let from = at - a;
                let u = from.dot(h) / det;
                let q = from.cross(e1);
                let (v, deep) = (way.dot(q) / det, e2.dot(q) / det);
                let hit = u >= 0.0 && v >= 0.0 && u + v <= 1.0;
                (hit && deep > 0.002 && deep < 0.04).then_some(deep)
            });
            let deep = under.fold(f32::INFINITY, f32::min);
            if deep.is_finite() {
                count += 1;
                worst = worst.max(deep);
            }
        }
        (count, worst)
    }

    /// Every drawn vertex of the cloak at the end of the last tick, from where the hero stands.
    fn sheet(&mut self) -> Vec<Vec3> {
        self.drawn().1.into_iter().flatten().collect()
    }
}

/// Shelves in a metre.
const SHELVES: f32 = 20.0;

/// Eleven seconds: stand, run, turn back hard, run a circle, walk and stop.
fn course(tick: u16) -> Vec3 {
    let t = f32::from(tick) * DT;
    match t {
        ..1.5 => Vec3::ZERO,
        1.5..3.5 => Vec3::NEG_Z * 5.0,
        3.5..5.0 => Vec3::Z * 5.0,
        5.0..7.0 => {
            let round = (t - 5.0) * std::f32::consts::PI;
            Vec3::new(round.sin(), 0.0, round.cos()) * 5.0
        }
        7.0..9.0 => Vec3::Z * 1.45,
        _ => Vec3::ZERO,
    }
}

/// A figure of eight at a run, in six seconds.
fn eight(tick: u16) -> Vec3 {
    let round = f32::from(tick % 180) / 180.0 * std::f32::consts::TAU;
    let way = if tick % 360 < 180 { 1.0 } else { -1.0 };
    Vec3::new(way * round.sin(), 0.0, -round.cos()) * 5.0
}

/// Turn on the spot, a quarter at a time and then right about, and jump at a stand and at a run.
fn yard(tick: u16) -> Vec3 {
    match tick {
        ..240 => {
            let quarter = f32::from(tick / 40) * std::f32::consts::FRAC_PI_2;
            Vec3::new(quarter.sin(), 0.0, quarter.cos()) * 0.11
        }
        240..360 if (tick / 30).is_multiple_of(2) => Vec3::NEG_Z * 0.11,
        240..360 => Vec3::Z * 0.11,
        360..450 => Vec3::ZERO,
        _ => Vec3::X * 5.0,
    }
}

/// Eight seconds of a player who cannot make up their mind: a way and a pace drawn at random, kept
/// for a moment, and a jump now and then.
fn wander(mut seed: u64) -> Vec<(Vec3, bool)> {
    let mut draw = |of: u16| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as u16 % of
    };
    let mut ways = Vec::new();
    while ways.len() < 500 {
        let round = f32::from(draw(360)).to_radians();
        let pace = [0.0, 0.11, 1.45, 5.0, 5.0][usize::from(draw(5))];
        let way = Vec3::new(round.sin(), 0.0, round.cos()) * pace;
        ways.push((way, draw(5) == 0));
        ways.extend((0..3 + draw(40)).map(|_| (way, false)));
    }
    ways
}

/// What a walk showed at its worst.
#[derive(Debug, Default)]
struct Worst {
    inside: (f32, String, u16),
    stretch: (f32, u16),
    through: (usize, f32, u16),
}

/// Take a hero along ways, each with whether to jump there.
fn walk(hero: &mut Hero, ways: impl IntoIterator<Item = (Vec3, bool)>) -> Worst {
    let mut worst = Worst::default();
    for (tick, (way, jumps)) in (0_u16..).zip(ways) {
        if jumps && hero.on_floor {
            hero.jump();
        }
        hero.go(way);
        let hung = hero.cloak.hung().expect("it swings");
        if hung.inside > worst.inside.0 {
            worst.inside = (hung.inside, hung.limb.to_owned(), tick);
        }
        if hung.stretch > worst.stretch.0 {
            worst.stretch = (hung.stretch, tick);
        }
        if tick % 11 == 0 {
            let (count, by) = hero.through();
            if count > worst.through.0 {
                worst.through = (count, by, tick);
            }
        }
    }
    worst
}

/// As a game maker sees it: no leg, arm or back shows through, and it is no rubber, whatever the hero
/// does.
fn stays_outside(ticks: u16, way: fn(u16) -> Vec3, jumps: &[u16]) {
    let ways = (0..ticks).map(|tick| (way(tick), jumps.contains(&tick)));
    let worst = walk(&mut Hero::new(Vec3::ZERO), ways);
    assert!(worst.inside.0 < 0.01, "{worst:?}");
    assert!(worst.through.0 <= 2, "{worst:?}");
    assert!(worst.stretch.0 < 0.15, "{worst:?}");
}

#[test]
fn the_cloak_stays_outside_the_body() {
    stays_outside(660, course, &[]);
}

#[test]
fn the_cloak_stays_outside_a_body_that_circles() {
    stays_outside(400, eight, &[]);
}

#[test]
fn the_cloak_stays_outside_a_body_that_turns_and_jumps() {
    stays_outside(540, yard, &[380, 480]);
}

/// The kernel was tuned on the routes above, and not on this one. Of 25 such routes it is the one
/// that shows most of the body.
#[test]
fn the_cloak_stays_outside_a_body_steered_at_random() {
    let worst = walk(&mut Hero::new(Vec3::ZERO), wander(0x5384_5412_7B09_6493));
    assert!(worst.inside.0 < 0.02, "{worst:?}");
    assert!(worst.through.0 <= 3, "{worst:?}");
    assert!(worst.stretch.0 < 0.2, "{worst:?}");
}

/// Ten seconds after its wearer is frozen no vertex moves by a millimetre in a second.
#[test]
fn it_comes_to_rest() {
    for running in [60, 200, 330] {
        let mut hero = Hero::new(Vec3::ZERO);
        for tick in 90..90 + running {
            hero.go(course(tick));
        }
        // Frozen where it is, mid-stride.
        hero.velocity = Vec3::ZERO;
        let still = |hero: &mut Hero| {
            let stands = Stands {
                joints: &hero.pose.model,
                turned: hero.turned(),
                floor: Some(0.0),
            };
            hero.cloak.step(Went::NOWHERE, stands, Vec3::ZERO, DT);
        };
        (0..600).for_each(|_| still(&mut hero));
        let before = hero.sheet();
        let mut most = 0.0_f32;
        for _ in 0..60 {
            still(&mut hero);
            let moved = hero
                .sheet()
                .iter()
                .zip(&before)
                .map(|(a, b)| a.distance(*b))
                .fold(0.0, f32::max);
            most = most.max(moved);
        }
        assert!(most < 0.001, "after {running} ticks of running: {most} m");
    }
}

/// Whether a joint is one of a leg's, or the toe that hangs from it.
fn of_a_leg(joint: u32) -> bool {
    let legs = PERSON.gaits.set().legs();
    let leg = |joint: u32| legs.iter().any(|leg| leg.chain().contains(&joint));
    leg(joint) || leg(PERSON.skeleton.joints()[joint as usize].parent)
}

/// Put elsewhere, a body is in the pose it was in, whatever it was in the middle of. Its feet find
/// the ground there.
#[test]
fn a_body_that_is_put_elsewhere_goes_on_in_its_stride() {
    let there = Published::new(Vec3::new(900.0, 0.0, 70.0), 1.0).supported(Support::Ground);
    for ticks in (91..200).step_by(3) {
        let mut hero = Hero::new(Vec3::ZERO);
        (90..ticks).for_each(|tick| hero.go(course(tick)));
        let before = std::mem::take(&mut hero.pose.model);
        hero.body.put(&PERSON.gaits, there);
        hero.body.pose(&PERSON.gaits, 1.0, &mut hero.pose);
        for (joint, (was, is)) in (0_u32..).zip(before.iter().zip(&hero.pose.model)) {
            if of_a_leg(joint) {
                continue;
            }
            // A hand goes as far in the first tick of a change of gait.
            let moved = was.w_axis.distance(is.w_axis);
            assert!(moved < 0.05, "tick {ticks}: joint {joint} by {moved} m");
        }
    }
}

/// A jump takes the body along from where the last picture had it, also out of the middle of a stop
/// or a turn on the spot, when its weight is on one leg.
#[test]
fn a_jump_does_not_jerk_the_body() {
    let mut start = Pose::default();
    for leaves in (4..100).step_by(3) {
        let mut hero = Hero::new(Vec3::ZERO);
        (90..130).for_each(|tick| hero.go(course(tick)));
        for tick in 0..leaves {
            // A stop, and then a quarter turn.
            hero.go(if tick == 50 {
                Vec3::X * 0.11
            } else {
                Vec3::ZERO
            });
        }
        let before = hero.pose.model.clone();
        hero.jump();
        hero.go(Vec3::ZERO);
        hero.body.pose(&PERSON.gaits, 0.0, &mut start);
        for (joint, (was, is)) in (0_u32..).zip(before.iter().zip(&start.model)) {
            if !of_a_leg(joint) {
                let moved = was.w_axis.distance(is.w_axis);
                assert!(
                    moved < 0.001,
                    "{leaves} ticks on: joint {joint} by {moved} m"
                );
            }
        }
    }
}

/// Put elsewhere and turned, it hangs in the same folds, and goes on as if nothing had happened.
#[test]
fn it_goes_along_when_its_wearer_is_put_elsewhere() {
    let mut hero = Hero::new(Vec3::ZERO);
    (90..180).for_each(|tick| hero.go(course(tick)));
    let before = hero.sheet();
    let turned = 2.0_f32;
    (hero.at, hero.heading) = (Vec3::new(1000.0, 0.0, -400.0), hero.heading + turned);
    let stands = Stands {
        joints: &hero.pose.model,
        turned: hero.turned(),
        floor: Some(0.0),
    };
    hero.cloak.step(put(turned), stands, Vec3::ZERO, DT);
    let turn = Mat4::from_rotation_y(turned);
    let off = |hero: &mut Hero, was: &[Vec3]| {
        let now = hero.sheet();
        let now = now.iter().zip(was);
        now.map(|(now, was)| now.distance(turn.transform_point3(*was)))
            .fold(0.0, f32::max)
    };
    let jumped = off(&mut hero, &before);
    assert!(jumped < 0.001, "{jumped} m");
}

/// Four seconds for a recording: stand, run, turn right about, run a circle and stop.
fn recorded(tick: u16) -> Vec3 {
    match tick {
        ..20 | 180.. => Vec3::ZERO,
        20..80 => Vec3::NEG_Z * 5.0,
        80..120 => Vec3::Z * 5.0,
        120..180 => {
            let round = f32::from(tick - 120) / 60.0 * std::f32::consts::PI;
            Vec3::new(round.sin(), 0.0, round.cos()) * 5.0
        }
    }
}

/// Write what `examples/deformables-run` replays, into the two files that the environment names.
#[test]
#[ignore = "run by scripts/deformables_conformance.py record"]
fn record() {
    let mut out = Vec::new();
    let rig = PERSON.cloak.rig();
    let full = rig.points(ClothLevel::Full);
    let short = |value: f32| ((value * 8192.0).round() as i16).to_le_bytes();
    let places = |out: &mut Vec<u8>, at: Vec3| {
        out.extend(at.to_array().into_iter().flat_map(short));
    };
    let ticks = 240_u16;
    for count in [
        rig.points(ClothLevel::Coarse),
        full,
        rig.limbs().len(),
        rig.held().len(),
        usize::from(ticks),
    ] {
        out.extend((count as u32).to_le_bytes());
    }
    out.extend(rig.scale().to_le_bytes());
    out.extend((rig.reach() * rig.scale()).to_le_bytes());
    out.extend(
        rig.rest()
            .iter()
            .flatten()
            .flat_map(|value| value.to_le_bytes()),
    );
    let mut hero = Hero::new(Vec3::ZERO);
    hero.cloak.places().for_each(|at| places(&mut out, at));
    let radii = rig.limbs().iter().flat_map(|limb| limb.radii);
    out.extend(radii.flat_map(|radius| (radius * rig.scale()).to_le_bytes()));
    let held: Vec<_> = rig.held().iter().map(|held| held.point).collect();
    let index = |point: u32| (point as u16).to_le_bytes();
    out.extend(held.iter().copied().flat_map(index));
    out.extend(rig.room().iter().copied().flat_map(short));
    for level in [ClothLevel::Coarse, ClothLevel::Full] {
        let lengths = [rig.threads(level), rig.bends(level), rig.leashes(level)];
        for count in lengths
            .map(<[_]>::len)
            .into_iter()
            .chain([rig.faces(level).len()])
        {
            out.extend((count as u32).to_le_bytes());
        }
        for length in lengths.into_iter().flatten() {
            out.extend(length.points.into_iter().flat_map(index));
            out.extend(length.rest.to_le_bytes());
        }
        out.extend(rig.faces(level).iter().flatten().copied().flat_map(index));
    }
    let vector = |at: thrum_sim3d::Vector3| {
        Vec3::from([at.x, at.y, at.z].map(|value| f32::from_bits(value.to_bits())))
    };
    for tick in 0..ticks {
        let (at, heading) = (hero.at, hero.heading);
        hero.go(recorded(tick));
        let went = went(hero.at - at, hero.heading - heading, DT);
        places(&mut out, vector(went.by));
        let [sine, cosine] = went.turned.map(|value| f32::from_bits(value.to_bits()));
        out.extend([sine, cosine, 1.0].into_iter().flat_map(short));
        let cloth = hero.cloak.cloth().expect("it swings");
        for end in cloth.limbs().iter().flat_map(|limb| limb.ends) {
            places(&mut out, vector(end));
        }
        for &point in &held {
            places(&mut out, vector(cloth.places()[point as usize]));
        }
    }
    let file = |name| std::env::var(name).expect("a file to write");
    std::fs::write(file("THRUM_CLOAK_RECORDING"), out).expect("a recording");
    let [skeleton, gaits] = [&PERSON.joints[..], PERSON.gaits.set().bytes()];
    let long = (skeleton.len() as u32).to_le_bytes();
    let person = [&long[..], skeleton, gaits].concat();
    std::fs::write(file("THRUM_CLOAK_PERSON"), person).expect("a person");
}

/// A cloak that comes into view on somebody who runs streams already, and goes on as one that they
/// have worn all along.
#[test]
fn it_starts_as_if_it_had_always_been_there() {
    let [mut along, mut seen] = [(); 2].map(|()| {
        let mut hero = Hero::new(Vec3::ZERO);
        (0..200).for_each(|_| hero.go(Vec3::NEG_Z * 5.0));
        hero
    });
    seen.start();
    let middle = |hero: &Hero| {
        let places: Vec<_> = hero.cloak.places().collect();
        // How it sways from side to side is chance: only its height and how far it streams count, and
        // in a run that middle goes 8 cm up and down by itself.
        (places.iter().sum::<Vec3>() / places.len() as f32).with_x(0.0)
    };
    for tick in 0..60 {
        let [was, now] = [&along, &seen].map(middle);
        assert!(was.distance(now) < 0.1, "tick {tick}: {was} and {now}");
        assert!(now.z > 0.2, "tick {tick}: it streams behind: {now}");
        along.go(Vec3::NEG_Z * 5.0);
        seen.go(Vec3::NEG_Z * 5.0);
    }
}
