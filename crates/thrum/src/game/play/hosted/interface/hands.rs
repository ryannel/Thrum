//! A tool's hands on the laid-out interface: the same routes and hit test as a player's own.
use serde_json::{Value, json};

use thrum_ui::Box2;

use super::{Display, Duration, Identity, TestGame};
use crate::{
    Result,
    frame::pad::PadIntent,
    game::{
        dev::hands::{Fingers, Spot},
        screen_events::ScreenEvent as Raw,
    },
};

/// The interface at one host frame.
pub(in crate::game::play) struct Reach<'a> {
    pub(in crate::game::play) display: &'a mut Display,
    pub(in crate::game::play) now: Duration,
}

impl Fingers for Reach<'_> {
    fn offer(&mut self, game: &mut TestGame, event: &Raw) -> Result<Option<Value>> {
        if let Some(reading) = event.pad_reading() {
            game.observe_pad(0, reading);
        }
        let routes = self
            .display
            .route_recorded(game, event, self.now, true, None)?;
        Ok(told(event, &routes))
    }

    fn work(&mut self, game: &mut TestGame, intent: PadIntent, down: bool) {
        self.display.route_pad(intent, down, self.now, game);
    }

    fn place(&self, spot: Spot) -> Option<[f64; 4]> {
        let display = &*self.display;
        let [low, high] = match spot {
            Spot::Control(id) => {
                let (node, _) = display.submitted_keys.iter().find(|(_, key)| **key == id)?;
                corners(display.router.bounds(*node)?)
            }
            Spot::Element(group, element) => {
                let tree = display.tree.as_ref()?;
                let part = |part| {
                    display
                        .identities
                        .get(&Identity::Element(group, element, part))
                };
                let parts = (0..).map_while(part).filter_map(|node| tree.bounds(*node));
                parts.map(corners).reduce(|[low, high], [from, to]| {
                    [
                        [low[0].min(from[0]), low[1].min(from[1])],
                        [high[0].max(to[0]), high[1].max(to[1])],
                    ]
                })?
            }
        };
        let place = [low[0], low[1], high[0] - low[0], high[1] - low[1]];
        Some(place.map(|points| points * f64::from(display.scale)))
    }

    fn focus(&self, _: &TestGame) -> Option<u64> {
        let node = self.display.router.focus()?;
        self.display.submitted_keys.get(&node).copied()
    }

    fn extent(&self) -> Option<[u32; 2]> {
        self.display.last_viewport.map(|viewport| viewport.extent)
    }
}

/// The first and last corner of a box.
fn corners(Box2 { origin, size }: Box2) -> [[f64; 2]; 2] {
    [origin, [origin[0] + size[0], origin[1] + size[1]]]
}

/// What one press did, in the few words a tool needs. The interface can handle it in several
/// parts, and the one that says most is the one that worked something.
fn told(event: &Raw, routes: &[Value]) -> Option<Value> {
    let press = match event {
        Raw::Key(name, true) | Raw::ClickLabel(name) | Raw::ChooseKey(name) => name.clone(),
        Raw::SetValue(label, value) => format!("{label}={value}"),
        Raw::Down(..) => "pointer".to_owned(),
        Raw::Up(..)
            if routes
                .iter()
                .any(|route| route["disposition"] == "activated") =>
        {
            "pointer".to_owned()
        }
        Raw::Pad { buttons, axes, .. } if *buttons != 0 || axes.iter().any(|axis| *axis != 0.0) => {
            "pad".to_owned()
        }
        _ => return None,
    };
    let actions = |route: &Value| -> Vec<String> {
        let bindings = route["bindings"].as_array().into_iter().flatten();
        bindings
            .filter(|binding| binding["enabled"] == true)
            .filter_map(|binding| {
                let part = |name| binding[name].as_str();
                Some(format!("{}.{}", part("map")?, part("field")?))
            })
            .collect()
    };
    let route = routes
        .iter()
        .find(|route| route["disposition"] == "activated")
        .or_else(|| routes.iter().find(|route| !actions(route).is_empty()))
        .or(routes.last())?;
    // What no rule reads can still be the screen's own, and a pause does not keep it from that.
    let sampled = route["sampling"].as_str().filter(|how| match *how {
        "unbound_input" => false,
        "paused_screen_ignores_new_press" => route["read_by_screen"] != true,
        _ => true,
    });
    let mut row = json!({"press": press, "did": sampled.or(route["disposition"].as_str())});
    if let Some(label) = route["label"].as_str().filter(|label| *label != press) {
        row["on"] = label.into();
    }
    let actions = actions(route);
    if !actions.is_empty() && row["did"] != "passed_to_game" {
        row["actions"] = actions.into();
    }
    Some(row)
}
