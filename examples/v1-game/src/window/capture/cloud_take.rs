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
    /// VEGETATION WP9: a named two-sided route, such as `turn-left` or `white-orbit`.
    VegetationTwoSided {
        route: String,
    },
    VegetationHold,
    /// VEGETATION WP21: a named canopy route, `nudge`, `walk` or `look`.
    VegetationCanopy {
        route: String,
    },
    /// VEGETATION WP20: the bank walk at a render-scale arm, `native`, `half` or `step`.
    VegetationWalk {
        scale: String,
    },
    VegetationRidgeWalk,
    /// VEGETATION WP5: generated forest route (held, travelling, off-trail, return).
    VegetationStagingForest,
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
    WeatherRamp {
        #[serde(default = "default_ramp_hold")]
        fair_seconds: f64,
        #[serde(default = "default_ramp_hold")]
        overcast_seconds: f64,
        #[serde(default)]
        return_to_fair: bool,
        #[serde(default)]
        pan_from: Option<f32>,
        #[serde(default)]
        pan_to: Option<f32>,
    },
    SunDescent {
        from_hours: f64,
        to_hours: f64,
        #[serde(default = "default_descent_hold")]
        hold_seconds: f64,
        #[serde(default = "default_descent_seconds")]
        descent_seconds: f64,
        #[serde(default = "default_descent_hold")]
        tail_seconds: f64,
        #[serde(default)]
        time_lapse: Option<f64>,
        #[serde(default)]
        yaw: Option<f32>,
    },
}

fn default_descent_hold() -> f64 {
    1.0
}

fn default_descent_seconds() -> f64 {
    8.0
}

fn default_ramp_hold() -> f64 {
    2.0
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
            // FOREST-ASSETS WP7's ground-kit walk shares the wind take's span.
            Self::Wind { .. } | Self::VegetationGroundWalk => (13.5, 13.0, 13.0),
            // The opaque comparison can complete fewer than 24 GPU
            // samples in six seconds under shared load. Keep the same
            // settled camera and wind, and measure a longer interval.
            Self::VegetationHold => (12.5, 12.0, 0.0),
            // Retreat, hold, approach and orbit.
            Self::VegetationRidgeWalk => (20.5, 20.0, 20.0),
            // Held, travelling, off-trail turn and return.
            Self::VegetationStagingForest => (12.5, 12.0, 12.0),
            // Long walks and lapses keep the short takes' bounds when
            // they finish inside them.
            Self::Walk { seconds, .. } | Self::Lapse { seconds } if *seconds > 6.0 => {
                (seconds + 2.5, seconds + 2.0, seconds + 2.0)
            }
            Self::WeatherRamp {
                fair_seconds,
                overcast_seconds,
                return_to_fair,
                ..
            } => {
                let end = 1.0
                    + *fair_seconds
                    + 5.0
                    + *overcast_seconds
                    + if *return_to_fair { 6.5 } else { 0.0 };
                (end + 0.5, end, end)
            }
            Self::SunDescent {
                hold_seconds,
                descent_seconds,
                tail_seconds,
                ..
            } => {
                let end = 1.0 + *hold_seconds + *descent_seconds + *tail_seconds;
                (end + 0.5, end, end)
            }
            // VEGETATION WP9: a 13 s orbit of the card row, or a 7 s walk between holds.
            Self::VegetationTwoSided { route } if route == "white-orbit" => (14.5, 14.0, 14.0),
            Self::VegetationTwoSided { .. } => (9.5, 9.0, 9.0),
            Self::VegetationCanopy { route } => {
                let seconds = crate::vegetation::canopy::route_seconds(route).unwrap_or(0.0);
                (seconds + 0.5, seconds, seconds)
            }
            Self::VegetationWalk { .. } => {
                let seconds = crate::vegetation::walk::ROUTE_SECONDS;
                (seconds + 0.5, seconds, seconds)
            }
            _ => (8.5, 8.0, 8.0),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded capture interpolation narrows to engine coordinates"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "dispatches all capture cloud and vegetation takes"
    )]
    pub(super) fn apply(
        &self,
        driver: &mut Offscreen<HostedGame<WindowGame>>,
        eye: [f32; 3],
        base_tick: u64,
        elapsed: f64,
        discrete_stage: &mut u8,
    ) -> Result<Option<Value>, String> {
        let phase = |start: f64, span: f64| ((elapsed - start) / span).clamp(0.0_f64, 1.0);
        let parameter = |driver: &mut Offscreen<HostedGame<WindowGame>>, value: Value| {
            driver
                .parameters(&value.to_string())
                .map_err(|error| error.to_string())?;
            Ok::<_, String>(Some(value))
        };
        match self {
            Self::Day | Self::Hold | Self::Lifecycle | Self::Frozen => Ok(None),
            Self::VegetationHold => Ok(Some(json!({"hold": true}))),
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
                let cut = opposite != (*discrete_stage != 0);
                crate::host::set_haze_eye(driver.host_mut(), next, cut)?;
                driver.host_mut().set_camera_yaw(yaw.to_radians())?;
                *discrete_stage = u8::from(opposite);
                Ok(Some(json!({"eye": next, "camera.yaw": yaw, "cut": cut})))
            }
            Self::VegetationOrbit => {
                let (eye, pitch, yaw) = crate::vegetation::orbit(elapsed);
                crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
                driver.host_mut().set_camera_pitch(pitch)?;
                driver.host_mut().set_camera_yaw(yaw)?;
                Ok(Some(json!({"eye":eye, "pitch":pitch, "yaw":yaw})))
            }
            Self::VegetationTwoSided { route } => {
                let (eye, pitch, yaw) = crate::vegetation::two_sided::route(route, elapsed)
                    .ok_or("unknown two-sided vegetation route")?;
                crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
                driver.host_mut().set_camera_pitch(pitch)?;
                driver.host_mut().set_camera_yaw(yaw)?;
                Ok(Some(
                    json!({"eye":eye, "pitch":pitch, "yaw":yaw, "route":route}),
                ))
            }
            Self::VegetationCanopy { route } => apply_canopy(driver, route, elapsed),
            Self::VegetationWalk { scale } => apply_walk(driver, scale, elapsed),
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
                let staging = driver
                    .game()
                    .0
                    .vegetation_content
                    .as_ref()
                    .and_then(|stats| {
                        Some(crate::vegetation::staging_forest::summary(
                            stats.lock().ok()?.foliage_draws.as_ref()?,
                        ))
                    });
                Ok(Some(
                    json!({"eye":eye, "pitch":pitch, "yaw":yaw, "staging":staging}),
                ))
            }
            Self::VegetationStagingForest => {
                let step = *discrete_stage;
                let pinned_seconds = f64::from(step.min(240)) * 0.05;
                let (eye, pitch, yaw) = crate::vegetation::staging_forest::route(pinned_seconds);
                let phase = crate::vegetation::staging_forest::phase_name(pinned_seconds);
                crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
                driver.host_mut().set_camera_pitch(pitch)?;
                driver.host_mut().set_camera_yaw(yaw)?;
                Ok(Some(json!({
                    "eye": eye,
                    "pitch": pitch,
                    "yaw": yaw,
                    "phase": phase,
                })))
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
            Self::WeatherRamp {
                fair_seconds,
                overcast_seconds,
                return_to_fair,
                pan_from,
                pan_to,
            } => {
                // Drive preset triggers and pan yaw from deterministic 60 Hz
                // simulation ticks after the opening hold so stride-2 and
                // stride-1 runs match on both tick and camera angle.
                let tick = driver.host().world().tick().saturating_sub(base_tick);
                let mut edit = None;
                let sim_elapsed = f64::from(u32::try_from(tick).unwrap_or(u32::MAX)) / 60.0;
                if let (Some(from), Some(to)) = (*pan_from, *pan_to) {
                    let (_, soft_end, _) = self.bounds();
                    let span = (soft_end - 1.0).max(0.1);
                    let progress = (sim_elapsed / span).clamp(0.0, 1.0);
                    let yaw = (to - from).mul_add(progress as f32, from);
                    driver.host_mut().set_camera_yaw(yaw.to_radians())?;
                    edit = Some(json!({"camera.yaw": yaw}));
                }
                let fair_at = *fair_seconds + 5.0 + *overcast_seconds;
                if *discrete_stage == 0 && sim_elapsed >= *fair_seconds {
                    *discrete_stage = 1;
                    let value: Value = serde_json::from_str(include_str!(
                        "../../../params/clouds-overcast.params.json"
                    ))
                    .map_err(|error| error.to_string())?;
                    return parameter(driver, value);
                }
                if *return_to_fair && *discrete_stage == 1 && sim_elapsed >= fair_at {
                    *discrete_stage = 2;
                    let value: Value = serde_json::from_str(include_str!(
                        "../../../params/clouds-fair.params.json"
                    ))
                    .map_err(|error| error.to_string())?;
                    return parameter(driver, value);
                }
                Ok(edit)
            }
            Self::SunDescent { .. } => self.apply_sun_descent(driver, base_tick, discrete_stage),
            _ if *discrete_stage != 0 || elapsed < 2.0 => Ok(None),
            action => {
                *discrete_stage = 1;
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

    pub(super) fn record_submitted_staging(
        &self,
        driver: &Offscreen<HostedGame<WindowGame>>,
        edit_val: &mut Value,
        discrete_stage: &mut u8,
    ) {
        if !matches!(
            self,
            Self::VegetationHold | Self::VegetationRidgeWalk | Self::VegetationStagingForest
        ) {
            return;
        }
        let staging = driver
            .game()
            .0
            .vegetation_content
            .as_ref()
            .and_then(|stats| {
                Some(crate::vegetation::staging_forest::summary(
                    stats.lock().ok()?.foliage_draws.as_ref()?,
                ))
            });
        if let Some(obj) = edit_val.as_object_mut() {
            obj.insert("staging".to_owned(), json!(staging));
            if matches!(self, Self::VegetationStagingForest) {
                let step = *discrete_stage;
                obj.insert(
                    "pinned_step".to_owned(),
                    json!((step < 240).then_some(step)),
                );
                if step < 240 {
                    *discrete_stage = step.saturating_add(1);
                }
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded solar-hour interpolation narrows to f32 for DayCycle"
    )]
    fn apply_sun_descent(
        &self,
        driver: &mut Offscreen<HostedGame<WindowGame>>,
        base_tick: u64,
        discrete_stage: &mut u8,
    ) -> Result<Option<Value>, String> {
        let Self::SunDescent {
            from_hours,
            to_hours,
            hold_seconds,
            descent_seconds,
            time_lapse,
            yaw,
            ..
        } = *self
        else {
            unreachable!("apply_sun_descent called for non-SunDescent take")
        };
        let tick = driver.host().world().tick().saturating_sub(base_tick);
        let sim_elapsed = f64::from(u32::try_from(tick).unwrap_or(u32::MAX)) / 60.0;
        if *discrete_stage == 0 {
            *discrete_stage = 1;
            if let Some(yaw) = yaw {
                driver.host_mut().set_camera_yaw(yaw.to_radians())?;
            }
            if let Some(rate) = time_lapse {
                driver
                    .parameters(&json!({"clouds.time_lapse": rate}).to_string())
                    .map_err(|error| error.to_string())?;
            }
        }
        let progress = ((sim_elapsed - hold_seconds) / descent_seconds.max(1e-6)).clamp(0.0, 1.0);
        let hours = (to_hours - from_hours).mul_add(progress, from_hours);
        crate::host::scrub_haze_sun(driver.host_mut(), (hours / 24.0) as f32)?;
        Ok(Some(json!({
            "sky.solar_time": hours,
            "sim_elapsed": sim_elapsed,
        })))
    }
}

/// Pose the camera on a VEGETATION WP21 canopy route and report the staged Sun casters of the
/// last submitted frame.
fn apply_canopy(
    driver: &mut Offscreen<HostedGame<WindowGame>>,
    route: &str,
    elapsed: f64,
) -> Result<Option<Value>, String> {
    let (eye, pitch, yaw) = crate::vegetation::canopy::route(route, elapsed)
        .ok_or("unknown canopy vegetation route")?;
    crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
    driver.host_mut().set_camera_pitch(pitch)?;
    driver.host_mut().set_camera_yaw(yaw)?;
    let sun_casters = driver
        .game()
        .0
        .vegetation_content
        .as_ref()
        .and_then(|stats| {
            stats
                .lock()
                .ok()?
                .foliage_draws
                .as_ref()
                .map(|d| d.sun_casters)
        });
    Ok(Some(json!({
        "eye": eye, "pitch": pitch, "yaw": yaw, "route": route, "sun_casters": sun_casters,
    })))
}

/// Pose the camera on the VEGETATION WP20 bank walk, apply the arm's render scale, and report the
/// staged tiers of the last submitted frame.
fn apply_walk(
    driver: &mut Offscreen<HostedGame<WindowGame>>,
    scale: &str,
    elapsed: f64,
) -> Result<Option<Value>, String> {
    let (eye, pitch, yaw) = crate::vegetation::walk::route(elapsed);
    let render_scale = crate::vegetation::walk::render_scale(scale, elapsed)
        .ok_or("the walk's render scale arm must be native, half or step")?;
    crate::host::set_haze_eye(driver.host_mut(), eye, false)?;
    driver.host_mut().set_camera_pitch(pitch)?;
    driver.host_mut().set_camera_yaw(yaw)?;
    driver
        .host_mut()
        .set_render_scale(render_scale)
        .map_err(|error| error.to_string())?;
    let walk = driver
        .game()
        .0
        .vegetation_content
        .as_ref()
        .and_then(|stats| {
            crate::vegetation::walk::summary(stats.lock().ok()?.foliage_draws.as_ref()?)
        });
    Ok(Some(json!({
        "eye": eye, "pitch": pitch, "yaw": yaw, "render_scale": render_scale.percent(), "walk": walk,
    })))
}
