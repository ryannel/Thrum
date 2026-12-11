//! Drive an elapsed cloud inspection through the ordinary controls and camera.
use super::{HostedGame, Offscreen, WindowGame};
use crate::GameHost as _;
use serde_json::{Value, json};

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Take {
    Sweep {
        key: String,
        from: f64,
        to: f64,
        #[serde(default)]
        logarithmic: bool,
    },
    Pan {
        from: f32,
        to: f32,
        #[serde(default = "default_pan_seconds")]
        seconds: f64,
    },
    RidgeTurn {
        from: f32,
        to: f32,
    },
    Walk {
        #[serde(default = "default_walk_seconds")]
        seconds: f64,
        #[serde(default = "default_walk_metres")]
        metres: f32,
    },
    VegetationOrbit,
    VegetationHold,
    VegetationRidgeWalk,
    VegetationGroundWalk,
    VegetationOverlookEdit,
    Lapse {
        #[serde(default = "default_lapse_seconds")]
        seconds: f64,
    },
    Lifecycle,
    Frozen,
    Wind {
        speed: f64,
        direction: f64,
        rate: f64,
    },
    Day,
    Hold,
    Preset,
    Cut,
    Profile,
}

fn default_pan_seconds() -> f64 {
    0.8
}

fn default_walk_seconds() -> f64 {
    5.0
}

fn default_walk_metres() -> f32 {
    40.0
}

fn default_lapse_seconds() -> f64 {
    6.0
}

/// Longest elapsed take the capture spool keeps under its record limit.
const LONGEST_TAKE_SECONDS: f64 = 64.0;

impl Take {
    pub(super) fn requested(scenario: &str) -> Result<Option<Self>, String> {
        if scenario != "clouds-inspect" {
            return Ok(None);
        }
        let path = crate::content::launch_value("THRUM_CAPTURE_CLOUD_TAKE").map_err(|error| {
            format!("clouds-inspect requires THRUM_CAPTURE_CLOUD_TAKE: {error}")
        })?;
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        let take = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        if let Some(Self::Pan { seconds, .. }) = take
            && !(0.0 < seconds && seconds <= 6.0)
        {
            return Err("pan duration must fit after the opening hold".into());
        }
        if let Some(Self::Walk { seconds, .. } | Self::Lapse { seconds }) = take
            && !(0.0 < seconds && seconds <= LONGEST_TAKE_SECONDS)
        {
            return Err(format!(
                "walk and lapse durations must lie in (0, {LONGEST_TAKE_SECONDS}] seconds"
            ));
        }
        Ok(take)
    }

    pub(super) fn bounds(&self) -> (f64, f64, f64) {
        match self {
            Self::Sweep { .. } => (22.5, 22.0, 22.0),
            Self::Day => (5.4, 5.2, 4.6),
            Self::Lifecycle => (27.5, 27.0, 27.0),
            Self::Wind { .. } => (13.5, 13.0, 13.0),
            // The opaque comparison can complete fewer than 24 GPU
            // samples in six seconds under shared load. Keep the same
            // settled camera and wind, and measure a longer interval.
            Self::VegetationHold => (12.5, 12.0, 0.0),
            // Retreat, hold, approach and orbit.
            Self::VegetationRidgeWalk => (20.5, 20.0, 20.0),
            // FOREST-ASSETS WP7: the walk across the ground-kit patch and its closing hold.
            Self::VegetationGroundWalk => (13.5, 13.0, 13.0),
            // Long walks and lapses keep the short takes' bounds when
            // they finish inside them.
            Self::Walk { seconds, .. } | Self::Lapse { seconds } if *seconds > 6.0 => {
                (seconds + 2.5, seconds + 2.0, seconds + 2.0)
            }
            _ => (8.5, 8.0, 8.0),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded capture interpolation narrows to engine coordinates"
    )]
    pub(super) fn apply(
        &self,
        driver: &mut Offscreen<HostedGame<WindowGame>>,
        eye: [f32; 3],
        elapsed: f64,
        discrete_done: &mut bool,
    ) -> Result<Option<Value>, String> {
        let phase = |start: f64, span: f64| ((elapsed - start) / span).clamp(0.0_f64, 1.0);
        let parameter = |driver: &mut Offscreen<HostedGame<WindowGame>>, value: Value| {
            driver
                .parameters(&value.to_string())
                .map_err(|error| error.to_string())?;
            Ok::<_, String>(Some(value))
        };
        match self {
            Self::Day | Self::Hold | Self::Lifecycle | Self::Frozen | Self::VegetationHold => {
                Ok(None)
            }
            Self::Sweep {
                key,
                from,
                to,
                logarithmic,
            } => {
                let progress = phase(1.0, 20.0);
                let value = if *logarithmic {
                    if *from <= 0.0 || *to <= 0.0 {
                        return Err(
                            "a logarithmic control sweep needs positive endpoints".to_owned()
                        );
                    }
                    (to.ln() - from.ln()).mul_add(progress, from.ln()).exp()
                } else {
                    (to - from).mul_add(progress, *from)
                };
                parameter(
                    driver,
                    json!({key: value.clamp(from.min(*to), from.max(*to))}),
                )
            }
            Self::Pan { from, to, seconds } => {
                let yaw = (to - from).mul_add(phase(2.0, *seconds) as f32, *from);
                driver.host_mut().set_camera_yaw(yaw.to_radians())?;
                Ok(Some(json!({"camera.yaw": yaw})))
            }
            Self::RidgeTurn { from, to } => {
                let progress = phase(1.0, 4.0) as f32;
                let opposite = (5.5..7.0).contains(&elapsed);
                let next = if elapsed >= 7.0 {
                    eye
                } else {
                    [eye[0] + 40.0 * progress, eye[1], eye[2]]
                };
                let bearing = if elapsed >= 7.0 {
                    *from
                } else if opposite {
                    *to + 180.0
                } else {
                    (to - from).mul_add(progress, *from)
                };
                let yaw = ((bearing + 180.0).rem_euclid(360.0)) - 180.0;
                let cut = opposite != *discrete_done;
                crate::host::set_haze_eye(driver.host_mut(), next, cut)?;
                driver.host_mut().set_camera_yaw(yaw.to_radians())?;
                *discrete_done = opposite;
                Ok(Some(json!({"eye": next, "camera.yaw": yaw, "cut": cut})))
            }
            Self::VegetationOrbit => {
                let (eye, pitch, yaw) = crate::vegetation::orbit(elapsed);
                crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
                driver.host_mut().set_camera_pitch(pitch)?;
                driver.host_mut().set_camera_yaw(yaw)?;
                Ok(Some(json!({"eye":eye, "pitch":pitch, "yaw":yaw})))
            }
            Self::VegetationGroundWalk => {
                let (eye, pitch, yaw) = crate::vegetation::ground_kit::walk(elapsed);
                crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
                driver.host_mut().set_camera_pitch(pitch)?;
                driver.host_mut().set_camera_yaw(yaw)?;
                Ok(Some(json!({"eye":eye, "pitch":pitch, "yaw":yaw})))
            }
            Self::VegetationRidgeWalk => {
                let (eye, pitch, yaw) = crate::vegetation::ridge::ridge_walk(elapsed);
                crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
                driver.host_mut().set_camera_pitch(pitch)?;
                driver.host_mut().set_camera_yaw(yaw)?;
                Ok(Some(json!({"eye":eye, "pitch":pitch, "yaw":yaw})))
            }
            Self::VegetationOverlookEdit => {
                // Reverse committed wind at t = 2.5 s, then shift sunset (17.9) to morning (7.36) at t = 5.0 s.
                let wind = if elapsed < 2.5 {
                    [9.5_f32, 2.5_f32]
                } else {
                    [-9.5_f32, -2.5_f32]
                };
                if let Some(handle) = &driver.host().source().vegetation_wind {
                    handle.set(wind);
                }
                let solar = if elapsed < 5.0 { 17.9_f32 } else { 7.36_f32 };
                driver.host_mut().set_time_of_day(solar / 24.0)?;
                Ok(Some(json!({"wind": wind, "solar_hours": solar})))
            }
            Self::Walk { seconds, metres } => {
                let next = [
                    eye[0] + metres * phase(1.0, *seconds) as f32,
                    eye[1],
                    eye[2],
                ];
                crate::host::set_haze_eye(driver.host_mut(), next, false)?;
                Ok(Some(json!({"eye": next})))
            }
            _ if *discrete_done || elapsed < 2.0 => Ok(None),
            action => {
                *discrete_done = true;
                match action {
                    Self::Lapse { .. } => parameter(driver, json!({"clouds.time_lapse":60})),
                    Self::Wind {
                        speed,
                        direction,
                        rate,
                    } => parameter(
                        driver,
                        json!({
                            "clouds.wind_speed": speed, "clouds.wind_direction": direction,
                            "clouds.time_lapse": rate,
                        }),
                    ),
                    Self::Preset => parameter(
                        driver,
                        serde_json::from_str(include_str!(
                            "../../../params/clouds-overcast.params.json"
                        ))
                        .map_err(|error| error.to_string())?,
                    ),
                    Self::Cut => {
                        let next = [eye[0] + 350.0, eye[1] + 100.0, eye[2]];
                        crate::host::set_haze_eye(driver.host_mut(), next, true)?;
                        Ok(Some(json!({"cut_eye": next})))
                    }
                    Self::Profile => {
                        let host = driver.host_mut();
                        let knob = host
                            .quality_knobs()
                            .into_iter()
                            .find(|knob| knob.name.ends_with("cloud layer scale"))
                            .ok_or("cloud layer scale is unavailable")?;
                        host.set_quality_knob(&knob.name, 75)
                            .map_err(|error| error.to_string())?;
                        Ok(Some(json!({"cloud layer scale": 75})))
                    }
                    _ => unreachable!("continuous takes handled before discrete edits"),
                }
            }
        }
    }
}
