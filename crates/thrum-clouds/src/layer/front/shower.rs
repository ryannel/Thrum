//! Open-air detail of the sampled shaft. No persistent particles and no
//! rain receipts. The wind integral and the shaft both come from the tick.
use super::{Front, State};
use thrum_render::contribution::EffectTime;

// Extinction per metre at full concentration for both the shaft and its
// near-field representatives. One sample carries a projected area, not mass.
// Geometric optics with a 1 mm effective radius.
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded coefficient for the GPU"
)]
pub(super) const EXTINCTION: f32 = (3.0 * Front::RAIN_WATER / (2. * 1000. * 0.001)) as f32;
const SIDE: f64 = 16.0;
const SHUTTER: f32 = 1.0 / 80.0;

#[derive(Default)]
pub(super) struct Shower {
    pub records: [[f32; 4]; 4],
    pub instances: u32,
}

impl Shower {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "wrapped unit phases and bounded nonnegative instance counts for the GPU"
    )]
    pub(super) fn at(
        state: &State,
        rain: f32,
        camera: [f32; 3],
        quality: u32,
        time: &EffectTime,
    ) -> Self {
        if rain <= 0.0 {
            return Self::default();
        }
        let budget = match quality {
            0 => 4096.0,
            1 => 8192.0,
            _ => 16384.0,
        };
        let count = budget * rain;
        let area = EXTINCTION * (SIDE as f32).powi(3) / budget;
        let dt = time.tick_duration.as_secs_f64();
        // Display interpolation or bounded prediction, relative to the
        // latest fully committed tick. A still capture never steps the air.
        let offset = if state.tick() == 0 {
            0.0
        } else {
            (f64::from(time.display_phase) - 1.0) * dt
        };
        let age = state.tick() as f64 * dt + offset;
        let [x, z] = state.world_travel();
        let [u, v] = state.parameters().wind;
        let phase =
            |distance: f64, eye: f32| ((distance - f64::from(eye)).rem_euclid(SIDE) / SIDE) as f32;
        // Four equal optical shares about the shaft's mean terminal
        // velocity. Wrap before conversion, even after a long passage.
        let speeds = [-1.5, -0.5, 0.5, 1.5].map(|delta| Front::RAIN_FALL_SPEED + delta);
        Self {
            instances: count.ceil() as u32,
            records: [
                [
                    phase(x + u * offset, camera[0]),
                    phase(z + v * offset, camera[2]),
                    count,
                    area,
                ],
                [u as f32, v as f32, SIDE as f32, SHUTTER],
                speeds.map(|speed| phase(-age * speed, camera[1])),
                speeds.map(|speed| speed as f32),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use thrum_cloud_model::Parameters;

    fn weather(scale: f64) -> State {
        let p = Parameters {
            coverage: 1.0,
            kind: 1.0,
            wind: [6.0, -2.0],
            time_scale: scale,
            tower: None,
        };
        let mut state = State::new(p, 1.0, 0)
            .unwrap()
            .with_initial_time(680.0)
            .unwrap();
        state.step(1, 0.125).unwrap();
        state
            .set_target(Parameters {
                wind: [1.0, 0.0],
                ..p
            })
            .unwrap();
        state.step(2, 0.125).unwrap();
        state
    }

    #[test]
    fn falling_drops_follow_the_world_wind_under_accelerated_weather_and_hold() {
        let mut time = EffectTime {
            epoch: 0,
            timeline: 0,
            tick: 2,
            tick_duration: Duration::from_millis(125),
            alpha: 0.5,
            display_phase: 0.5,
            capture: false,
        };
        let a = weather(1.0);
        let b = weather(60.0);
        assert!(b.travel()[0] > a.travel()[0]);
        assert_eq!(b.world_travel(), [0.875, -0.25]);
        let eye = [0.0, 1.0, 3.0];
        let sample = Shower::at(&a, 0.375, eye, 2, &time);
        time.capture = true;
        let held = Shower::at(&b, 0.375, eye, 2, &time);
        assert_eq!(sample.records, held.records);
        assert_eq!(sample.instances, 6144);
        assert_eq!(held.records[0][0], 0.8125 / 16.0);
        assert_eq!(held.records[2][0], (15.0 - 0.1875 * 5.5) / 16.0);
        let repeated = Shower::at(&a, 0.375, [16.0, -15.0, 3.0], 2, &time);
        assert_eq!(sample.records, repeated.records);
        let area = |s: &Shower| s.records[0][2] * s.records[0][3];
        for q in 0..=2 {
            let other = Shower::at(&b, 0.375, eye, q, &time);
            assert_eq!(area(&sample), area(&other));
            assert_eq!(Shower::at(&b, 0.0, eye, q, &time).instances, 0);
        }
        time.display_phase = 1.0;
        let next = Shower::at(&b, 0.375, eye, 2, &time);
        assert_eq!(next.records[0][0], 0.875 / 16.0);
        assert!(next.records[2][0] < sample.records[2][0]);
    }
}
