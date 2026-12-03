use std::{collections::HashMap, sync::Arc, time::Duration};

use thrum_app::{GameError, KeyCode, OutputMetrics};
use thrum_asset::{FontProduct, ProductBytes};
use thrum_render::sprite::{EmbeddedSheet, NamedSheet, SpriteRect, SpriteRow};
use thrum_ui::{
    Alignment, Anchor, Axis, Button, ButtonState, Contact, Elision, Event, Font, Image,
    InputLayout, InterfaceConfig, Node, NodeId, NodeKind, PaintInputs, PaintList, Routed, Router,
    Scope, Size, SizeRule, Text, TextOptions, Tree, TreeError, Viewport,
};

use crate::{
    Key, TestGame,
    frame::ui::{Element, Group, Place},
};

const MODAL: NodeId = 1;
const ROOT: NodeId = 2;
const SCRIM: NodeId = 3;
const ACCENT: [f32; 4] = [0.20, 0.63, 0.85, 1.0];
const SURFACE: [f32; 4] = [0.012, 0.024, 0.045, 0.96];
const INK: [f32; 4] = [0.94, 0.97, 1.0, 1.0];
const SECONDARY: [f32; 4] = [0.61, 0.73, 0.84, 1.0];
// Separate rounding of ascent and descent must fit at every cooked scale.
const TITLE_HEIGHT: f64 = 36.0;
const TEXT_HEIGHT: f64 = 23.0;
const WHITE: Image = Image {
    sheet: 0,
    frame: 0,
    texels: [1, 1],
};

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Identity {
    Group(usize, u8),
    Element(usize, usize),
    Control(u64, u8),
}

pub(super) struct Display {
    font: FontProduct,
    config: InterfaceConfig,
    output: Option<OutputMetrics>,
    tree: Option<Tree>,
    description: Vec<Group>,
    identities: HashMap<Identity, NodeId>,
    draft: Option<Draft>,
    router: Router<KeyCode>,
    submitted_keys: HashMap<NodeId, u64>,
    scale: u32,
    open: bool,
    activation: Option<NodeId>,
    adjusted: Option<AdjustedPaint>,
    pub(super) error: Option<String>,
}

struct AdjustedPaint {
    layout_rows: Arc<[SpriteRow]>,
    rows: Arc<[SpriteRow]>,
}

struct Draft {
    layout: Option<InputLayout>,
    keys: HashMap<NodeId, u64>,
    has_modal: bool,
    scale: u32,
}

impl Display {
    pub(super) fn new() -> Result<Self, GameError> {
        let font = FontProduct::open(ProductBytes::copy_from(
            &miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
                include_bytes!("../../../../assets/interface/roboto.font.zlib"),
                6 * 1024 * 1024,
            )
            .map_err(super::rejected)?,
        ))
        .map_err(super::rejected)?;
        let mut white = [0_u8; 36];
        white[16..20].fill(255);
        let mut sheets = vec![NamedSheet::pixel(
            "interface fill",
            EmbeddedSheet {
                extent: [3, 3],
                rgba: Arc::from(white),
                frames: Arc::from([SpriteRect {
                    origin: [1, 1],
                    size: [1, 1],
                }]),
                texels_per_unit: 1.0,
            },
        )];
        for scale in 1..=3 {
            let product = font
                .sheet(scale)
                .ok_or_else(|| super::rejected("missing UI font scale"))?;
            let texture = product.texture();
            let level = &texture.levels()[0];
            sheets.push(NamedSheet::pixel(
                format!("interface text {scale}"),
                EmbeddedSheet {
                    extent: [level.width, level.height],
                    rgba: Arc::from(texture.level_data(level)),
                    frames: product
                        .frames()
                        .map(|(_, frame)| SpriteRect {
                            origin: frame.origin,
                            size: frame.size,
                        })
                        .collect(),
                    texels_per_unit: 1.0,
                },
            ));
        }
        Ok(Self {
            font,
            config: InterfaceConfig {
                sheets,
                cooked: None,
                row_capacity: 4096,
            },
            output: None,
            tree: None,
            description: Vec::new(),
            draft: None,
            router: Router::default(),
            identities: HashMap::new(),
            submitted_keys: HashMap::new(),
            scale: 1,
            open: false,
            activation: None,
            adjusted: None,
            error: None,
        })
    }

    pub(super) fn config(&self) -> InterfaceConfig {
        self.config.clone()
    }

    pub(super) fn output(&mut self, output: OutputMetrics) {
        self.output = Some(output);
    }

    fn id(&mut self, identity: Identity) -> NodeId {
        let next = 4 + u32::try_from(self.identities.len()).expect("interface node count fits u32");
        *self.identities.entry(identity).or_insert(next)
    }

    pub(super) fn paint(
        &mut self,
        extent: [u32; 2],
        description: &[Group],
    ) -> Result<PaintList, TreeError> {
        let (scale, insets) = self.output.map_or((1, [0.0; 4]), |output| {
            let scale = if output.density < 1.5 {
                1
            } else if output.density < 2.5 {
                2
            } else {
                3
            };
            (
                scale,
                output
                    .insets
                    .map(|value| value * output.density / f64::from(scale)),
            )
        });
        let mut keys = HashMap::new();
        let same = same_structure(&self.description, description);
        let modal = description.iter().any(|group| group.place == Place::Modal);
        let new_tree = if self.tree.is_none() || !same {
            let mut root = Node::new(ROOT, NodeKind::Overlay);
            root.size = full();
            if modal {
                let mut overlay = Node::new(MODAL, NodeKind::Scope(Scope::default()));
                overlay.size = full();
                overlay.full_bleed = true;
                let mut scrim = Node::new(SCRIM, NodeKind::Fill([0.004, 0.009, 0.020, 0.67]));
                scrim.size = full();
                overlay.children.push(scrim);
                root.children.push(overlay);
            }
            for (index, group) in description.iter().enumerate() {
                let node = self.group(index, group);
                if group.place == Place::Modal {
                    root.children
                        .last_mut()
                        .expect("modal scope")
                        .children
                        .push(node);
                } else if modal {
                    root.children.insert(root.children.len() - 1, node);
                } else {
                    root.children.push(node);
                }
            }
            Some(Tree::new(root)?)
        } else {
            None
        };
        if let Some(tree) = new_tree {
            self.tree = Some(tree);
        }
        for (index, group) in description.iter().enumerate() {
            for (element, value) in group.elements.iter().enumerate() {
                match value {
                    Element::Control(control) => {
                        let id = self.id(Identity::Control(control.id, 0));
                        let fill = self.id(Identity::Control(control.id, 1));
                        let text = self.id(Identity::Control(control.id, 2));
                        let detail = self.id(Identity::Control(control.id, 3));
                        keys.insert(id, control.id);
                        let tint = if control.enabled {
                            match self.router.button_state(id) {
                                ButtonState::Pressed => [0.13, 0.43, 0.62, 1.0],
                                ButtonState::Focused => [0.065, 0.30, 0.45, 1.0],
                                _ => [0.032, 0.064, 0.105, 1.0],
                            }
                        } else {
                            [0.06, 0.08, 0.12, 0.92]
                        };
                        let tree = self.tree.as_mut().expect("prepared tree");
                        tree.set_enabled(id, control.enabled);
                        tree.set_tint(fill, tint);
                        tree.set_text(text, &control.label);
                        if let Some(value) = &control.detail {
                            tree.set_text(detail, value);
                        }
                    }
                    Element::Text(value, _) => {
                        let id = self.id(Identity::Element(index, element));
                        self.tree
                            .as_mut()
                            .expect("prepared tree")
                            .set_text(id, value);
                    }
                    Element::Bar(value) => {
                        let id = self.id(Identity::Element(index, element));
                        self.tree
                            .as_mut()
                            .expect("prepared tree")
                            .set_fraction(id, f64::from(*value));
                    }
                }
            }
        }
        if self.description != description {
            self.description = description.to_vec();
        }
        let viewport = Viewport {
            extent,
            insets,
            scale,
        };
        let tree = self.tree.as_mut().expect("prepared tree");
        let lists_before = tree.stats().lists;
        let paint = tree.frame(
            viewport,
            PaintInputs {
                stamp: None,
                fonts: &[Font {
                    product: &self.font,
                    sheet: scale,
                }],
                white: WHITE,
            },
        )?;
        let layout = (tree.stats().lists != lists_before
            || scale != self.scale
            || self.open != modal
            || self.submitted_keys != keys
            || self.draft.is_some())
        .then(|| tree.input_layout());
        self.draft = Some(Draft {
            layout,
            keys,
            has_modal: modal,
            scale,
        });
        Ok(self.place_embedded_glyphs(paint))
    }

    fn place_embedded_glyphs(&mut self, mut paint: PaintList) -> PaintList {
        // Tree text rows carry baseline pens. A cooked sheet applies trim/pivot
        // while resolving the row. The embedded sheet has raw rectangles, so
        // apply the same placement here and keep the adjusted list by allocation.
        if self
            .adjusted
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(&old.layout_rows, &paint.rows))
        {
            let rows = paint
                .rows
                .iter()
                .copied()
                .map(|mut row| {
                    if let Some(frame) = self
                        .font
                        .sheet(row.sheet)
                        .and_then(|sheet| sheet.frame_at(row.frame))
                    {
                        for axis in 0..2 {
                            row.position[axis] += (f64::from(frame.trim[axis])
                                - f64::from(frame.pivot[axis]))
                                * f64::from(row.scale[axis]);
                        }
                    }
                    row
                })
                .collect();
            self.adjusted = Some(AdjustedPaint {
                layout_rows: Arc::clone(&paint.rows),
                rows,
            });
        }
        paint.rows = Arc::clone(&self.adjusted.as_ref().expect("adjusted paint cache").rows);
        paint
    }

    fn group(&mut self, index: usize, group: &Group) -> Node {
        let modal = group.place == Place::Modal;
        let mut panel = Node::new(self.id(Identity::Group(index, 0)), NodeKind::Overlay);
        panel.anchor = placement(group.place);
        let gap = if modal { 10.0 } else { 6.0 };
        let height = group
            .elements
            .iter()
            .map(|value| match value {
                Element::Text(_, true) => TITLE_HEIGHT,
                Element::Text(_, false) => TEXT_HEIGHT,
                Element::Bar(_) => 7.0,
                Element::Control(control) if control.detail.is_some() => 64.0,
                Element::Control(_) => 46.0,
            })
            .sum::<f64>()
            + (0..group.elements.len().saturating_sub(1))
                .map(|_| gap)
                .sum::<f64>()
            + if modal { 36.0 } else { 16.0 };
        panel.size = [
            Size::fixed(if modal { 348.0 } else { 214.0 }),
            Size::fixed(height),
        ];
        let mut background = Node::new(self.id(Identity::Group(index, 1)), NodeKind::Fill(SURFACE));
        background.size = full();
        panel.children.push(background);
        let mut column = Node::new(
            self.id(Identity::Group(index, 2)),
            NodeKind::Stack {
                axis: Axis::Column,
                gap,
                align: Anchor::Start,
            },
        );
        column.size[0] = panel.size[0];
        column.padding = if modal {
            [20.0, 18.0, 20.0, 18.0]
        } else {
            [12.0, 8.0, 12.0, 8.0]
        };
        let inner = if modal { 308.0 } else { 190.0 };
        for (element, value) in group.elements.iter().enumerate() {
            match value {
                Element::Text(value, title) => {
                    let id = self.id(Identity::Element(index, element));
                    column.children.push(text(
                        id,
                        value,
                        if *title { 24.0 } else { 16.0 },
                        inner,
                        INK,
                    ));
                }
                Element::Bar(fraction) => {
                    let mut bar = Node::new(
                        self.id(Identity::Element(index, element)),
                        NodeKind::Bar {
                            fraction: f64::from(*fraction),
                            track: [0.08, 0.14, 0.19, 1.0],
                            fill: ACCENT,
                        },
                    );
                    bar.size = [Size::fixed(inner), Size::fixed(7.0)];
                    column.children.push(bar);
                }
                Element::Control(control) => {
                    let mut button = Node::new(
                        self.id(Identity::Control(control.id, 0)),
                        NodeKind::Button(Button {
                            enabled: control.enabled,
                            ..Button::default()
                        }),
                    );
                    let height = if control.detail.is_some() { 64.0 } else { 46.0 };
                    button.size = [Size::fixed(inner), Size::fixed(height)];
                    let mut bg = Node::new(
                        self.id(Identity::Control(control.id, 1)),
                        NodeKind::Fill(SURFACE),
                    );
                    bg.size = full();
                    button.children.push(bg);
                    let mut title = text(
                        self.id(Identity::Control(control.id, 2)),
                        &control.label,
                        16.0,
                        inner - 24.0,
                        INK,
                    );
                    title.anchor = [
                        Anchor::Point(12.0),
                        if control.detail.is_some() {
                            Anchor::Point(7.0)
                        } else {
                            Anchor::Centre
                        },
                    ];
                    button.children.push(title);
                    if let Some(detail) = &control.detail {
                        let mut label = text(
                            self.id(Identity::Control(control.id, 3)),
                            detail,
                            16.0,
                            inner - 24.0,
                            SECONDARY,
                        );
                        label.anchor = [Anchor::Point(12.0), Anchor::Point(32.0)];
                        button.children.push(label);
                    }
                    column.children.push(button);
                }
            }
        }
        panel.children.push(column);
        panel
    }

    pub(super) fn submitted(&mut self, now: Duration) {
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
        }
        self.open = draft.has_modal;
        self.submitted_keys = draft.keys;
        self.scale = draft.scale;
    }

    pub(super) fn witness(&self) -> serde_json::Value {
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
            "layout": keys.iter().map(|(node, key, at)| {
                serde_json::json!({"node": node, "key": key.to_string(), "origin": at.origin, "size": at.size})
            }).collect::<Vec<_>>(),
            "layouts_built": stats.map(|stats| stats.layouts),
            "paint_lists": stats.map(|stats| stats.lists),
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "window pixels fit the SDK's f32 pointer precision"
    )]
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
        if let Some((key, down)) = raw_key {
            game.screen.input.key(key, down);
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
        let point = |p: [f64; 2]| p.map(|v| v / f64::from(self.scale));
        let event = match event {
            Event::Press {
                contact,
                position,
                intent,
            } => Event::Press {
                contact,
                position: position.map(point),
                intent,
            },
            Event::Release(contact, position) => Event::Release(contact, position.map(point)),
            Event::Move(contact, position) => Event::Move(contact, point(position)),
            Event::Hover(position) => Event::Hover(point(position)),
            event => event,
        };
        match self.router.route(event, now) {
            Some(Routed::Activated(node)) => {
                self.activation = Some(node);
                if let Some(&key) = self.submitted_keys.get(&node) {
                    game.screen.interface.get_mut().activation = Some(key);
                }
            }
            Some(Routed::Interrupted | Routed::Game(Event::Interrupted)) => {
                game.screen.input.release_all();
            }
            Some(Routed::Game(event)) => {
                if let Some(position) = pointer_position {
                    game.screen.input.pointer(position.map(|v| v as f32), 0.0);
                }
                forward_pointer(&event, game);
            }
            _ => {}
        }
    }
}

fn placement(place: Place) -> [Anchor; 2] {
    use Place::{
        BottomCenter, BottomLeft, BottomRight, Center, Left, Modal, Right, TopCenter, TopLeft,
        TopRight,
    };
    let across = match place {
        TopLeft | Left | BottomLeft => Anchor::Point(14.0),
        TopRight | Right | BottomRight => Anchor::End,
        TopCenter | Center | Modal | BottomCenter => Anchor::Centre,
    };
    let down = match place {
        TopLeft | TopRight | TopCenter => Anchor::Point(14.0),
        BottomLeft | BottomCenter | BottomRight => Anchor::End,
        Left | Center | Right | Modal => Anchor::Centre,
    };
    [across, down]
}

fn full() -> [Size; 2] {
    [Size::new(SizeRule::Fraction(1.0)); 2]
}

fn text(id: NodeId, value: &str, points: f32, width: f64, tint: [f32; 4]) -> Node {
    let mut node = Node::new(
        id,
        NodeKind::Text(Text {
            value: value.to_owned(),
            font: 0,
            options: TextOptions {
                points,
                scale: 1,
                extent: [0, 0],
                alignment: Alignment::Left,
                wrap: true,
                elision: Elision::End,
                tabular_digits: true,
                outlined: false,
            },
            tint,
            outline: [0.0; 4],
        }),
    );
    node.size = [
        Size::fixed(width),
        Size::fixed(if points > 16.0 {
            TITLE_HEIGHT
        } else {
            TEXT_HEIGHT
        }),
    ];
    node
}

fn same_structure(before: &[Group], after: &[Group]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(old, new)| {
            old.place == new.place
                && old.elements.len() == new.elements.len()
                && old
                    .elements
                    .iter()
                    .zip(&new.elements)
                    .all(|(old, new)| match (old, new) {
                        (Element::Text(_, a), Element::Text(_, b)) => a == b,
                        (Element::Bar(_), Element::Bar(_)) => true,
                        (Element::Control(a), Element::Control(b)) => {
                            a.id == b.id && a.detail.is_some() == b.detail.is_some()
                        }
                        _ => false,
                    })
        })
}

fn forward_pointer(event: &Event<KeyCode>, game: &mut TestGame) {
    match event {
        Event::Press {
            contact: Contact::Pointer(button),
            ..
        }
        | Event::Release(Contact::Pointer(button), _)
        | Event::Cancel(Contact::Pointer(button)) => {
            if let Some(&key) =
                [Key::MouseLeft, Key::MouseRight, Key::MouseMiddle].get(usize::from(*button))
            {
                game.screen
                    .input
                    .key(key, matches!(event, Event::Press { .. }));
            }
        }
        _ => {}
    }
}
