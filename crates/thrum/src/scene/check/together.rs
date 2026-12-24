//! What a game says about people at one machine, held against what its scenes give them.
use super::{Definition, named, short};
use crate::{
    Error, Key, LocalPlayers, Result,
    frame::{
        input::{axis_keys, button_key, stick_keys},
        pad::FieldBinding,
    },
    game::seating::on_the_right,
    input::frame::Maps,
    player::SEAT_COUNT,
};

/// The game and its scenes disagree about who plays at one machine.
const PEOPLE: &str = "T0223";
/// An action that somebody on half a keyboard cannot do.
const HALVES: &str = "T0224";

/// What a game and its scenes say about people at one machine.
pub(crate) struct Party {
    said: Option<LocalPlayers>,
    /// A camera turns with a player's own look.
    turns: bool,
    /// A scene that says how people share its picture.
    split: Option<&'static str>,
}

impl Party {
    /// Refuse a number of people that no scene seats.
    pub(crate) fn of(scenes: &[Definition], said: Option<LocalPlayers>) -> Result<Self> {
        if let Some(said) = said {
            if !(1..=SEAT_COUNT).contains(&said.most) {
                return Err(Error::refused(
                    PEOPLE,
                    "Game::local_players",
                    format!("the game asks to seat {} at one machine", said.most),
                    format!("Say a number from 1 to {SEAT_COUNT} in LocalPlayers::up_to(..)."),
                ));
            }
            if said.most > 1 && !scenes.iter().any(|scene| scene.players) {
                return Err(Error::refused(
                    PEOPLE,
                    "Game::local_players",
                    format!(
                        "{} may play at one machine, and no scene says what a player is",
                        said.most
                    ),
                    "Add scene.players().spawn(..).control(..) to the scene they play in.",
                ));
            }
        }
        let looks = |scene: &Definition| scene.camera3d.is_some_and(|view| view.look.is_some());
        let split = scenes.iter().find(|scene| scene.split.is_some());
        Ok(Self {
            said,
            turns: scenes.iter().any(looks),
            split: split.map(|scene| scene.label),
        })
    }

    /// How many may play at one machine: what the game says, or else as many as its matches seat.
    ///
    /// A match says that a game is for several, but not that they can play here. They share one
    /// picture and have a pad each. So where the camera turns with a player's own look, or no action
    /// takes a pad, the game has one seat here unless it says otherwise.
    pub(crate) fn seats(&self, maps: &Maps, match_seats: Option<usize>) -> Result<LocalPlayers> {
        let pads = || {
            let mut bindings = maps.fields().flat_map(|(_, fields)| fields);
            bindings.any(|field| field.bindings.iter().any(|key| key.starts_with("Pad")))
        };
        let players = self.said.unwrap_or_else(|| match match_seats {
            Some(seats) if !self.turns && pads() => LocalPlayers::up_to(seats),
            _ => LocalPlayers::one(),
        });
        if players.halves {
            halves(maps.fields())?;
        }
        if let Some(scene) = self.split.filter(|_| players.most == 1) {
            return Err(Error::refused(
                PEOPLE,
                named(scene),
                "the scene says how people at one machine share its picture, and the game seats one",
                "Add .local_players(LocalPlayers::up_to(2)) to the game, or leave scene.split(..) out.",
            ));
        }
        Ok(players)
    }
}

/// Refuse an action that only one half of the keyboard can do, in a game that seats a person on each.
fn halves<'a>(maps: impl Iterator<Item = (&'static str, &'a [FieldBinding])>) -> Result {
    for (map, fields) in maps {
        for field in fields {
            let action = format!("{}::{}", short(map), field.name.to_uppercase());
            let turns = |source: &&str| source.contains("look");
            if field.aim.is_some() || field.bindings.iter().any(turns) {
                return Err(Error::refused(
                    HALVES,
                    action,
                    "a look turns with the mouse, and two on one keyboard share none",
                    "Leave .halves_of_the_keyboard() out, or make the action a Stick or an Axis.",
                ));
            }
            let sides: Vec<bool> = field.bindings.iter().filter_map(|key| side(key)).collect();
            for (right, half) in [(false, "left"), (true, "right")] {
                if !sides.contains(&right) {
                    return Err(Error::refused(
                        HALVES,
                        action,
                        format!("the action has no key on the {half} half of the keyboard"),
                        if right {
                            "Bind one that a second player reaches too: Keys::ARROWS, Keys::LEFT_RIGHT, Keys::UP_DOWN, Key::Enter, or a letter right of T, G and B."
                        } else {
                            "Bind one that the first player reaches too: Keys::WASD, Keys::A_D, Keys::W_S, Key::Space, or a letter up to T, G and B."
                        },
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The half a source is on, and whether that is the right. The mouse is the first player's.
fn side(source: &str) -> Option<bool> {
    let keys = axis_keys(source).map(|keys| keys[0]);
    let keys = keys.or_else(|| stick_keys(source).map(|keys| keys[0]));
    let head = source.split("::").next().unwrap_or_default().trim();
    let key = keys.or_else(|| matches!(head, "Key" | "Mouse").then(|| button_key(source)))?;
    Key::named(key).map(on_the_right)
}
