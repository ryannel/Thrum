//! A player's hand: which door he means.

use crate::{Entity, Level3d, Num, Params, Query, Vec3, num, vec3};

use super::Door3d;

/// How far to the side of where he looks a door may be, as a cosine.
const MEANT: Num = num(0.62);

/// The scene's doors, for a rule in which a player's hand opens them.
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)]
/// struct Walk {
///     #[bind(Mouse::look())] look: Aim,
///     #[bind(Key::E)] hand: Button,
/// }
/// fn hands(people: Query<(&Player, &Transform3d)>, input: Inputs<Walk>, mut doors: Doors3d) {
///     for (player, at) in &people {
///         let walk = input.of(*player);
///         let eyes = at.position + Vec3::UP * num(1.6);
///         if walk.hand.pressed && let Some((_, door)) = doors.ahead(eyes, walk.look.direction(), 1.6) {
///             door.toggle(at.position);
///         }
///     }
/// }
/// ```
#[derive(Params)]
pub struct Doors3d<'t> {
    doors: Query<'t, (Entity, &'t mut Door3d)>,
    level: Level3d<'t>,
}

impl Doors3d<'_> {
    /// The door that somebody means who looks from his eyes one way, within so many metres: the one
    /// nearest the middle of his view whose doorway or leaf no wall hides. Whether he looks up or down
    /// makes no difference.
    /// ```
    /// use thrum::prelude::*;
    /// fn prompt(me: Single<(&Transform3d, &Player)>, mut doors: Doors3d) {
    ///     let (at, _) = me.into_inner();
    ///     let eyes = at.position + Vec3::UP * num(1.6);
    ///     let _in_reach = doors.ahead(eyes, at.rotation.forward(), 1.6).is_some();
    /// }
    /// ```
    pub fn ahead(
        &mut self,
        eyes: Vec3,
        look: Vec3,
        reach: impl Into<Num>,
    ) -> Option<(Entity, &mut Door3d)> {
        let reach = reach.into();
        let look = vec3(look.x, 0, look.z).normalized_or_zero();
        let mut best: Option<(Num, Entity)> = None;
        for (entity, door) in &self.doors {
            let Some(way) = door.doorway() else { continue };
            let foot = eyes.y - way.sill.y;
            if foot < 0 || foot > way.height + num(0.6) {
                continue;
            }
            for place in [way.sill, way.leaf] {
                let to = vec3(place.x - eyes.x, 0, place.z - eyes.z);
                let far = to.length();
                let meant = if far < 0.3 {
                    Num::ONE
                } else {
                    to.normalized_or_zero().dot(look)
                };
                if far > reach || meant < MEANT || best.is_some_and(|(least, _)| least >= meant) {
                    continue;
                }
                let end = eyes + to * num(0.95);
                let hidden = self.level.ray(eyes, end).first_hit().is_some();
                if !hidden {
                    best = Some((meant, entity));
                }
            }
        }
        let (_, entity) = best?;
        self.doors.get_mut(entity).map(|(who, door)| (who, door))
    }

    /// One door, by its entity.
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Resource)] struct Cell(Entity);
    /// fn let_out(cell: Res<Cell>, mut doors: Doors3d) {
    ///     if let Some(door) = doors.get_mut(cell.0) { door.unlock(); }
    /// }
    /// ```
    pub fn get_mut(&mut self, door: Entity) -> Option<&mut Door3d> {
        self.doors.get_mut(door).map(|(_, door)| door)
    }
}
