//! Views of the course for judging its sky. No part of the game: an agent writes the resource.

use crate::rules::{Survey, survey_weather};
use thrum::prelude::*;


pub fn survey(scene: &mut Scene) {
    scene.resource(Survey::default());
    scene.weather(Weather::clear());
    scene.rules(survey_weather);
    scene.each_frame(show);
}

fn show(survey: Res<Survey>, mut camera: Screen<Camera3d>, mut sky: Screen<Sky>, frame: Frame) {
    let light = match survey.light {
        1 => Sky::clear().sun(68.0, 215.0).haze(0.08),
        2 => Sky::dusk(),
        3 => Sky::night(),
        4 => Sky::clear().sun(5.0, 250.0),
        _ => Sky::clear().sun(32.0, 215.0).haze(0.08),
    };
    *sky = match survey.below {
        1 => light.open(),
        2 => light,
        3 => light.over_clouds(-60.0),
        _ => light.over_clouds(-30.0),
    };
    let (eye, target) = match survey.view {
        0 => return,
        1 => ([-12.0, 70.0, -58.0], [-12.0, -5.0, -58.2]),
        2 => ([22.0, -21.0, -20.0], [-20.0, -5.0, -72.0]),
        3 => ([46.0, 4.0, 8.0], [-22.0, 0.0, -70.0]),
        4 => ([-26.0, 1.0, -47.0], [-26.4, -30.0, -53.0]),
        5 => ([-12.0, -31.0, 30.0], [-12.0, -20.0, -60.0]),
        6 => ([-12.0, 6.0, 40.0], [-12.0, 6.0, 140.0]),
        7 => ([-12.0, 400.0, 60.0], [-12.0, 0.0, -160.0]),
        _ => {
            // Once round the course, from above it to below it and back, in eight seconds.
            let turn = frame.in_scene() / 8.0 * std::f32::consts::TAU;
            let eye = [-12.0 + 70.0 * turn.sin(), 12.0 + 32.0 * turn.cos(), -58.0 + 70.0 * turn.cos()];
            (eye, [-12.0, -6.0, -58.0])
        }
    };
    *camera = Camera3d::looking_at(eye, target).fov(60.0);
}
