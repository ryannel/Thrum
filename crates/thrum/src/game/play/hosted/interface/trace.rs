//! Replay adapter on the same display, key bindings and hit test as the hosted game.
use super::{Contact, Display, Duration, Event, Place, TestGame, UiKey};
use crate::{
    Error, Result,
    game::screen_events::{Contact as RawContact, ScreenEvent as Raw},
};
use serde_json::{Value, json};

fn contact(id: RawContact) -> Contact<thrum_app::KeyCode> {
    match id {
        RawContact::Touch(n) => Contact::Touch(n),
        RawContact::Pointer(n) => Contact::Pointer(n),
    }
}

impl Display {
    pub(in crate::game) fn replay() -> Result<Self> {
        Self::new().map_err(|e| Error::invalid("trace layout", e.to_string()))
    }

    pub(in crate::game) fn draw_layout(&mut self, game: &mut TestGame, extent: [u32; 2]) -> Result {
        game.sync_touch_bindings();
        let interface = game.screen.interface.borrow();
        let modal = interface.draft.iter().any(|g| g.place == Place::Modal);
        let touch = (!modal)
            .then(|| game.screen.input.touch.overlay())
            .flatten();
        self.paint(extent, &interface.draft, touch)
            .map_err(|e| Error::invalid("trace layout", e.to_string()))?;
        Ok(())
    }

    pub(in crate::game) fn submit_layout(&mut self, game: &mut TestGame, now: Duration) {
        self.submitted(now);
        game.screen().__picture_submitted();
    }

    pub(in crate::game) fn focus_node(&self) -> Option<u32> {
        self.router.focus()
    }

    pub(super) fn note_route(&mut self, event: &Event<UiKey>, now: Duration, game: &TestGame) {
        use thrum_ui::Routing;
        let witness = self.router.disposition(event, now);
        let reason = match witness.routing {
            Routing::Activated => "activated",
            Routing::Cancelled => "cancelled",
            Routing::DisabledControl => "disabled_control",
            Routing::DisarmedScope => "disarmed_scope",
            Routing::ExclusiveScope => "exclusive_modal_scrim",
            Routing::SlidOffControl => "slid_off_control",
            Routing::SuspendedContact => "suspended_contact",
            Routing::PassedToGame => "passed_to_game",
            Routing::Handled => "handled",
            Routing::Ignored => "ignored",
        };
        let key = witness.node.and_then(|id| self.submitted_keys.get(&id));
        let interface = game.screen.interface.borrow();
        let control = interface.controls().find(|c| Some(&c.id) == key);
        let modal = interface
            .submitted
            .iter()
            .find(|g| g.place == Place::Modal)
            .and_then(|g| {
                g.elements.iter().find_map(|e| match e {
                    super::Element::Text(title, _) => Some(title),
                    _ => None,
                })
            });
        let bounds = |b: thrum_ui::Box2| [b.origin[0], b.origin[1], b.size[0], b.size[1]];
        self.routes.as_mut().expect("tracing").push(json!({
            "disposition":reason,"node":witness.node,"modal":modal,
            "control":control.map(|c|if c.detail.is_some(){"card"}else{"button"}),
            "label":control.map(|c|&c.label),"choice_key":control.and_then(|c|c.key).map(|k|k.to_string()),
            "drawn":witness.drawn.map(bounds),"hit":witness.hit.map(bounds)
        }));
    }

    pub(in crate::game) fn route_recorded(
        &mut self,
        game: &mut TestGame,
        raw: &Raw,
        now: Duration,
        observe: bool,
    ) -> Result<Vec<Value>> {
        let widget = |game: &TestGame| match *raw {
            Raw::Down(RawContact::Touch(id), _)
            | Raw::Move(RawContact::Touch(id), _)
            | Raw::Up(RawContact::Touch(id), _)
            | Raw::Cancel(RawContact::Touch(id)) => game.screen.input.touch.widget(id),
            _ => None,
        };
        let held = if observe { widget(game) } else { None };
        self.routes = observe.then(Vec::new);
        let event = match *raw {
            Raw::Key(ref name, down) => {
                let key =
                    crate::Key::named(name).ok_or_else(|| Error::invalid("trace input", name))?;
                if let Some(code) = super::super::key_code(key) {
                    Some(thrum_app::interface_key(code, down, false, false))
                } else {
                    game.screen_key(key, down);
                    None
                }
            }
            Raw::Pad {
                connected,
                buttons,
                axes,
            } => {
                let reading = crate::__derive::PadReading {
                    connected,
                    buttons,
                    axes,
                };
                for (intent, down) in game.screen.input.pad(reading) {
                    self.route_pad(intent, down, now, game);
                }
                None
            }
            Raw::Down(id, p) => Some(Event::Press {
                contact: contact(id),
                position: Some(p),
                intent: None,
            }),
            Raw::Move(id, p) => Some(Event::Move(contact(id), p)),
            Raw::Up(id, p) => Some(Event::Release(contact(id), p)),
            Raw::Cancel(id) => Some(Event::Cancel(contact(id))),
            Raw::Hover(p) => Some(Event::Hover(p)),
            Raw::Interrupted => Some(Event::Interrupted),
            Raw::Motion(delta) => {
                game.screen.input.movement(delta);
                None
            }
            Raw::Captured(value) => {
                game.screen.input.captured(value);
                None
            }
            Raw::Activate(id) => {
                let node = self
                    .submitted_keys
                    .iter()
                    .find(|(_, key)| **key == id)
                    .map(|(n, _)| *n);
                if let Some(p) = node.and_then(|n| self.router.bounds(n)) {
                    let position =
                        Some(std::array::from_fn(|i| p.size[i].mul_add(0.5, p.origin[i])));
                    self.route(
                        Event::Press {
                            contact: Contact::Pointer(0),
                            position,
                            intent: None,
                        },
                        now,
                        game,
                    );
                    Some(Event::Release(Contact::Pointer(0), position))
                } else {
                    return Err(Error::invalid(
                        "trace input",
                        "control absent from submitted layout",
                    ));
                }
            }
            Raw::Viewport(..) | Raw::Draw { .. } | Raw::Submit => None,
        };
        if let Some(event) = event {
            self.route(event, now, game);
        }
        let mut routes = self.routes.take().unwrap_or_default();
        if observe {
            if routes.is_empty() {
                routes.push(json!({"disposition":"passed_to_game"}));
            }
            for row in &mut routes {
                row["event"] = json!(raw);
                if matches!(raw, Raw::Captured(true)) {
                    row["disposition"] = json!("pointer_capture_gesture");
                } else if row["disposition"] == "passed_to_game" {
                    sampling(game, raw, widget(game).or(held), row);
                }
            }
        }
        Ok(routes)
    }
}

fn sampling(game: &TestGame, raw: &Raw, widget: Option<(&str, Option<&str>)>, row: &mut Value) {
    use crate::frame::{
        input::{axis_keys, button_key, stick_keys},
        touch::{is_touch_call, parse_button_label},
    };
    let input = &game.screen.input;
    let key = match raw {
        Raw::Key(name, _) => Some(name.as_str()),
        Raw::Down(RawContact::Pointer(n), _) | Raw::Up(RawContact::Pointer(n), _) => {
            ["MouseLeft", "MouseRight", "MouseMiddle"]
                .get(usize::from(*n))
                .copied()
        }
        _ => None,
    };
    if let Some((widget, label)) = widget {
        row["widget"] = json!(widget);
        row["label"] = json!(label);
    }
    let bindings = game.authority.state.input.trace_bindings(input, |binding| {
        if let Some(key) = key {
            button_key(binding) == key
                || axis_keys(binding).is_some_and(|keys| keys.contains(&key))
                || stick_keys(binding).is_some_and(|keys| keys.contains(&key))
        } else if let Raw::Pad { buttons, axes, .. } = raw {
            crate::Pad::parse(binding).is_some_and(|pad| {
                pad.button().is_some_and(|i| buttons & (1 << i) != 0)
                    || pad.axis().is_some_and(|i| axes[i] != 0.0)
                    || matches!(pad.name(), "LEFT_STICK" | "RIGHT_STICK")
                        && axes[..4].iter().any(|v| *v != 0.0)
            })
        } else if let Some((widget, label)) = widget {
            match widget {
                "Touch::button" => parse_button_label(binding) == label,
                "Touch::stick" => {
                    is_touch_call(binding, "stick") || is_touch_call(binding, "stick_x")
                }
                _ => is_touch_call(binding, widget.trim_start_matches("Touch::")),
            }
        } else {
            matches!(raw, Raw::Motion(_)) && binding.contains("Mouse") && binding.contains("look_x")
        }
    });
    let pressed = matches!(raw, Raw::Key(_, true) | Raw::Down(..))
        || matches!(raw,Raw::Pad{buttons,..} if *buttons!=0);
    row["sampling"] = if pressed && !input.accepts_play_presses() {
        json!("paused_screen_ignores_new_press")
    } else if bindings.is_empty() && pressed {
        json!("unbound_input")
    } else if !bindings.is_empty() && !bindings.iter().any(|v| v["enabled"] == true) {
        row["active"] = bindings[0]["active"].clone();
        row["required"] = bindings[0]["required"].clone();
        json!("inactive_context")
    } else {
        json!("sampled")
    };
    row["bindings"] = json!(bindings);
}
