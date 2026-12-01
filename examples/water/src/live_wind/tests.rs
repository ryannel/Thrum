use super::*;

#[test]
fn high_lake_preset_edits_keep_the_named_target_at_identical_physical_values() {
    let route = Route::HighLakeCraft;
    let mut model = Controls::new();
    let sliders =
        WindControls::declare(&mut model, Wind::Trade, route, OverlaySelection::default()).unwrap();
    let values = |model: &Controls| sliders.values.map(|slider| model.get(slider).to_bits());
    let at_start = values(&model);
    assert_eq!(model.text_of(sliders.preset), "trade");

    model
        .edit_value(sliders.preset.id(), Value::Text("strong".into()))
        .unwrap();
    assert_eq!(model.text_of(sliders.preset), "strong");
    assert_eq!(values(&model), at_start);

    let report = model
        .apply_file(r#"{"wind.speed":13,"wind.preset":"trade"}"#)
        .unwrap();
    assert_eq!(report.problems.len(), 0, "{report}");
    assert_eq!(model.text_of(sliders.preset), "trade");
    assert_eq!(values(&model), at_start);

    let report = model
        .apply_file(r#"{"wind.speed":12,"wind.preset":"strong"}"#)
        .unwrap();
    assert_eq!(report.problems.len(), 0, "{report}");
    assert_eq!(model.text_of(sliders.preset), "custom");

    let trade = prepare(route, Target::Named(Wind::Trade)).unwrap();
    for target in PRESETS
        .map(Target::Named)
        .into_iter()
        .chain([Target::Custom([12.0, 13.0, 0.8, 9.0, 20.0])])
    {
        let prepared = prepare(route, target).unwrap();
        thrum_sea_model::Transition::new(
            trade.sea.spectrum().clone(),
            prepared.sea.spectrum().clone(),
            0.0,
            RESPONSE_SECONDS,
        )
        .expect("all high-lake targets preserve the startup wave identities");
    }
}

#[test]
fn worker_prepares_the_authored_shelter_energy_with_the_wave_target() {
    let route = Route::HighLakeCraft;
    let target = Target::Named(Wind::Strong);
    let trade = prepare(route, Target::Named(Wind::Trade)).unwrap();
    let strong = prepare(route, target).unwrap();
    let [trade_lake, trade_pond] = trade.shelter.as_slice() else {
        panic!("lake and pond")
    };
    let [strong_lake, strong_pond] = strong.shelter.as_slice() else {
        panic!("lake and pond")
    };
    let [local, exposed] = trade_lake.variances();
    assert_eq!(local[1].to_bits(), exposed[1].to_bits());
    assert_eq!(
        exposed[1].to_bits(),
        trade.sea.spectrum().cascades[0].variance().to_bits()
    );
    assert_eq!(
        strong_lake.gains().map(f64::to_bits),
        thrum_water_model::shelter(&target.forcing(route), crate::island::ISLAND_BASIN_FETCH[0])
            .unwrap()
            .map(f64::to_bits)
    );
    assert_eq!(trade_pond.variances(), strong_pond.variances());
    assert!(trade_lake.blend(*strong_lake, 0.5).gains()[1] > strong_lake.gains()[1]);
    assert!(trade_lake.blend(*strong_lake, 0.5).gains()[1] < 1.0);
}

#[test]
fn the_same_drag_can_admit_or_coalesce_the_middle_target() {
    let route = Route::HighLakeCraft;
    let initial = prepare(route, Target::Named(Wind::Calm)).unwrap();
    let run = |delays| {
        let schedule = PreparedSchedule::new(route, delays).unwrap();
        let mut worker = Worker::new(route, &initial.sea, Some(schedule)).unwrap();
        let mut admitted = Vec::new();
        for tick in 0..12 {
            let input = match tick {
                1 => Some((Wind::Breeze, [0.0, 2.75])),
                3 => Some((Wind::Strong, [0.0, 2.75])),
                5 => Some((Wind::Gale, [0.25, 2.7])),
                _ => None,
            };
            if let Some((wind, stage)) = input {
                worker.request(Request {
                    revision: tick,
                    target: Target::Named(wind),
                    stage,
                });
            }
            if let Some((request, prepared)) = worker.take_ready(tick) {
                assert_eq!(prepared.unwrap().shelter.len(), 2);
                admitted.push((tick, request.revision, request.stage.map(f32::to_bits)));
            }
            worker.start_pending(tick);
        }
        admitted
    };
    let old = [0.0_f32, 2.75].map(f32::to_bits);
    let new = [0.25_f32, 2.7].map(f32::to_bits);
    assert_eq!(run([1, 1, 1]), [(2, 1, old), (4, 3, old), (6, 5, new)]);
    assert_eq!(run([5, 1, 1]), [(6, 1, old), (7, 5, new)]);
}
