use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use thrum_app::{GameError, KeyCode, OutputMetrics};
use thrum_ui::{
    Anchor, Box2, Button, ButtonState, Contact, Direction, Event, Image, InputLayout, Intent,
    InterfaceConfig, Node, NodeId, NodeKind, PaintInputs, PaintList, Routed, Router, Scope, Size,
    SizeRule, Tree, TreeError, Viewport,
};

use crate::{
    TestGame, Theme,
    frame::{
        pad::PadIntent,
        touch::TouchOverlay,
        ui::{Edit, Element, Group, Place},
    },
};

/// The interface's key type: the window's keys and the pad's menu controls, each bound to an intent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum UiKey {
    Key(KeyCode),
    Pad(u8),
}

fn lift_contact(contact: Contact<KeyCode>) -> Contact<UiKey> {
    match contact {
        Contact::Key(code) => Contact::Key(UiKey::Key(code)),
        Contact::Pointer(button) => Contact::Pointer(button),
        Contact::Touch(id) => Contact::Touch(id),
    }
}

fn lift(event: Event<KeyCode>) -> Event<UiKey> {
    match event {
        Event::Press {
            contact,
            position,
            intent,
        } => Event::Press {
            contact: lift_contact(contact),
            position,
            intent,
        },
        Event::Repeat(contact) => Event::Repeat(lift_contact(contact)),
        Event::Move(contact, at) => Event::Move(lift_contact(contact), at),
        Event::Hover(at) => Event::Hover(at),
        Event::Scroll(at, by) => Event::Scroll(at, by),
        Event::Pinch(at, times) => Event::Pinch(at, times),
        Event::Release(contact, at) => Event::Release(lift_contact(contact), at),
        Event::Cancel(contact) => Event::Cancel(lift_contact(contact)),
        Event::Interrupted => Event::Interrupted,
        Event::Text(text, source) => Event::Text(text, source),
    }
}

const MODAL: NodeId = 1;
const ROOT: NodeId = 2;
/// The side of the square a finger is given on a smaller control, in points of the display.
const FINGER: f64 = 44.0;
/// Rows one interface may draw: a full screen of text is about two thousand letters, and as many
/// shadows where it stands on the scene.
const ROWS: u32 = 8192;

/// What a node of the tree is, the same from one picture to the next.
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
enum Identity {
    /// A part of an element: its text, a bar's track and fill, a prompt's caps and caption.
    Element(usize, usize, usize),
    /// The panel behind a run of one group's elements.
    Panel(usize, usize),
    /// A part of a control. Part 0 is what is pressed.
    Control(u64, u8),
    TouchStick(u8),
    TouchButton(usize, u8),
    /// A part of the thumb beside a column that scrolls.
    Thumb(Place, u8),
    Scrim,
}

#[cfg(feature = "dev")]
pub(in crate::game::play) mod hands;
mod layout;
#[cfg(feature = "dev")]
mod marks;
#[cfg(feature = "dev")]
mod pick;
#[cfg(feature = "dev")]
pub(in crate::game::play::hosted) use pick::Painted;
mod reach;
#[cfg(feature = "dev")]
pub(in crate::game) mod trace;

use layout::{Canvas, Draw, Item, Placed, State, Type};

pub(in crate::game) struct Display {
    #[cfg(feature = "dev")]
    routes: Option<Vec<serde_json::Value>>,
    theme: Theme,
    /// How much larger than its theme the player wants the interface.
    enlarged: f32,
    kind: Type,
    output: Option<OutputMetrics>,
    tree: Option<Tree>,
    description: Vec<Group>,
    touch_overlay: Option<TouchOverlay>,
    placed: Placed,
    /// How each control was held when it was last drawn, in the order described.
    held: Vec<State>,
    canvas: Option<Canvas>,
    last_viewport: Option<Viewport>,
    identities: HashMap<Identity, NodeId>,
    draft: Option<Draft>,
    router: Router<UiKey>,
    submitted_keys: HashMap<NodeId, u64>,
    scale: u32,
    open: bool,
    activation: Option<NodeId>,
    /// The control that the game knows to have the focus. Where it names another, a menu moved it.
    focus: Option<u64>,
    reaching: reach::Reaching,
    /// The start of each text already said to be cut and where it stood, so each is said once.
    said: HashSet<(Identity, String)>,
    pub(super) error: Option<String>,
}

struct Draft {
    layout: Option<InputLayout>,
    keys: HashMap<NodeId, u64>,
    has_modal: bool,
    scale: u32,
}

impl Display {
    pub(super) fn new(theme: &Theme) -> Result<Self, GameError> {
        Ok(Self {
            #[cfg(feature = "dev")]
            routes: None,
            theme: *theme,
            enlarged: 1.0,
            kind: typeface(theme)?,
            output: None,
            tree: None,
            description: Vec::new(),
            touch_overlay: None,
            placed: Placed::default(),
            held: Vec::new(),
            canvas: None,
            last_viewport: None,
            draft: None,
            router: Router::default(),
            identities: HashMap::new(),
            submitted_keys: HashMap::new(),
            scale: 1,
            open: false,
            activation: None,
            focus: None,
            reaching: reach::Reaching::default(),
            said: HashSet::new(),
            error: None,
        })
    }

    #[cfg(all(feature = "dev", any(target_os = "macos", test)))]
    pub(super) fn for_reload(
        theme: Option<&Theme>,
        output: Option<OutputMetrics>,
    ) -> Result<Option<Self>, GameError> {
        let Some(theme) = theme else {
            return Ok(None);
        };
        // Start with a fresh layout and router. Only the window metrics survive.
        let mut display = Self::new(theme)?;
        display.output = output;
        Ok(Some(display))
    }

    /// A new world must submit its own layout before it can receive input, and may have a new
    /// theme. The window and the glyph page are still the same.
    #[cfg(all(
        feature = "dev",
        any(target_os = "macos", target_arch = "wasm32", test)
    ))]
    pub(super) fn clear_for_reload(&mut self, theme: &Theme) {
        self.routes = None;
        if self.theme != *theme {
            let epoch = self.kind.atlas.sheet().epoch;
            match Type::new(theme) {
                Ok(mut kind) => {
                    kind.atlas.restart_after(epoch);
                    self.kind = kind;
                }
                Err((name, error)) => crate::notice::say(&format!("{name}: {error}")),
            }
            self.theme = *theme;
        }
        self.tree = None;
        self.description.clear();
        self.touch_overlay = None;
        self.placed = Placed::default();
        self.held.clear();
        self.canvas = None;
        self.last_viewport = None;
        self.draft = None;
        self.router = Router::default();
        self.identities.clear();
        self.submitted_keys.clear();
        self.scale = 1;
        self.open = false;
        self.activation = None;
        self.reaching = reach::Reaching::default();
        self.said.clear();
        self.error = None;
    }

    pub(super) fn config() -> InterfaceConfig {
        InterfaceConfig {
            sheets: Vec::new(),
            cooked: None,
            row_capacity: ROWS,
            glyphs: true,
        }
    }

    pub(super) fn output(&mut self, output: OutputMetrics) {
        self.output = Some(output);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "interface viewport points fit f32"
    )]
    pub(in crate::game) fn touch_metrics(&self, extent: [u32; 2]) -> ([f32; 2], [f32; 4]) {
        let (scale, insets) = self.scale_and_insets();
        let viewport = [
            extent[0] as f32 / scale as f32,
            extent[1] as f32 / scale as f32,
        ];
        (viewport, insets.map(|v| v as f32))
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "record the same point-space insets as the touch sampler"
    )]
    pub(super) fn recorded_layout(&self) -> Option<crate::game::screen_events::Layout> {
        let (scale, insets) = self.scale_and_insets();
        (scale != 1 || insets.iter().any(|&v| v != 0.0)).then(|| {
            crate::game::screen_events::Layout {
                scale,
                insets: insets.map(|n| n as f32),
            }
        })
    }

    /// The display's density as touch controls and recordings know it, and the insets in its points.
    fn scale_and_insets(&self) -> (u32, [f64; 4]) {
        self.output.map_or((1, [0.0; 4]), |output| {
            let scale = whole_density(output.density);
            (
                scale,
                output
                    .insets
                    .map(|value| value * output.density / f64::from(scale)),
            )
        })
    }

    /// Draw the interface at the size its player asks for from now on.
    pub(super) fn enlarge(&mut self, game: &TestGame) {
        self.enlarged = game.screen.comfort().text_size.times();
    }

    pub(super) fn paint(
        &mut self,
        extent: [u32; 2],
        description: &[Group],
        touch: Option<TouchOverlay>,
        mut highlight: impl FnMut(NodeId),
    ) -> Result<PaintList, TreeError> {
        let (scale, insets) = self.scale_and_insets();
        let density = f64::from(scale);
        let canvas = Canvas::new(
            extent,
            insets.map(|inset| inset * density),
            density,
            self.theme.scale * self.enlarged,
        );
        let mut keys = HashMap::new();
        let mut held = Vec::new();
        for control in description.iter().flat_map(|group| &group.elements) {
            let Element::Control(control) = control else {
                continue;
            };
            let node = node(&mut self.identities, Identity::Control(control.id, 0));
            keys.insert(node, control.id);
            held.push(match self.router.button_state(node) {
                ButtonState::Pressed => State::Pressed,
                ButtonState::Focused => {
                    highlight(node);
                    State::Focused
                }
                _ => State::Idle,
            });
        }
        let moved = self.reaching.ease() | std::mem::take(&mut self.reaching.dragged);
        let same = self.tree.is_some()
            && !moved
            && !self.reaching.follow
            && self.canvas == Some(canvas)
            && self.held == held
            && self.touch_overlay == touch
            && self.description == description;
        if !same {
            let mut place = |scrolled: &HashMap<_, f64>| {
                let scene = layout::Scene {
                    canvas,
                    theme: &self.theme,
                    groups: description,
                    touch: touch.as_ref(),
                    held: &held,
                    scrolled,
                };
                layout::place(&mut self.kind, &scene)
            };
            let mut placed = place(&self.reaching.scrolled);
            let focus = self.router.focus();
            let focus = focus.and_then(|node| keys.get(&node).copied());
            if self.reaching.laid_out(&placed.bands, focus) {
                placed = place(&self.reaching.scrolled);
            }
            self.show(placed)?;
            self.say_cut(extent);
            self.held = held;
            self.canvas = Some(canvas);
            if self.description != description {
                self.description = description.to_vec();
            }
            self.touch_overlay = touch;
        }
        self.last_viewport = Some(Viewport {
            extent,
            insets,
            scale,
        });
        let modal = !self.placed.over.is_empty();
        let sheet = self.kind.atlas.sheet();
        let tree = self.tree.as_mut().expect("prepared tree");
        let lists_before = tree.stats().lists;
        // The layout already stands on the output's own pixels.
        let paint = tree.frame(
            Viewport {
                extent,
                insets: [0.0; 4],
                scale: 1,
            },
            PaintInputs {
                stamp: None,
                fonts: &[],
                white: Image {
                    sheet: 0,
                    frame: 0,
                    texels: [1, 1],
                },
                glyphs: Some((&sheet, 0)),
            },
        )?;
        let layout = (tree.stats().lists != lists_before
            || scale != self.scale
            || self.open != modal
            || self.submitted_keys != keys
            || self.draft.is_some())
        .then(|| {
            let mut layout = tree.input_layout();
            layout.set_finger(FINGER * density);
            layout
        });
        self.draft = Some(Draft {
            layout,
            keys,
            has_modal: modal,
            scale,
        });
        Ok(paint)
    }

    /// Give the tree what was placed: in the boxes it has when only their contents changed.
    fn show(&mut self, placed: Placed) -> Result<(), TreeError> {
        let old = std::mem::replace(&mut self.placed, placed);
        let pairs = |before: &[Item], after: &[Item]| {
            before.len() == after.len()
                && before.iter().zip(after).all(|(before, after)| {
                    before.key == after.key
                        && before.rect.map(f64::to_bits) == after.rect.map(f64::to_bits)
                        && std::mem::discriminant(&before.draw)
                            == std::mem::discriminant(&after.draw)
                })
        };
        if let Some(tree) = &mut self.tree
            && pairs(&old.items, &self.placed.items)
            && pairs(&old.over, &self.placed.over)
        {
            let old = old.items.iter().chain(&old.over);
            let new = self.placed.items.iter().chain(&self.placed.over);
            for (_, new) in old.zip(new).filter(|(old, new)| old.draw != new.draw) {
                let id = node(&mut self.identities, new.key);
                let kind = new.draw.kind(&mut self.identities);
                tree.set_kind(id, kind);
            }
            return Ok(());
        }
        let mut root = whole(ROOT, NodeKind::Overlay);
        let mut nodes = |items: &[Item]| -> Vec<Node> {
            items
                .iter()
                .map(|item| {
                    let kind = item.draw.kind(&mut self.identities);
                    let mut leaf = Node::new(node(&mut self.identities, item.key), kind);
                    let [x, y, width, height] = item.rect;
                    leaf.anchor = [Anchor::Point(x), Anchor::Point(y)];
                    leaf.size = [Size::fixed(width), Size::fixed(height)];
                    leaf
                })
                .collect()
        };
        root.children = nodes(&self.placed.items);
        if !self.placed.over.is_empty() {
            let mut scope = whole(MODAL, NodeKind::Scope(Scope::default()));
            scope.children = nodes(&self.placed.over);
            root.children.push(scope);
        }
        self.tree = Some(Tree::new(root)?);
        Ok(())
    }

    /// Tell the game's maker about text a player cannot read, once for each.
    fn say_cut(&mut self, [width, height]: [u32; 2]) {
        for line in &self.placed.cut {
            // A clock or a score that counts is still the same text.
            let letters = line.text.chars().filter(|ch| !ch.is_ascii_digit());
            if !self.said.insert((line.key, letters.take(48).collect())) {
                continue;
            }
            let mut start: String = line.text.chars().take(48).collect();
            if start.len() < line.text.len() {
                start.push('…');
            }
            let how = if line.scrolls {
                "so its list scrolls under a wheel or a finger, and a pad cannot reach it there. \
                 Put it in a modal or a page, which keys and pads scroll, or say less at once."
            } else {
                "however small it is set: part of it is cut or covered. Say less at once, or \
                 divide it between pages."
            };
            crate::notice::say(&format!(
                "Ui: a {width}x{height} picture has no room for {start:?}, {how}"
            ));
        }
    }

    /// The texts of an interface that a player could not read in a picture of this size and
    /// density.
    pub(in crate::game) fn cut_text(
        theme: &Theme,
        (extent, density): ([u32; 2], f64),
        description: &[Group],
        touch: Option<&TouchOverlay>,
    ) -> crate::Result<Vec<String>> {
        let mut kind = Type::new(theme)
            .map_err(|(name, error)| crate::Error::invalid(name, error.to_string()))?;
        let held = vec![State::Idle; description.iter().map(|group| group.elements.len()).sum()];
        let scene = layout::Scene {
            canvas: Canvas::new(
                extent,
                [0.0; 4],
                f64::from(whole_density(density)),
                theme.scale,
            ),
            theme,
            groups: description,
            touch,
            held: &held,
            scrolled: &HashMap::new(),
        };
        let cut = layout::place(&mut kind, &scene).cut;
        Ok(cut.into_iter().map(|line| line.text).collect())
    }

    /// The picture that was painted is on the screen, and its game has the focus on this control.
    pub(super) fn submitted(&mut self, focus: Option<u64>, now: Duration) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        self.router.advance(now);
        if self.open && !draft.has_modal {
            self.router.close(MODAL);
        }
        if let Some(layout) = draft.layout {
            self.router.submitted(layout);
        }
        if !self.open && draft.has_modal {
            self.router.open(MODAL, Scope::default(), now);
            self.reaching.follow = true;
        }
        self.open = draft.has_modal;
        self.submitted_keys = draft.keys;
        if focus != self.focus {
            self.focus = focus;
            let node = focus.and_then(|id| self.identities.get(&Identity::Control(id, 0)));
            if let Some(&node) = node {
                self.router.focus_on(node);
                self.reaching.follow = true;
            }
        }
        self.scale = draft.scale;
    }

    pub(super) fn witness(&self) -> serde_json::Value {
        self.layout_witness(1.0)
    }

    #[cfg(feature = "dev")]
    pub(in crate::game) fn trace_witness(&self) -> serde_json::Value {
        self.layout_witness(f64::from(self.scale))
    }

    fn layout_witness(&self, unit: f64) -> serde_json::Value {
        let point = |v: f32| f64::from(v) * unit;
        // The router works in output pixels.
        let pixel = unit / f64::from(self.scale);
        let focused = self.router.focus();
        let stats = self.tree.as_ref().map(Tree::stats);
        let mut keys: Vec<_> = self
            .submitted_keys
            .iter()
            .filter_map(|(&node, &key)| {
                let at = self.router.bounds(node)?;
                Some((node, key, at))
            })
            .collect();
        keys.sort_by(|a, b| {
            a.2.origin[1]
                .total_cmp(&b.2.origin[1])
                .then(a.2.origin[0].total_cmp(&b.2.origin[0]))
        });
        serde_json::json!({
            "scope": self.open.then_some(MODAL),
            "scale": self.scale,
            "error": self.error,
            "focused": focused,
            "activation": self.activation,
            "viewport": self.last_viewport.map(|vp| {
                let safe = vp.safe();
                serde_json::json!({
                    "extent": vp.extent,
                    "insets": vp.insets,
                    "scale": vp.scale,
                    "safe_origin": safe.origin,
                    "safe_size": safe.size,
                })
            }),
            "touch": self.touch_overlay.as_ref().map(|overlay| {
                serde_json::json!({
                    "stick": overlay.stick.map(|s| serde_json::json!({
                        "center": s.center.map(point),
                        "knob": s.knob.map(point),
                        "radius": point(s.radius),
                        "vector": s.vector,
                    })),
                    "buttons": overlay.buttons.iter().map(|b| serde_json::json!({
                        "label": b.label,
                        "center": b.center.map(point),
                        "radius": point(b.radius),
                        "pressed": b.pressed,
                    })).collect::<Vec<_>>(),
                })
            }),
            "layout": keys.iter().map(|(node, key, at)| {
                serde_json::json!({"node": node, "key": key.to_string(), "origin": at.origin.map(|v| v * pixel), "size": at.size.map(|v| v * pixel)})
            }).collect::<Vec<_>>(),
            "texts": self.text_witness(),
            "cut": self.placed.cut.iter().map(|line| &line.text).collect::<Vec<_>>(),
            "layouts_built": stats.map(|stats| stats.layouts),
            "paint_lists": stats.map(|stats| stats.lists),
        })
    }

    /// Each text's box and size in output pixels, in paint order.
    fn text_witness(&self) -> Vec<serde_json::Value> {
        self.placed
            .lines
            .iter()
            .map(|line| {
                let [x, y, width, height] = line.rect;
                serde_json::json!({
                    "text": line.text,
                    "place": format!("{:?}", line.place),
                    "pixels": line.pixels,
                    "origin": [x, y],
                    "size": [width, height],
                })
            })
            .collect()
    }

    pub(super) fn route(&mut self, event: Event<KeyCode>, now: Duration, game: &mut TestGame) {
        let raw_key = match &event {
            Event::Press {
                contact: Contact::Key(code),
                ..
            } => super::key(*code).map(|key| (key, true)),
            Event::Release(Contact::Key(code), _) | Event::Cancel(Contact::Key(code)) => {
                super::key(*code).map(|key| (key, false))
            }
            _ => None,
        };
        // InputContext separates game actions from context-free local keys while a modal is open.
        let mut place = 0;
        if let Some((key, down)) = raw_key {
            let Some((whose, _)) = game.hand_key(key, down) else {
                return;
            };
            place = whose;
        }
        if game.recording.is_some()
            && let Some(raw) =
                crate::game::screen_events::ScreenEvent::from_interface(&event, super::key)
        {
            game.observe_input_at(place, || raw);
        }
        self.router.advance(now);
        let pointer_position = match &event {
            Event::Hover(position) | Event::Move(Contact::Pointer(_), position) => Some(*position),
            Event::Press {
                contact: Contact::Pointer(_),
                position,
                ..
            }
            | Event::Release(Contact::Pointer(_), position) => *position,
            _ => None,
        };
        self.deliver(lift(event), pointer_position, now, game);
    }

    /// Work the interface with a pad's menu control: a direction, activate or cancel.
    pub(super) fn route_pad(
        &mut self,
        intent: PadIntent,
        down: bool,
        now: Duration,
        game: &mut TestGame,
    ) {
        self.router.advance(now);
        self.hold_pad(intent, down, now);
        let contact = Contact::Key(UiKey::Pad(intent as u8));
        let event = if down {
            Event::Press {
                contact,
                position: None,
                intent: Some(match intent {
                    PadIntent::Up => Intent::Direction(Direction::Up),
                    PadIntent::Down => Intent::Direction(Direction::Down),
                    PadIntent::Left => Intent::Direction(Direction::Left),
                    PadIntent::Right => Intent::Direction(Direction::Right),
                    PadIntent::Activate => Intent::Activate,
                    PadIntent::Cancel => Intent::Cancel,
                }),
            }
        } else {
            Event::Release(contact, None)
        };
        self.deliver(event, None, now, game);
    }

    fn deliver(
        &mut self,
        event: Event<UiKey>,
        pointer_position: Option<[f64; 2]>,
        now: Duration,
        game: &mut TestGame,
    ) {
        if reach::answer(&event, game) {
            #[cfg(feature = "dev")]
            if let Some(routes) = &mut self.routes {
                routes.push(serde_json::json!({"disposition": "handled"}));
            }
            return;
        }
        #[cfg(feature = "dev")]
        if self.routes.is_some() {
            self.note_route(&event, now, game);
        }
        // A finger on a button is a finger in use, though the game never sees it.
        if let Event::Press {
            contact: Contact::Touch(_),
            ..
        } = &event
        {
            game.screen.input.device = crate::Device::Touch;
        }
        let Some(event) = self.reach(event, now, game) else {
            return;
        };
        let down = match &event {
            Event::Press {
                intent: Some(Intent::Direction(way @ (Direction::Up | Direction::Down))),
                ..
            } => Some(*way == Direction::Down),
            _ => None,
        };
        let by_key = match &event {
            Event::Press {
                contact: Contact::Key(_),
                ..
            }
            | Event::Repeat(_) => Some(self.router.focus()),
            _ => None,
        };
        let released = match &event {
            Event::Release(Contact::Pointer(_) | Contact::Touch(_), at) => *at,
            _ => None,
        };
        let routed = self.router.route(event, now);
        if let Some(before) = by_key {
            if self.router.focus() == before {
                if let Some(down) = down {
                    self.read_on(down);
                }
            } else {
                self.reaching.follow = true;
            }
        }
        match routed {
            Some(Routed::Activated(node)) => {
                self.activation = Some(node);
                if let Some(&key) = self.submitted_keys.get(&node) {
                    let edit = released.map_or(Edit::Press, |at| self.pressed_part(key, at));
                    let interface = game.screen.interface.get_mut();
                    if edit == Edit::Press {
                        interface.activation = Some(key);
                    } else {
                        interface.edits.push((key, edit));
                    }
                }
            }
            Some(Routed::Interrupted | Routed::Game(Event::Interrupted)) => {
                game.screen.input.release_all();
            }
            Some(Routed::Game(event)) => {
                if let Some(position) = pointer_position {
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "window pixels fit the SDK's f32 pointer precision"
                    )]
                    let point = position.map(|v| v as f32);
                    game.screen.input.pointer(point, 0.0);
                }
                forward_pointer(&event, f64::from(self.scale), game);
            }
            _ => {}
        }
        if self.open && self.focus != self.focused() {
            self.focus = self.focused();
            game.screen.interface.get_mut().focus = self.focus;
        }
    }
}

impl Draw {
    fn kind(&self, identities: &mut HashMap<Identity, NodeId>) -> NodeKind {
        match self {
            Self::Plate(plate, shadow) => NodeKind::Plate(*plate, *shadow),
            Self::Marks(marks) => NodeKind::Marks(marks.clone()),
            Self::Button {
                enabled,
                near,
                within,
            } => {
                let [before, after] =
                    near.map(|id| id.map(|id| node(identities, Identity::Control(id, 0))));
                NodeKind::Button(Button {
                    enabled: *enabled,
                    within: within.map(|[x, y, width, height]| Box2 {
                        origin: [x, y],
                        size: [width, height],
                    }),
                    neighbours: [None, None, before, after],
                })
            }
        }
    }
}

/// A display's density as the interface is laid out at it.
pub(in crate::game) fn whole_density(density: f64) -> u32 {
    if density < 1.5 {
        1
    } else if density < 2.5 {
        2
    } else {
        3
    }
}

fn typeface(theme: &Theme) -> Result<Type, GameError> {
    Type::new(theme).map_err(|(name, error)| super::rejected(format!("{name}: {error}")))
}

fn node(identities: &mut HashMap<Identity, NodeId>, identity: Identity) -> NodeId {
    let next = 4 + u32::try_from(identities.len()).expect("interface node count fits u32");
    *identities.entry(identity).or_insert(next)
}

/// A node over the whole picture.
fn whole(id: NodeId, kind: NodeKind) -> Node {
    let mut node = Node::new(id, kind);
    node.size = [Size::new(SizeRule::Fraction(1.0)); 2];
    node.full_bleed = true;
    node
}

/// The wheel or a pinch over a game that draws no interface.
pub(super) fn forward_wheel(event: &Event<KeyCode>, game: &mut TestGame) {
    match *event {
        Event::Scroll(at, by) => {
            game.observe_input(|| crate::game::screen_events::ScreenEvent::Scroll(at, by));
            game.screen.input.wheel(by[1]);
        }
        Event::Pinch(at, times) => {
            game.observe_input(|| crate::game::screen_events::ScreenEvent::Pinch(at, times));
            game.screen.input.pinch(times);
        }
        _ => {}
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "interface touch coordinates fit f32"
)]
fn forward_pointer(event: &Event<UiKey>, density: f64, game: &mut TestGame) {
    // Touch controls work in points of the display, where a thumb has one size.
    let point = |at: &[f64; 2]| at.map(|pixels| (pixels / density) as f32);
    match event {
        Event::Press {
            contact: Contact::Pointer(button),
            ..
        }
        | Event::Release(Contact::Pointer(button), _)
        | Event::Cancel(Contact::Pointer(button)) => {
            if let Some(key) = super::mouse_key(usize::from(*button)) {
                game.screen
                    .input
                    .key(key, matches!(event, Event::Press { .. }));
            }
        }
        Event::Press {
            contact: Contact::Touch(id),
            position: Some(pos),
            ..
        } => {
            game.sync_touch_bindings();
            game.screen.input.touch_down(*id, point(pos));
        }
        Event::Move(Contact::Touch(id), pos) => {
            game.screen.input.touch_move(*id, point(pos));
        }
        Event::Release(Contact::Touch(id), _) => {
            game.screen.input.touch_up(*id);
        }
        Event::Cancel(Contact::Touch(id)) => {
            game.screen.input.touch_cancel(*id);
        }
        // What scrolls on the screen has had its part of it.
        Event::Scroll(_, by) => game.screen.input.wheel(by[1]),
        Event::Pinch(_, times) => game.screen.input.pinch(*times),
        _ => {}
    }
}

#[cfg(all(test, feature = "dev"))]
mod tests;
