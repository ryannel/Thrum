use crate::{
    Bed, Body, BodyKind, BreakerSection, Field, Map, Profile, Sheet, Stage, SurfProfile, cut,
};
use thrum_sea_model::{Component, LongWaves};

#[test]
fn trimmed_breaker_keeps_every_crossing_and_the_same_highest_branch() {
    let bed = Bed::new(
        [0.0; 2],
        1.,
        [121, 45],
        (0..=120)
            .map(|i| ((f64::from(i) - 106.) * 0.22).clamp(-9., -1.3))
            .collect::<Vec<_>>()
            .repeat(45),
    )
    .unwrap();
    let wave = Component {
        wave_vector: [0.043_552, 0.032_664],
        amplitude: 2.08,
        phase: -1.3,
    };
    let section = BreakerSection::from_swell(&bed, 0., [0., 22.], [120., 22.], wave).unwrap();
    let run = section.breaker().unwrap();
    let [impact, place, ..] = run.strike().unwrap();
    let entry = run.grid().0;
    let body = Body {
        name: "ocean".into(),
        kind: BodyKind::Sea,
        level: 0.,
        stage: Stage {
            min: 0.,
            max: 0.25,
            value: 0.,
        },
        fetch: 1.0e6,
        gains: [1.; 4],
    };
    let mut map = Map::prepare(
        bed,
        vec![body],
        Profile {
            margin_height: 1.5,
            swash_ratio: 0.7,
        },
    )
    .unwrap();
    map.enable_surf(SurfProfile {
        section,
        ..Default::default()
    })
    .unwrap();
    let mut field = Field {
        layers: std::array::from_fn(|_| LongWaves::new(vec![], 0.).unwrap()),
    };
    let other = Component {
        wave_vector: [0.12, -0.032],
        amplitude: 0.29,
        phase: 0.12,
    };
    let mut nodes = [0usize; 2];
    let mut overhang = false;
    for (stage, components) in [
        (0., vec![other, wave]),
        (0.25, vec![wave]),
        (0., vec![other]),
    ] {
        map.set_stage(0, stage).unwrap();
        field.layers[0] = LongWaves::new(components, 0.83).unwrap();
        let config = map.surf_profile().unwrap().cut;
        for i in 0..24 {
            let z = 17. + 0.41 * f64::from(i);
            let delay = wave.anchored_phase([entry, z], 0.) / wave.frequency();
            let time = delay + impact + 0.07 * f64::from(i - 14);
            let sheet = map.surf_sheet(&field, 0, time).unwrap();
            // Find a material edge travelling back under the lip. A
            // horizontal midpoint there must include the buried branches.
            let fold = (320..450)
                .map(|k| sheet.forward([0.25 * f64::from(k), z]).world[0])
                .collect::<Vec<_>>()
                .windows(2)
                .filter(|pair| pair[0] > pair[1])
                .max_by(|a, b| (a[0] - a[1]).total_cmp(&(b[0] - b[1])))
                .map(|pair| f64::midpoint(pair[0], pair[1]));
            for x in [
                fold.unwrap_or(place - 0.8),
                place - 1.3 + 0.09 * f64::from(i),
                place + 0.25,
                117.25,
                entry + 7.82,
            ] {
                let point = [x, z];
                let full = cut(&sheet, point, config).unwrap();
                let trimmed = sheet.column(point, sheet.reach(point)).unwrap();
                assert_eq!(full.hits, trimmed.hits);
                assert_eq!(full.rest.map(f64::to_bits), trimmed.rest.map(f64::to_bits));
                assert_eq!(full.height.to_bits(), trimmed.height.to_bits());
                overhang |= full.hits >= 3
                    && fold == Some(x)
                    && stage == 0.
                    && field.layers[0].components().len() == 2;
                nodes[0] += full.nodes;
                nodes[1] += trimmed.nodes;
            }
        }
    }
    assert!(overhang);
    assert!(nodes[1] < nodes[0], "{nodes:?}");
}
