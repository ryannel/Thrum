use super::{Spread, Vec2, Vec3, kind, launch, time};
use thrum_particles::age_seconds;

#[test]
fn no_drag_is_ballistic_and_the_level_and_lifetime_are_final() {
    let wind = Vec2::new(9.0, -4.0);
    let mut batch = launch(1);
    let mut kind = kind(1);
    kind.gravity = Spread::fixed(10.0);
    let drop = batch.particle(&kind, 1, 0, wind).expect("first drop");
    assert!(drop.at(-0.1).is_none());
    assert_eq!(drop.at(0.0).expect("birth").position, batch.position);
    let peak = drop.at(0.5).expect("apex");
    assert_eq!(peak.position, Vec3::new(-0.5, 1.25, 2.0));
    assert_eq!(peak.velocity, Vec3::X);
    assert_eq!(drop.at(1.0).expect("return").position, 2.0 * Vec3::Z);
    assert!(drop.at(5.99).is_some());
    assert!(drop.at(6.0).is_none());
    batch.level = Some(0.0);
    let bounded = batch.particle(&kind, 1, 0, wind).expect("return to water");
    assert!(bounded.at(1.0).is_some());
    assert!(bounded.at(1.001).is_none());
    batch.position.y = -0.01;
    assert!(
        batch
            .particle(&kind, 1, 0, wind)
            .expect("born under water")
            .at(0.5)
            .is_none()
    );
}

#[test]
fn drag_follows_the_wind_and_matches_a_double_precision_integral() {
    let mut kind = kind(1);
    let wind = Vec2::new(-3.0, 4.0);
    let source = launch(1);
    for drag in [0.00001, 0.0199, 0.02, 0.0201, 0.35, 2.5, 16.0] {
        kind.drag = Spread::fixed(drag);
        let particle = source.particle(&kind, 7, 0, wind).expect("test mist");
        for age in [0.00001, 0.02, 0.5, 1.75, 5.0] {
            let actual = particle.at(age).expect("live");
            let (dt, k) = (f64::from(age), f64::from(drag));
            let w = particle.wind.as_dvec3();
            let velocity = particle.velocity.as_dvec3();
            let air = w - glam::DVec3::Y * f64::from(particle.gravity) / k;
            let position =
                particle.position.as_dvec3() + air * dt - (velocity - air) * (-k * dt).exp_m1() / k;
            let rate = air + (velocity - air) * (-k * dt).exp();
            assert!(
                actual.position.as_dvec3().distance(position) < 0.0001,
                "{drag} {age}: {:?} vs {position}",
                actual.position
            );
            assert!(actual.velocity.as_dvec3().distance(rate) < 0.00002);
        }
        if drag >= 2.5 {
            let rate = particle.at(5.0).expect("live").velocity;
            assert!(rate.with_y(0.0).distance(particle.wind) < 0.0001);
            assert!((rate.y + particle.gravity / drag).abs() < 0.0001);
        }
    }
}

#[test]
fn display_lead_survives_long_runs_and_detached_captures_take_the_endpoint() {
    for tick in [99, (1 << 56) + 99, u64::MAX - 2] {
        let mut sample = time(tick + 1);
        let dist = |t| 20.0 * age_seconds(t, tick);
        sample.display_phase = 0.92;
        sample.alpha = 0.92;
        let first = dist(sample);
        sample.alpha = 1.0;
        sample.display_phase = 1.42;
        let led = dist(sample);
        sample.capture = true;
        assert!((dist(sample) - 1.0 / 3.0).abs() < 1e-6);
        sample.tick += 1;
        sample.capture = false;
        sample.display_phase = 0.92;
        let third = dist(sample);
        for step in [led - first, third - led] {
            assert!((step - 1.0 / 6.0).abs() < 1e-6);
        }
        assert!(age_seconds(sample, tick + 2) < 0.0);
    }
}
