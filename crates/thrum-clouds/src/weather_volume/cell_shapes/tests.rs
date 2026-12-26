use super::{CellShapes, MOST_SPHERES};
use crate::{RowStamp, weather_volume::geometry};
use thrum_cloud_model::{Field, Parameters, Profile, Type};

const PITCH: f64 = 4600.0;
const ROWS: u32 = 128;
const STRIP: u32 = 5;

fn field() -> Field {
    let model = Profile {
        pitch: PITCH,
        puff_fade: 300.0,
        puff_erosion: 0.85,
        period: 1800.0,
        detail_mean: 0.5,
        erosion: 0.61,
    };
    let kind = |depth, deck| Type {
        base: 1600.0,
        depth,
        liquid_water: 0.000_32,
        droplet_radius: 12e-6,
        deck,
        profile: [0.25, 0.47],
    };
    let kinds = vec![kind([1550.0, 2900.0], 0.5), kind([1450.0, 3800.0], 0.0)];
    Field::new(39, model, kinds).expect("a field of puffs")
}

fn stamp(tick: u64) -> RowStamp {
    RowStamp {
        tick,
        // Fast enough that cells are born, turn over and end within the test.
        time: 400.0 + tick as f64 * 8.0,
        parameters: Parameters {
            // A ramp, so that the weather changes the strength of every cell.
            coverage: 0.4 + tick as f64 * 0.001,
            kind: 0.84,
            wind: [10.0, 0.0],
            time_scale: 1.0,
            tower: None,
        },
        procedural_share: 1.0,
    }
}

/// The strip of a map that the refresh of `tick` draws, as the map's own upload asks for it.
fn strip(texel: f64, tick: u64) -> geometry::Region {
    // The window moves a quarter of its width halfway through, as it does behind a traveller.
    let block = texel * f64::from(ROWS) / 4.0;
    let left = if tick < 40 { -2.0 } else { -1.0 } * block;
    let row = u32::try_from(tick).expect("a short test") * STRIP % (ROWS - STRIP);
    geometry::Region {
        pitch: PITCH,
        spacing: texel,
        size: [ROWS, STRIP],
        origin: [left, -2.0 * block + f64::from(row) * texel],
        bin_width: texel * (PITCH / (12.0 * texel)).ceil().max(1.0),
        sampled_centres: true,
        height_origin: 1600.0,
        apron: 0.0,
    }
}

#[test]
fn kept_cells_draw_what_cells_worked_out_afresh_draw() {
    let field = field();
    for texel in [40.0, 160.0, 640.0] {
        let mut kept = CellShapes::default();
        for tick in 0..80 {
            let [ours, fresh] = [&mut kept, &mut CellShapes::default()].map(|shapes| {
                let mut words = Vec::new();
                let region = strip(texel, tick);
                let bins =
                    geometry::append(&mut words, 1 << 20, &field, shapes, &region, stamp(tick))
                        .expect("the strip fits");
                (words, bins.offset, bins.stride)
            });
            assert!(ours == fresh, "tick {tick} of a {texel} m map");
        }
    }
}

#[test]
fn a_cell_is_worked_out_once_while_it_lives() {
    let field = field();
    let mut shapes = CellShapes::default();
    let mut draw = |tick: u64| {
        geometry::append(
            &mut Vec::new(),
            1 << 20,
            &field,
            &mut shapes,
            &strip(640.0, tick % 26),
            // Four weather seconds over the whole test: no cell is born or ends.
            RowStamp {
                time: 400.0 + tick as f64 / 60.0,
                ..stamp(0)
            },
        )
        .expect("the strip fits");
        shapes.kept.len()
    };
    let first = (0..26).map(&mut draw).max().expect("one turn of the map");
    assert!(first > 100, "the map shows cells: {first}");
    let later = (26..260).map(&mut draw).max().expect("nine more turns");
    assert_eq!(later, first, "a later refresh works out no cell again");
}

#[test]
fn a_long_journey_keeps_no_more_than_the_limit_and_what_it_shows() {
    let field = field();
    let mut shapes = CellShapes::default();
    let [mut most, mut held, mut left] = [0; 3];
    for step in 0..150 {
        let region = geometry::Region {
            pitch: PITCH,
            spacing: 100.0,
            size: [256; 2],
            origin: [f64::from(step) * 25_600.0, 0.0],
            bin_width: 800.0,
            sampled_centres: false,
            height_origin: 0.0,
            apron: 0.0,
        };
        geometry::append(
            &mut Vec::new(),
            1 << 20,
            &field,
            &mut shapes,
            &region,
            stamp(0),
        )
        .expect("the region fits");
        most = most.max(shapes.spheres);
        left += usize::from(shapes.kept.len() < held);
        held = shapes.kept.len();
        assert_eq!(
            shapes.spheres,
            shapes
                .kept
                .values()
                .map(|kept| kept.shape.spheres.len())
                .sum::<usize>()
        );
    }
    assert!(left > 0, "the journey leaves cells behind");
    assert!(most <= MOST_SPHERES + 1000, "and kept to the limit: {most}");
}
