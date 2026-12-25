use glam::{Mat4, Vec3};
use thrum_scenery::{By, Hull};

use super::{Form, Part, Role, fewer, hull, named, study};

/// The twelve triangles of an upright box, facing out.
fn block(low: [f32; 3], high: [f32; 3]) -> Vec<[Vec3; 3]> {
    let at = |corner: usize| {
        let of = |axis: usize| {
            if corner >> axis & 1 == 0 {
                low[axis]
            } else {
                high[axis]
            }
        };
        Vec3::new(of(0), of(1), of(2))
    };
    [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ]
    .iter()
    .flat_map(|&[a, b, c, d]| [[at(a), at(b), at(c)], [at(a), at(c), at(d)]])
    .collect()
}

fn part(role: Role, triangles: Vec<[Vec3; 3]>) -> Part {
    Part {
        role,
        triangles,
        axes: Mat4::IDENTITY,
    }
}

fn gateway() -> Vec<[Vec3; 3]> {
    let mut soup = block([-2.0, 0.0, 0.0], [-1.0, 3.0, 0.5]);
    soup.extend(block([1.0, 0.0, 0.0], [2.0, 3.0, 0.5]));
    soup.extend(block([-2.0, 3.0, 0.0], [2.0, 4.0, 0.5]));
    soup
}

/// A ball of many triangles.
fn ball(radius: f32, rings: u32) -> Vec<[Vec3; 3]> {
    let at = |ring: u32, side: u32| {
        let down = std::f32::consts::PI * ring as f32 / rings as f32;
        let round = std::f32::consts::TAU * (side % (rings * 2)) as f32 / (rings * 2) as f32;
        Vec3::new(
            down.sin() * round.cos(),
            down.cos(),
            -down.sin() * round.sin(),
        ) * radius
    };
    let mut soup = Vec::new();
    for ring in 0..rings {
        for side in 0..rings * 2 {
            let [a, b] = [at(ring, side), at(ring, side + 1)];
            let [c, d] = [at(ring + 1, side), at(ring + 1, side + 1)];
            soup.extend([[a, c, b], [b, c, d]]);
        }
    }
    soup
}

fn inside(hull: &Hull, point: Vec3) -> bool {
    hull.faces.iter().all(|face| {
        let [a, b, c] = [0, 1, 2].map(|at| Vec3::from(hull.corners[usize::from(face[at])]));
        (point - a).dot((b - a).cross(c - a).normalize()) <= 1e-3
    })
}

fn sound(hull: &Hull) {
    assert!(hull.corners.len() <= hull::CORNERS);
    let middle = hull.corners.iter().copied().map(Vec3::from).sum::<Vec3>();
    assert!(inside(hull, middle / hull.corners.len() as f32));
    let edges: usize = hull.faces.iter().map(Vec::len).sum::<usize>() / 2;
    assert_eq!(
        hull.corners.len() + hull.faces.len(),
        edges + 2,
        "Euler's count of a solid without a hole: {hull:?}"
    );
}

#[test]
fn a_gateway_is_open_where_it_looks_open() {
    let study = study("gate", &[part(Role::Looks, gateway())]);
    assert_eq!(study.solids.by, By::Triangles);
    assert!(study.solids.away <= 0.0);
    let surface = study.solids.surface.expect("a surface");
    assert_eq!(surface.triangles.len(), 36);
    // One that is carried about is three hulls with the way between them.
    assert_eq!(study.solids.hulls.len(), 3);
    study.solids.hulls.iter().for_each(sound);
    let through = Vec3::new(0.0, 1.0, 0.25);
    assert!(!study.solids.hulls.iter().any(|hull| inside(hull, through)));
    let post = Vec3::new(-1.5, 1.0, 0.25);
    assert!(study.solids.hulls.iter().any(|hull| inside(hull, post)));
    assert!(study.hollow < 0.01, "{}", study.hollow);
}

#[test]
fn a_block_is_six_faces_and_eight_corners() {
    let study = study(
        "block",
        &[part(Role::Looks, block([0.0; 3], [2.0, 1.0, 3.0]))],
    );
    let [hull] = &study.solids.hulls[..] else {
        panic!("one hull");
    };
    sound(hull);
    assert_eq!((hull.corners.len(), hull.faces.len()), (8, 6));
}

#[test]
fn a_ball_of_many_triangles_keeps_its_place_with_fewer() {
    let soup = ball(0.5, 48);
    let (surface, away) = fewer::surface(&soup);
    assert!(
        surface.triangles.len() * 4 < soup.len(),
        "{}",
        surface.triangles.len()
    );
    assert!(away <= 0.01, "{away}");
    for corner in &surface.corners {
        assert!((Vec3::from(*corner).length() - 0.5).abs() < 0.01);
    }
    let study = study("ball", &[part(Role::Looks, soup)]);
    assert_eq!(study.solids.by, By::Fewer);
    let [hull] = &study.solids.hulls[..] else {
        panic!("one hull for a ball");
    };
    sound(hull);
    assert!(hull.corners.len() >= 24);
}

#[test]
fn a_bucket_holds_what_is_put_in_it() {
    // Four walls and a floor.
    let mut soup = block([-0.5, 0.0, -0.5], [0.5, 0.1, 0.5]);
    soup.extend(block([-0.5, 0.1, -0.5], [-0.4, 1.0, 0.5]));
    soup.extend(block([0.4, 0.1, -0.5], [0.5, 1.0, 0.5]));
    soup.extend(block([-0.4, 0.1, -0.5], [0.4, 1.0, -0.4]));
    soup.extend(block([-0.4, 0.1, 0.4], [0.4, 1.0, 0.5]));
    let study = study("bucket", &[part(Role::Looks, soup)]);
    let hulls = &study.solids.hulls;
    assert!((2..=hull::HULLS).contains(&hulls.len()), "{}", hulls.len());
    hulls.iter().for_each(sound);
    let within = Vec3::new(0.0, 0.6, 0.0);
    assert!(!hulls.iter().any(|hull| inside(hull, within)));
}

#[test]
fn a_sheet_has_a_hull_with_a_little_depth_and_a_line_has_none() {
    let sheet = vec![
        [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0)],
        [Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0), Vec3::Z],
    ];
    let points: Vec<_> = sheet.iter().flatten().map(|at| at.as_dvec3()).collect();
    sound(&hull::around(&points, 0.0).expect("a slab"));
    assert!(hull::around(&[Vec3::ZERO.as_dvec3(), Vec3::X.as_dvec3()], 0.0).is_none());
}

#[test]
fn what_the_maker_marks_is_solid_and_nothing_else() {
    let looks = || part(Role::Looks, ball(1.0, 24));
    let own = part(Role::Unseen(Form::Hull), block([-1.0; 3], [1.0; 3]));
    let study_own = study("rock", &[looks(), own]);
    assert_eq!(study_own.solids.by, By::Maker);
    assert_eq!(study_own.solids.hulls.len(), 1);
    assert_eq!(study_own.solids.surface.expect("a box").triangles.len(), 12);
    let air = study("mist", &[part(Role::Air, ball(1.0, 24))]);
    assert_eq!((air.solids.surface, air.solids.hulls.len()), (None, 0));
    let boxed = study(
        "crate",
        &[part(Role::Marked(Form::Box), ball(1.0, 24)), looks()],
    );
    assert_eq!(boxed.solids.surface.expect("a box").triangles.len(), 12);
}

#[test]
fn names_say_what_other_engines_have_them_say() {
    for (name, role, whose) in [
        ("House", Role::Looks, "House"),
        ("House.001", Role::Looks, "House.001"),
        ("UCX_House", Role::Unseen(Form::Hull), "House"),
        ("ucx_House_02", Role::Unseen(Form::Hull), "House_02"),
        ("UBX_Door.003", Role::Unseen(Form::Hull), "Door"),
        ("Wall-col", Role::Marked(Form::Triangles), "Wall"),
        ("Wall-colonly.012", Role::Unseen(Form::Triangles), "Wall"),
        ("Rock-convcolonly", Role::Unseen(Form::Hull), "Rock"),
        ("Rock-CONVCOL", Role::Marked(Form::Hull), "Rock"),
        ("Scale man-noimp", Role::Out, "Scale man"),
        ("Protocol", Role::Looks, "Protocol"),
        ("", Role::Looks, ""),
    ] {
        assert_eq!(named(name), (role, whose), "{name}");
    }
}
