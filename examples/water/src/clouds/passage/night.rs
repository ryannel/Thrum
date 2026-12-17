//! The same fixed catalogue as the proving ground at its printed equinox.
use glam::Vec3;
use thrum_app::sky::SkyGame;

/// At the spring equinox the Sun itself supplies zero right ascension.
/// The renderer supplies its direction each frame. Keep the pole fixed
/// perpendicular to the orbit, including when a camera walks or turns.
pub(super) fn basis(noon: f32, sun: [f32; 3]) -> [[f32; 3]; 3] {
    let (sin, cos) = noon.to_radians().sin_cos();
    let (vertical, horizontal) = crate::settings::NOON_ELEVATION.to_radians().sin_cos();
    let pole = Vec3::new(-vertical * sin, horizontal, vertical * cos);
    let tangent = pole.cross(Vec3::from(sun));
    [sun, tangent.to_array(), pole.to_array()]
}

pub(super) fn with_stars(game: SkyGame, noon: f32) -> SkyGame {
    game.with_stars(&thrum_app::sky::HARVARD_1908, move |_, _, sun| {
        basis(noon, sun)
    })
}
