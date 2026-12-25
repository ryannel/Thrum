use super::*;
use crate::{Angle, Color, Rot3, SpriteAsset, Transform3d, Vec3};

const LAID: u32 = MaterialRecord::LAID;

fn pose(at: Transform3d) -> Pose3d {
    Pose3d::sample(at, None, 1.0, false, false)
}

/// Where the pattern has a corner of a piece's box, each part of it from -1 to 1.
fn on_pattern(lie: &Lie, corner: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| corner[axis] / 2.0 * lie.scale[axis] + lie.shift[axis])
}

#[test]
fn the_pattern_of_a_wall_goes_on_from_one_piece_to_the_next() {
    let brick = Material::brick(Color::RED);
    let piece = |at: Transform3d, long: i32| {
        let model = Model::cuboid(long, 3, 0.2).standing().material(brick);
        Covered::new(
            &model,
            [1.0; 3],
            Stands::Level {
                pose: pose(at),
                seed: 9,
            },
        )
        .lie
    };
    let far = Rot3::about_y(Angle::degrees(30));
    let along = far.rotate(Vec3::X);
    let place = |far_along: f32| Transform3d::from(along * crate::num(far_along)).rotated(far);
    let (left, right) = (piece(place(0.0), 4), piece(place(3.0), 2));
    for up in [-1.0, 1.0] {
        let ends = [
            on_pattern(&left, [1.0, up, 1.0]),
            on_pattern(&right, [-1.0, up, 1.0]),
        ];
        for (a, b) in ends[0].iter().zip(ends[1]) {
            assert!((a - b).abs() < 1e-4, "{ends:?}");
        }
    }
    assert!(!left.edged, "no seam shows where they meet");
}

#[test]
fn a_pattern_stands_on_the_foot_of_an_entity_and_meets_itself_round_it() {
    let free = |model: Model| Covered::new(&model, [2.0; 3], Stands::Free { seed: 9 }).lie;
    let crate_of = free(Model::cuboid(1, 1, 1).material(Material::planks(Color::RED)));
    assert_eq!(on_pattern(&crate_of, [-1.0; 3]), [0.0; 3]);
    assert!(crate_of.edged && crate_of.boxed);
    let barrel = Model::cylinder(0.5, 1).material(Material::planks(Color::RED).sized(0.3));
    let round = free(barrel).wrap[0] / 0.3;
    assert!(
        (round - round.round()).abs() < 1e-4 && round > 1.0,
        "{round}"
    );
    // Its own places go along a pipe, however it bends.
    let pipe = Model::pipe([[0, 0, 0], [0, 2, 0], [3, 2, 0]], 0.05);
    assert!(free(pipe.material(Material::rust(Color::GREY))).own);
}

#[test]
fn a_surface_waits_in_its_own_colour_for_a_picture_and_then_shows_it() {
    let mut shown = Shown::new(None, None);
    let catalog = Assets::default();
    let poster = Material::picture(SpriteAsset::new("poster")).and(Color::RED);
    let rock = Material::from(SoilAsset::ROCK);
    for material in [poster, rock] {
        let row = Covered::from(material).record(0.0, &mut shown);
        assert_eq!(row.flags[0] & LAID, 0, "{material:?}");
        assert!(row.base_rgba[0] > row.base_rgba[2], "{row:?}");
    }
    assert!(shown.follow(&catalog), "the soil that Thrum makes is there");
    assert!(!shown.follow(&catalog), "and nothing is new");
    let mut row =
        |material: Material| Covered::from(material).record(0.0, &mut shown).flags[0] & LAID;
    assert_eq!([row(rock), row(poster)], [LAID, 0]);
    assert_eq!(row(Material::brick(Color::RED)), LAID);
    assert_eq!(row(Material::matte(Color::RED)), 0);
    assert_eq!(shown.take_notice(), None);
}

#[test]
fn only_so_many_pictures_are_shown_and_the_rest_are_said() {
    let mut shown = Shown::new(None, None);
    for at in 0..=MOST_PICTURES {
        let name: &'static str = Box::leak(format!("poster{at}").into_boxed_str());
        let poster = Material::picture(SpriteAsset::new(name));
        Covered::from(poster).record(0.0, &mut shown);
        assert_eq!(shown.take_notice().is_some(), at == MOST_PICTURES);
    }
}
