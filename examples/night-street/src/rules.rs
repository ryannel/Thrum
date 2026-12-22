//! The night street's rules: a figure carrying an ember walks the street from west to east,
//! hopping now and then; each lamp a rule lights as the figure reaches it; the tower's beam
//! sweeps across the street; and lightning strikes once. The cost scenes keep the street and
//! the walk and light it with a set number of lights in view instead.

use thrum::prelude::*;

use crate::art::{glow::FLAME, glow::STAR, halo::SOFT as HALO, lamp::POST, tower::TOWER};

/// The night street, seen as the figure walks it. Its first scene, so `thrum run` opens it.
#[derive(Scene, Default)]
pub struct Street {
    /// Unused; the scene has no setting.
    pub view: u32,
}

/// The same street with the camera close on the second lamp.
#[derive(Scene, Default)]
pub struct Close {
    /// Unused; the scene has no setting.
    pub view: u32,
}

/// The cost account's lit arm: the street with no lamp lit and no ember, lit by `lights`
/// lights spread over the view, each with a radius of four tiles.
#[derive(Scene)]
pub struct Lit {
    /// Lights in view: 1, 16 or 256.
    pub lights: u32,
}

impl Default for Lit {
    fn default() -> Self {
        Self { lights: 16 }
    }
}

/// The cost account's arm that is not lit: the same street and walk with no lighting.
#[derive(Scene, Default)]
pub struct Unlit {
    /// Unused; the arm has no setting.
    pub lights: u32,
}

/// The weather and impacts scene (RENDER-2D WP17.5): rain over the whole view with two gusts,
/// bursts of sparks on three lamp hits, and a comet crossing at 60 units a second with a tail.
#[derive(Scene, Default)]
pub struct Effects {
    /// Unused; the scene has no setting.
    pub view: u32,
}

/// The figure who walks the street.
#[derive(Component, Default)]
pub struct Figure {
    /// Units a second, upward.
    pub rising: Num,
    /// Whether it stands on the street.
    pub on_street: bool,
    /// Whether it has reached the street's east end.
    pub arrived: bool,
}

/// A lamp on its post, lit by a rule when the figure reaches it.
#[derive(Component, Default)]
pub struct Lantern {
    /// Whether a rule has lit it.
    pub lit: bool,
}

/// A lit lamp's flame, which carries the lamp's light.
#[derive(Component, Default)]
pub struct Flame;

/// The tower's beam, a cone a rule turns.
#[derive(Component, Default)]
pub struct Beam;

/// A light of the cost scenes.
#[derive(Component, Default)]
pub struct Spread;

/// Whether the storm has struck yet.
#[derive(Resource, Default)]
pub struct Storm {
    /// Lightning has struck.
    pub struck: bool,
}

/// A lamp came on.
#[derive(Event)]
pub struct LampLit {
    /// Where its flame is.
    pub at: Vec2,
}

/// Lightning struck the street.
#[derive(Event)]
pub struct Strike {
    /// Where the bolt meets the roofs.
    pub at: Vec2,
}

/// The street's top surface, in units above the bottom of the map.
pub const SURFACE: Num = num(2.0);
/// Half the figure's height: its pivot is its middle.
pub const HALF_HEIGHT: Num = num(0.75);
/// Where the figure starts and where it stops.
pub const WALK: [Num; 2] = [num(3.0), num(51.0)];
/// The figure's walking speed in units a second.
pub const PACE: Num = num(2.4);
/// Seconds between hops.
pub const HOP_EVERY: f64 = 3.0;
/// A hop's upward speed and the fall's pull, in units a second and units a second squared.
pub const HOP: Num = num(7.0);
/// Downward pull in units a second squared.
pub const PULL: Num = num(24.0);
/// The lamps' places along the street.
pub const LAMPS: [Num; 3] = [num(9.0), num(16.0), num(37.0)];
/// A lamp's flame, above its post's foot.
pub const FLAME_HEIGHT: Num = num(2.6);
/// How near the figure comes before a lamp lights.
pub const REACH: Num = num(0.5);
/// The lamps' warm light.
pub const LAMPLIGHT: Color = Color::rgb(1.0, 0.72, 0.42);
/// The tower's place and its beam's height.
pub const TOWER_AT: Num = num(25.0);
/// The beam's source, at the tower's lamp room.
pub const BEAM_HEIGHT: Num = num(9.1);
/// The beam's reach, in units.
pub const BEAM_REACH: Num = num(15.0);
/// Seconds for the beam to sweep there and back.
pub const BEAM_PERIOD: Num = num(9.0);
/// Lit cost scenes' light radius: four tiles.
pub const SPREAD_RADIUS: Num = num(4.0);
/// The view the street is drawn in: 30 by 16.875 units, four output pixels a texel at 1920x1080.
pub const VIEW: [f32; 2] = [30.0, 16.875];
/// The view's width, as the rules measure it.
pub const VIEW_WIDTH: Num = num(30.0);
/// The view's height, as the rules measure it.
pub const VIEW_HEIGHT: Num = num(16.875);
/// Seconds into the walk at which lightning strikes.
pub const STORM: f64 = 10.0;
/// The street's length in units.
pub const LENGTH: Num = num(54.0);

/// The street's authored record: its tiles, from the top row down, one character a unit.
#[derive(Content)]
pub struct StreetDef {
    /// The houses' fronts, their windows and roofs, and the cobbled street.
    pub tiles: Tilemap,
}

ids! {
    /// The one street.
    pub const NIGHT_STREET: Id<StreetDef> = "night";
}

/// The street's tiles, its posts, its tower, its stars and the figure.
pub fn build_street(
    streets: Content<'_, StreetDef>,
    mut tiles: LevelMut2d<'_>,
    mut entities: Entities<'_>,
    mut random: Random,
) {
    let _ = tiles.load(&streets.get(NIGHT_STREET).tiles);
    for x in LAMPS {
        entities.spawn((
            Transform2d::at(x, SURFACE),
            Sprite::new(POST).layer(1),
            Lantern::default(),
        ));
    }
    entities.spawn((Transform2d::at(TOWER_AT, SURFACE), Sprite::new(TOWER)));
    for _ in 0..40 {
        let at = vec2(
            random.between(num(0.0), LENGTH),
            random.between(num(10.0), num(17.0)),
        );
        entities.spawn((Transform2d::at(at.x, at.y), Sprite::new(STAR).unlit()));
    }
}

/// The figure, at the street's west end.
pub fn figure() -> (Transform2d, Sprite, Figure) {
    (
        Transform2d::at(WALK[0], SURFACE + HALF_HEIGHT),
        Sprite::new(crate::art::figure::STAND).layer(2),
        Figure {
            on_street: true,
            ..Figure::default()
        },
    )
}

/// The street at night: the figure carries an ember and the tower's beam sweeps.
pub fn walk_lit(mut entities: Entities<'_>) {
    let (at, sprite, walker) = figure();
    entities.spawn((
        at,
        sprite,
        walker,
        Light2d::point(Color::rgb(1.0, 0.55, 0.25), 2.6)
            .inner(0.3)
            .strength(1.4),
    ));
    entities.spawn((
        Transform2d::at(TOWER_AT, BEAM_HEIGHT).turned(Angle::degrees(-90)),
        Light2d::cone(Color::rgb(0.75, 0.85, 1.0), BEAM_REACH, Angle::degrees(26))
            .inner(1)
            .strength(0.9),
        Beam,
    ));
    entities.spawn((
        Transform2d::at(TOWER_AT, BEAM_HEIGHT),
        Sprite::new(HALO)
            .tint(Color::rgb(0.5, 0.62, 0.85))
            .glow(1.0)
            .unlit()
            .layer(4),
    ));
}

/// The cost scenes' figure carries no light.
pub fn walk_plain(mut entities: Entities<'_>) {
    entities.spawn(figure());
}

/// The lit cost arm's lights, in a square grid that fills the view.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn spread(scene: Res<'_, Lit>, mut entities: Entities<'_>) {
    let side = (1..=16)
        .find(|side| side * side >= scene.lights)
        .unwrap_or(16);
    let centre = cost_view_centre();
    let whole = |count: u32| Num::from(i32::try_from(count).unwrap_or(i32::MAX));
    let across =
        |index: u32, extent: Num| extent * ((whole(index) + num(0.5)) / whole(side) - num(0.5));
    for index in 0..scene.lights {
        let x = centre.x + across(index % side, VIEW_WIDTH);
        let y = centre.y + across(index / side, VIEW_HEIGHT);
        let hue = [
            Color::rgb(1.0, 0.72, 0.42),
            Color::rgb(0.55, 0.75, 1.0),
            Color::rgb(0.9, 0.5, 0.9),
        ][(index % 3) as usize];
        entities.spawn((
            Transform2d::at(x, y),
            Light2d::point(hue, SPREAD_RADIUS).strength(0.6),
            Spread,
        ));
    }
}

/// The cost scenes' fixed view centre: the middle of the street.
pub fn cost_view_centre() -> Vec2 {
    vec2(LENGTH / 2, VIEW_HEIGHT / 2)
}

/// The figure walks east and hops every few seconds until it reaches the street's end.
pub fn walk(mut figures: Query<'_, (&mut Figure, &mut Transform2d)>, tick: Tick) {
    let dt = tick.dt();
    let rest = SURFACE + HALF_HEIGHT;
    for (figure, at) in &mut figures {
        if at.position.x < WALK[1] {
            at.position.x = (at.position.x + PACE * dt).min(WALK[1]);
        } else {
            figure.arrived = true;
        }
        if figure.on_street && !figure.arrived && tick.every(seconds(HOP_EVERY)) {
            figure.rising = HOP;
            figure.on_street = false;
        }
        if !figure.on_street {
            figure.rising -= PULL * dt;
            at.position.y += figure.rising * dt;
            if at.position.y <= rest {
                at.position.y = rest;
                figure.rising = Num::ZERO;
                figure.on_street = true;
            }
        }
    }
}

/// A lamp comes on when the figure reaches it: a flame that carries the lamp's light, and a
/// halo that adds its colour and stays bright in the dark.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn light_lamps(
    figures: Query<'_, &Transform2d, With<Figure>>,
    mut lamps: Query<'_, (&mut Lantern, &Transform2d)>,
    mut entities: Entities<'_>,
    mut lit: Emit<'_, LampLit>,
) {
    for figure in &figures {
        for (lamp, post) in &mut lamps {
            if lamp.lit || (figure.position.x - post.position.x).abs() > REACH {
                continue;
            }
            lamp.lit = true;
            let at = vec2(post.position.x, post.position.y + FLAME_HEIGHT);
            entities.spawn((
                Transform2d::at(at.x, at.y),
                Sprite::new(FLAME).unlit().layer(3),
                Light2d::point(LAMPLIGHT, 5.5).inner(0.3).strength(1.1),
                Flame,
            ));
            entities.spawn((
                Transform2d::at(at.x, at.y),
                Sprite::new(HALO).glow(1.0).unlit().layer(4),
            ));
            lit.send(LampLit { at });
        }
    }
}

/// The tower's beam sweeps there and back across the street.
pub fn sweep(mut beams: Query<'_, &mut Transform2d, With<Beam>>, tick: Tick) {
    let phase = Angle::turns(tick.in_scene().num() / BEAM_PERIOD);
    let swing = Angle::degrees(num(-90.0) + phase.sin() * 38);
    for at in &mut beams {
        at.turn = swing;
    }
}

/// Lightning strikes once, ahead of the figure, `STORM` seconds into the walk.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn storm(
    figures: Query<'_, &Transform2d, With<Figure>>,
    mut storm: ResMut<'_, Storm>,
    mut strike: Emit<'_, Strike>,
    tick: Tick,
) {
    if storm.struck || tick.in_scene() < seconds(STORM) {
        return;
    }
    if let Some(figure) = figures.iter().next() {
        storm.struck = true;
        strike.send(Strike {
            at: vec2(figure.position.x + 5, num(8.5)),
        });
    }
}
