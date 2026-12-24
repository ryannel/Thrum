//! Each `Aim` this screen's player turns, kept between ticks and ahead of them.

use super::{
    input::{InputContext, ScreenActions, ScreenInput, degrees_angle},
    pad::{self, FieldBinding, Remap},
};
use crate::{Action, Aim, Angle, input::aim::AimLimits};

/// Degrees turned for each count of raw mouse movement. Raw counts carry no pointer acceleration,
/// so a full turn takes the same distance of the hand at any speed.
const MOUSE_DEGREES: f64 = 0.07;
/// Degrees a second a fully pushed stick turns, and lifts: the view is wider than it is tall, so
/// the same push lifts it less.
const STICK_DEGREES: [f64; 2] = [pad::STICK_LOOK_RATE, 120.0];

/// What turned a look.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LookSource {
    Mouse,
    Touch,
    LeftStick,
    RightStick,
}

impl LookSource {
    fn parse(binding: &str) -> Option<Self> {
        let (device, control) = binding.split_once("::")?;
        let control: String = control.chars().filter(|c| !c.is_whitespace()).collect();
        Some(match (device.trim(), control.as_str()) {
            ("Mouse", "look()") => Self::Mouse,
            ("Touch", "look()") => Self::Touch,
            ("Pad", "LEFT_STICK") => Self::LeftStick,
            ("Pad", "RIGHT_STICK") => Self::RightStick,
            _ => return None,
        })
    }
}

/// An action map that declares an `Aim`.
#[doc(hidden)]
///
/// ```
/// fn maps(aims: &[thrum::__derive::AimMap]) -> usize { aims.len() }
/// ```
#[derive(Clone, Copy)]
pub struct AimMap {
    map: &'static str,
    context: Option<InputContext>,
    fields: &'static [FieldBinding],
}

impl AimMap {
    pub(crate) fn of<A: ScreenActions>() -> Option<Self> {
        A::FIELDS
            .iter()
            .any(|field| field.aim.is_some())
            .then(|| Self {
                map: crate::names::type_name::<A>(),
                context: A::CONTEXT,
                fields: A::FIELDS,
            })
    }
}

struct Turned {
    map: &'static str,
    field: &'static str,
    /// The field's name in the player's bindings.
    key: String,
    context: Option<InputContext>,
    limits: AimLimits,
    bindings: &'static [&'static str],
    /// Degrees, kept within one turn.
    yaw: f64,
    /// Degrees, never past the limits, so a hand that turns round is followed at once.
    pitch: f64,
}

impl Turned {
    fn reads(&self, source: LookSource, remap: &Remap) -> bool {
        let is = |binding: &str| LookSource::parse(binding) == Some(source);
        match remap.binding(&self.key) {
            Some(bindings) => bindings.iter().any(|binding| is(binding)),
            None => self.bindings.iter().any(|binding| is(binding)),
        }
    }

    fn active(&self, context: InputContext) -> bool {
        self.context.is_none_or(|own| own == context)
    }

    fn value(&self) -> Aim {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a pitch within its limits is kept as an f32 turn"
        )]
        let pitch = Angle::degrees(crate::num(self.pitch as f32));
        Aim::of(degrees_angle(self.yaw), pitch)
    }
}

/// The looks of every action map this screen samples.
#[derive(Default)]
pub(crate) struct Aims(Vec<Turned>);

impl Aims {
    /// Start keeping the aims of these maps. A map already kept stays where it is.
    pub(crate) fn watch(&mut self, maps: impl Iterator<Item = AimMap>) {
        for map in maps {
            for field in map.fields {
                let Some(limits) = field.aim else { continue };
                if self.find(map.map, field.name).is_some() {
                    continue;
                }
                self.0.push(Turned {
                    map: map.map,
                    field: field.name,
                    key: format!("{}.{}", map.map, field.name),
                    context: map.context,
                    limits,
                    bindings: field.bindings,
                    yaw: 0.0,
                    pitch: limits.hold_degrees(0.0),
                });
            }
        }
    }

    /// The same looks for somebody new, who has turned none of them.
    pub(crate) fn at_rest(&self) -> Self {
        let looks = self.0.iter().map(|aim| Turned {
            key: aim.key.clone(),
            yaw: 0.0,
            pitch: aim.limits.hold_degrees(0.0),
            ..*aim
        });
        Self(looks.collect())
    }

    /// Carry on from where another build of the same maps was looking.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(crate) fn carry_on(&mut self, from: &Self) {
        for aim in &mut self.0 {
            if let Some(last) = from.find(aim.map, aim.field) {
                aim.yaw = last.yaw;
                aim.pitch = aim.limits.hold_degrees(last.pitch);
            }
        }
    }

    fn find(&self, map: &str, field: &str) -> Option<&Turned> {
        self.0
            .iter()
            .find(|aim| aim.field == field && aim.map == map)
    }

    pub(super) fn value(&self, map: &str, field: &str) -> Option<Aim> {
        self.find(map, field).map(Turned::value)
    }

    /// Turn every active aim bound to this source, by degrees to the right and up.
    pub(super) fn turn(
        &mut self,
        source: LookSource,
        [right, up]: [f64; 2],
        context: InputContext,
        remap: &Remap,
    ) {
        if !(right.is_finite() && up.is_finite()) {
            return;
        }
        for aim in &mut self.0 {
            if !aim.active(context) || !aim.reads(source, remap) {
                continue;
            }
            let (scale, invert_x, invert_y) =
                remap.look(&aim.key).map_or((1.0, false, false), |look| {
                    (look.sensitivity, look.invert_x, look.invert_y)
                });
            let signed = |by: f64, inverted: bool| if inverted { -by } else { by } * scale;
            // A positive yaw turns left, so a push to the right takes it down.
            aim.yaw = (aim.yaw - signed(right, invert_x)).rem_euclid(360.0);
            aim.pitch = aim.limits.hold_degrees(aim.pitch + signed(up, invert_y));
        }
    }

    pub(super) fn turn_mouse(&mut self, [dx, dy]: [f32; 2], context: InputContext, remap: &Remap) {
        let by = [f64::from(dx), -f64::from(dy)].map(|counts| counts * MOUSE_DEGREES);
        self.turn(LookSource::Mouse, by, context, remap);
    }

    /// Turn by each stick held over for `dt` seconds. The push, past the dead zone, is squared: half
    /// way over turns at a quarter of the rate, which leaves room for a small correction.
    pub(super) fn turn_sticks(
        &mut self,
        axes: &[f32; 6],
        dt: f32,
        context: InputContext,
        remap: &Remap,
    ) {
        if self.0.is_empty() || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        for (source, stick) in [(LookSource::LeftStick, 0), (LookSource::RightStick, 2)] {
            let push = [axes[stick], axes[stick + 1]].map(f64::from);
            let length = push[0].hypot(push[1]);
            if length > 0.0 {
                let by = [0, 1]
                    .map(|axis| push[axis] * length.min(1.0) * STICK_DEGREES[axis] * f64::from(dt));
                self.turn(source, by, context, remap);
            }
        }
    }

    /// Whether an aim in this context turns with the mouse: a view that holds the pointer.
    pub(super) fn holds_mouse(&self, context: InputContext, remap: &Remap) -> bool {
        self.0
            .iter()
            .any(|aim| aim.active(context) && aim.reads(LookSource::Mouse, remap))
    }
}

/// A `Heading` or `Aim` of one action map, named without its types so a camera can keep it.
#[derive(Clone, Copy)]
pub(crate) struct LiveLook {
    pub(crate) map: &'static str,
    pub(crate) field: &'static str,
    pub(crate) limits: AimLimits,
    context: Option<InputContext>,
    device: fn(&ScreenInput, &str) -> Option<Aim>,
}

impl PartialEq for LiveLook {
    fn eq(&self, other: &Self) -> bool {
        (self.map, self.field) == (other.map, other.field)
    }
}

impl LiveLook {
    /// Name the look an action turns. A look whose value a rule or screen sends has no device.
    pub(crate) fn of<A: ScreenActions, T: super::input::Look>(action: Action<A, T>) -> Self {
        let field = pad::field_of(action);
        Self {
            map: crate::names::type_name::<A>(),
            field: field.map_or("", |field| field.name),
            limits: field
                .and_then(|field| field.aim)
                .unwrap_or(AimLimits::DEFAULT),
            context: A::CONTEXT,
            device: |input, field| {
                let mut map = A::default();
                map.sample(&super::input::DeviceInput::frame::<A>(input));
                map.look(field)
            },
        }
    }

    /// Whether the player's input goes to this look, and not to a menu over the game.
    pub(crate) fn is_read(&self, input: &ScreenInput) -> bool {
        input.binding_epoch(self.context).is_some()
    }

    /// Where this screen's own devices have turned the look to now.
    pub(crate) fn on_device(&self, input: &ScreenInput) -> Aim {
        (self.device)(input, self.field).unwrap_or_default()
    }
}
