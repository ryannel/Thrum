//! A game's screen in words for the system's own reader, `VoiceOver` on a Mac and an iPhone.
//!
//! Nothing is made until a reader asks. It then hears every part of the screen, and works a control
//! as a player's hand does.

use std::{
    ffi::c_void,
    sync::{Arc, Mutex},
};

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role,
    Toggled, Tree, TreeId, TreeUpdate,
};
#[cfg(target_os = "ios")]
use accesskit_ios::SubclassingAdapter;
#[cfg(target_os = "macos")]
use accesskit_macos::SubclassingAdapter;
use thrum_ui::{Ask, Spoken, SpokenPart, SpokenRole};

/// The screen itself, over every part of it. A part's own number is a hash, which is never this.
const SCREEN: NodeId = NodeId(0);

#[derive(Default)]
struct Shared {
    /// Whether a reader listens, once it has begun or stopped.
    listens: Option<bool>,
    asks: Vec<ActionRequest>,
}

/// The reader's side of one window.
pub(crate) struct Reader {
    adapter: SubclassingAdapter,
    shared: Arc<Mutex<Shared>>,
    title: String,
    heard: Option<Spoken>,
}

struct Ears(Arc<Mutex<Shared>>);

impl ActivationHandler for Ears {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.lock().expect("screen reader").listens = Some(true);
        // The game describes its screen with its next picture.
        None
    }
}

#[cfg(target_os = "ios")]
impl accesskit::DeactivationHandler for Ears {
    fn deactivate_accessibility(&mut self) {
        self.0.lock().expect("screen reader").listens = Some(false);
    }
}

impl ActionHandler for Ears {
    fn do_action(&mut self, request: ActionRequest) {
        self.0.lock().expect("screen reader").asks.push(request);
    }
}

impl Reader {
    /// Listen for a reader on this view, before it is shown.
    ///
    /// # Safety
    /// `view` is the live `NSView` or `UIView` of a window that outlives this.
    #[expect(unsafe_code, reason = "the system asks a view what is in it")]
    pub(crate) unsafe fn new(view: *mut c_void, title: &str) -> Self {
        let shared = Arc::<Mutex<Shared>>::default();
        let ears = || Ears(Arc::clone(&shared));
        // SAFETY: The caller lends a live view, which the adapter then holds.
        #[cfg(target_os = "macos")]
        let adapter = unsafe { SubclassingAdapter::new(view, ears(), ears()) };
        // SAFETY: As above.
        #[cfg(target_os = "ios")]
        let adapter = unsafe { SubclassingAdapter::new(view, ears(), ears(), ears()) };
        Self {
            adapter,
            shared,
            title: title.to_owned(),
            heard: None,
        }
    }

    /// Whether a reader listens from here on, once each time that changes.
    pub(crate) fn listens(&self) -> Option<bool> {
        self.shared.lock().expect("screen reader").listens.take()
    }

    /// Say what is on the screen now. `scale` takes a pixel of the picture to one of the window.
    pub(crate) fn hear(&mut self, spoken: &Spoken, scale: [f64; 2]) {
        let title = &self.title;
        let events = self.adapter.update_if_active(|| tree(title, spoken, scale));
        if let Some(events) = events {
            events.raise();
        }
        self.heard = Some(spoken.clone());
    }

    /// Whether the window has the keyboard.
    #[cfg(target_os = "macos")]
    pub(crate) fn focused(&mut self, focused: bool) {
        if let Some(events) = self.adapter.update_view_focus_state(focused) {
            events.raise();
        }
    }

    /// What the reader asks of the screen since the last call.
    pub(crate) fn asks(&self) -> Vec<Ask> {
        let asked = std::mem::take(&mut self.shared.lock().expect("screen reader").asks);
        let part = |id: u64| self.heard.as_ref().and_then(|heard| heard.part(id));
        asked
            .into_iter()
            .filter_map(|request| ask(&request, part(request.target_node.0)))
            .collect()
    }
}

/// The letters a key writes, a step back over one among them.
pub(crate) fn letters(event: &winit::event::KeyEvent) -> Option<String> {
    use winit::keyboard::{Key, NamedKey};
    match event.logical_key {
        Key::Named(NamedKey::Backspace) => Some("\u{8}".to_owned()),
        Key::Named(NamedKey::Delete) => Some("\u{7f}".to_owned()),
        _ => {
            let text = event.text.as_deref()?;
            let written = |letter: char| !letter.is_control();
            text.contains(written).then(|| text.to_owned())
        }
    }
}

/// What a reader's request means to the part it is for.
fn ask(request: &ActionRequest, part: Option<&SpokenPart>) -> Option<Ask> {
    let id = request.target_node.0;
    let steps = |to: f64| match part?.role {
        SpokenRole::Slider { now, .. } if to > now => Some(Ask::Step(id, 1)),
        SpokenRole::Slider { now, .. } if to < now => Some(Ask::Step(id, -1)),
        _ => None,
    };
    match (request.action, &request.data) {
        (Action::Click, _) => Some(Ask::Press(id)),
        (Action::Focus, _) => Some(Ask::Focus(id)),
        (Action::Increment, _) => Some(Ask::Step(id, 1)),
        (Action::Decrement, _) => Some(Ask::Step(id, -1)),
        (Action::SetValue, Some(ActionData::Value(text))) => {
            Some(Ask::Write(id, text.to_string(), text.chars().count()))
        }
        (Action::SetValue, Some(ActionData::NumericValue(to))) => steps(*to),
        _ => None,
    }
}

/// The whole screen as the system's reader takes it.
fn tree(title: &str, spoken: &Spoken, scale: [f64; 2]) -> TreeUpdate {
    let mut screen = Node::new(Role::Window);
    screen.set_label(spoken.menu.as_deref().unwrap_or(title));
    screen.set_children(ids(spoken).collect::<Vec<_>>());
    let mut nodes = vec![(SCREEN, screen)];
    nodes.extend(
        ids(spoken)
            .zip(&spoken.parts)
            .map(|(id, part)| (id, node(part, scale))),
    );
    let focus = spoken.writing.map(|(id, _)| id).or(spoken.focus);
    let focus = focus.filter(|id| spoken.part(*id).is_some());
    TreeUpdate {
        nodes,
        tree: Some(Tree::new(SCREEN)),
        tree_id: TreeId::ROOT,
        focus: focus.map_or(SCREEN, NodeId),
    }
}

fn ids(spoken: &Spoken) -> impl Iterator<Item = NodeId> {
    spoken.parts.iter().map(|part| NodeId(part.id))
}

fn node(part: &SpokenPart, scale: [f64; 2]) -> Node {
    let mut node = Node::new(match part.role {
        SpokenRole::Text => Role::Label,
        SpokenRole::Heading => Role::Heading,
        SpokenRole::Picture => Role::Image,
        SpokenRole::Button => Role::Button,
        SpokenRole::Switch(_) => Role::Switch,
        SpokenRole::Slider { .. } | SpokenRole::Choice => Role::Slider,
        SpokenRole::Field => Role::TextInput,
        SpokenRole::Meter(_) => Role::Meter,
    });
    let [x, y, wide, high] = part.bounds;
    node.set_bounds(Rect {
        x0: x * scale[0],
        y0: y * scale[1],
        x1: (x + wide) * scale[0],
        y1: (y + high) * scale[1],
    });
    if part.role == SpokenRole::Text {
        // A text's words are what it says, and not a name for it.
        node.set_value(match &part.value {
            Some(value) => format!("{}, {value}", part.words),
            None => part.words.clone(),
        });
    } else {
        node.set_label(part.words.as_str());
        if let Some(value) = &part.value {
            node.set_value(value.as_str());
        }
    }
    match part.role {
        SpokenRole::Switch(on) => node.set_toggled(Toggled::from(on)),
        SpokenRole::Slider { low, high, now } => {
            node.set_min_numeric_value(low);
            node.set_max_numeric_value(high);
            node.set_numeric_value(now);
        }
        SpokenRole::Meter(full) => {
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(1.0);
            node.set_numeric_value(full);
        }
        _ => {}
    }
    if part.chosen {
        node.set_selected(true);
    }
    if !part.role.works() {
        return node;
    }
    if !part.enabled {
        node.set_disabled();
        return node;
    }
    node.add_action(Action::Focus);
    node.add_action(Action::Click);
    if matches!(part.role, SpokenRole::Slider { .. } | SpokenRole::Choice) {
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    }
    if part.role == SpokenRole::Field {
        node.add_action(Action::SetValue);
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: u64, role: SpokenRole, words: &str) -> SpokenPart {
        SpokenPart {
            id,
            role,
            words: words.to_owned(),
            value: None,
            enabled: true,
            chosen: false,
            bounds: [10.0, 20.0, 100.0, 40.0],
        }
    }

    fn request(action: Action, target: u64, data: Option<ActionData>) -> ActionRequest {
        ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(target),
            data,
        }
    }

    #[test]
    fn a_reader_hears_every_part_in_order_and_stands_where_the_keys_do() {
        let slider = SpokenRole::Slider {
            low: 0.0,
            high: 10.0,
            now: 4.0,
        };
        let spoken = Spoken {
            parts: vec![
                part(7, SpokenRole::Heading, "Hollow"),
                part(8, SpokenRole::Field, "Your name"),
                part(9, slider, "Sound"),
            ],
            focus: Some(8),
            writing: None,
            menu: Some("Hollow".to_owned()),
        };
        let update = tree("A game", &spoken, [0.5, 0.5]);
        let names: Vec<_> = update.nodes.iter().map(|(_, node)| node.label()).collect();
        assert_eq!(
            names,
            [
                Some("Hollow"),
                Some("Hollow"),
                Some("Your name"),
                Some("Sound")
            ]
        );
        assert_eq!(update.focus, NodeId(8));
        let place = update.nodes[2].1.bounds().expect("a place");
        assert_eq!((place.x0, place.y1), (5.0, 30.0));

        let sound = spoken.part(9);
        let to = |value| request(Action::SetValue, 9, Some(ActionData::NumericValue(value)));
        assert_eq!(ask(&to(6.0), sound), Some(Ask::Step(9, 1)));
        assert_eq!(ask(&to(1.0), sound), Some(Ask::Step(9, -1)));
        let ada = request(Action::SetValue, 8, Some(ActionData::Value("Ada".into())));
        assert_eq!(
            ask(&ada, spoken.part(8)),
            Some(Ask::Write(8, "Ada".to_owned(), 3))
        );
    }
}
