use std::{collections::HashMap, sync::Arc, time::Duration};

use thrum_app::{GameError, KeyCode, OutputMetrics};
use thrum_asset::{FontProduct, ProductBytes};
use thrum_render::sprite::{EmbeddedSheet, NamedSheet, SpriteRect, SpriteRow};
use thrum_ui::{
    Alignment, Anchor, Axis, Button, ButtonState, Contact, Elision, Event, Font, Image,
    InputLayout, InterfaceConfig, Node, NodeId, NodeKind, PaintInputs, PaintList, Routed, Router,
    Scope, Size, SizeRule, Text, TextOptions, TextRun, Tree, TreeError, Viewport,
};

use crate::{
    Key, TestGame,
    frame::{
        pad::PadIntent,
        touch::{ActiveStick, TouchButtonDraw, TouchOverlay},
        ui::{Align, Element, Glyph, Group, INK, Look, Place, Prompt, SURFACE},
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
        Event::Release(contact, at) => Event::Release(lift_contact(contact), at),
        Event::Cancel(contact) => Event::Cancel(lift_contact(contact)),
        Event::Interrupted => Event::Interrupted,
        Event::Text(text, source) => Event::Text(text, source),
    }
}

const MODAL: NodeId = 1;
const ROOT: NodeId = 2;
const SCRIM: NodeId = 3;
const TOUCH_SHEET: u32 = 4;
const TOUCH_STICK_BASE: Image = Image {
    sheet: TOUCH_SHEET,
    frame: 0,
    texels: [128, 128],
};
const TOUCH_STICK_KNOB: Image = Image {
    sheet: TOUCH_SHEET,
    frame: 1,
    texels: [128, 128],
};
const TOUCH_BUTTON_IDLE: Image = Image {
    sheet: TOUCH_SHEET,
    frame: 2,
    texels: [128, 128],
};
const TOUCH_BUTTON_PRESSED: Image = Image {
    sheet: TOUCH_SHEET,
    frame: 3,
    texels: [128, 128],
};
const PROMPT_FACE: u32 = 4;
const PROMPT_PAD: u32 = 8;
const PROMPT_KEY: u32 = 9;
const PROMPT_HEIGHT: f64 = 30.0;
const ACCENT: [f32; 4] = [0.20, 0.63, 0.85, 1.0];
const SECONDARY: [f32; 4] = [0.61, 0.73, 0.84, 1.0];
// Separate rounding of ascent and descent must fit at every cooked scale.
const TITLE_HEIGHT: f64 = 36.0;
const TEXT_HEIGHT: f64 = 23.0;
const EDGE_MARGIN: f64 = 14.0;
const WHITE: Image = Image {
    sheet: 0,
    frame: 0,
    texels: [1, 1],
};

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Identity {
    Group(usize, u8),
    Element(usize, usize),
    /// The panel behind one element of a group whose elements' panels differ.
    ElementPanel(usize, usize),
    Prompt(usize, usize, u8),
    Control(u64, u8),
    TouchStick(u8),
    TouchButton(usize, u8),
}

#[cfg(feature = "dev")]
pub(in crate::game::play) mod hands;
#[cfg(feature = "dev")]
pub(in crate::game) mod trace;
pub(in crate::game) struct Display {
    #[cfg(feature = "dev")]
    routes: Option<Vec<serde_json::Value>>,
    font: FontProduct,
    config: InterfaceConfig,
    output: Option<OutputMetrics>,
    tree: Option<Tree>,
    description: Vec<Group>,
    touch_overlay: Option<TouchOverlay>,
    last_viewport: Option<Viewport>,
    identities: HashMap<Identity, NodeId>,
    draft: Option<Draft>,
    router: Router<UiKey>,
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
                24 * 1024 * 1024,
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
        sheets.push(NamedSheet::pixel(
            "interface touch shapes",
            touch_shapes_sheet(),
        ));
        Ok(Self {
            #[cfg(feature = "dev")]
            routes: None,
            font,
            config: InterfaceConfig {
                sheets,
                cooked: None,
                row_capacity: 4096,
            },
            output: None,
            tree: None,
            description: Vec::new(),
            touch_overlay: None,
            last_viewport: None,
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

    #[cfg(all(feature = "dev", any(target_os = "macos", test)))]
    pub(super) fn for_reload(
        enabled: bool,
        output: Option<OutputMetrics>,
    ) -> Result<Option<Self>, GameError> {
        if !enabled {
            return Ok(None);
        }
        // Start with a fresh layout and router. Only the window metrics survive.
        let mut display = Self::new()?;
        display.output = output;
        Ok(Some(display))
    }

    /// A new world must submit its own layout before it can receive input.
    /// The window, font and embedded sheets are still the same.
    #[cfg(all(
        feature = "dev",
        any(target_os = "macos", target_arch = "wasm32", test)
    ))]
    pub(super) fn clear_for_reload(&mut self) {
        self.routes = None;
        self.tree = None;
        self.description.clear();
        self.touch_overlay = None;
        self.last_viewport = None;
        self.draft = None;
        self.router = Router::default();
        self.identities.clear();
        self.submitted_keys.clear();
        self.scale = 1;
        self.open = false;
        self.activation = None;
        self.adjusted = None;
        self.error = None;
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

    fn scale_and_insets(&self) -> (u32, [f64; 4]) {
        self.output.map_or((1, [0.0; 4]), |output| {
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
        })
    }

    pub(super) fn paint(
        &mut self,
        extent: [u32; 2],
        description: &[Group],
        touch: Option<TouchOverlay>,
        mut highlight: impl FnMut(NodeId),
    ) -> Result<PaintList, TreeError> {
        let (scale, insets) = self.scale_and_insets();
        let mut keys = HashMap::new();
        let same = same_structure(&self.description, description, |value, look, width| {
            text_lines(&self.font, value, look, width)
        }) && self.touch_overlay == touch;
        let modal = description.iter().any(|group| group.place == Place::Modal);
        let new_tree = if self.tree.is_none() || !same {
            let mut root = Node::new(ROOT, NodeKind::Overlay);
            root.size = full();
            if let Some(overlay) = &touch {
                if let Some(stick) = overlay.stick {
                    self.push_touch_stick(&mut root, stick, insets);
                }
                for (index, button) in overlay.buttons.iter().enumerate() {
                    self.push_touch_button(&mut root, index, button, insets);
                }
            }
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
                                ButtonState::Focused => {
                                    highlight(id);
                                    [0.065, 0.30, 0.45, 1.0]
                                }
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
                    Element::Text(value, title, style) => {
                        let look = Look::of(style.as_ref(), *title);
                        let id = self.id(Identity::Element(index, element));
                        let tree = self.tree.as_mut().expect("prepared tree");
                        tree.set_text(id, value);
                        tree.set_tint(id, look.tint());
                    }
                    Element::Bar(value) => {
                        let id = self.id(Identity::Element(index, element));
                        self.tree
                            .as_mut()
                            .expect("prepared tree")
                            .set_fraction(id, f64::from(*value));
                    }
                    // A prompt's glyph and caption are its structure.
                    Element::Prompt(_) => {}
                }
            }
        }
        for (index, group) in description.iter().enumerate() {
            match panels(group) {
                Panels::One(Some(tint)) => {
                    let id = self.id(Identity::Group(index, 1));
                    self.tree
                        .as_mut()
                        .expect("prepared tree")
                        .set_tint(id, tint);
                }
                Panels::One(None) => {}
                Panels::Each => {
                    for (element, value) in group.elements.iter().enumerate() {
                        if let Some(tint) = element_panel(value) {
                            let id = self.id(Identity::ElementPanel(index, element));
                            self.tree
                                .as_mut()
                                .expect("prepared tree")
                                .set_tint(id, tint);
                        }
                    }
                }
            }
        }
        if self.description != description {
            self.description = description.to_vec();
        }
        self.touch_overlay = touch;
        let viewport = Viewport {
            extent,
            insets,
            scale,
        };
        self.last_viewport = Some(viewport);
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
            // A text faded to nothing adds nothing to the picture's paint.
            let rows = paint
                .rows
                .iter()
                .copied()
                .filter(|row| row.tint[3] > 0.0 || row.additive != 0.0)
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
        let inner = inner_width(group.place);
        let heights: Vec<f64> = group
            .elements
            .iter()
            .map(|value| match value {
                Element::Text(value, title, style) => {
                    text_height(&self.font, value, &Look::of(style.as_ref(), *title), inner)
                }
                Element::Bar(_) => 7.0,
                Element::Prompt(_) => PROMPT_HEIGHT,
                Element::Control(control) if control.detail.is_some() => 64.0,
                Element::Control(_) => 46.0,
            })
            .collect();
        let height = heights.iter().sum::<f64>()
            + (0..group.elements.len().saturating_sub(1))
                .map(|_| gap)
                .sum::<f64>()
            + if modal { 36.0 } else { 16.0 };
        let width = if modal { 348.0 } else { 214.0 };
        // A panel at the right or bottom edge keeps the same margin as one at the left or top.
        let [margin_x, margin_y] = end_margins(group.place);
        panel.size = [
            Size::fixed(width + margin_x),
            Size::fixed(height + margin_y),
        ];
        let padding = if modal {
            [20.0, 18.0, 20.0, 18.0]
        } else {
            [12.0, 8.0, 12.0, 8.0]
        };
        match panels(group) {
            // The panel of a group whose elements agree: the one fill an unstyled group has always had.
            Panels::One(tint) => {
                if let Some(tint) = tint {
                    let mut background =
                        Node::new(self.id(Identity::Group(index, 1)), NodeKind::Fill(tint));
                    background.size = [Size::fixed(width), Size::fixed(height)];
                    panel.children.push(background);
                }
            }
            // Otherwise each element has its own panel, the gaps between them shared out, so
            // neighbours with the default panel still read as one.
            Panels::Each => {
                let mut top = 0.0;
                let mut bottom = padding[1];
                let last = group.elements.len().saturating_sub(1);
                for (element, (value, height)) in group.elements.iter().zip(&heights).enumerate() {
                    bottom += height;
                    let end = if element == last {
                        bottom + padding[3]
                    } else {
                        bottom + gap / 2.0
                    };
                    if let Some(tint) = element_panel(value) {
                        let mut fill = Node::new(
                            self.id(Identity::ElementPanel(index, element)),
                            NodeKind::Fill(tint),
                        );
                        fill.anchor = [Anchor::Point(0.0), Anchor::Point(top)];
                        fill.size = [Size::fixed(width), Size::fixed(end - top)];
                        panel.children.push(fill);
                    }
                    top = end;
                    bottom += gap;
                }
            }
        }
        let mut column = Node::new(
            self.id(Identity::Group(index, 2)),
            NodeKind::Stack {
                axis: Axis::Column,
                gap,
                align: Anchor::Start,
            },
        );
        column.size[0] = Size::fixed(width);
        column.padding = padding;
        for (element, value) in group.elements.iter().enumerate() {
            match value {
                Element::Text(value, title, style) => {
                    let look = Look::of(style.as_ref(), *title);
                    let id = self.id(Identity::Element(index, element));
                    let mut line = text(id, value, look.points(), inner, look.tint());
                    if let NodeKind::Text(text) = &mut line.kind {
                        text.options.alignment = alignment(look.align);
                        text.options.tabular_digits = look.tabular;
                    }
                    // Longer text wraps onto as many lines as it needs, so a message is read whole.
                    line.size[1] = Size::fixed(text_height(&self.font, value, &look, inner));
                    column.children.push(line);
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
                Element::Prompt(prompt) => {
                    column
                        .children
                        .push(self.prompt(index, element, prompt, inner));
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

    fn prompt(&mut self, group: usize, element: usize, prompt: &Prompt, width: f64) -> Node {
        let mut row = Node::new(
            self.id(Identity::Element(group, element)),
            NodeKind::Overlay,
        );
        row.size = [Size::fixed(width), Size::fixed(PROMPT_HEIGHT)];
        let characters = prompt.label.chars().count();
        let (frame, ink, glyph_width) = match prompt.glyph {
            Glyph::Face(face) => (PROMPT_FACE + u32::from(face), INK, PROMPT_HEIGHT),
            Glyph::Pad => (
                PROMPT_PAD,
                INK,
                (14.0 + 9.0 * characters as f64).max(PROMPT_HEIGHT),
            ),
            Glyph::Key => (
                PROMPT_KEY,
                [0.03, 0.05, 0.09, 1.0],
                (14.0 + 9.0 * characters as f64).max(PROMPT_HEIGHT),
            ),
        };
        let mut plate = Node::new(
            self.id(Identity::Prompt(group, element, 0)),
            NodeKind::Image(Image {
                sheet: TOUCH_SHEET,
                frame,
                texels: [128, 128],
            }),
        );
        plate.anchor = [Anchor::Point(0.0), Anchor::Centre];
        plate.size = [Size::fixed(glyph_width), Size::fixed(PROMPT_HEIGHT)];
        row.children.push(plate);
        let mut label = text(
            self.id(Identity::Prompt(group, element, 1)),
            &prompt.label,
            16.0,
            glyph_width,
            ink,
        );
        if let NodeKind::Text(text) = &mut label.kind {
            text.options.alignment = Alignment::Centre;
            text.options.wrap = false;
        }
        label.anchor = [Anchor::Point(0.0), Anchor::Centre];
        row.children.push(label);
        if let Some(caption) = &prompt.caption {
            let mut caption = text(
                self.id(Identity::Prompt(group, element, 2)),
                caption,
                16.0,
                (width - glyph_width - 10.0).max(20.0),
                INK,
            );
            caption.anchor = [Anchor::Point(glyph_width + 10.0), Anchor::Centre];
            row.children.push(caption);
        }
        row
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
        self.layout_witness(1.0)
    }

    #[cfg(feature = "dev")]
    pub(in crate::game) fn trace_witness(&self) -> serde_json::Value {
        self.layout_witness(f64::from(self.scale))
    }

    fn layout_witness(&self, unit: f64) -> serde_json::Value {
        let point = |v: f32| f64::from(v) * unit;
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
                serde_json::json!({"node": node, "key": key.to_string(), "origin": at.origin.map(|v| v * unit), "size": at.size.map(|v| v * unit)})
            }).collect::<Vec<_>>(),
            "texts": self.text_witness(),
            "layouts_built": stats.map(|stats| stats.layouts),
            "paint_lists": stats.map(|stats| stats.lists),
        })
    }

    /// Each text's laid-out box in output pixels, with its alignment and the cooked side bearings of
    /// its first and last glyphs at the scale in use, so a proof can find a run's advance box from
    /// its ink.
    fn text_witness(&self) -> Vec<serde_json::Value> {
        let scale = self.last_viewport.map_or(1, |viewport| viewport.scale);
        let bearings = |character: char, points: f32| -> Option<[i64; 2]> {
            let strike = self.font.strike(points, scale)?;
            let glyph = strike.glyph(character)?;
            let frame = self.font.sheet(scale)?.frame_at(glyph.frame)?;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a glyph's pivot is a whole texel"
            )]
            let left = i64::from(frame.trim[0]) - frame.pivot[0].round() as i64;
            Some([
                left,
                i64::from(glyph.advance) - left - i64::from(frame.size[0]),
            ])
        };
        let mut texts = Vec::new();
        for (index, group) in self.description.iter().enumerate() {
            for (element, value) in group.elements.iter().enumerate() {
                let Element::Text(text, title, style) = value else {
                    continue;
                };
                let look = Look::of(style.as_ref(), *title);
                let Some(id) = self.identities.get(&Identity::Element(index, element)) else {
                    continue;
                };
                let rect = self.tree.as_ref().and_then(|tree| tree.bounds(*id));
                let unit = f64::from(scale);
                texts.push(serde_json::json!({
                    "text": text,
                    "place": format!("{:?}", group.place),
                    "align": format!("{:?}", look.align),
                    "points": look.points(),
                    "tint": look.tint(),
                    "origin": rect.map(|rect| rect.origin.map(|v| v * unit)),
                    "size": rect.map(|rect| rect.size.map(|v| v * unit)),
                    "first": text.chars().next().and_then(|c| bearings(c, look.points())),
                    "last": text.chars().last().and_then(|c| bearings(c, look.points())),
                }));
            }
        }
        texts
    }

    fn push_touch_stick(&mut self, root: &mut Node, stick: ActiveStick, insets: [f64; 4]) {
        let r = f64::from(stick.radius);
        let d = r * 2.0;
        let base_x = f64::from(stick.center[0]) - insets[0] - r;
        let base_y = f64::from(stick.center[1]) - insets[1] - r;

        let mut base = Node::new(
            self.id(Identity::TouchStick(0)),
            NodeKind::Image(TOUCH_STICK_BASE),
        );
        base.anchor = [Anchor::Point(base_x), Anchor::Point(base_y)];
        base.size = [Size::fixed(d), Size::fixed(d)];
        root.children.push(base);

        let kr = r * 0.44;
        let kd = kr * 2.0;
        let knob_x = f64::from(stick.center[0] + stick.knob[0]) - insets[0] - kr;
        let knob_y = f64::from(stick.center[1] + stick.knob[1]) - insets[1] - kr;

        let mut knob = Node::new(
            self.id(Identity::TouchStick(1)),
            NodeKind::Image(TOUCH_STICK_KNOB),
        );
        knob.anchor = [Anchor::Point(knob_x), Anchor::Point(knob_y)];
        knob.size = [Size::fixed(kd), Size::fixed(kd)];
        root.children.push(knob);
    }

    fn push_touch_button(
        &mut self,
        root: &mut Node,
        index: usize,
        button: &TouchButtonDraw,
        insets: [f64; 4],
    ) {
        let r = f64::from(button.radius);
        let d = r * 2.0;
        let x = f64::from(button.center[0]) - insets[0] - r;
        let y = f64::from(button.center[1]) - insets[1] - r;

        let mut container = Node::new(self.id(Identity::TouchButton(index, 0)), NodeKind::Overlay);
        container.anchor = [Anchor::Point(x), Anchor::Point(y)];
        container.size = [Size::fixed(d), Size::fixed(d)];

        let mut disc = Node::new(
            self.id(Identity::TouchButton(index, 1)),
            NodeKind::Image(if button.pressed {
                TOUCH_BUTTON_PRESSED
            } else {
                TOUCH_BUTTON_IDLE
            }),
        );
        disc.size = full();
        container.children.push(disc);

        let mut label = Node::new(
            self.id(Identity::TouchButton(index, 2)),
            NodeKind::Text(Text {
                value: button.label.to_owned(),
                font: 0,
                options: TextOptions {
                    points: 16.0,
                    scale: 1,
                    extent: [0, 0],
                    alignment: Alignment::Centre,
                    wrap: false,
                    elision: Elision::End,
                    tabular_digits: false,
                    outlined: false,
                },
                tint: INK,
                outline: [0.0; 4],
            }),
        );
        label.anchor = [Anchor::Centre, Anchor::Centre];
        label.size = [Size::fixed((d - 10.0).max(20.0)), Size::fixed(TEXT_HEIGHT)];
        container.children.push(label);

        root.children.push(container);
    }

    pub(super) fn route(&mut self, event: Event<KeyCode>, now: Duration, game: &mut TestGame) {
        if game.recording.is_some()
            && let Some(raw) =
                crate::game::screen_events::ScreenEvent::from_interface(&event, super::key)
        {
            game.observe_input(|| raw);
        }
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
        use thrum_ui::{Direction, Intent};
        self.router.advance(now);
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
        #[cfg(feature = "dev")]
        if self.routes.is_some() {
            self.note_route(&event, now, game);
        }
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
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "window pixels fit the SDK's f32 pointer precision"
                    )]
                    let point = position.map(|v| v as f32);
                    game.screen.input.pointer(point, 0.0);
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
        TopLeft | Left | BottomLeft => Anchor::Point(EDGE_MARGIN),
        TopRight | Right | BottomRight => Anchor::End,
        TopCenter | Center | Modal | BottomCenter => Anchor::Centre,
    };
    let down = match place {
        TopLeft | TopRight | TopCenter => Anchor::Point(EDGE_MARGIN),
        BottomLeft | BottomCenter | BottomRight => Anchor::End,
        Left | Center | Right | Modal => Anchor::Centre,
    };
    [across, down]
}

/// Width of a group's column inside its padding.
fn inner_width(place: Place) -> f64 {
    if place == Place::Modal { 308.0 } else { 190.0 }
}

/// Space left outside a panel placed against the right or bottom edge.
fn end_margins(place: Place) -> [f64; 2] {
    use Place::{BottomCenter, BottomLeft, BottomRight, Right, TopRight};
    [
        if matches!(place, TopRight | Right | BottomRight) {
            EDGE_MARGIN
        } else {
            0.0
        },
        if matches!(place, BottomLeft | BottomCenter | BottomRight) {
            EDGE_MARGIN
        } else {
            0.0
        },
    ]
}

/// Lines the text takes when it wraps at the column width.
fn text_lines(font: &FontProduct, value: &str, look: &Look, width: f64) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "column widths are small positive points"
    )]
    let width = width as u32;
    let options = TextOptions {
        points: look.points(),
        scale: 1,
        extent: [width, 1 << 16],
        alignment: Alignment::Left,
        wrap: true,
        elision: Elision::End,
        tabular_digits: look.tabular,
        outlined: false,
    };
    let height = |value: &str| TextRun::new(font, value, options).map(|run| run.size()[1]);
    match (height(value), height("A")) {
        (Ok(all), Ok(one)) if one > 0 && !value.is_empty() => {
            usize::try_from((all + one / 2) / one).unwrap_or(1).max(1)
        }
        _ => 1,
    }
}

fn text_height(font: &FontProduct, value: &str, look: &Look, width: f64) -> f64 {
    let line = if look.points() > 16.0 {
        TITLE_HEIGHT
    } else {
        TEXT_HEIGHT
    };
    #[expect(clippy::cast_precision_loss, reason = "a handful of lines")]
    let lines = text_lines(font, value, look, width) as f64;
    line * lines
}

fn alignment(align: Align) -> Alignment {
    match align {
        Align::Left => Alignment::Left,
        Align::Center => Alignment::Centre,
        Align::Right => Alignment::Right,
    }
}

/// The panel tint an element asks for: a text's from its look, the default for everything else.
fn element_panel(element: &Element) -> Option<[f32; 4]> {
    match element {
        Element::Text(_, title, style) => Look::of(style.as_ref(), *title).panel_tint(),
        _ => Some(SURFACE),
    }
}

/// How a group's panel is drawn.
#[derive(Clone, Copy)]
enum Panels {
    /// Every element asks for this panel, or every element asks for none.
    One(Option<[f32; 4]>),
    /// The elements differ, so each takes its own.
    Each,
}

fn panels(group: &Group) -> Panels {
    let mut tints = group.elements.iter().map(element_panel);
    let first = tints.next().unwrap_or(Some(SURFACE));
    let bits = |panel: Option<[f32; 4]>| panel.map(|tint| tint.map(f32::to_bits));
    if tints.all(|panel| bits(panel) == bits(first)) {
        Panels::One(first)
    } else {
        Panels::Each
    }
}

/// Whether two panels keep the same nodes: a fill or none, alone or per element.
fn same_panels(before: &Group, after: &Group) -> bool {
    match (panels(before), panels(after)) {
        (Panels::One(a), Panels::One(b)) => a.is_some() == b.is_some(),
        (Panels::Each, Panels::Each) => before
            .elements
            .iter()
            .zip(&after.elements)
            .all(|(a, b)| element_panel(a).is_some() == element_panel(b).is_some()),
        _ => false,
    }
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

/// Whether the interface keeps its tree: the same groups, elements and lines of text.
fn same_structure(
    before: &[Group],
    after: &[Group],
    lines: impl Fn(&str, &Look, f64) -> usize,
) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(old, new)| {
            let width = inner_width(new.place);
            old.place == new.place
                && old.elements.len() == new.elements.len()
                && same_panels(old, new)
                && old
                    .elements
                    .iter()
                    .zip(&new.elements)
                    .all(|(old, new)| match (old, new) {
                        (Element::Text(old, a, old_style), Element::Text(new, b, new_style)) => {
                            let (before, after) = (
                                Look::of(old_style.as_ref(), *a),
                                Look::of(new_style.as_ref(), *b),
                            );
                            // Colour and opacity are tints; everything else is the text's node.
                            a == b
                                && (before.size, before.align, before.tabular)
                                    == (after.size, after.align, after.tabular)
                                && (old == new
                                    || lines(old, &before, width) == lines(new, &after, width))
                        }
                        (Element::Bar(_), Element::Bar(_)) => true,
                        (Element::Prompt(a), Element::Prompt(b)) => a == b,
                        (Element::Control(a), Element::Control(b)) => {
                            a.id == b.id && a.detail.is_some() == b.detail.is_some()
                        }
                        _ => false,
                    })
        })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "interface touch coordinates fit f32"
)]
fn forward_pointer(event: &Event<UiKey>, game: &mut TestGame) {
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
        Event::Press {
            contact: Contact::Touch(id),
            position: Some(pos),
            ..
        } => {
            game.sync_touch_bindings();
            game.screen
                .input
                .touch_down(*id, [pos[0] as f32, pos[1] as f32]);
        }
        Event::Move(Contact::Touch(id), pos) => {
            game.screen
                .input
                .touch_move(*id, [pos[0] as f32, pos[1] as f32]);
        }
        Event::Release(Contact::Touch(id), _) => {
            game.screen.input.touch_up(*id);
        }
        Event::Cancel(Contact::Touch(id)) => {
            game.screen.input.touch_cancel(*id);
        }
        _ => {}
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "1280x128 procedural anti-aliased touch stick, button and prompt glyph atlas"
)]
fn touch_shapes_sheet() -> EmbeddedSheet {
    const CELL: u32 = 128;
    const FRAMES: u32 = 10;
    const WIDTH: u32 = CELL * FRAMES;
    const HEIGHT: u32 = CELL;
    let mut rgba = vec![0_u8; (WIDTH * HEIGHT * 4) as usize];
    let center = (CELL as f32 - 1.0) * 0.5;
    let outer_r = 59.0_f32;
    let ring_w = 5.5_f32;

    let blend_disc_ring = |fill: [f32; 4], ring: [f32; 4], dist: f32| -> [u8; 4] {
        let outer = ((outer_r - dist + 0.75) / 1.5).clamp(0.0, 1.0);
        let inner = ((dist - (outer_r - ring_w) + 0.75) / 1.5).clamp(0.0, 1.0);
        let ring_a = (outer * inner * ring[3]).clamp(0.0, 1.0);
        let fill_a = (outer * fill[3]).clamp(0.0, 1.0);
        let out_a = ring_a + fill_a * (1.0 - ring_a);
        if out_a <= 1e-4 {
            return [0, 0, 0, 0];
        }
        let mut out = [0_u8; 4];
        for c in 0..3 {
            let premul = ring[c] * ring_a + fill[c] * fill_a * (1.0 - ring_a);
            out[c] = ((premul / out_a).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        out[3] = (out_a * 255.0).round() as u8;
        out
    };
    // A rounded square's distance, shifted so its edge sits where the disc's does.
    let rounded = |dx: f32, dy: f32| -> f32 {
        let corner = 24.0_f32;
        let half = outer_r - corner;
        let qx = dx.abs() - half;
        let qy = dy.abs() - half;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) + half
    };

    // (fill, rim, rounded): frames 0 to 3 draw touch controls, 4 to 9 draw prompt glyphs.
    let palettes = [
        // 0: stick base (translucent dark disc + crisp bright rim)
        ([0.05, 0.10, 0.17, 0.45], [0.85, 0.94, 1.0, 0.82], false),
        // 1: stick knob (vibrant cyan disc + bright white rim)
        ([0.28, 0.76, 0.96, 0.92], [0.98, 0.99, 1.0, 0.94], false),
        // 2: touch button idle (dark translucent disc + cyan rim)
        ([0.04, 0.08, 0.15, 0.68], [0.35, 0.76, 0.96, 0.90], false),
        // 3: touch button pressed (bright cyan disc + white rim)
        ([0.20, 0.60, 0.84, 0.90], [0.98, 0.99, 1.0, 1.0], false),
        // 4 to 7: the face buttons south, east, west and north (green, red, blue, amber)
        ([0.20, 0.62, 0.22, 1.0], [0.86, 0.96, 0.86, 1.0], false),
        ([0.78, 0.17, 0.15, 1.0], [0.98, 0.86, 0.85, 1.0], false),
        ([0.13, 0.38, 0.80, 1.0], [0.84, 0.90, 0.99, 1.0], false),
        ([0.88, 0.62, 0.08, 1.0], [0.99, 0.94, 0.80, 1.0], false),
        // 8: another pad control (dark rounded plate + light rim)
        ([0.10, 0.12, 0.16, 0.97], [0.80, 0.86, 0.93, 1.0], true),
        // 9: a keycap (pale plate + soft grey rim)
        ([0.90, 0.93, 0.97, 1.0], [0.55, 0.61, 0.70, 1.0], true),
    ];

    for y in 0..HEIGHT {
        for x in 0..CELL {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            for (frame, &(fill, ring, square)) in palettes.iter().enumerate() {
                let dist = if square {
                    rounded(dx, dy)
                } else {
                    dx.hypot(dy)
                };
                let px = blend_disc_ring(fill, ring, dist);
                let idx = ((y * WIDTH + (frame as u32 * CELL + x)) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&px);
            }
        }
    }
    EmbeddedSheet {
        extent: [WIDTH, HEIGHT],
        rgba: Arc::from(rgba),
        frames: (0..FRAMES)
            .map(|frame| SpriteRect {
                origin: [CELL * frame, 0],
                size: [CELL, CELL],
            })
            .collect(),
        texels_per_unit: 1.0,
    }
}

#[cfg(all(test, feature = "dev"))]
mod tests {
    use super::{Display, Element, Group, Look, OutputMetrics, Place, inner_width, text_lines};
    use crate::{Panel, Style};

    #[test]
    fn the_sdk_font_draws_the_set_the_test_screen_reports() {
        let display = Display::new().expect("interface");
        let reported: std::collections::BTreeSet<u32> = (0..=0x2fff_u32)
            .filter_map(char::from_u32)
            .filter(|&character| crate::frame::ui::drawn(character))
            .map(u32::from)
            .collect();
        assert!(reported.contains(&u32::from('·')));
        for points in [16.0, 24.0] {
            for scale in 1..=3 {
                let strike = display.font.strike(points, scale).expect("cooked strike");
                let cooked: std::collections::BTreeSet<u32> = strike.glyphs[1..]
                    .iter()
                    .map(|glyph| glyph.scalar)
                    .collect();
                assert_eq!(cooked, reported, "{points} points at scale {scale}");
            }
        }
    }

    fn rows(display: &mut Display, elements: Vec<Element>) -> usize {
        let description = [Group {
            place: Place::BottomCenter,
            elements,
        }];
        display
            .paint([1280, 720], &description, None, |_| {})
            .expect("paint")
            .rows
            .len()
    }

    #[test]
    fn a_panel_is_one_fill_when_a_group_agrees_and_one_an_element_otherwise() {
        let mut display = Display::new().expect("interface");
        let line = |style: Option<Style>| Element::Text("A story line".into(), false, style);
        let plain = rows(&mut display, vec![line(None)]);
        let bare = rows(
            &mut display,
            vec![line(Some(Style::new().panel(Panel::None)))],
        );
        let veiled = rows(
            &mut display,
            vec![line(Some(Style::new().panel(Panel::Color(
                crate::Color::rgba(0.0, 0.0, 0.0, 0.5),
            ))))],
        );
        assert_eq!(plain, bare + 1, "a bare line keeps its group's panel");
        assert_eq!(veiled, plain);
        // A bare line beside a bar: the bar keeps a panel of its own and the line has none.
        let bar = rows(&mut display, vec![Element::Bar(0.5)]);
        let mixed = rows(
            &mut display,
            vec![
                line(Some(Style::new().panel(Panel::None))),
                Element::Bar(0.5),
            ],
        );
        assert_eq!(mixed, bare + bar);
        // Faded to nothing, the line and its panel add no row.
        let faded = rows(&mut display, vec![line(Some(Style::new().alpha(0.0)))]);
        assert_eq!(faded, 0);
        let half = rows(&mut display, vec![line(Some(Style::new().alpha(0.5)))]);
        assert_eq!(half, plain);
    }

    #[test]
    fn a_long_message_wraps_onto_lines_and_a_short_one_keeps_one() {
        let display = Display::new().expect("interface");
        let width = inner_width(Place::Center);
        let lines = |value| text_lines(&display.font, value, &Look::of(None, false), width);
        assert_eq!(lines("Lobby"), 1);
        assert_eq!(lines("The match is full."), 1);
        // The longest lobby lines name a next step, and still fit the centre panel in a few lines.
        for message in [
            "This match runs a different version of the game. Update to the host's version to join.",
            "This device does not trust the match service's certificate. Tell the game's makers.",
            "The match service is busy. Try again shortly.",
        ] {
            assert!(
                (2..=4).contains(&lines(message)),
                "{message}: {}",
                lines(message)
            );
        }
    }

    #[test]
    fn reload_keeps_window_points_and_insets_even_after_a_ui_free_game() {
        let extent = [1600, 900];
        let output = Some(OutputMetrics {
            extent,
            density: 2.0,
            insets: [14.0, 3.0, 1.0, 2.0],
        });
        assert!(Display::for_reload(false, output).expect("no UI").is_none());
        let mut next = Display::for_reload(true, output)
            .expect("reload")
            .expect("with UI");
        assert_eq!(
            next.touch_metrics(extent),
            ([800.0, 450.0], [14.0, 3.0, 1.0, 2.0])
        );
        next.submitted_keys.insert(4, 25);
        next.open = true;
        next.activation = Some(4);
        next.clear_for_reload();
        assert_eq!(
            next.touch_metrics(extent),
            ([800.0, 450.0], [14.0, 3.0, 1.0, 2.0])
        );
        assert!(!next.open);
        assert!(next.activation.is_none());
        assert!(next.submitted_keys.is_empty());
        assert!(next.last_viewport.is_none());
        let offscreen = Display::for_reload(true, None)
            .expect("reload")
            .expect("with UI");
        assert_eq!(offscreen.touch_metrics(extent), ([1600.0, 900.0], [0.0; 4]));
    }
}
