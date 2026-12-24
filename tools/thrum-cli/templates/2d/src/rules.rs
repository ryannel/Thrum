use crate::art;
use thrum::prelude::*;

#[derive(Actions)]
pub(crate) struct Pilot {
    #[bind(Keys::A_D, Keys::LEFT_RIGHT, Pad::LEFT_STICK_X, Touch::stick_x())]
    steer: Axis,
}

const SHIP_START_Y: i32 = -6;

pub(crate) fn ship() -> impl Spawn {
    (
        Transform2d::at(0, SHIP_START_Y),
        Sprite::new(art::ship::SHIP),
    )
}

pub(crate) fn steer(at: &mut Transform2d, pilot: &Pilot, tick: Tick) {
    at.position.x =
        (at.position.x + pilot.steer * Num::from(9) * tick.dt()).clamp(num(-11.0), num(11.0));
}
