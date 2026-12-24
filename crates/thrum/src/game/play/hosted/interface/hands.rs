//! A tool's hands on the laid-out interface: the same routes and hit test as a player's own.
use serde_json::{Value, json};

use super::{Display, Duration, Identity, TestGame};
use crate::{
    Result,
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
            game.observe_pad(reading);
        }
        let routes = self
            .display
            .route_recorded(game, event, self.now, true, None)?;
        Ok(told(event, &routes))
    }

    fn place(&self, spot: Spot) -> Option<[f64; 4]> {
        let display = &*self.display;
        let bounds = match spot {
            Spot::Control(id) => {
                let (node, _) = display.submitted_keys.iter().find(|(_, key)| **key == id)?;
                display.router.bounds(*node)?
            }
            Spot::Element(group, element) => {
                let node = [
                    Identity::Element(group, element),
                    Identity::Prompt(group, element, 1),
                ]
                .iter()
                .find_map(|identity| display.identities.get(identity))?;
                display.tree.as_ref()?.bounds(*node)?
            }
        };
        let [x, y] = bounds.origin;
        let [width, height] = bounds.size;
        Some([x, y, width, height].map(|points| points * f64::from(display.scale)))
    }

    fn focus(&self, _: &TestGame) -> Option<u64> {
        let node = self.display.router.focus()?;
        self.display.submitted_keys.get(&node).copied()
    }

    fn extent(&self) -> Option<[u32; 2]> {
        self.display.last_viewport.map(|viewport| viewport.extent)
    }
}

/// What one press did, in the few words a tool needs. The interface can handle it in several
/// parts, and the one that says most is the one that worked something.
fn told(event: &Raw, routes: &[Value]) -> Option<Value> {
    let press = match event {
        Raw::Key(name, true) | Raw::ClickLabel(name) | Raw::ChooseKey(name) => name.clone(),
        Raw::Down(..) => "pointer".to_owned(),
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
    // A key that no rule reads can still be one of the screen's own, so do not call it unbound.
    let sampled = route["sampling"]
        .as_str()
        .filter(|how| *how != "unbound_input");
    let mut row = json!({"press": press, "did": sampled.or(route["disposition"].as_str())});
    if let Some(label) = route["label"].as_str().filter(|label| *label != press) {
        row["on"] = label.into();
    }
    let actions = actions(route);
    if !actions.is_empty() {
        row["actions"] = actions.into();
    }
    Some(row)
}
