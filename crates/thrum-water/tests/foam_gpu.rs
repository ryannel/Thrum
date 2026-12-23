//! Whitewater transport and endpoint transitions on the submitted Metal field.
use crate::interaction_fixture;

use interaction_fixture::{Fixture, current, plane_beach, terrain};
use thrum_sea_model::Component;

#[derive(Debug)]
struct Patch {
    mass: f64,
    centre: [f64; 2],
    width: f64,
}

fn patch(fixture: &Fixture, stock: usize) -> Patch {
    let (witness, cells) = fixture.foam();
    let side = usize::try_from(witness.side).expect("foam grid");
    let active = usize::try_from(witness.active_side).expect("active foam grid");
    let plane = witness.banks[1] * 2 * side * side;
    let spacing = f64::from(witness.spacing[0]);
    let origin = witness.origins[1][0].map(f64::from);
    let mut mass = 0.0;
    let mut first = [0.0; 2];
    let mut second = 0.0;
    for y in 0..active {
        let row = plane + y * side;
        for (x, value) in cells[row..row + active].iter().enumerate() {
            let value = f64::from(value[stock]);
            let position = [
                u32::try_from(x).expect("foam cell x"),
                u32::try_from(y).expect("foam cell y"),
            ];
            let [wx, wz] = std::array::from_fn(|axis| {
                origin[axis] + (f64::from(position[axis]) + 0.5) * spacing
            });
            mass += value;
            first[0] += value * wx;
            first[1] += value * wz;
            second += value * (wx * wx + wz * wz);
        }
    }
    let centre = if mass > 0.0 {
        first.map(|sum| sum / mass)
    } else {
        [0.0; 2]
    };
    let width = if mass > 0.0 {
        (second / mass - centre[0].powi(2) - centre[1].powi(2))
            .max(0.0)
            .sqrt()
    } else {
        0.0
    };
    Patch {
        mass,
        centre,
        width,
    }
}

fn seed(fixture: &Fixture, spot: [f32; 2], stock: usize) {
    fixture.seed_foam(0, |p| {
        let mut stocks = [0.0; 4];
        if (p[0] - spot[0]).abs().max((p[1] - spot[1]).abs()) <= 0.25 {
            stocks[stock] = 0.25;
        }
        stocks
    });
}

fn aged_mass(before: f64, ticks: u32) -> f64 {
    before * (-(Fixture::STEP * ticks).as_secs_f64() / 13.0).exp()
}

fn assert_age(after: &Patch, before: &Patch, ticks: u32) {
    let expected = aged_mass(before.mass, ticks);
    assert!(
        (after.mass - expected).abs() < before.mass * 0.000_015,
        "{after:?}, expected mass {expected}"
    );
}

#[test]
fn resizing_active_foam_recovers_both_endpoint_banks() {
    let Some(mut fixture) = Fixture::new_foam(terrain(|_| -8.0), None, [9.0, -2.0]) else {
        return;
    };
    fixture.draw(0);
    let initial = fixture.foam().0;
    assert_eq!(initial.active_side, initial.side);
    assert_eq!(initial.side, 256);

    let interior_spot = [-4.0_f32, 0.0];
    let outer_spot = [-30.0_f32, 0.0];
    fixture.seed_foam(0, |p| {
        let mut stocks = [0.0; 4];
        if (p[0] - interior_spot[0])
            .abs()
            .max((p[1] - interior_spot[1]).abs())
            <= 0.25
        {
            stocks[2] = 0.25;
        }
        if (p[0] - outer_spot[0])
            .abs()
            .max((p[1] - outer_spot[1]).abs())
            <= 0.25
        {
            stocks[3] = 0.25;
        }
        stocks
    });

    let seeded_interior = patch(&fixture, 2);
    let seeded_outer = patch(&fixture, 3);
    assert!(seeded_interior.mass > 0.0, "{seeded_interior:?}");
    assert!(seeded_outer.mass > 0.0, "{seeded_outer:?}");

    let mut previous = initial;
    let mut kept = seeded_interior;
    for (side, tick) in [(128, 8), (256, 24)] {
        fixture.foam_quality("water.foam_level_size", side);
        fixture.draw(tick);
        let resized = fixture.foam().0;
        assert_eq!(resized.active_side, side);
        assert_eq!(resized.side, previous.side);
        assert_eq!(resized.report.resets, previous.report.resets);
        assert_eq!(resized.report.ticks, [tick; 2]);

        let resampled = patch(&fixture, 2);
        assert!(
            (resampled.mass - kept.mass).abs() < 1e-6,
            "side {side}: resampled {resampled:?}, expected mass {}",
            kept.mass
        );
        for axis in 0..2 {
            assert!(
                (resampled.centre[axis] - kept.centre[axis]).abs() < 1e-6,
                "side {side}: resampled {resampled:?}, expected centre {:?}",
                kept.centre
            );
        }
        let outer = patch(&fixture, 3);
        assert!(
            outer.mass == 0.0,
            "side {side}: outer patch should be dropped, got {outer:?}"
        );

        fixture.draw(tick + 8);
        let aged = patch(&fixture, 2);
        assert_age(&aged, &resampled, 8);
        kept = aged;
        previous = fixture.foam().0;
    }
}

#[test]
fn foam_cadence_defers_the_step_and_integrates_the_elapsed_ticks() {
    let Some(mut fixture) = Fixture::new_foam(terrain(|_| -8.0), None, [9.0, -2.0]) else {
        return;
    };
    fixture.draw(0);
    seed(&fixture, [-4.0, 0.0], 2);
    let before = patch(&fixture, 2);
    let (initial, stocks) = fixture.foam();
    fixture.foam_quality("water.foam_cadence", 2);
    fixture.draw(1);
    let (held, quiet_stocks) = fixture.foam();
    assert_eq!(held.report.ticks, [0, 0]);
    assert_eq!(held.report.resets, initial.report.resets);
    assert_eq!(quiet_stocks, stocks, "held frame rewrote the foam banks");
    fixture.draw(2);
    assert_eq!(fixture.foam().0.report.ticks, [0, 2]);
    let stepped = patch(&fixture, 2);
    assert_age(&stepped, &before, 2);
    fixture.foam_quality("water.foam_cadence", 1);
    fixture.draw(3);
    let final_state = fixture.foam().0.report;
    assert_eq!(final_state.ticks, [2, 3]);
    assert_eq!(final_state.resets, initial.report.resets);
    assert_age(&patch(&fixture, 2), &stepped, 1);
    fixture.foam_quality("water.foam_cadence", 2);
    // The impact is consumed by the wake on tick four. Its integrated
    // annulus must reach foam once on tick five even though four held.
    fixture.mailbox().post_impulse(thrum_water_model::Impulse {
        tick: 4,
        id: 27,
        place: [6.0, 0.0],
        vertical: 570.0,
        radius: 0.4,
    });
    let bank = |fixture: &Fixture| {
        let (w, cells) = fixture.foam();
        let stride = w.side as usize;
        let base = 2 * w.banks[1] * stride * stride;
        let spacing = f64::from(w.spacing[0]);
        let [x0, z0] = w.origins[1][0].map(f64::from);
        let mut sum = 0.;
        for j in 0..w.active_side {
            for i in 0..w.active_side {
                let x = x0 + (f64::from(i) + 0.5) * spacing;
                let z = z0 + (f64::from(j) + 0.5) * spacing;
                if (x - 6.).hypot(z) < 1.5 {
                    sum += f64::from(cells[base + (j * w.side + i) as usize][3]);
                }
            }
        }
        sum
    };
    fixture.draw(4);
    assert_eq!(fixture.foam().0.report.ticks, [2, 3]);
    assert_eq!(bank(&fixture), 0.);
    let midpoint = fixture.read();
    fixture.draw(5);
    impact_drift(&fixture, &midpoint);
    let deposited = bank(&fixture);
    assert!(deposited > 0.1, "deposited {deposited}");
    fixture.draw(7);
    assert!(bank(&fixture) < 1.1 * deposited);
    // The impact now carries film beyond its source. Give the shaft
    // the same two-tick cadence on genuinely still water.
    fixture.timeline(2);
    fixture.draw(5);
    fixture.draw(7);
    propeller_cadence(&mut fixture);
    bow_cadence(&mut fixture);
}

// The impact was consumed at the held tick. The two-tick transport
// samples that midpoint's potential together with the wind drift.
fn impact_drift(f: &Fixture, midpoint: &interaction_fixture::Field) {
    let (page, parcels) = f.foam_parcels();
    let spacing = page.spacing[0];
    let [x0, z0] = page.origins[0][0];
    let scale = 2. * Fixture::STEP.as_secs_f32() / spacing;
    let mut peak = 0_f32;
    for z in 0..page.active_side {
        for x in 0..page.active_side {
            let at = [
                x0 + (x as f32 + 0.5) * spacing,
                z0 + (z as f32 + 0.5) * spacing,
            ];
            if (at[0] - 6.).hypot(at[1]) > 1.5 {
                continue;
            }
            let velocity = midpoint.horizontal_velocity(at);
            let shift = parcels[(z * page.side + x) as usize][1];
            for (i, wind) in [9., -2.].into_iter().enumerate() {
                let expected = ((velocity[i] + 0.027 * wind) * scale).clamp(-2., 2.);
                peak = peak.max(velocity[i].abs());
                assert!(
                    (shift[i] - expected).abs() < 2e-5,
                    "at {at:?} drift {shift:?}, axis {i} expected {expected}"
                );
            }
        }
    }
    assert!(peak > 0.1);
}

// Two cells either side of the jet, two stations aft. Estimate the
// liberated power by finite differences of slip power, independently
// of the analytic derivative used for transport. At rest the two
// Gaussian jets carry the whole thrust in their momentum flux.
fn stationary_air(thrust: f64, depth: f64, radius: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let spacing: f64 = 0.25;
    let dt = 2. * Fixture::STEP.as_secs_f64();
    let slip_power = |x: f64| {
        let w = radius + 0.14 * x;
        let image = (-2. * (depth / w).powi(2)).exp();
        let speed = (2. * thrust / (1000. * pi * w * w * (1. + image))).sqrt();
        0.5 * thrust * speed
    };
    let air_work = 1000. * 9.81 * 0.12 * 0.637;
    let at = |x: f64| {
        let dx = 0.001;
        let loss = (slip_power(x - dx) - slip_power(x + dx)) / (2. * dx);
        let width = radius + 0.14 * x;
        let area = width * width + spacing * spacing / 6.;
        let reach = (-(depth / width).powi(2) - 0.25 * spacing * spacing / area).exp();
        let density = loss * reach / (pi * area).sqrt();
        -(-0.065 * dt * density / air_work).exp_m1()
    };
    2. * (at(2. - spacing * 0.5) + at(2. + spacing * 0.5))
}

// Read the shader's own source parcels at the same held cadence. An
// otherwise stationary launch under thrust stirs only the downstream
// side. Without a fresh page that extra drift must be gone next step.
fn propeller_cadence(fixture: &mut Fixture) {
    use thrum_water::foam::{Hull, Propeller};
    let contacts = fixture.contacts.clone().expect("driven hull fixture");
    let hull = Hull {
        place: [4., 4.],
        forward: [1., 0.],
        extent: [2., 0.8],
        velocity: [0.; 2],
        drag_power: 0.,
    };
    let shaft = Propeller {
        thrust: [9000., 0.],
        depth: 0.4,
    };
    let sample = |f: &Fixture| {
        let (w, cells) = f.foam_parcels();
        let [x0, z0] = w.origins[0][0].map(f64::from);
        let spacing = f64::from(w.spacing[0]);
        let mut shifts = [0.; 2];
        let mut air = 0.;
        let mut count = 0;
        for j in 0..w.active_side {
            let z = z0 + (f64::from(j) + 0.5) * spacing;
            if (z - 4.0).abs() >= 0.25 {
                continue;
            }
            for i in 0..w.active_side {
                let x = x0 + (f64::from(i) + 0.5) * spacing;
                if ((x - 2.).abs() - 2.).abs() >= 0.25 {
                    continue;
                }
                let [stocks, movement] = cells[(j * w.side + i) as usize];
                shifts[usize::from(x > 2.)] += movement[0];
                if x < 2. {
                    air += stocks[0];
                }
                count += 1;
            }
        }
        assert_eq!(count, 8);
        (shifts, air)
    };
    contacts.post_with_propellers(8, [(hull, Some(shaft))]);
    fixture.draw(8);
    assert_eq!(fixture.foam().0.report.ticks, [5, 7]);
    contacts.post(9, [hull]);
    fixture.draw(9);
    let (still, before) = sample(fixture);
    assert!((still[0] - still[1]).abs() < 1e-5);
    contacts.post_with_propellers(11, [(hull, Some(shaft))]);
    fixture.draw(11);
    let (running, after) = sample(fixture);
    assert!(
        running[0] < still[0] - 0.1 && (running[1] - still[1]).abs() < 1e-5,
        "downstream and forward shifts {running:?}, held {still:?}"
    );
    // The old stock was an arbitrary area response to slip power.
    // Check the measured volume at the same four downstream cells.
    let expected = stationary_air(
        f64::from(shaft.thrust[0]),
        f64::from(shaft.depth),
        0.25 * f64::from(hull.extent[1]),
    );
    let rise = f64::from(after - before);
    assert!(
        expected > 0. && (rise / expected - 1.).abs() < 0.01,
        "entrained air at stern {before} to {after}, expected rise {expected}"
    );
    fixture.draw(13);
    let (coasting, _) = sample(fixture);
    assert!(
        (coasting[0] - still[0]).abs() < 1e-5,
        "retained stale thrust {coasting:?}"
    );
}

// Continue the same two-tick transport sequence. A submerged shaft
// admits the attached bow, a hold leaves it alone, a hub that clears
// the water for one step keeps it, and an unpowered hull frees the lanes.
fn bow_cadence(f: &mut Fixture) {
    use thrum_water::foam::{Hull, Propeller};
    let contacts = f.contacts.clone().expect("driven hull fixture");
    let hull = Hull {
        place: [0., 0.],
        forward: [1., 0.],
        extent: [2., 0.8],
        velocity: [4., 0.],
        drag_power: 24_000.,
    };
    let shaft = Propeller {
        thrust: [6_000., 0.],
        depth: 0.4,
    };
    // Inspect the submitted parcel tail by tag. Its offset depends on
    // both the shore profile and the crest particle budget.
    let parcels = |f: &Fixture, tags: std::ops::Range<f32>| {
        let (w, cells) = f.foam();
        let beyond = 4 * (w.side as usize).pow(2) + 2;
        cells[beyond..]
            .windows(2)
            .filter(|pair| tags.contains(&pair[1][3]))
            .map(|pair| (pair[0], pair[1]))
            .collect::<Vec<_>>()
    };
    let attached = |f: &Fixture| parcels(f, 512.0..544.0);
    // A sheet climbs under gravity. Half a second of steady running
    // brings every station to the speed its own flow supports.
    let settle = |f: &mut Fixture, from: u64, contact: thrum_water::foam::Contact| {
        for tick in (from..=from + 28).step_by(2) {
            contacts.post_contacts(tick, [contact]);
            f.draw(tick);
        }
    };
    let measured = |yaw| thrum_water::foam::Waterline {
        transom: 0.6,
        areas: [4. * (0.8 - 0.2 * 7. / 33.), 4. * 0.8 * (1. - 7. / 33.)],
        yaw,
    };
    let running = thrum_water::foam::Contact {
        hull,
        propeller: Some(shaft),
        waterline: None,
    };
    let climb = 9.81 * 2. * Fixture::STEP.as_secs_f32() + 1e-3;
    // Clear the earlier jet before testing kinetic head in still water.
    f.timeline(3);
    f.draw(14);
    contacts.post_with_propellers(16, [(hull, Some(shaft))]);
    f.draw(16);
    bow_flux(f, hull);
    // Free spray leaves the same cubic. Its velocity is stored in
    // world space and its vertical speed in quarter metres per second.
    let fans = parcels(f, 448.0..512.0);
    assert!(fans.iter().any(|(_, v)| v[1] > 0.));
    assert!(fans.iter().any(|(_, v)| v[1] < 0.));
    for (p, [u, v, cover, tag]) in fans {
        let x = p[0] / hull.extent[0];
        let width = hull.extent[1] * (1. - x.powi(3));
        assert!((p[2].abs() - width).abs() < 0.001, "fan origin {p:?}");
        let rise = (tag.floor() - 448.) * 0.25;
        let speed2 = (u - hull.velocity[0]).powi(2) + v * v + rise * rise;
        assert!(speed2 <= 16.001 && rise > 0. && cover > 0., "fan {speed2}");
    }
    let fresh = attached(f);
    assert_eq!(fresh.len(), 32);
    assert!(fresh.iter().all(|(_, v)| v[2] <= climb), "{fresh:?}");
    settle(f, 18, running);
    let joined = attached(f);
    assert_eq!(joined.len(), 32);
    // Flat water at rest. The two sides kick outwards, meet at the
    // stem and cannot gain kinetic energy in the frame of the hull.
    for &[(a, left), (b, right)] in joined.as_chunks::<2>().0 {
        assert!((a[0] - b[0]).abs() < 1e-5 && (a[2] + b[2]).abs() < 1e-5);
        assert!(a[1].abs() < 1e-5 && b[1].abs() < 1e-5);
        assert!(left[1] <= 0. && right[1] >= 0.);
        for [x, z, rise, _] in [left, right] {
            assert!(rise >= 0. && x * x + z * z + rise * rise <= 16.001);
        }
    }
    assert!(joined[0].0[2].abs() < 1e-5 && joined[0].1[2] > 1.);
    assert!(joined[30].1[2].abs() < 1e-5);
    // The high edge follows a travelling ripple. Compare the angle
    // relative to the local normal on the cubic entry, leaving out the
    // almost dry stations where the sheet is already transparent.
    let angle = |index: usize| {
        let [u, v, rise, _] = joined[index].1;
        let x = 1. - (index / 2) as f32 / 15.;
        let slope = 3. * hull.extent[1] / hull.extent[0] * x * x;
        let normal = (u * slope + v.abs()) / slope.hypot(1.);
        normal.atan2(rise)
    };
    for (i, (_, velocity)) in joined.iter().enumerate().skip(2) {
        if velocity[2] > 0.2 {
            let change = (angle(i) - angle(i - 2)).abs();
            assert!(change < 0.2, "bow lane {i} kinks by {change} radians");
        }
    }
    contacts.post_with_propellers(47, [(hull, Some(shaft))]);
    f.draw(47);
    assert_eq!(attached(f), joined, "held film emitted new water");
    // The stern lifts out over a crest with the bow still in the water.
    contacts.post_contacts(
        48,
        [thrum_water::foam::Contact {
            propeller: None,
            waterline: Some(measured(0.)),
            ..running
        }],
    );
    f.draw(48);
    let dry = attached(f);
    assert_eq!(dry.len(), 32, "a dry hub dropped the bow sheet");
    for ((_, old), (_, new)) in joined.iter().zip(&dry) {
        assert!(
            (old[2] - new[2]).abs() <= climb,
            "sheet jumped {old:?} {new:?}"
        );
    }
    // A stall longer than the foam's own catch-up does not put it out.
    contacts.post_contacts(60, [running]);
    f.draw(60);
    let resumed = attached(f);
    assert_eq!(resumed.len(), 32);
    let crown =
        |lanes: &[([f32; 4], [f32; 4])]| lanes.iter().map(|(_, v)| v[2]).fold(0_f32, f32::max);
    let (old, new) = (crown(&dry), crown(&resumed));
    assert!(
        old > 2. * climb && new > 0.5 * old,
        "sheet restarted: {old} {new}"
    );
    contacts.post(62, [hull]);
    f.draw(62);
    assert!(
        attached(f).is_empty(),
        "unpowered hull kept an attached sheet"
    );
    // Forward speed stays the same when the shaft yaws. The two
    // shoulders then see different incident velocities and the side
    // that receives the spray reverses with the turn.
    let mut previous: Vec<f32> = Vec::new();
    for (tick, yaw) in [(64, 0.65), (94, -0.65)] {
        let waterline = Some(measured(yaw));
        settle(
            f,
            tick,
            thrum_water::foam::Contact {
                waterline,
                ..running
            },
        );
        let turn = attached(f);
        assert_eq!(turn.len(), 32);
        for (index, (p, v)) in turn.iter().enumerate() {
            let x = 1. - (index / 2) as f32 / 15.;
            let width = 0.8 * (1. - (x * x).midpoint(x.powi(10)));
            let z = if index % 2 == 0 { -width } else { width };
            let speed2 = (4. + yaw * z).powi(2) + (2. * yaw * x).powi(2);
            let work = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            assert!((p[2] - z).abs() < 0.001, "section {index}: {p:?} vs {z}");
            assert!(work <= speed2 + 0.001, "head {index}: {work} vs {speed2}");
        }
        let rises: Vec<_> = turn.iter().map(|(_, v)| v[2]).collect();
        if !previous.is_empty() {
            let mut largest = 0.0_f32;
            for (i, &height) in rises.iter().enumerate() {
                largest = largest.max((height - previous[i]).abs());
            }
            assert!(largest > 0.4, "opposite turns had the same spray {rises:?}");
        }
        previous = rises;
    }
    // Continue the same bow stroke over a rising pulse. With the
    // shaft straight again the normal at the stem is axial. A centred
    // impulse has zero horizontal velocity by symmetry there.
    settle(f, 124, running);
    let point = [2., 0.];
    f.mailbox().post_impulse(thrum_water_model::Impulse {
        tick: 153,
        id: 65,
        place: point.map(f64::from),
        radius: 0.6,
        vertical: -600.,
    });
    contacts.post_with_propellers(154, [(hull, Some(shaft))]);
    f.draw(154);
    let mut field = f.read();
    let [old, new] = field.endpoint.endpoints;
    let top = field.height(point);
    let [u, v] = field.horizontal_velocity(point);
    field.endpoint.endpoints[1] = old;
    let interval = u32::try_from(new.tick - old.tick).expect("short wake interval");
    let heave = (top - field.height(point)) / (Fixture::STEP * interval).as_secs_f32();
    assert!(
        heave > 0.1 && heave < 2.0 && u.hypot(v) < 0.001,
        "incoming {heave}, horizontal {u} {v}"
    );
    let sheet = attached(f);
    assert_eq!(sheet.len(), 32);
    for (_, [axial, side, rise, _]) in &sheet[..2] {
        let expected = 16. + heave * heave;
        let actual = axial * axial + side * side + rise * rise;
        assert!(
            (actual - expected).abs() < 0.008,
            "squared speed {actual} expected {expected}"
        );
    }
}

// The fine bank is empty before the first powered step. Invert the
// saturating birth to integrate the source in square metres per second.
// Submerged air, wave breaking and the stern jet cannot create a fresh
// surface patch at this bow during the same step.
fn bow_flux(f: &Fixture, hull: thrum_water::foam::Hull) {
    let (w, cells) = f.foam_parcels();
    let [x0, z0] = w.origins[0][0].map(f64::from);
    let spacing = f64::from(w.spacing[0]);
    let dt = 2. * Fixture::STEP.as_secs_f64();
    let mut air = [0.; 2];
    let mut film = [0.; 2];
    let mut sweep = [0.; 2];
    for j in 0..w.active_side {
        let z = z0 + (f64::from(j) + 0.5) * spacing;
        let side = usize::from(z > 0.);
        for i in 0..w.active_side {
            let x = x0 + (f64::from(i) + 0.5) * spacing + 0.5 * dt * f64::from(hull.velocity[0]);
            if !(0. ..=f64::from(hull.extent[0])).contains(&x) {
                continue;
            }
            let [stocks, movement] = cells[(j * w.side + i) as usize];
            let flux = -(-f64::from(stocks[1])).ln_1p() * spacing.powi(2) / dt;
            air[side] -= (-f64::from(stocks[0])).ln_1p() * spacing.powi(2) / dt;
            film[side] += flux;
            sweep[side] += flux * f64::from(movement[1]) * spacing / dt;
        }
    }
    let per_side = 0.60 * f64::from(hull.drag_power) / (320. * 3. * 2.);
    let lifting = 0.065 * f64::from(hull.drag_power) / (3. * 2.);
    for side in 0..2 {
        // Eight cells along the forebody bound the quadrature error.
        assert!((film[side] / per_side - 1.).abs() < 0.14, "births {film:?}");
        let watts = air[side] * 1000. * 9.81 * 0.12 * 0.637;
        assert!(
            (watts / lifting - 1.).abs() < 0.14,
            "lift {watts} vs {lifting}"
        );
        let sign = if side == 0 { -1. } else { 1. };
        assert!(sign * sweep[side] > film[side] * 0.2, "sweep {sweep:?}");
    }
}

#[test]
fn wind_transport_and_shift_keep_the_interior_patch() {
    let Some(mut fixture) = Fixture::new_foam(terrain(|_| -8.0), None, [9.0, -2.0]) else {
        return;
    };
    fixture.draw(0);
    assert!(fixture.foam().1.iter().flatten().all(|value| *value == 0.0));
    seed(&fixture, [-4.0, 0.0], 2);
    let before = patch(&fixture, 2);
    let (witness, _) = fixture.foam();
    fixture.move_camera(-4.0);
    fixture.draw(8);
    let after = patch(&fixture, 2);
    let shifted = fixture.foam().0;
    assert_ne!(shifted.origins[1], witness.origins[1]);
    assert_age(&after, &before, 8);
    for (axis, wind) in [9.0, -2.0].into_iter().enumerate() {
        let expected = before.centre[axis] + 0.027 * wind * (Fixture::STEP * 8).as_secs_f64();
        assert!(
            (after.centre[axis] - expected).abs() < 0.000_04,
            "{after:?}, expected {expected}"
        );
    }
    assert!(after.width > before.width);
    for tick in (16..=8 * 151).step_by(8) {
        fixture.draw(tick);
    }
    let faded = patch(&fixture, 2);
    assert!(faded.mass < before.mass * 0.22);
    eprintln!(
        "Metal wind, shift and dispersal: seed {before:?}, shifted {after:?}, 20 s {faded:?}"
    );
}

// A stationary obstruction and a wader with no propeller, far enough
// apart that their source footprints cannot overlap. Recover the work
// from the film and slick on the first step, before advection or decay.
fn unpowered_contacts(f: &mut Fixture) {
    f.timeline(2);
    f.draw(65);
    let post = thrum_water::foam::Hull {
        place: [-8., 0.],
        forward: [1., 0.],
        extent: [0.15, 0.21],
        velocity: [0., 0.],
        drag_power: 0.,
    };
    let wader = thrum_water::foam::Hull {
        place: [8., 0.],
        velocity: [-1., 0.],
        drag_power: 1500.,
        ..post
    };
    f.contacts.as_ref().expect("foam").post(66, [post, wader]);
    f.draw(66);
    let (page, cells) = f.foam_parcels();
    let mut totals = [[0.; 2]; 2];
    for i in 0..page.side * page.side {
        let [air, film, _, slick] = cells[i as usize][0].map(|v| -(-f64::from(v)).ln_1p());
        let x = f64::from(page.origins[0][0][0])
            + (f64::from(i % page.side) + 0.5) * f64::from(page.spacing[0]);
        let swept = if x < 0. {
            film / 0.72
        } else {
            let stern = slick / 0.14;
            (film - 0.80 * stern) / 0.32 + stern
        };
        let total = &mut totals[usize::from(x >= 0.)];
        total[0] += air * 1000. * 9.81 * 0.12 * 0.637;
        total[1] += 0.065 * swept * 320.;
    }
    for [lift, budget] in totals {
        assert!(
            budget > 0. && (lift / budget - 1.).abs() < 0.01,
            "lift {lift}, budget {budget}"
        );
    }
}

#[test]
fn chart_current_carries_material_and_a_dry_patch_only_ages() {
    if let Some(mut fixture) = Fixture::new_foam(current(1.8), None, [0.0; 2]) {
        fixture.draw(0);
        seed(&fixture, [-4.0, 0.0], 2);
        let before = patch(&fixture, 2);
        for tick in (8..=64).step_by(8) {
            fixture.draw(tick);
        }
        let after = patch(&fixture, 2);
        let displacement = after.centre[0] - before.centre[0];
        let expected = 1.8 * (Fixture::STEP * 64).as_secs_f64();
        assert_age(&after, &before, 64);
        assert!(
            (displacement - expected).abs() < 0.000_1,
            "{after:?}, measured {displacement}"
        );
        eprintln!("Metal chart transport: {displacement:.6} m, expected {expected:.6} m");
        unpowered_contacts(&mut fixture);
    }
    if let Some(mut fixture) = Fixture::new_foam(terrain(|x| 0.1 * x), None, [18.0, 6.0]) {
        fixture.draw(0);
        seed(&fixture, [3.0, 0.0], 2);
        let before = patch(&fixture, 2);
        fixture.draw(8);
        let after = patch(&fixture, 2);
        assert_age(&after, &before, 8);
        assert!((after.centre[0] - before.centre[0]).abs() < 1e-8);
        assert!((after.centre[1] - before.centre[1]).abs() < 1e-8);
        assert!((after.width - before.width).abs() < 1e-8);
        eprintln!("Metal stranded film: {before:?} to {after:?}");
    }
}

#[test]
fn a_regular_wave_carries_foam_up_a_plane_beach() {
    let wave = Component {
        wave_vector: [std::f64::consts::TAU / 36.0, 0.0],
        amplitude: 0.8,
        phase: 1.1,
    };
    let Some(mut fixture) = Fixture::new_foam(plane_beach(), Some(wave), [0.0; 2]) else {
        return;
    };
    fixture.draw(0);
    seed(&fixture, [-0.25, 0.0], 3);
    let before = patch(&fixture, 3);
    // No per-frame observation is needed between seeding and the final stock readback.
    for tick in (4..=40).step_by(4) {
        fixture.draw(tick);
    }
    let after = patch(&fixture, 3);
    let delta = after.centre[0] - before.centre[0];
    assert!(delta > 0.12, "swash displacement {delta}, {after:?}");
    let expected = before.mass * (-(Fixture::STEP * 40).as_secs_f64() / 8.0).exp();
    assert!(
        (after.mass - expected).abs() < 0.000_1,
        "{after:?}, expected {expected}"
    );
    eprintln!("Metal plane beach with one regular wave: upslope displacement {delta:.4} m");
}

#[test]
fn eight_tick_hitch_ages_and_transports_once_and_only_submissions_commit() {
    let Some(mut fixture) = Fixture::new_foam(terrain(|_| -8.0), None, [8.0, 0.0]) else {
        return;
    };
    fixture.draw(0);
    seed(&fixture, [-6.0, 0.0], 2);
    let before = patch(&fixture, 2);
    let old = fixture.foam();
    fixture.discard(4);
    fixture.capture();
    let unchanged = fixture.foam();
    assert_eq!(unchanged.0.report.ticks, [0; 2]);
    assert_eq!(old.1, unchanged.1);
    fixture.draw(8);
    let hitched = patch(&fixture, 2);
    assert_age(&hitched, &before, 8);
    assert_eq!(fixture.foam().0.report.ticks, [0, 8]);
    fixture.draw(8);
    assert_eq!(fixture.foam().0.report.ticks, [0, 8]);
    fixture.draw(20);
    assert_eq!(fixture.foam().0.report.dropped_ticks, 4);
    fixture.draw(1);
    assert_eq!(fixture.foam().0.report.ticks, [1; 2]);
    assert!(fixture.foam().1.iter().flatten().all(|value| *value == 0.0));
    fixture.timeline(2);
    fixture.draw(1);
    seed(&fixture, [-6.0, 0.0], 2);
    for tick in 2..=9 {
        fixture.draw(tick);
    }
    let stepped = patch(&fixture, 2);
    assert!(
        (hitched.mass - stepped.mass).abs() < before.mass * 0.000_015,
        "{hitched:?} vs {stepped:?}"
    );
    assert!((hitched.centre[0] - stepped.centre[0]).abs() < 0.000_04);
    assert!(
        (hitched.centre[0] - before.centre[0] - 0.027 * 8.0 * (Fixture::STEP * 8).as_secs_f64())
            .abs()
            < 0.000_04
    );
    assert!(hitched.mass < before.mass);
    fixture.timeline(3);
    fixture.draw(9);
    assert_eq!(fixture.foam().0.report.ticks, [9; 2]);
    assert!(fixture.foam().1.iter().flatten().all(|value| *value == 0.0));
    seed(&fixture, [-6.0, 0.0], 2);
    fixture.replace_device();
    fixture.draw(10);
    assert_eq!(fixture.foam().0.report.ticks, [10; 2]);
    assert!(fixture.foam().1.iter().flatten().all(|value| *value == 0.0));
    eprintln!("Metal hitch: seed {before:?}, eight at once {hitched:?}, eight singly {stepped:?}");
}

#[test]
fn air_feeds_both_films_over_a_hitch() {
    let Some(mut fixture) = Fixture::new_foam(terrain(|_| -8.0), None, [0.0; 2]) else {
        return;
    };
    let measure = |fixture: &mut Fixture, run: &[u64], air| {
        fixture.draw(0);
        fixture.seed_foam(0, |[x, z]| {
            if (x + 4.0).abs().max(z.abs()) <= 0.25 {
                [air, 0.16, 0.10, 0.0]
            } else {
                [0.0; 4]
            }
        });
        for &tick in run {
            fixture.draw(tick);
        }
        [0, 1, 2].map(|stock| patch(fixture, stock).mass / 4.0)
    };
    let hitched = measure(&mut fixture, &[8], 0.30);
    let stepped = measure(&mut fixture, &[1, 2, 3, 4, 5, 6, 7, 8], 0.30);
    let without_air = measure(&mut fixture, &[8], 0.0);
    for (once, repeated) in hitched.into_iter().zip(stepped) {
        assert!(
            (once - repeated).abs() <= 0.000_003,
            "{hitched:?} vs {stepped:?}"
        );
    }
    assert!(hitched[0] < 0.30 && hitched[1] > without_air[1]);
    assert!(without_air[2] > aged_mass(0.10, 8));
    assert!(hitched[2] > without_air[2] + 0.000_05);
    assert!(0.60 * hitched[0] + hitched[1] + hitched[2] < 0.60 * 0.30 + 0.16 + 0.10);
    eprintln!(
        "Metal air, fresh and aged stocks: hitch {hitched:?}, single steps {stepped:?}, no air {without_air:?}"
    );
}
