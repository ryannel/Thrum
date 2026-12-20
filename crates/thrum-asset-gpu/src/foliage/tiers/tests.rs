//! The tier index on its own: partitions, co-tier sharing, terminal dispersion and sink, and the
//! setup refusals (WP19). No device is opened.

use super::{
    Cover, DEFAULT_DISPERSION, PlantTier, TERMINAL_FADE, TierFault, TierIndex, TierSource,
};
use crate::foliage::{DetailThresholds, FoliageDetailBand, FoliageInstance};

const CROWN_M: f32 = 0.4;
const PIVOT_M: f32 = 0.2;

fn plants(ids: std::ops::Range<u64>) -> Vec<FoliageInstance> {
    ids.map(|id| FoliageInstance {
        id,
        root: [id as f32, 0.0, 0.0],
        scale: 1.0,
        yaw_degrees: 0.0,
    })
    .collect()
}

fn geometry(band: FoliageDetailBand) -> TierSource {
    TierSource::Geometry {
        band,
        crossover_px: None,
        dispersion: None,
    }
}

fn impostor(t: DetailThresholds) -> TierSource {
    TierSource::Impostor {
        max_proj_px: t.transition_high_px,
        hysteresis_px: t.hysteresis_px,
        transition_band_px: (t.transition_low_px, t.transition_high_px),
        crown_height_m: CROWN_M,
        crown_pivot_y_m: PIVOT_M,
    }
}

fn three_tiers(plants: &[FoliageInstance]) -> (TierIndex, Vec<Vec<PlantTier>>) {
    let t = DetailThresholds::default();
    TierIndex::build([
        (
            plants,
            geometry(FoliageDetailBand::full(t, CROWN_M, PIVOT_M)),
        ),
        (
            plants,
            geometry(FoliageDetailBand::reduced(t, CROWN_M, PIVOT_M)),
        ),
        (plants, impostor(t)),
    ])
    .expect("valid tiers")
}

/// Projected sizes from 0 to 600 px in 0.05 px steps, with the band edges themselves.
fn sweep() -> impl Iterator<Item = f32> {
    let t = DetailThresholds::default();
    (0..=12_000).map(|k| k as f32 * 0.05).chain([
        t.full_px,
        t.transition_high_px,
        t.transition_low_px,
    ])
}

/// The tiers' intervals tile `[0, 1)` in order, and every tier holding a non-empty interval
/// is admitted: no hole, no double coverage.
fn assert_partition(covers: &[Cover], px: f32) {
    let mut at = 0.0;
    for (k, cover) in covers.iter().enumerate() {
        if cover.hi > cover.lo {
            assert!(
                cover.admitted,
                "{px} px: tier {k} covers {cover:?} but is not admitted"
            );
            assert_eq!(cover.lo, at, "{px} px: tier {k} leaves a gap or overlaps");
            at = cover.hi;
        }
    }
    assert_eq!(at, 1.0, "{px} px: coverage {covers:?} does not reach 1");
}

#[test]
fn foliage_scale_stability_full_reduced_and_impostor_partition_the_unit_interval() {
    let plants = plants(0..1);
    let (index, tiers) = three_tiers(&plants);
    for px in sweep() {
        for was in [false, true] {
            let covers: Vec<Cover> = tiers
                .iter()
                .map(|batch| index.cover(&[px], batch[0], was))
                .collect();
            assert_partition(&covers, px);
        }
    }
    // Deep inside a band one tier holds everything; across a crossover two tiers share.
    let t = DetailThresholds::default();
    let at = |px: f32| -> Vec<(f32, f32)> {
        tiers
            .iter()
            .map(|b| {
                let c = index.cover(&[px], b[0], false);
                (c.lo, c.hi)
            })
            .collect()
    };
    assert_eq!(at(1000.0), [(0.0, 1.0), (1.0, 1.0), (1.0, 1.0)]);
    assert_eq!(
        at(t.full_px)[0].1,
        0.5,
        "the Full crossover is centred on full_px"
    );
    assert_eq!(at(10.0)[2], (0.0, 1.0));
    let mid = at(f32::midpoint(t.transition_low_px, t.transition_high_px));
    assert!(mid[1].1 > mid[1].0 && mid[2].1 > mid[2].0, "{mid:?}");
}

#[test]
fn foliage_scale_stability_co_tier_batches_share_one_interval() {
    let plants = plants(0..4);
    let t = DetailThresholds::default();
    let full = FoliageDetailBand::full(t, CROWN_M, PIVOT_M);
    let reduced = FoliageDetailBand::reduced(t, CROWN_M, PIVOT_M);
    // Wood and cutout at Full, wood and cutout at Reduced.
    let (index, tiers) = TierIndex::build([
        (plants.as_slice(), geometry(full)),
        (plants.as_slice(), geometry(full)),
        (plants.as_slice(), geometry(reduced)),
        (plants.as_slice(), geometry(reduced)),
    ])
    .expect("valid tiers");
    assert_eq!(tiers[0], tiers[1]);
    assert_eq!(tiers[2], tiers[3]);
    assert_ne!(tiers[0], tiers[2]);
    for px in sweep() {
        for (&wood, &cutout) in tiers[0].iter().zip(&tiers[1]) {
            let wood = index.cover(&[px; 4], wood, true);
            assert_eq!(wood, index.cover(&[px; 4], cutout, true), "{px} px");
        }
    }
}

#[test]
fn foliage_scale_stability_terminal_cutoffs_disperse_by_plant_id() {
    // A lone 7 px band is terminal: it sinks into the root below a cutoff dispersed by ID.
    let band = FoliageDetailBand {
        min_proj_px: 7.0,
        max_proj_px: f32::INFINITY,
        hysteresis_px: 0.5,
        crown_height_m: 0.08,
        crown_pivot_y_m: 0.04,
    };
    let plants = plants(0..64);
    let (index, tiers) = TierIndex::build([(plants.as_slice(), geometry(band))]).expect("valid");
    let (again, _) = TierIndex::build([(plants.as_slice(), geometry(band))]).expect("valid");
    assert_eq!(index, again, "dispersion is deterministic");
    let cutoffs: Vec<f32> = tiers[0]
        .iter()
        .map(|&plant| {
            // The smallest size at which the plant stands whole.
            let mut px = 20.0_f32;
            while index.cover(&[px; 64], plant, false).sink >= 1.0 {
                px -= 0.001;
            }
            px
        })
        .collect();
    let (lo, hi) = cutoffs
        .iter()
        .fold((f32::INFINITY, 0.0_f32), |(a, b), &c| (a.min(c), b.max(c)));
    println!("dispersed cutoffs from {lo:.3} px to {hi:.3} px over 64 plants");
    assert!(lo >= 7.0 * (1.0 - DEFAULT_DISPERSION) - 0.01);
    assert!(hi <= 7.0 * (1.0 + DEFAULT_DISPERSION) + 0.01);
    assert!(
        hi - lo > 7.0 * DEFAULT_DISPERSION,
        "cutoffs must spread: {lo}..{hi}"
    );
}

#[test]
fn foliage_scale_stability_terminal_sink_ramps_monotonically_both_ways() {
    let band = FoliageDetailBand {
        min_proj_px: 7.0,
        max_proj_px: f32::INFINITY,
        hysteresis_px: 0.5,
        crown_height_m: 0.08,
        crown_pivot_y_m: 0.04,
    };
    let plants = plants(0..8);
    let (index, tiers) = TierIndex::build([(plants.as_slice(), geometry(band))]).expect("valid");
    for &plant in &tiers[0] {
        let mut was = false;
        let mut last: Option<f32> = None;
        let mut seen = (false, false);
        // Approach from far (small) to near (large), then retreat.
        let approach: Vec<f32> = (0..=2000).map(|k| k as f32 * 0.01).collect();
        for (leg, path) in [approach.clone(), approach.into_iter().rev().collect()]
            .into_iter()
            .enumerate()
        {
            last = None;
            for &px in &path {
                let cover = index.cover(&[px; 8], plant, was);
                was = cover.admitted;
                let sink = if cover.admitted { cover.sink } else { 0.0 };
                assert!((0.0..=1.0).contains(&sink));
                if let Some(prev) = last {
                    if leg == 0 {
                        assert!(sink >= prev, "approach {px} px: {prev} -> {sink}");
                    } else {
                        assert!(sink <= prev, "retreat {px} px: {prev} -> {sink}");
                    }
                }
                seen.0 |= sink == 0.0;
                seen.1 |= sink > 0.0 && sink < 1.0;
                last = Some(sink);
            }
        }
        assert!(seen.0 && seen.1, "the sink must cross its ramp");
        assert_eq!(last, Some(0.0));
    }
    // Sunk away at the fade's foot.
    const { assert!(TERMINAL_FADE > 0.0 && TERMINAL_FADE < 1.0) };
}

#[test]
fn foliage_scale_stability_tiers_refuse_bad_overrides_and_mismatched_crowns() {
    let plants = plants(0..2);
    let t = DetailThresholds::default();
    let full = FoliageDetailBand::full(t, CROWN_M, PIVOT_M);
    let fault = |sources: Vec<TierSource>| {
        TierIndex::build(sources.into_iter().map(|s| (plants.as_slice(), s))).err()
    };
    let taller = FoliageDetailBand::reduced(t, CROWN_M * 2.0, PIVOT_M);
    let lower = FoliageDetailBand::reduced(t, CROWN_M, PIVOT_M * 0.5);
    assert_eq!(
        fault(vec![geometry(full), geometry(taller)]),
        Some((1, TierFault::CrownReference(0)))
    );
    assert_eq!(
        fault(vec![geometry(full), geometry(lower)]),
        Some((1, TierFault::CrownReference(0)))
    );
    for width in [-1.0, f32::NAN, f32::INFINITY] {
        let source = TierSource::Geometry {
            band: full,
            crossover_px: Some(width),
            dispersion: None,
        };
        assert!(matches!(
            fault(vec![source]),
            Some((0, TierFault::Crossover(_)))
        ));
    }
    for fraction in [-0.1, 1.0, f32::NAN] {
        let source = TierSource::Geometry {
            band: full,
            crossover_px: None,
            dispersion: Some(fraction),
        };
        assert!(matches!(
            fault(vec![source]),
            Some((0, TierFault::Dispersion(_)))
        ));
    }
    for band in [
        (150.0, 100.0),
        (-1.0, 100.0),
        (f32::NAN, 100.0),
        (100.0, f32::NAN),
    ] {
        let source = TierSource::Impostor {
            max_proj_px: 150.0,
            hysteresis_px: 10.0,
            transition_band_px: band,
            crown_height_m: CROWN_M,
            crown_pivot_y_m: PIVOT_M,
        };
        assert!(matches!(
            fault(vec![source]),
            Some((0, TierFault::Crossover(_)))
        ));
    }
    // An impostor with its own crown never conflicts with geometry: geometry sets the reference.
    assert_eq!(
        fault(vec![
            geometry(full),
            TierSource::Impostor {
                max_proj_px: 150.0,
                hysteresis_px: 10.0,
                transition_band_px: (100.0, 150.0),
                crown_height_m: 9.0,
                crown_pivot_y_m: 3.0,
            }
        ]),
        None
    );
}

#[test]
fn foliage_scale_stability_an_invalid_size_admits_no_tier() {
    let plants = plants(0..1);
    let (index, tiers) = three_tiers(&plants);
    for batch in &tiers {
        for was in [false, true] {
            assert!(!index.cover(&[f32::NAN], batch[0], was).admitted);
        }
    }
}
