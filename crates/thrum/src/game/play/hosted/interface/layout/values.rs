//! The rows of a menu that hold a value: a slider, a toggle, a choice, the keys of an action, and
//! the names of its pages.

use thrum_ui::Plate;

use crate::frame::ui::{Align, Control, Place, Prompt, Works, Written, linear};

use super::{Block, Clip, Column, Draw, Held, Identity, Item, Set, State, Type};

/// How a pointer works a control that holds a value, by the box it is in.
#[derive(Clone, Debug, PartialEq)]
pub(in super::super) struct Grip {
    pub(in super::super) id: u64,
    pub(in super::super) part: Part,
}

#[derive(Clone, Debug, PartialEq)]
pub(in super::super) enum Part {
    /// The value goes where the pointer is along this box.
    Track([f64; 4]),
    /// Before this box's right edge is the one before, and past it the one after.
    Before([f64; 4]),
    /// Each of these opens the page of its place.
    Pages(Vec<[f64; 4]>),
}

impl Grip {
    pub(super) fn shifted(self, [x, y]: [f64; 2]) -> Self {
        let shift = |[left, top, width, height]: [f64; 4]| [left + x, top + y, width, height];
        Self {
            part: match self.part {
                Part::Track(rect) => Part::Track(shift(rect)),
                Part::Before(rect) => Part::Before(shift(rect)),
                Part::Pages(rects) => Part::Pages(rects.into_iter().map(shift).collect()),
            },
            ..self
        }
    }
}

/// The colours of one row, by how it is held.
#[derive(Clone, Copy)]
pub(super) struct Tones {
    pub(super) fill: [f32; 4],
    pub(super) rim: [f32; 4],
    pub(super) text: [f32; 4],
    /// What a value is drawn in, on the row's own fill.
    mark: [f32; 4],
}

impl Tones {
    /// These on their way to those, `share` of it gone.
    fn toward(self, to: Self, share: f32) -> Self {
        Self {
            fill: blend(self.fill, to.fill, share),
            rim: blend(self.rim, to.rim, share),
            text: blend(self.text, to.text, share),
            mark: blend(self.mark, to.mark, share),
        }
    }
}

/// A colour between two, wholly the first at 0 and the second at 1.
pub(super) fn blend(from: [f32; 4], to: [f32; 4], share: f32) -> [f32; 4] {
    if share <= 0.0 {
        return from;
    }
    if share >= 1.0 {
        return to;
    }
    std::array::from_fn(|channel| (to[channel] - from[channel]).mul_add(share, from[channel]))
}

const fn tinted([r, g, b, _]: [f32; 4], a: f32) -> [f32; 4] {
    [r, g, b, a]
}

impl Column<'_> {
    /// The colours of a row held like this, on their way from how it was held before.
    pub(super) fn tones(&self, enabled: bool, held: Held) -> Tones {
        let resting = self.tones_of(enabled, State::Idle);
        if !enabled {
            return resting;
        }
        // On a picture of the game's own the letters keep their colour, and a line round it shows
        // the focus.
        if self.theme.skins.button.is_some() {
            return Tones {
                mark: resting.text,
                ..resting
            };
        }
        resting
            .toward(self.tones_of(enabled, State::Focused), held.lit)
            .toward(self.tones_of(enabled, State::Pressed), held.sunk)
    }

    fn tones_of(&self, enabled: bool, state: State) -> Tones {
        let theme = self.theme;
        let ink = linear(theme.ink);
        let accent = linear(theme.accent);
        let light = 0.2126 * accent[0] + 0.7152 * accent[1] + 0.0722 * accent[2];
        let on_accent = if light > 0.18 {
            [0.008, 0.014, 0.026, 1.0]
        } else {
            [1.0; 4]
        };
        let edge = linear(theme.border);
        match state {
            _ if !enabled => {
                let fill = if self.bare {
                    tinted(linear(theme.panel), 0.6)
                } else {
                    tinted(ink, 0.025)
                };
                let faint = tinted(ink, 0.42);
                Tones {
                    fill,
                    rim: tinted(edge, edge[3] * 0.6),
                    text: faint,
                    mark: faint,
                }
            }
            State::Pressed => Tones {
                fill: [accent[0] * 0.6, accent[1] * 0.6, accent[2] * 0.6, 1.0],
                rim: [1.0, 1.0, 1.0, 0.25],
                text: on_accent,
                mark: on_accent,
            },
            State::Focused => Tones {
                fill: tinted(accent, 1.0),
                rim: [1.0, 1.0, 1.0, 0.45],
                text: on_accent,
                mark: on_accent,
            },
            State::Idle => {
                let mixed = |at: usize| f32::midpoint(ink[at], accent[at]);
                Tones {
                    fill: if self.bare {
                        linear(theme.panel)
                    } else {
                        [mixed(0), mixed(1), mixed(2), 0.075]
                    },
                    rim: edge,
                    text: ink,
                    mark: accent,
                }
            }
        }
    }

    /// The least a value takes of its row's width.
    fn value_width(&self, kind: &mut Type, works: &Works) -> f64 {
        match works {
            Works::Press | Works::Tabs(..) | Works::Slot(_) | Works::Tile => 0.0,
            Works::Slider(_) => self.px(168.0),
            Works::Field(_) => self.px(190.0),
            Works::Toggle(_) => self.px(84.0),
            Works::Choice(options, _) => {
                let widest = options
                    .iter()
                    .map(|option| self.words(kind, option, 1e6).size()[0])
                    .fold(0.0, f64::max);
                widest + 2.0 * self.px(28.0)
            }
            Works::Waits { asks, .. } => self.words(kind, asks, 1e6).size()[0],
            Works::Binding(caps, _) => {
                let between = self.px(10.0);
                let caps = caps.iter().map(|cap| self.reach(kind, cap) + between);
                caps.sum::<f64>().max(self.px(60.0))
            }
        }
    }

    fn words(&self, kind: &mut Type, text: &str, most: f64) -> Set {
        kind.set(text, self.plain(16.0), most, Align::Left, true)
    }

    /// The width a row that holds a value asks for.
    pub(super) fn value_natural(&self, kind: &mut Type, control: &Control) -> f64 {
        if let Works::Tabs(names, _) = &control.works {
            let turns = 2.0 * self.turning(kind).0;
            let names = names.iter();
            return turns + names.map(|name| self.tab(kind, name).1).sum::<f64>();
        }
        let label = kind.set(&control.label, self.strong(16.0), 1e6, Align::Left, true);
        let value = self.value_width(kind, &control.works);
        let least = self.px(match self.place {
            _ if self.nested => 200.0,
            // A title page has a name to write in among its buttons.
            Place::Page if matches!(control.works, Works::Field(_)) => super::PAGE_BUTTON,
            Place::Modal | Place::Page => 420.0,
            _ => 280.0,
        });
        (label.size()[0] + value + 3.0 * self.px(14.0)).clamp(least, self.px(520.0).max(least))
    }

    /// One row that holds a value: its label at the left and the value at the right, or below
    /// where there is no room beside it.
    pub(super) fn value(
        &self,
        kind: &mut Type,
        control: &Control,
        held: Held,
        width: f64,
    ) -> Block {
        let mut block = Block::default();
        let tones = self.tones(control.enabled, held);
        let side = self.px(14.0);
        let inside = (width - 2.0 * side).max(1.0);
        // Values start at one place down a menu, unless one needs more room.
        let asked = self.value_width(kind, &control.works);
        let share = asked.max((inside * 0.46).round());
        let label = kind.set(&control.label, self.strong(16.0), 1e6, Align::Left, true);
        let beside = label.size()[0] + side + asked <= inside;
        let share = if beside {
            share.min(inside - side - label.size()[0])
        } else {
            inside
        };
        let label = if beside {
            label
        } else {
            kind.set(&control.label, self.strong(16.0), inside, Align::Left, true)
        };
        let note = match &control.works {
            Works::Binding(_, Some(note)) => {
                let set = kind.set(note, self.plain(14.0), inside, Align::Left, true);
                Some((set, note))
            }
            _ => None,
        };
        let line = self.px(27.0).max(label.size()[1]);
        let pad = self.px(8.0);
        let lines = match &control.works {
            Works::Binding(caps, _) if !beside => self.cap_lines(kind, caps, inside).len().max(1),
            _ => 1,
        };
        let below = if beside {
            0.0
        } else {
            lines as f64 * self.px(30.0)
        };
        let noted = note.as_ref().map_or(0.0, |(set, _)| set.size()[1]);
        let height = (line + below + noted + 2.0 * pad).max(self.px(44.0));
        let key = |part: u8| Identity::Control(control.id, part);
        self.plate(&mut block, control, (&tones, held), [width, height]);
        let mut top = ((height - line - below - noted) / 2.0).round();
        let [wide, tall] = label.size();
        let rect = [side, top + ((line - tall) / 2.0).round(), wide, tall];
        block.push(
            key(2),
            rect,
            Draw::Marks(kind.marks(&label, tones.text, false)),
        );
        block.say(key(2), &control.label, self.place, label.pixels, rect);
        if !beside {
            top += line;
        }
        let row = if beside { line } else { below };
        let at = [side + inside - share, top, share, row];
        self.held_value(kind, &mut block, control, &tones, at);
        if let Some((set, note)) = note {
            let [wide, tall] = set.size();
            let rect = [side, height - pad - tall, wide, tall];
            // A warning keeps its colour whatever the row is doing.
            let tint = match held.state {
                State::Idle => [1.0, 0.45, 0.10, 1.0],
                _ => tones.text,
            };
            block.push(key(3), rect, Draw::Marks(kind.marks(&set, tint, false)));
            block.say(key(3), note, self.place, set.pixels, rect);
        }
        block.size = [width, height];
        block
    }

    /// What is pressed, and what shows that it can be.
    pub(super) fn plate(
        &self,
        block: &mut Block,
        control: &Control,
        (tones, held): (&Tones, Held),
        [width, height]: [f64; 2],
    ) {
        block.push(
            Identity::Control(control.id, 0),
            [0.0, 0.0, width, height],
            Draw::Button {
                enabled: control.enabled,
                within: None,
            },
        );
        if let Some(skin) = self.button_skin(held, control.enabled) {
            let whole = [0.0, 0.0, width, height];
            block.push(Identity::Control(control.id, 1), whole, skin);
            if held.lit > 0.0 {
                let [r, g, b, _] = blend(linear(self.theme.accent), [1.0; 4], 0.35);
                let out = self.px(3.0).max(2.0);
                let ring = Plate {
                    radius: self.corner() + length(out),
                    border: length(out),
                    edge: [r, g, b, held.lit],
                    ..Plate::default()
                };
                let rect = [-out, -out, width + 2.0 * out, height + 2.0 * out];
                block.push(
                    Identity::Control(control.id, 250),
                    rect,
                    Draw::Plate(ring, None),
                );
            }
            return;
        }
        block.push(
            Identity::Control(control.id, 1),
            [0.0, 0.0, width, height],
            Draw::Plate(
                Plate {
                    radius: self.corner().min(length(height / 2.0)),
                    fill: tones.fill,
                    border: self.border(),
                    edge: tones.rim,
                    ..Plate::default()
                },
                self.bare.then(|| self.shadow(12.0, 0.35)),
            ),
        );
    }

    /// The value itself, in the box it has at the right of its row.
    fn held_value(
        &self,
        kind: &mut Type,
        block: &mut Block,
        control: &Control,
        tones: &Tones,
        [left, top, width, height]: [f64; 4],
    ) {
        let key = |part: u8| Identity::Control(control.id, part);
        let middle = |tall: f64| top + ((height - tall) / 2.0).round();
        let mut plate = |part: u8, [x, wide, tall]: [f64; 3], fill, edge: Option<[f32; 4]>| {
            Column::pill(block, key(part), [x, middle(tall), wide, tall], fill, edge);
        };
        let quiet = tinted(tones.text, tones.text[3] * 0.2);
        match &control.works {
            Works::Slider(track) => {
                let shown = self.words(kind, &track.shown(), 1e6);
                let words = self.px(52.0).max(shown.size()[0]);
                let gap = self.px(12.0);
                let run = (width - words - gap).max(self.px(40.0));
                let knob = self.px(18.0);
                let along = (f64::from(track.along()) * (run - knob)).round();
                let thick = self.px(6.0).max(2.0);
                plate(4, [left, run, thick], quiet, None);
                plate(5, [left, along + knob / 2.0, thick], tones.mark, None);
                plate(
                    6,
                    [left + along, knob, knob],
                    tones.text,
                    Some([0.0, 0.004, 0.012, 0.35]),
                );
                block.grips.push(Grip {
                    id: control.id,
                    part: Part::Track([left + knob / 2.0, top, run - knob, height]),
                });
                let [wide, tall] = shown.size();
                let rect = [left + width - wide, middle(tall), wide, tall];
                let marks = Draw::Marks(kind.marks(&shown, tones.text, false));
                block.push(key(7), rect, marks);
                block.say(key(7), &track.shown(), self.place, shown.pixels, rect);
            }
            Works::Toggle(on) => {
                let track = [self.px(44.0), self.px(24.0)];
                let knob = track[1] - 2.0 * self.px(3.0);
                let x = left + width - track[0];
                let (fill, dot) = if *on {
                    (tones.mark, tones.fill)
                } else {
                    (quiet, tones.text)
                };
                let edge = tinted(tones.text, tones.text[3] * 0.55);
                plate(4, [x, track[0], track[1]], fill, Some(edge));
                let slid = if *on { track[0] - knob } else { 0.0 };
                let inset = self.px(3.0) * if *on { -1.0 } else { 1.0 };
                let dot = if *on && dot[3] < 0.9 { tones.text } else { dot };
                plate(5, [x + slid + inset, knob, knob], dot, None);
                let word = control.works.shown().unwrap_or_default();
                let set = self.words(kind, &word, 1e6);
                let [wide, tall] = set.size();
                let rect = [x - self.px(10.0) - wide, middle(tall), wide, tall];
                let marks = Draw::Marks(kind.marks(&set, tones.text, false));
                block.push(key(6), rect, marks);
                block.say(key(6), &word, self.place, set.pixels, rect);
            }
            Works::Choice(options, at) => {
                let arrow = self.px(28.0);
                let option = options.get(*at).map_or("", String::as_str);
                let room = (width - 2.0 * arrow).max(1.0);
                let set = kind.set(option, self.plain(16.0), room, Align::Left, true);
                let voice = self.strong(20.0);
                let ends = [("‹", 4_u8, 0.0), ("›", 5, width - arrow)];
                for (sign, part, x) in ends {
                    let sign = kind.set(sign, voice, 1e6, Align::Left, false);
                    let [wide, tall] = sign.size();
                    let at = [
                        left + x + ((arrow - wide) / 2.0).round(),
                        middle(tall),
                        wide,
                        tall,
                    ];
                    let marks = kind.marks(&sign, tones.mark, false);
                    block.push(key(part), at, Draw::Marks(marks));
                }
                let [wide, tall] = set.size();
                let x = left + arrow + ((width - 2.0 * arrow - wide) / 2.0).round();
                let rect = [x, middle(tall), wide, tall];
                let marks = Draw::Marks(kind.marks(&set, tones.text, false));
                block.push(key(6), rect, marks);
                block.say(key(6), option, self.place, set.pixels, rect);
                block.grips.push(Grip {
                    id: control.id,
                    part: Part::Before([left, top, arrow, height]),
                });
            }
            Works::Waits { asks, .. } => {
                let set = self.words(kind, asks, width);
                let [wide, tall] = set.size();
                let rect = [left + width - wide, middle(tall), wide, tall];
                let marks = Draw::Marks(kind.marks(&set, tones.text, false));
                block.push(key(4), rect, marks);
                block.say(key(4), asks, self.place, set.pixels, rect);
            }
            Works::Binding(caps, _) => {
                let between = self.px(10.0);
                let lines = self.cap_lines(kind, caps, width);
                let each = height / lines.len() as f64;
                let mut part = 8;
                for (line, (wide, caps)) in lines.into_iter().enumerate() {
                    let mut x = left + (width - wide).max(0.0);
                    for cap in caps {
                        let y = top + (each * (line as f64 + 0.5) - cap.size[1] / 2.0).round();
                        for item in cap.items {
                            let [ix, iy, w, h] = item.rect;
                            block.push(key(part), [x + ix, y + iy, w, h], item.draw);
                            part = part.saturating_add(1);
                        }
                        x += cap.size[0] + between;
                    }
                }
            }
            Works::Field(written) => {
                self.written(
                    kind,
                    block,
                    (control, written),
                    tones,
                    [left, top, width, height],
                );
            }
            Works::Press | Works::Tabs(..) | Works::Slot(_) | Works::Tile => {}
        }
    }

    /// The letters of a field on a darker ground, with the line where the next one goes.
    fn written(
        &self,
        kind: &mut Type,
        block: &mut Block,
        (control, written): (&Control, &Written),
        tones: &Tones,
        [left, top, width, height]: [f64; 4],
    ) {
        let key = |part: u8| Identity::Control(control.id, part);
        let typing = written.caret.filter(|_| control.enabled);
        let ground = Plate {
            radius: length(self.px(6.0)),
            fill: [
                0.0,
                0.002,
                0.008,
                if typing.is_some() { 0.62 } else { 0.42 },
            ],
            border: length(self.px(1.0).max(1.0)),
            edge: tinted(tones.text, if typing.is_some() { 0.7 } else { 0.22 }),
            ..Plate::default()
        };
        let tall = self.px(32.0).min(height.max(self.px(28.0)));
        let top = top + ((height - tall) / 2.0).round();
        block.push(key(4), [left, top, width, tall], Draw::Plate(ground, None));
        let side = self.px(9.0);
        let room = (width - 2.0 * side).max(1.0);
        // On its own dark ground a letter is pale, whatever the row is doing.
        let ink = if control.enabled {
            [0.94, 0.97, 1.0, 1.0]
        } else {
            tones.text
        };
        let (shown, tint) = if written.text.is_empty() {
            (written.hint.as_str(), tinted(ink, 0.45))
        } else {
            (written.text.as_str(), ink)
        };
        let set = self.words(kind, shown, 1e6);
        let caret = typing.map(|at| {
            let before: String = written.text.chars().take(at).collect();
            let mut wide = |text: &str| self.words(kind, text, 1e6).size()[0];
            // The end mark keeps the width of a space before it.
            (wide(&format!("{before}|")) - wide("|")).max(0.0)
        });
        // A text longer than its field shows the part the player is at.
        let over = caret.map_or(0.0, |at| (at + self.px(4.0) - room).max(0.0));
        let clip = Clip {
            rect: [left + side - self.px(4.0), top, room + self.px(8.0), tall],
            radius: 0.0,
            fade: self.px(3.0),
        };
        let mut inside = |part: u8, rect: [f64; 4], draw: Draw| {
            let mut item = Item::new(key(part), rect, draw);
            item.clipped(clip);
            block.items.push(item);
        };
        let [wide, high] = set.size();
        let rect = [
            (left + side - over).round(),
            top + ((tall - high) / 2.0).round(),
            wide,
            high,
        ];
        if !shown.is_empty() {
            inside(5, rect, Draw::Marks(kind.marks(&set, tint, false)));
        }
        if let Some(at) = caret {
            let line = self.px(18.0);
            let at = [
                (left + side + at - over).round(),
                top + ((tall - line) / 2.0).round(),
                self.px(2.0).max(1.0),
                line,
            ];
            let plate = Plate {
                fill: ink,
                ..Plate::default()
            };
            inside(6, at, Draw::Plate(plate, None));
        }
        if !shown.is_empty() {
            let seen = [rect[0].max(left), rect[1], wide.min(room), high];
            block.say(key(5), shown, self.place, set.pixels, seen);
        }
    }

    fn pill(
        block: &mut Block,
        key: Identity,
        rect: [f64; 4],
        fill: [f32; 4],
        edge: Option<[f32; 4]>,
    ) {
        block.push(
            key,
            rect,
            Draw::Plate(
                Plate {
                    radius: length(rect[2].min(rect[3]) / 2.0),
                    fill,
                    border: if edge.is_some() { 1.0 } else { 0.0 },
                    edge: edge.unwrap_or_default(),
                    ..Plate::default()
                },
                None,
            ),
        );
    }

    /// A prompt's caps without its caption.
    pub(super) fn caps_alone(&self, kind: &mut Type, cap: &Prompt) -> Block {
        let mut cap = cap.clone();
        cap.caption = None;
        self.prompt(kind, (0, &cap), 0.0, 1e6)
    }

    /// Caps side by side, wrapped into lines no wider than this.
    fn cap_lines(&self, kind: &mut Type, caps: &[Prompt], most: f64) -> Vec<(f64, Vec<Block>)> {
        let between = self.px(10.0);
        let mut lines: Vec<(f64, Vec<Block>)> = Vec::new();
        for cap in caps {
            let cap = self.caps_alone(kind, cap);
            let wide = cap.size[0];
            match lines.last_mut() {
                Some(line) if line.0 + between + wide <= most => {
                    line.0 += between + wide;
                    line.1.push(cap);
                }
                _ => lines.push((wide, vec![cap])),
            }
        }
        lines
    }

    /// The buttons of a pad that turn the pages, and the room they take at each side.
    fn turning(&self, kind: &mut Type) -> (f64, Vec<Block>) {
        let turns = self.turns.into_iter().flatten();
        let caps: Vec<_> = turns.map(|cap| self.caps_alone(kind, cap)).collect();
        let wide = caps.iter().map(|cap| cap.size[0]).fold(0.0, f64::max);
        let room = if caps.is_empty() {
            0.0
        } else {
            wide + self.px(6.0)
        };
        (room, caps)
    }

    fn tab(&self, kind: &mut Type, name: &str) -> (Set, f64) {
        let set = kind.set(name, self.strong(15.0), 1e6, Align::Left, false);
        let wide = set.size()[0] + 2.0 * self.px(12.0);
        (set, wide)
    }

    /// The names of a menu's pages, wrapped into lines, the open one marked.
    pub(super) fn tabs(
        &self,
        kind: &mut Type,
        control: &Control,
        (names, open): (&[String], usize),
        held: Held,
        width: f64,
    ) -> Block {
        let mut block = Block::default();
        let tall = self.px(36.0);
        let gap = self.px(4.0);
        let (aside, caps) = self.turning(kind);
        let whole = width;
        let width = (width - 2.0 * aside).max(1.0);
        let mut lines: Vec<(f64, Vec<Tab>)> = vec![(0.0, Vec::new())];
        for (at, name) in names.iter().enumerate() {
            let (set, wide) = self.tab(kind, name);
            let line = lines.last_mut().expect("a line of names");
            if !line.1.is_empty() && line.0 + wide > width {
                lines.push((wide, vec![(at, set, wide)]));
            } else {
                line.0 += wide;
                line.1.push((at, set, wide));
            }
        }
        let height = lines.len() as f64 * (tall + gap) - gap;
        block.push(
            Identity::Control(control.id, 0),
            [0.0, 0.0, whole, height],
            Draw::Button {
                enabled: control.enabled,
                within: None,
            },
        );
        for (cap, x) in caps.into_iter().zip([0.0, whole]) {
            let left = if x > 0.0 { x - cap.size[0] } else { x };
            let top = ((height - cap.size[1]) / 2.0).round();
            for item in cap.items {
                let [ix, iy, wide, high] = item.rect;
                let part = 200 + u8::try_from(block.items.len()).unwrap_or(0) % 50;
                let rect = [left + ix, top + iy, wide, high];
                block.push(Identity::Control(control.id, part), rect, item.draw);
            }
        }
        let here = self.tones_of(true, State::Focused);
        let calm = self.tones_of(true, State::Idle);
        let mut pages = Vec::new();
        for (line, (wide, tabs)) in lines.into_iter().enumerate() {
            // The room a line leaves is shared, so the names reach from edge to edge.
            let spare = ((width - wide) / tabs.len() as f64).floor().max(0.0);
            let y = line as f64 * (tall + gap);
            let mut x = aside;
            for (at, set, wide) in tabs {
                let wide = wide + spare;
                let rect = [x, y, wide, tall];
                let is_open = at == open;
                let focused = is_open && held.state != State::Idle;
                let part = u8::try_from(at * 3).unwrap_or(0);
                let key = |more: u8| Identity::Control(control.id, 1 + part + more);
                if is_open {
                    let fill = if focused {
                        here.fill
                    } else {
                        tinted(calm.text, 0.14)
                    };
                    let edge = if focused { here.rim } else { calm.rim };
                    let radius = f64::from(self.corner()).min(tall / 2.0);
                    block.push(
                        key(0),
                        rect,
                        Draw::Plate(
                            Plate {
                                radius: length(radius),
                                fill,
                                border: self.border(),
                                edge,
                                ..Plate::default()
                            },
                            None,
                        ),
                    );
                }
                let [across, high] = set.size();
                let tint = match (is_open, focused) {
                    (_, true) => here.text,
                    (true, false) => calm.text,
                    (false, false) => tinted(calm.text, calm.text[3] * 0.66),
                };
                let at = [
                    x + ((wide - across) / 2.0).round(),
                    y + ((tall - high) / 2.0).round(),
                    across,
                    high,
                ];
                block.push(key(1), at, Draw::Marks(kind.marks(&set, tint, false)));
                block.say(key(1), &names[pages.len()], self.place, set.pixels, at);
                pages.push(rect);
                x += wide;
            }
        }
        block.grips.push(Grip {
            id: control.id,
            part: Part::Pages(pages),
        });
        block.size = [whole, height];
        block
    }
}

/// One page of a menu: its place, its name and how wide it is drawn.
type Tab = (usize, Set, f64);

#[expect(
    clippy::cast_possible_truncation,
    reason = "a control's lengths in output pixels fit f32"
)]
fn length(pixels: f64) -> f32 {
    pixels as f32
}
