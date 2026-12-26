//! Whether a level file can be taken as its scene asks, and what in it nobody takes.
//!
//! All of it is said by the name that the object has in the modelling program.

use thrum_scenery::{Kind, Level, Thing, Value, Wish};

use super::{Plan, Says, Wished, fits, plain, ron};
use crate::{
    Collider3d, Error, Result,
    data::Stored,
    prefab::{self, Field, Prepared},
    scenery,
};

/// The property that names an object's prefab.
pub(super) const PREFAB: &str = "prefab";
/// Properties that say how solid an object is.
const SPOKEN_FOR: [&str; 1] = ["solid"];
/// How far from the origin the rules can meet anything, in metres.
#[expect(clippy::cast_precision_loss, reason = "a power of two")]
const FARTHEST: f32 = thrum_sim3d::DOMAIN_BOUND as f32;

/// What is wrong with an object, and what mends it.
type Checked = std::result::Result<(), (String, &'static str)>;

impl Plan {
    /// The name of the level, as its file has it.
    fn name(&self) -> &'static str {
        self.level.name.label.unwrap_or("level")
    }

    /// Whether the file gives what it spawns from this prefab a shape: the scene says that it spawns
    /// some, or an object asks for it by name.
    pub(crate) fn shapes(&self, prefab: u128) -> bool {
        let says = self.says();
        if says.spawns.iter().any(|(_, own)| own.kept_key() == prefab) {
            return true;
        }
        let level = scenery::level(self.level.name.id).unwrap_or_default();
        crate::library::with_set(self.library, || {
            let mut things = level.things.iter();
            things.any(
                |thing| matches!(says.prefab(thing), Ok(Some(own)) if own.kept_key() == prefab),
            )
        })
    }

    /// Whether the file can be taken as the scene asks.
    pub(crate) fn check(&self, prefabs: &prefab::Catalog) -> Result {
        let name = self.name();
        let Some(level) = scenery::level(self.level.name.id) else {
            return Err(Error::refused(
                "T0636",
                format!("level {name:?}"),
                "src/art.world holds no such level",
                "Save it as assets/<name>.level.glb and run thrum check --cook.",
            ));
        };
        let says = self.says();
        for thing in &level.things {
            let checked = self
                .near(&says, thing, &level)
                .and_then(|()| self.spawnable(&says, thing, prefabs));
            if let Err((why, fix)) = checked {
                let object = format!("object {:?} of level {name:?}", thing.name);
                return Err(Error::refused("T0636", object, why, fix));
            }
        }
        // Every object is known to have a prefab that there is.
        for own in self.sorted(&says, &level).spawned {
            let prepared = prefabs.spawn(&own.prefab.spec())?;
            let (pose, collider) = (Stored(own.pose), own.collider.map(Stored));
            let given = collider.as_ref().map(|own| -> &dyn Field { own });
            let given = given.filter(|_| prepared.get::<Collider3d>().is_none());
            let given: Vec<&dyn Field> =
                std::iter::once::<&dyn Field>(&pose).chain(given).collect();
            if let Some(fault) = prepared.fault_with(&given) {
                return Err(Error::refused(
                    "T0636",
                    format!("object {:?} of level {name:?}", own.name),
                    format!("as the prefab {:?} it is {fault}", prepared.name()),
                    "Give the prefab a Collider3d, or name only objects that have a solid mesh, or have one under them.",
                ));
            }
        }
        Ok(())
    }

    /// Whether the rules can meet an object where it stands.
    fn near(&self, says: &Says, thing: &Thing, level: &Level) -> Checked {
        let wish = says.wish(thing);
        let air = matches!(
            thing.kind,
            Kind::Lamp(_)
                | Kind::Camera { .. }
                | Kind::Mark
                | Kind::Model {
                    solid: Wish::Nothing,
                    ..
                }
        );
        let spawned = matches!(
            crate::library::with_set(self.library, || says.prefab(thing)),
            Ok(Some(_))
        );
        let met = spawned || !(air || matches!(wish, Some(Wished::LookOnly)));
        let far = level.reach(thing);
        if matches!(wish, Some(Wished::LeaveOut)) || !met || far <= FARTHEST {
            return Ok(());
        }
        Err((
            format!(
                "it reaches {} m from the origin, and the rules of a game reach {FARTHEST} m",
                far.ceil()
            ),
            "Move it nearer or make it smaller in the modelling program. What nobody reaches can be .look_only(..), or left out with .leave_out(..).",
        ))
    }

    /// Whether an object can be spawned as the scene or its own property asks.
    fn spawnable(&self, says: &Says, thing: &Thing, prefabs: &prefab::Catalog) -> Checked {
        if matches!(says.wish(thing), Some(Wished::LeaveOut)) {
            return Ok(());
        }
        let named = crate::library::with_set(self.library, || says.prefab(thing));
        let prefab = match named {
            Ok(Some(prefab)) => prefab,
            Ok(None) => return Ok(()),
            Err(why) => {
                return Err((
                    why,
                    "Name a prefab of prefabs! in the property prefab, or take the property away.",
                ));
            }
        };
        let prepared = match prefabs.spawn(&prefab.spec()) {
            Ok(prepared) => prepared,
            Err(error) => {
                return Err((
                    error.cause().to_string(),
                    "Name a prefab that the game defines with Game::prefab.",
                ));
            }
        };
        if let Some(column) = prepared.required().first() {
            return Err((
                format!(
                    "the prefab {:?} needs a {} from whoever spawns it, and a file has none to give",
                    prepared.name(),
                    column.name
                ),
                "Give the prefab the component itself, and the file sets it with .property(..).",
            ));
        }
        let values = thing.values.iter().filter(|(key, _)| key != PREFAB);
        values
            .into_iter()
            .try_for_each(|(key, value)| says.takes(key, value, &prepared))
    }

    /// What the scene says of names that no object has, and the properties that nobody takes, a
    /// sentence each.
    pub(crate) fn unread(&self) -> Vec<String> {
        let name = self.name();
        let Some(level) = scenery::level(self.level.name.id) else {
            return Vec::new();
        };
        let mut told = Vec::new();
        let says = self.says();
        let names = || level.things.iter().map(|thing| plain(&thing.name));
        let wishes = says.wishes.iter().map(|(names, _)| (names, true));
        let spawns = says.spawns.iter().map(|(names, _)| (names, false));
        for (asked, below) in wishes.chain(spawns) {
            let under = |thing: &Thing| thing.under.iter().any(|over| fits(asked, over));
            let found = |thing: &Thing| fits(asked, &thing.name) || below && under(thing);
            if !level.things.iter().any(found) {
                let nearest = crate::content::nearest(asked, names());
                let nearest =
                    nearest.map_or_else(String::new, |near| format!("; the nearest is {near:?}"));
                told.push(format!(
                    "level {name:?}: no object is called {asked:?}{nearest}"
                ));
            }
        }
        for thing in &level.things {
            let named = crate::library::with_set(self.library, || says.prefab(thing));
            if !matches!(named, Ok(Some(_))) {
                continue;
            }
            for (key, _) in thing.values.iter().filter(|(key, _)| key != PREFAB) {
                let taken = says.properties.iter().any(|taker| taker.name == *key);
                if !taken && !SPOKEN_FOR.contains(&key.as_str()) {
                    told.push(format!(
                        "object {:?} of level {name:?}: its property {key:?} is given to nothing; \
                         take it with .property({key:?}, ..)",
                        thing.name
                    ));
                }
            }
        }
        for own in self.sorted(&says, &level).spawned {
            if let Some(many) = own.solids.too_many() {
                told.push(format!(
                    "object {:?} of level {name:?}: {many} objects are solid with it, and a body \
                     has at most {} parts, so only the first of them is; join some in the \
                     modelling program, or say .look_only(..) of those that need not be solid",
                    own.name,
                    crate::space3d::MAX_PARTS
                ));
            }
        }
        told.dedup();
        told
    }
}

impl Says {
    /// Whether a property of an object can be given to the prefab that the object is.
    fn takes(&self, key: &str, value: &Value, prepared: &Prepared) -> Checked {
        let mut takers = self.properties.iter().filter(|taker| taker.name == key);
        let first = takers.next();
        let mut takers = first.into_iter().chain(takers);
        if let Some(taker) = takers.find(|taker| (taker.held)(prepared)) {
            let Err(error) = (taker.check)(value) else {
                return Ok(());
            };
            return Err((
                format!(
                    "its property {key:?} is {}, which {} cannot take: {}",
                    ron(value),
                    taker.component,
                    error.cause()
                ),
                "Correct the property of the object in the modelling program.",
            ));
        }
        match first {
            None => Ok(()),
            Some(taker) => Err((
                format!(
                    "its property {key:?} is for {}, which the prefab {:?} does not have",
                    taker.component,
                    prepared.name()
                ),
                "Give the prefab the component, or take the property away.",
            )),
        }
    }
}
