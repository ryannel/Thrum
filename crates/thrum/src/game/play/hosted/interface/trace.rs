//! Replay adapter on the same display, key bindings and hit test as the hosted game.
use super::{Contact, Display, Duration, Event, TestGame, Theme, UiKey};
use crate::{
    Error, Result,
    game::screen_events::{Contact as RawContact, Layout, ScreenEvent as Raw},
};
use serde_json::{Value, json};

fn contact(id: RawContact) -> Contact<thrum_app::KeyCode> {
    match id {
        RawContact::Touch(n) => Contact::Touch(n),
        RawContact::Pointer(n) => Contact::Pointer(n),
    }
}

pub(in crate::game) fn choice_key(control: &crate::frame::ui::Control) -> Option<String> {
    let name = control.choice_key.as_ref()?;
    Some(serde_json::from_str::<String>(name).unwrap_or_else(|_| name.clone()))
}

/// Opening a scope can change logical focus at submission, after paint.
/// Touch can hide its highlight while the button keeps keyboard focus.
pub(in crate::game) struct Painted {
    pub(in crate::game) list: thrum_ui::PaintList,
    pub(in crate::game) highlight: Option<u32>,
}

impl Display {
    pub(in crate::game) fn replay(theme: &Theme) -> Result<Self> {
        Self::new(theme).map_err(|e| Error::invalid("trace layout", e.to_string()))
    }

    pub(in crate::game) fn replay_layout(&mut self, extent: [u32; 2], layout: Option<Layout>) {
        // The recorded insets are already in the units of the chosen font
        // sheet. Use that scale directly on a private 1x output.
        self.output = layout.map(|m| thrum_app::OutputMetrics {
            extent,
            density: f64::from(m.scale),
            insets: m.insets.map(f64::from),
        });
    }

    pub(in crate::game) fn draw_layout(
        &mut self,
        game: &mut TestGame,
        extent: [u32; 2],
        reflow: bool,
    ) -> Painted {
        game.sync_touch_bindings();
        let interface = game.screen.interface.borrow();
        let groups = if reflow {
            &interface.submitted
        } else {
            &interface.draft
        };
        let modal = groups.iter().any(crate::frame::ui::Group::exclusive);
        let touch = (!modal)
            .then(|| game.screen.input.touch.overlay())
            .flatten();
        let mut highlight = None;
        self.enlarge(game);
        let list = self.paint(extent, groups, touch.as_ref(), |id| highlight = Some(id));
        Painted { list, highlight }
    }

    pub(in crate::game) fn submit_layout(&mut self, game: &TestGame, now: Duration) {
        self.submitted(&mut game.screen.interface.borrow_mut(), now);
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
            .find(|g| g.place.exclusive())
            .and_then(|g| {
                g.elements.iter().find_map(|e| match e {
                    super::Element::Text(title, ..) => Some(&title.text),
                    _ => None,
                })
            });
        let bounds = |b: thrum_ui::Box2| [b.origin[0], b.origin[1], b.size[0], b.size[1]];
        self.routes.as_mut().expect("tracing").push(json!({
            "disposition":reason,"node":witness.node,"modal":modal,
            "control":control.map(|c|if c.detail.is_some(){"card"}else{"button"}),
            "label":control.map(|c|&c.label),"choice_key":control.and_then(choice_key),
            "drawn":witness.drawn.map(bounds),"hit":witness.hit.map(bounds)
        }));
    }

    /// Work a control by its name: a press where it is, or its value at once.
    fn named_action(
        &mut self,
        game: &mut TestGame,
        raw: &Raw,
        now: Duration,
    ) -> Result<Option<Event<thrum_app::KeyCode>>> {
        use crate::frame::ui::{Edit, TestTarget, key_id};
        let (id, edit) = {
            let interface = game.screen.interface.borrow();
            match raw {
                Raw::Activate(id) => (*id, Edit::Press),
                Raw::ClickLabel(label) => {
                    TestTarget::Label(label.as_str()).resolve(&interface, None)?
                }
                Raw::SetValue(label, value) => {
                    TestTarget::Label(label.as_str()).resolve(&interface, Some(value))?
                }
                Raw::ChooseKey(name) => {
                    TestTarget::Key(name.as_str(), key_id(name)).resolve(&interface, None)?
                }
                _ => unreachable!("named activation"),
            }
        };
        let bounds = self
            .identities
            .get(&super::Identity::Control(id, 0))
            .copied()
            .filter(|node| self.submitted_keys.contains_key(node))
            .and_then(|node| self.router.bounds(node));
        let Some(bounds) = bounds else {
            return Err(Error::invalid(
                "trace input",
                "control absent from submitted layout",
            ));
        };
        if edit != Edit::Press || self.out_of_sight(id) {
            let interface = game.screen.interface.get_mut();
            interface.edits.push((id, edit));
            if let Some(routes) = &mut self.routes {
                let control = interface.controls().find(|control| control.id == id);
                routes.push(json!({
                    "disposition": "activated", "label": control.map(|control| &control.label)
                }));
            }
            return Ok(None);
        }
        let position = Some(std::array::from_fn(|i| {
            bounds.size[i].mul_add(0.5, bounds.origin[i])
        }));
        self.route(
            Event::Press {
                contact: Contact::Pointer(0),
                position,
                intent: None,
            },
            now,
            game,
        );
        Ok(Some(Event::Release(Contact::Pointer(0), position)))
    }

    pub(in crate::game) fn route_recorded(
        &mut self,
        game: &mut TestGame,
        raw: &Raw,
        now: Duration,
        observe: bool,
        selected: Option<u16>,
    ) -> Result<Vec<Value>> {
        let place = game.screen.seats.replayed.unwrap_or(0);
        let pad = if observe {
            raw.pad_reading().map(|reading| {
                PadChange::new(
                    game.screen.input.at(place).pad.reading,
                    reading.conditioned(),
                    selected,
                )
            })
        } else {
            None
        };
        let observe = observe
            && pad
                .as_ref()
                .is_none_or(|p| p.selected.is_none() || p.buttons != 0);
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
            Raw::Pad { .. } => {
                let reading = raw.pad_reading().expect("pad event");
                for (intent, down) in game.screen.input.at(place).pad(reading) {
                    if pad.as_ref().is_none_or(|p| p.follows(intent)) {
                        self.route_pad(intent, down, now, game);
                    } else {
                        let keep = self.routes.take();
                        self.route_pad(intent, down, now, game);
                        self.routes = keep;
                    }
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
            Raw::Scroll(p, by) => Some(Event::Scroll(p, by)),
            Raw::Pinch(p, times) => Some(Event::Pinch(p, times)),
            Raw::Interrupted => Some(Event::Interrupted),
            Raw::Typed(ref text) => {
                super::reader::typed(text, game);
                None
            }
            Raw::Motion(delta) => {
                game.screen.input.movement(delta);
                None
            }
            Raw::Captured(value) => {
                game.pointer_captured(value);
                None
            }
            Raw::Activate(_) | Raw::ClickLabel(_) | Raw::ChooseKey(_) | Raw::SetValue(..) => {
                self.named_action(game, raw, now)?
            }
            Raw::Viewport(..)
            | Raw::Draw { .. }
            | Raw::Submit
            | Raw::SubmitInterface
            | Raw::Queued { .. } => None,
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
                    sampling(game, raw, widget(game).or(held), pad.as_ref(), row);
                }
            }
        }
        Ok(routes)
    }
}

fn sampling(
    game: &TestGame,
    raw: &Raw,
    widget: Option<(&str, Option<&str>)>,
    pad: Option<&PadChange>,
    row: &mut Value,
) {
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
        } else if let Some(change) = pad {
            crate::Pad::parse(binding).is_some_and(|binding| change.includes(binding))
        } else if let Some((widget, label)) = widget {
            match widget {
                "Touch::button" => parse_button_label(binding) == label,
                "Touch::stick" => {
                    is_touch_call(binding, "stick") || is_touch_call(binding, "stick_x")
                }
                _ => is_touch_call(binding, widget.trim_start_matches("Touch::")),
            }
        } else {
            let mouse = |names: &[&str]| {
                let name = binding.rsplit("::").next().unwrap_or_default().trim();
                binding.contains("Mouse") && names.iter().any(|own| name.starts_with(own))
            };
            match raw {
                Raw::Motion(_) => mouse(&["look"]),
                Raw::Scroll(..) => mouse(&["wheel", "WHEEL"]),
                Raw::Pinch(..) => mouse(&["wheel"]) || is_touch_call(binding, "pinch"),
                _ => false,
            }
        }
    });
    let pressed =
        matches!(raw, Raw::Key(_, true) | Raw::Down(..)) || pad.is_some_and(|p| p.presses != 0);
    let read = key.is_some_and(|key| input.reads.key(key))
        || pad.is_some_and(|change| input.reads.buttons(change.presses));
    if pressed && read {
        row["read_by_screen"] = true.into();
    }
    row["sampling"] = if bindings.is_empty() && pressed {
        json!("unbound_input")
    } else if pressed && !input.accepts_play_presses() {
        json!("paused_screen_ignores_new_press")
    } else if !bindings.is_empty() && !bindings.iter().any(|v| v["enabled"] == true) {
        row["active"] = bindings[0]["active"].clone();
        row["required"] = bindings[0]["required"].clone();
        json!("inactive_context")
    } else {
        json!("sampled")
    };
    row["bindings"] = json!(bindings);
}

use crate::{
    __derive::PadReading,
    frame::pad::{BUTTONS, PadIntent, button_intent},
};

/// A shell reports the entire pad at once. Attribute only changed controls,
/// even on release and when another axis or button is held.
struct PadChange {
    buttons: u16,
    presses: u16,
    axes: [bool; 6],
    selected: Option<u16>,
}

impl PadChange {
    fn new(before: PadReading, after: PadReading, selected: Option<u16>) -> Self {
        let buttons = (before.buttons ^ after.buttons) & selected.unwrap_or(u16::MAX);
        let presses = buttons & after.buttons;
        let axes = std::array::from_fn(|i| {
            before.axes[i].to_bits() != after.axes[i].to_bits() && selected.is_none()
        });
        Self {
            buttons,
            presses,
            axes,
            selected,
        }
    }

    fn includes(&self, pad: crate::Pad) -> bool {
        let changed = |p: crate::Pad| p.button().is_some_and(|i| self.buttons & (1 << i) != 0);
        match pad.name() {
            "LEFT_STICK" => self.axes[0] || self.axes[1],
            "RIGHT_STICK" => self.axes[2] || self.axes[3],
            "DPAD_X" => changed(crate::Pad::DPAD_LEFT) || changed(crate::Pad::DPAD_RIGHT),
            "DPAD_Y" => changed(crate::Pad::DPAD_UP) || changed(crate::Pad::DPAD_DOWN),
            _ => changed(pad) || pad.axis().is_some_and(|i| self.axes[i]),
        }
    }

    fn follows(&self, intent: PadIntent) -> bool {
        self.selected.is_none()
            || BUTTONS
                .iter()
                .enumerate()
                .any(|(i, _)| self.buttons & (1 << i) != 0 && button_intent(i) == Some(intent))
    }
}
