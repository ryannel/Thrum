use super::Sheets;
use glam::Vec3;
use thrum_water_model::{Bed, Body, BodyKind, Map, Profile, Stage};

/// Level ground 64 m across with a hole 8 m wide and 2 m deep in the middle, which this water fills.
fn filled(kind: BodyKind) -> Map {
    let side = 33;
    let heights = (0..side * side)
        .map(|index| {
            let from_middle = |cell: usize| cell.abs_diff(side / 2);
            if from_middle(index % side).max(from_middle(index / side)) <= 2 {
                -2.0
            } else {
                1.0
            }
        })
        .collect();
    let bed = Bed::new([-32.0; 2], 2.0, [side; 2], heights).expect("bed");
    let water = Body {
        name: "Water".into(),
        kind,
        level: 0.0,
        stage: Stage {
            min: 0.0,
            max: 0.5,
            value: 0.0,
        },
        fetch: 8.0,
        gains: [0.0, 0.0, 0.2, 1.0],
    };
    let profile = Profile {
        margin_height: 0.3,
        swash_ratio: 0.7,
    };
    Map::prepare(bed, vec![water], profile).expect("water")
}

fn pond() -> Map {
    filled(BodyKind::Basin { seed: [0.0; 2] })
}

const AT_THE_POND: [f32; 3] = [0.0, 0.0, 0.0];
const AWAY: [f32; 3] = [0.0, 1.0, 40.0];
const BESIDE: [f32; 3] = [0.0, 2.0, 14.0];

/// Whether a view sees water within 15 m of a place.
fn sees(map: &Map, [from, to]: [[f32; 3]; 2], [x, z]: [f32; 2]) -> bool {
    let view = glam::camera::rh::view::look_at_mat4(from.into(), to.into(), Vec3::Y);
    let lens = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.8, 0.1);
    let mut sheets = Sheets::default();
    sheets.record(map, (lens * view).to_cols_array_2d());
    sheets.reach(map, [x - 7.5, z - 7.5], 15.0)
}

#[test]
fn a_pond_behind_the_eye_is_out_of_sight_and_one_around_it_is_not() {
    let map = pond();
    assert!(sees(&map, [BESIDE, AT_THE_POND], [0.0, 5.0]));
    assert!(!sees(&map, [BESIDE, AWAY], [0.0, 5.0]));
    // Under the surface, looking down at the bed.
    let within = [[0.0, -0.5, 0.0], [0.3, -2.0, 0.0]];
    assert!(sees(&map, within, [0.0, 0.0]));
}

#[test]
fn a_pond_reaches_only_the_ground_around_it_and_a_sea_all_of_it() {
    let view = [BESIDE, AT_THE_POND];
    assert!(!sees(&pond(), view, [0.0, 17.0]));
    assert!(sees(&filled(BodyKind::Sea), view, [0.0, 17.0]));
    assert!(sees(&filled(BodyKind::Sea), [BESIDE, AWAY], [500.0, 0.0]));
}
