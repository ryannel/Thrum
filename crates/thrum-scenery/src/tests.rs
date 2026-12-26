use super::*;

fn scenery() -> Scenery {
    let thing = |name: &str, kind| Thing {
        name: name.to_owned(),
        under: vec!["Street".to_owned()],
        place: Place::default(),
        kind,
        values: vec![
            ("prefab".to_owned(), Value::Words("chest".to_owned())),
            (
                "loot".to_owned(),
                Value::Group(vec![
                    ("gold".to_owned(), Value::Whole(12)),
                    (
                        "open".to_owned(),
                        Value::List(vec![Value::Bool(true), Value::Number(0.5)]),
                    ),
                ]),
            ),
        ],
    };
    Scenery {
        models: vec![Solids {
            model: "gate".to_owned(),
            surface: Some(Surface {
                corners: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                triangles: vec![[0, 1, 2]],
            }),
            hulls: vec![Hull {
                corners: vec![[0.0; 3]; 4],
                faces: vec![vec![0, 1, 2], vec![3, 2, 1]],
            }],
            away: 0.01,
            by: By::Fewer,
            source: 7,
        }],
        levels: vec![Level {
            name: "village".to_owned(),
            models: vec![LevelModel {
                name: "village#House".to_owned(),
                low: [-1.0; 3],
                high: [1.0; 3],
                drawn: true,
            }],
            things: vec![
                thing("Start", Kind::Mark),
                thing(
                    "House.001",
                    Kind::Model {
                        model: 0,
                        solid: Wish::Box,
                    },
                ),
                thing(
                    "Lantern",
                    Kind::Lamp(Lamp {
                        color: [1.0, 0.8, 0.5],
                        candela: 64.0,
                        reach: Some(12.0),
                        cone: None,
                    }),
                ),
                thing(
                    "Over the square",
                    Kind::Camera {
                        tall: 0.8,
                        near: 0.1,
                    },
                ),
            ],
            source: u64::MAX,
        }],
    }
}

#[test]
fn a_file_reads_back_as_it_was_written() {
    let scenery = scenery();
    let bytes = scenery.to_bytes();
    assert_eq!(Scenery::from_bytes(&bytes), Ok(scenery));
}

#[test]
fn a_file_that_is_cut_or_changed_is_refused_and_never_stops_the_reader() {
    let bytes = scenery().to_bytes();
    for cut in 0..bytes.len() {
        assert!(Scenery::from_bytes(&bytes[..cut]).is_err(), "cut at {cut}");
    }
    for at in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 0xff;
        // Many changes are another good file. What counts is that none stops the reader.
        drop(Scenery::from_bytes(&changed));
    }
    let mut old = bytes;
    old[4] = 9;
    assert_eq!(Scenery::from_bytes(&old), Err(Broken::Version(9)));
}

#[test]
fn an_object_reaches_as_far_as_its_farthest_corner() {
    let level = scenery().levels.remove(0);
    let mut house = level.things[1].clone();
    // Its two metres become twenty along x, which a quarter turn about y lays along z.
    house.place = Place {
        at: [3.0, 0.0, -100.0],
        turn: [0.0, 0.5_f32.sqrt(), 0.0, 0.5_f32.sqrt()],
        size: [10.0, 1.0, 1.0],
    };
    assert!((level.reach(&house) - 110.0).abs() < 1e-3);
    let mut start = level.things[0].clone();
    start.place.at = [0.0, -7.0, 2.0];
    assert!((level.reach(&start) - 7.0).abs() < 1e-6);
}
