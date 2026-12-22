use super::*;
use thrum_water_model::{
    Bed, Body, Chart, ChartSamples, End, FlowSample, Gauge, Profile, River, Stage,
};

const N: usize = 97;
const DATUM: Stage = Stage {
    min: 0.,
    max: 0.,
    value: 0.,
};

// Two isolated wet edges and a shelf that floods only at the middle
// survey. A displacement can cross several bed cells in either direction.
fn chart(registered: bool, joined: bool) -> Map {
    let n = N * N;
    let bed = Bed::new(
        [0.13, -0.27],
        0.5,
        [N; 2],
        (0..n)
            .map(|i| {
                let x = (i % N).abs_diff(48);
                let z = i / N;
                if joined && z == 2 && x <= 1 {
                    -6.
                } else if !(4..93).contains(&z) {
                    4.
                } else if x < 5 {
                    -0.5
                } else if x < 10 {
                    0.1
                } else if x < 16 || (z < 32 && x < 25) {
                    0.635
                } else {
                    4.
                }
            })
            .collect(),
    )
    .unwrap();
    let footprint = (0..n)
        .map(|i| {
            let column = i % N;
            (2..95).contains(&(i / N))
                && (if registered { 2..95 } else { 18..79 }).contains(&column)
        })
        .collect();
    let sample = |level| FlowSample {
        levels: vec![level; n],
        currents: vec![[0., 1.]; n],
        loss: vec![0.; n],
        gains: vec![[0.1; 2]; n],
    };
    let base = sample(0.);
    let body = Body {
        name: "reach".into(),
        kind: BodyKind::Chart(Chart {
            levels: base.levels.clone(),
            currents: base.currents.clone(),
            footprint,
            ends: if joined {
                vec![End {
                    body: 0,
                    segment: [[23.63, 0.73], [24.63, 0.73]],
                    length: 2.,
                    mouth: true,
                }]
            } else {
                vec![]
            },
        }),
        level: 0.,
        stage: DATUM,
        fetch: 300.,
        gains: [1.; 4],
    };
    let mut bodies = vec![];
    if joined {
        bodies.push(Body {
            name: "ocean".into(),
            kind: BodyKind::Sea,
            level: -5.,
            ..body.clone()
        });
    }
    bodies.push(body);
    let mut map = Map::prepare(
        bed,
        bodies,
        Profile {
            margin_height: 0.19,
            swash_ratio: 0.7,
        },
    )
    .unwrap();
    if registered {
        map.add_river(River {
            name: "stages".into(),
            gauges: vec![0., 1., 2.],
            gauge: Gauge::Stage(Stage { max: 2., ..DATUM }),
            charts: vec![ChartSamples {
                body: usize::from(joined),
                samples: vec![base, sample(1.), sample(0.)],
                wetting: vec![vec![Some(0.55); n], vec![None; n]],
            }],
        })
        .unwrap();
    }
    map
}

#[test]
fn every_owned_hit_keeps_both_triangles_at_all_gauges() {
    for varying in [false, true] {
        let mut map = chart(varying, false);
        for diagonal in [false, true] {
            let mut geometry = Geometry::default();
            geometry.grid(
                [[-4; 2], [100; 2]],
                0.5,
                1.,
                crate::prepare::RingHole::default(),
                diagonal,
                0.0,
            );
            let original = geometry.indices.clone();
            let vertices = geometry.vertices.clone();
            geometry.compact_chart(&map, 0, 0, 1.25);
            assert_eq!(geometry.vertices, vertices);
            assert!(geometry.indices.len() < original.len() * 4 / 5);
            let retained = geometry.indices.as_chunks::<6>().0;
            let mut next = retained.iter().peekable();
            let mut present = vec![false; vertices.len()];
            for cell in original.as_chunks::<6>().0 {
                if next.peek() == Some(&cell) {
                    present[cell[0] as usize] = true;
                    next.next();
                }
            }
            assert!(next.next().is_none());
            for gauge in [0., 0.55, 0.551, 0.87, 1., 1.33, 2.] {
                if varying {
                    map.set_gauge(0, gauge).unwrap();
                }
                let mut hits = 0;
                for x in 0..192 {
                    for z in 0..192 {
                        let p = [x, z].map(|i| f64::from(i) * 0.25 + 0.07);
                        if map.sample(p).is_none() {
                            continue;
                        }
                        hits += 1;
                        for dx in [-5, 0, 5] {
                            for dz in [-5, 0, 5] {
                                let column = usize::try_from((x + 8 + dx) / 2).unwrap();
                                let row = usize::try_from((z + 8 + dz) / 2).unwrap();
                                assert!(present[105 * row + column], "{p:?} gauge={gauge}");
                            }
                        }
                    }
                }
                if !varying {
                    break;
                }
                if gauge.to_bits() == 1.0_f64.to_bits() {
                    assert!(hits > 10500);
                }
            }
        }
    }
}

#[test]
fn uncertain_reach_and_joins_keep_the_rectangle() {
    for (map, id, reach) in [
        (chart(true, false), 0, f32::INFINITY),
        (chart(true, true), 1, 0.),
    ] {
        let mut mesh = Geometry::default();
        mesh.grid(
            [[0; 2], [96; 2]],
            0.5,
            1.,
            crate::prepare::RingHole::default(),
            false,
            0.0,
        );
        let indices = mesh.indices.clone();
        mesh.compact_chart(&map, id, 0, reach);
        assert_eq!(mesh.indices, indices);
    }
}
