//! Virtual touch stick, look drag and touch buttons for touch viewports and iOS.

use crate::InputContext;

/// A touch control declared on an action map field via `#[bind(Touch::..)]`.
///
/// ```
/// let stick = thrum::__derive::TouchBinding::Stick;
/// assert_eq!(stick, thrum::__derive::TouchBinding::Stick);
/// ```
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchBinding {
    /// Two-axis virtual thumb stick on the left half of the screen.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::Stick;
    /// ```
    Stick,
    /// Horizontal axis of the virtual thumb stick.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::StickX;
    /// ```
    StickX,
    /// Horizontal drag anywhere on the screen.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::DragX;
    /// ```
    DragX,
    /// A drawn touch button with a label.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::Button("Jump");
    /// ```
    Button(
        /// The label shown on the touch button.
        ///
        /// ```
        /// let thrum::__derive::TouchBinding::Button(label) = thrum::__derive::TouchBinding::Button("Jump") else { unreachable!() };
        /// assert_eq!(label, "Jump");
        /// ```
        &'static str,
    ),
    /// A tap anywhere not consumed by a button or stick.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::Tap;
    /// ```
    Tap,
    /// Horizontal look drag on the half of the screen with no stick.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::LookX;
    /// ```
    LookX,
    /// Look drag in both directions on the half of the screen with no stick.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::Look;
    /// ```
    Look,
    /// Two fingers moved apart or together, where neither is on a button or the stick.
    ///
    /// ```
    /// let _ = thrum::__derive::TouchBinding::Pinch;
    /// ```
    Pinch,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one thing about the button, and they change apart"
)]
#[derive(Clone, Copy, Default)]
pub(crate) struct TouchButtonState {
    pub(crate) label: &'static str,
    pub(crate) center: [f32; 2],
    pub(crate) radius: f32,
    pub(crate) held: bool,
    pub(crate) epoch: u64,
    pub(crate) shared: bool,
    pub(crate) frames: usize,
    pub(crate) context_frames: usize,
    pub(crate) shared_frames: usize,
    pub(crate) ticks: usize,
    pub(crate) released: bool,
    /// Whether its last press put it on, for a player who presses once in place of holding.
    pub(crate) latched: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ActiveStick {
    pub(crate) contact: u64,
    /// Center of the stick ring in full viewport points.
    pub(crate) center: [f32; 2],
    /// Thumb knob offset from `center` in points, magnitude `<= radius`.
    pub(crate) knob: [f32; 2],
    /// Radius of the outer stick ring in points.
    pub(crate) radius: f32,
    /// Normalized stick vector with +Y up, magnitude `<= 1.0`.
    pub(crate) vector: [f32; 2],
}

/// Snapshot of drawn touch controls for `thrum-ui` rendering, in interface points.
#[cfg(feature = "ui")]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TouchOverlay {
    pub(crate) stick: Option<ActiveStick>,
    pub(crate) buttons: Vec<TouchButtonDraw>,
}

#[cfg(feature = "ui")]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TouchButtonDraw {
    pub(crate) label: &'static str,
    pub(crate) center: [f32; 2],
    pub(crate) radius: f32,
    pub(crate) pressed: bool,
}

/// Two fingers closer than this many points are measured as this far apart.
const CLOSEST: f32 = 16.0;

/// Degrees turned per interface point dragged on `Touch::look_x()` or `Touch::look()`.
const LOOK_DEGREES_PER_POINT: f32 = 0.35;

#[expect(
    clippy::struct_excessive_bools,
    reason = "touch bindings expose independent presence flags and visibility"
)]
pub(crate) struct TouchState {
    pub(crate) viewport: [f32; 2],
    /// Safe-area insets `[left, top, right, bottom]` in interface points.
    pub(crate) insets: [f32; 4],
    /// Whether virtual touch controls should be drawn on screen.
    pub(crate) visible: bool,
    pub(crate) has_stick: bool,
    pub(crate) has_drag_x: bool,
    pub(crate) has_look_x: bool,
    pub(crate) has_look: bool,
    pub(crate) has_tap: bool,
    has_pinch: bool,
    pub(crate) buttons: Vec<TouchButtonState>,
    pub(crate) tap: TouchButtonState,
    pub(crate) stick: Option<ActiveStick>,
    look: Option<(u64, [f32; 2])>,
    drag: Option<(u64, f32)>,
    pub(crate) drag_x: f32,
    button_contacts: Vec<(u64, usize)>,
    tap_contact: Option<u64>,
    /// The first two fingers that are on no button and not on the stick, while a pinch is bound.
    fingers: Vec<(u64, [f32; 2])>,
    /// How far they have gone apart since this was last read, as a ratio.
    pinched: f32,
}

impl Default for TouchState {
    fn default() -> Self {
        Self {
            viewport: [390.0, 844.0],
            insets: [0.0; 4],
            visible: cfg!(target_os = "ios"),
            has_stick: false,
            has_drag_x: false,
            has_look_x: false,
            has_look: false,
            has_tap: false,
            has_pinch: false,
            buttons: Vec::new(),
            tap: TouchButtonState::default(),
            stick: None,
            look: None,
            drag: None,
            drag_x: 0.0,
            button_contacts: Vec::new(),
            tap_contact: None,
            fingers: Vec::new(),
            pinched: 1.0,
        }
    }
}

impl TouchState {
    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn widget(&self, id: u64) -> Option<(&'static str, Option<&'static str>)> {
        if self.stick.is_some_and(|s| s.contact == id) {
            Some(("Touch::stick", None))
        } else if let Some((_, index)) = self.button_contacts.iter().find(|(held, _)| *held == id) {
            Some(("Touch::button", Some(self.buttons[*index].label)))
        } else if self.drag.is_some_and(|(held, _)| held == id) {
            Some(("Touch::drag_x", None))
        } else if self.fingers.len() == 2 && self.fingers.iter().any(|(held, _)| *held == id) {
            Some(("Touch::pinch", None))
        } else if self.look.is_some_and(|(held, _)| held == id) {
            Some((
                if self.has_look {
                    "Touch::look"
                } else {
                    "Touch::look_x"
                },
                None,
            ))
        } else if self.tap_contact == Some(id) {
            Some(("Touch::tap", None))
        } else {
            None
        }
    }
    pub(crate) fn set_viewport(&mut self, viewport: [f32; 2], insets: [f32; 4]) {
        let viewport = [viewport[0].max(1.0), viewport[1].max(1.0)];
        let insets = insets.map(|v| v.max(0.0));
        if self.viewport.map(f32::to_bits) != viewport.map(f32::to_bits)
            || self.insets.map(f32::to_bits) != insets.map(f32::to_bits)
        {
            self.viewport = viewport;
            self.insets = insets;
            self.layout_buttons();
            let radius = self.stick_radius();
            let safe = self.safe_rect();
            if let Some(stick) = &mut self.stick {
                stick.radius = radius;
                stick.center = clamp_in_safe(safe, stick.center, radius);
                let dist = stick.knob[0].hypot(stick.knob[1]);
                if dist > radius && dist > 0.0 {
                    stick.knob = [stick.knob[0] / dist * radius, stick.knob[1] / dist * radius];
                }
            }
        }
    }

    pub(crate) fn safe_rect(&self) -> ([f32; 2], [f32; 2]) {
        let origin = [self.insets[0], self.insets[1]];
        let size = [
            (self.viewport[0] - self.insets[0] - self.insets[2]).max(1.0),
            (self.viewport[1] - self.insets[1] - self.insets[3]).max(1.0),
        ];
        (origin, size)
    }

    pub(crate) fn stick_radius(&self) -> f32 {
        let (_, size) = self.safe_rect();
        let short = size[0].min(size[1]);
        (short * 0.145).clamp(44.0, 68.0)
    }

    fn button_radius(&self) -> f32 {
        let (_, size) = self.safe_rect();
        let short = size[0].min(size[1]);
        (short * 0.085).clamp(27.0, 38.0)
    }

    fn clamp_center(&self, pos: [f32; 2], radius: f32) -> [f32; 2] {
        clamp_in_safe(self.safe_rect(), pos, radius)
    }

    pub(crate) fn sync_bindings<'a>(
        &mut self,
        current: InputContext,
        bindings: impl Iterator<Item = (Option<InputContext>, &'a [TouchBinding])>,
    ) {
        let mut has_stick = false;
        let mut has_drag_x = false;
        let mut has_look_x = false;
        let mut has_look = false;
        let mut has_tap = false;
        let mut has_pinch = false;
        let mut labels: Vec<&'static str> = Vec::new();
        for (context, list) in bindings {
            if context.is_some_and(|ctx| ctx != current) {
                continue;
            }
            for &binding in list {
                match binding {
                    TouchBinding::Stick | TouchBinding::StickX => has_stick = true,
                    TouchBinding::DragX => has_drag_x = true,
                    TouchBinding::LookX => has_look_x = true,
                    TouchBinding::Look => has_look = true,
                    TouchBinding::Tap => has_tap = true,
                    TouchBinding::Pinch => has_pinch = true,
                    TouchBinding::Button(label) => {
                        if !labels.contains(&label) {
                            labels.push(label);
                        }
                    }
                }
            }
        }
        self.has_stick = has_stick;
        self.has_drag_x = has_drag_x;
        self.has_look_x = has_look_x;
        self.has_look = has_look;
        self.has_tap = has_tap;
        self.has_pinch = has_pinch;
        if !has_pinch {
            self.fingers.clear();
        }
        if !has_stick {
            self.stick = None;
        }
        if !has_look_x && !has_look {
            self.look = None;
        }
        if !has_drag_x {
            self.drag = None;
            self.drag_x = 0.0;
        }
        if !has_tap {
            self.tap_contact = None;
            self.tap.held = false;
        }
        let changed = self.buttons.len() != labels.len()
            || self.buttons.iter().zip(&labels).any(|(b, &l)| b.label != l);
        if changed {
            let old = std::mem::take(&mut self.buttons);
            self.buttons = labels
                .into_iter()
                .map(|label| {
                    old.iter()
                        .find(|b| b.label == label)
                        .copied()
                        .unwrap_or(TouchButtonState {
                            label,
                            ..TouchButtonState::default()
                        })
                })
                .collect();
            self.button_contacts
                .retain(|(_, idx)| *idx < self.buttons.len());
            self.layout_buttons();
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "touch button counts are small single-digit integers"
    )]
    fn layout_buttons(&mut self) {
        let (origin, size) = self.safe_rect();
        let short = size[0].min(size[1]);
        let radius = self.button_radius();
        let margin = (short * 0.045).clamp(14.0, 24.0);
        let gap = (radius * 0.45).clamp(12.0, 18.0);
        let safe_right = origin[0] + size[0];
        let safe_bottom = origin[1] + size[1];
        let safe = (origin, size);
        for (index, button) in self.buttons.iter_mut().enumerate() {
            let cx = safe_right - margin - radius - (index as f32) * (radius * 2.0 + gap);
            let cy = safe_bottom - margin - radius;
            let [cx, cy] = clamp_in_safe(safe, [cx, cy], radius);
            button.center = [cx, cy];
            button.radius = radius;
        }
    }

    pub(crate) fn down(&mut self, id: u64, pos: [f32; 2], epoch: u64, accepts_play_presses: bool) {
        self.visible = true;
        // 1. Drawn touch buttons always take priority and never leak touches underneath.
        for (index, button) in self.buttons.iter_mut().enumerate() {
            let dist = (pos[0] - button.center[0]).hypot(pos[1] - button.center[1]);
            if dist <= button.radius * 1.15 {
                self.button_contacts.push((id, index));
                press_button(button, epoch, accepts_play_presses);
                return;
            }
        }
        // 2. Left half of the safe area places the virtual stick where the thumb lands.
        let (origin, size) = self.safe_rect();
        let midline = origin[0] + size[0] * 0.5;
        if self.has_stick && self.stick.is_none() && pos[0] < midline {
            let radius = self.stick_radius();
            let center = self.clamp_center(pos, radius);
            self.stick = Some(ActiveStick {
                contact: id,
                center,
                knob: [0.0, 0.0],
                radius,
                vector: [0.0, 0.0],
            });
            return;
        }
        // 3. A second finger ends what the first one turned or dragged: the two pinch.
        if self.has_pinch && self.fingers.len() < 2 {
            self.fingers.push((id, pos));
            if self.fingers.len() == 2 {
                self.look = None;
                self.drag = None;
                self.drag_x = 0.0;
                return;
            }
        }
        // 4. Look drag on the other half (or anywhere when no stick is bound).
        //    A second contact on the stick's own half never turns the heading.
        if (self.has_look_x || self.has_look)
            && self.look.is_none()
            && (!self.has_stick || pos[0] >= midline)
        {
            self.look = Some((id, pos));
            return;
        }
        // 5. Horizontal drag anywhere on the screen.
        if self.has_drag_x && self.drag.is_none() {
            self.drag = Some((id, pos[0]));
            return;
        }
        // 6. Fallback tap anywhere else.
        if self.has_tap && self.tap_contact.is_none() {
            self.tap_contact = Some(id);
            press_button(&mut self.tap, epoch, accepts_play_presses);
        }
    }

    /// Returns the look's delta in degrees, right and down, if a look finger moved.
    pub(crate) fn moved(&mut self, id: u64, pos: [f32; 2]) -> Option<[f32; 2]> {
        if self.button_contacts.iter().any(|(c, _)| *c == id) {
            return None;
        }
        if let Some(stick) = &mut self.stick
            && stick.contact == id
        {
            let dx = pos[0] - stick.center[0];
            let dy = pos[1] - stick.center[1];
            let dist = dx.hypot(dy);
            let r = stick.radius.max(1.0);
            if dist > 0.0 {
                let clamped = dist.min(r);
                stick.knob = [dx / dist * clamped, dy / dist * clamped];
                stick.vector = [stick.knob[0] / r, -stick.knob[1] / r];
            } else {
                stick.knob = [0.0, 0.0];
                stick.vector = [0.0, 0.0];
            }
            return None;
        }
        if let Some(moved) = self.fingers.iter().position(|(finger, _)| *finger == id) {
            let before = self.spread();
            self.fingers[moved].1 = pos;
            if let (Some(before), Some(after)) = (before, self.spread()) {
                self.pinched *= after / before;
                return None;
            }
        }
        if let Some((look_id, last)) = &mut self.look
            && *look_id == id
        {
            let delta = [pos[0] - last[0], pos[1] - last[1]];
            *last = pos;
            return Some(delta.map(|points| points * LOOK_DEGREES_PER_POINT));
        }
        if let Some((drag_id, origin_x)) = self.drag
            && drag_id == id
        {
            let r = self.stick_radius().max(1.0);
            self.drag_x = ((pos[0] - origin_x) / r).clamp(-1.0, 1.0);
            return None;
        }
        None
    }

    /// How far apart the two fingers of a pinch are.
    fn spread(&self) -> Option<f32> {
        let [(_, a), (_, b)] = self.fingers[..] else {
            return None;
        };
        Some((a[0] - b[0]).hypot(a[1] - b[1]).max(CLOSEST))
    }

    /// How many times as far apart the fingers of a pinch went since this was last asked.
    pub(super) fn pinched(&mut self) -> Option<f64> {
        let times = std::mem::replace(&mut self.pinched, 1.0);
        (times.to_bits() != 1.0_f32.to_bits()).then_some(f64::from(times))
    }

    /// Take a finger out of a pinch. The one that stays goes on turning the view from where it is.
    fn end_pinch(&mut self, id: u64) {
        let two = self.fingers.len() == 2;
        self.fingers.retain(|(finger, _)| *finger != id);
        if let [(left, at)] = self.fingers[..]
            && two
            && self.look.is_none()
            && (self.has_look || self.has_look_x)
        {
            self.look = Some((left, at));
        }
    }

    pub(crate) fn up(&mut self, id: u64) {
        self.end_pinch(id);
        if let Some(pos) = self.button_contacts.iter().position(|(c, _)| *c == id) {
            let (_, index) = self.button_contacts.remove(pos);
            let still_held = self.button_contacts.iter().any(|(_, idx)| *idx == index);
            if !still_held
                && let Some(button) = self.buttons.get_mut(index)
                && button.held
            {
                button.held = false;
                button.released = true;
            }
            return;
        }
        if self.stick.is_some_and(|stick| stick.contact == id) {
            self.stick = None;
            return;
        }
        if self.look.is_some_and(|(look_id, _)| look_id == id) {
            // The finger that is left of a pinch turns the view from where it is.
            self.look = match self.fingers[..] {
                [last] if self.has_look || self.has_look_x => Some(last),
                _ => None,
            };
            return;
        }
        if self.drag.is_some_and(|(drag_id, _)| drag_id == id) {
            self.drag = None;
            self.drag_x = 0.0;
            return;
        }
        if self.tap_contact == Some(id) {
            self.tap_contact = None;
            if self.tap.held {
                self.tap.held = false;
                self.tap.released = true;
            }
        }
    }

    pub(crate) fn context_changed(&mut self) {
        self.stick = None;
        self.look = None;
        self.drag = None;
        self.drag_x = 0.0;
        self.button_contacts.clear();
        self.tap_contact = None;
        self.fingers.clear();
        for button in &mut self.buttons {
            button.context_frames = 0;
            button.shared_frames = 0;
            button.ticks = 0;
            button.held = false;
        }
        self.tap.context_frames = 0;
        self.tap.shared_frames = 0;
        self.tap.ticks = 0;
        self.tap.held = false;
    }

    /// The buttons and the tap, with what went down or up since the last picture.
    pub(super) fn pressed(&self) -> (Vec<TouchButtonState>, TouchButtonState) {
        (self.buttons.clone(), self.tap)
    }

    pub(super) fn take_back(&mut self, (buttons, tap): (Vec<TouchButtonState>, TouchButtonState)) {
        self.buttons = buttons;
        self.tap = tap;
    }

    pub(crate) fn finish_frame(&mut self) {
        for button in &mut self.buttons {
            button.frames = 0;
            button.context_frames = 0;
            button.shared_frames = 0;
            button.released = false;
        }
        self.tap.frames = 0;
        self.tap.context_frames = 0;
        self.tap.shared_frames = 0;
        self.tap.released = false;
    }

    pub(crate) fn finish_tick(&mut self) {
        for button in &mut self.buttons {
            button.ticks = 0;
        }
        self.tap.ticks = 0;
    }

    pub(crate) fn release_all(&mut self) {
        self.stick = None;
        self.look = None;
        self.drag = None;
        self.drag_x = 0.0;
        self.button_contacts.clear();
        self.tap_contact = None;
        self.fingers.clear();
        for button in &mut self.buttons {
            button.held = false;
            button.frames = 0;
            button.context_frames = 0;
            button.shared_frames = 0;
            button.ticks = 0;
            button.released = false;
        }
        self.tap = TouchButtonState::default();
    }

    pub(crate) fn button(&self, label: &str) -> Option<TouchButtonState> {
        self.buttons.iter().find(|b| b.label == label).copied()
    }

    pub(crate) fn button_center(&self, label: &str) -> Option<[f32; 2]> {
        self.buttons
            .iter()
            .find(|b| b.label == label)
            .map(|b| b.center)
    }

    /// The buttons as a touch screen of this many points shows them, whatever this one does.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn buttons_on(&self, viewport: [f32; 2]) -> Option<TouchOverlay> {
        let mut other = Self {
            viewport,
            visible: true,
            buttons: self.buttons.clone(),
            ..Self::default()
        };
        other.layout_buttons();
        other.overlay()
    }

    #[cfg(feature = "ui")]
    pub(crate) fn overlay(&self) -> Option<TouchOverlay> {
        if !self.visible || (self.stick.is_none() && self.buttons.is_empty()) {
            return None;
        }
        Some(TouchOverlay {
            stick: self.stick,
            buttons: self
                .buttons
                .iter()
                .map(|b| TouchButtonDraw {
                    label: b.label,
                    center: b.center,
                    radius: b.radius,
                    pressed: b.held,
                })
                .collect(),
        })
    }
}

fn clamp_in_safe((origin, size): ([f32; 2], [f32; 2]), pos: [f32; 2], radius: f32) -> [f32; 2] {
    let pad = radius + 4.0;
    let min_x = origin[0] + pad;
    let max_x = origin[0] + size[0] - pad;
    let min_y = origin[1] + pad;
    let max_y = origin[1] + size[1] - pad;
    let x = if min_x <= max_x {
        pos[0].clamp(min_x, max_x)
    } else {
        origin[0] + size[0] * 0.5
    };
    let y = if min_y <= max_y {
        pos[1].clamp(min_y, max_y)
    } else {
        origin[1] + size[1] * 0.5
    };
    [x, y]
}

fn press_button(button: &mut TouchButtonState, epoch: u64, accepts_play_presses: bool) {
    if !button.held {
        button.latched = button.epoch != epoch || !button.latched;
        button.epoch = epoch;
        button.shared = accepts_play_presses;
        button.frames = button.frames.saturating_add(1);
        button.context_frames = button.context_frames.saturating_add(1);
        if button.shared {
            button.shared_frames = button.shared_frames.saturating_add(1);
            button.ticks = button.ticks.saturating_add(1);
        }
    }
    button.held = true;
}

/// Extract the string label from a stringified `Touch::button("...")` binding.
pub(crate) fn parse_button_label(binding: &str) -> Option<&str> {
    let trimmed = binding.trim();
    let rest = trimmed
        .strip_prefix("Touch")?
        .trim_start()
        .strip_prefix("::")?
        .trim_start()
        .strip_prefix("button")?
        .trim_start()
        .strip_prefix('(')?
        .trim()
        .strip_suffix(')')?
        .trim();
    rest.strip_prefix('"')?.strip_suffix('"')
}

pub(crate) fn is_touch_call(binding: &str, method: &str) -> bool {
    let Some(rest) = binding
        .trim()
        .strip_prefix("Touch")
        .and_then(|s| s.trim_start().strip_prefix("::"))
        .and_then(|s| s.trim_start().strip_prefix(method))
    else {
        return false;
    };
    rest.trim() == "()"
}
