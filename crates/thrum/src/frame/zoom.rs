//! Each `Zoom` this screen's player changes, kept between ticks and ahead of them.

use super::{
    actions::ActionMap,
    input::{InputContext, ScreenInput, axis_keys},
    pad::{Pad, Remap},
};
use crate::{Key, Zoom, input::zoom::ZoomLimits, num};

/// How far a wheel turns for one step in or out, in points of what it scrolls. A trackpad goes there by
/// degrees, and a wheel in one notch or, in some browsers, two and a half.
pub(crate) const NOTCH: f64 = 40.0;
/// How much larger one notch makes things: seven of them double them.
const STEP: f64 = 1.1;
/// How much larger a key or a stick held all the way over makes things in a second.
const HELD: f64 = 2.0;

pub(super) const WHEEL: &str = "Mouse::wheel()";
const PINCH: &str = "Touch::pinch()";
/// What a pinch on a trackpad changes. Whoever follows the wheel means this too, as a page does.
const PINCHED: [&str; 2] = [WHEEL, PINCH];

fn has(sources: &[String], source: &str) -> bool {
    sources.iter().any(|own| own == source)
}

struct Zoomed {
    map: &'static str,
    field: &'static str,
    /// The field's name in the player's bindings.
    key: String,
    context: Option<InputContext>,
    limits: ZoomLimits,
    bindings: &'static [&'static str],
    times: f64,
}

impl Zoomed {
    fn sources(&self, remap: &Remap) -> Vec<String> {
        remap.binding(&self.key).map_or_else(
            || self.bindings.iter().map(ToString::to_string).collect(),
            <[String]>::to_vec,
        )
    }
}

/// The zooms of every action map this screen samples.
#[derive(Default)]
pub(crate) struct Zooms {
    zooms: Vec<Zoomed>,
    /// What a trackpad has scrolled towards the next press of a `Mouse::WHEEL_UP` or `WHEEL_DOWN`.
    towards: f64,
}

impl Zooms {
    /// Start keeping the zooms of these maps. A map already kept stays where it is.
    pub(crate) fn watch(&mut self, maps: impl Iterator<Item = ActionMap>) {
        for map in maps {
            for field in map.fields {
                let Some(limits) = field.zoom else { continue };
                if self.find(map.name, field.name).is_none() {
                    self.zooms.push(Zoomed {
                        map: map.name,
                        field: field.name,
                        key: map.key(field),
                        context: map.context,
                        limits,
                        bindings: field.bindings,
                        times: limits.hold(1.0),
                    });
                }
            }
        }
    }

    /// The same zooms for somebody new, who has changed none of them.
    pub(crate) fn at_rest(&self) -> Self {
        let zooms = self.zooms.iter().map(|zoom| Zoomed {
            key: zoom.key.clone(),
            times: zoom.limits.hold(1.0),
            ..*zoom
        });
        Self {
            zooms: zooms.collect(),
            towards: 0.0,
        }
    }

    /// Carry on from where another build of the same maps was.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(crate) fn carry_on(&mut self, from: &Self) {
        for zoom in &mut self.zooms {
            if let Some(last) = from.find(zoom.map, zoom.field) {
                zoom.times = zoom.limits.hold(last.times);
            }
        }
    }

    fn find(&self, map: &str, field: &str) -> Option<&Zoomed> {
        self.zooms
            .iter()
            .find(|zoom| zoom.field == field && zoom.map == map)
    }

    pub(crate) fn value(&self, map: &str, field: &str) -> Option<Zoom> {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a zoom within its limits is kept as an f32"
        )]
        self.find(map, field)
            .map(|zoom| Zoom::of(num(zoom.times as f32)))
    }

    /// Make every active zoom larger by what its sources say together, or smaller below 1.
    fn change(&mut self, context: InputContext, remap: &Remap, by: impl Fn(&[String]) -> f64) {
        for zoom in &mut self.zooms {
            if zoom.context.is_none_or(|own| own == context) {
                let by = by(&zoom.sources(remap));
                if by.is_finite() && by > 0.0 {
                    zoom.times = zoom.limits.hold(zoom.times * by);
                }
            }
        }
    }
}

impl ScreenInput {
    /// Whether the game reads the wheel where the player is now, to zoom or as a button.
    #[cfg(any(test, all(target_arch = "wasm32", feature = "ui")))]
    pub(crate) fn takes_wheel(&self) -> bool {
        self.reads(&[WHEEL, "Mouse::WHEEL_UP", "Mouse::WHEEL_DOWN"])
    }

    /// Whether a pinch changes something of the game where the player is now, as [`Self::pinch`] does.
    #[cfg(any(test, all(target_arch = "wasm32", feature = "ui")))]
    pub(crate) fn takes_pinch(&self) -> bool {
        self.reads(&PINCHED)
    }

    /// Whether an action that the player can use now is bound to one of these.
    #[cfg(any(test, all(target_arch = "wasm32", feature = "ui")))]
    fn reads(&self, any: &[&str]) -> bool {
        let remap = self.remap.borrow();
        self.maps.iter().any(|map| {
            map.context.is_none_or(|own| own == self.context)
                && map
                    .fields
                    .iter()
                    .any(|field| match remap.binding(&map.key(field)) {
                        Some(sources) => any.iter().any(|source| has(sources, source)),
                        None => field.bindings.iter().any(|source| any.contains(source)),
                    })
        })
    }

    /// The wheel turned, or two fingers moved over a trackpad, by so many points up. A notch of a
    /// wheel is a press of its button too, and a trackpad makes one each time it has gone as far.
    pub(crate) fn wheel(&mut self, up: f64) {
        if !up.is_finite() || up == 0.0 {
            return;
        }
        self.physical = true;
        self.device = super::pad::Device::Keys;
        let larger = STEP.powf(up / NOTCH);
        self.zooms
            .change(self.context, &self.remap.borrow(), |sources| {
                if has(sources, WHEEL) { larger } else { 1.0 }
            });
        let towards = if self.zooms.towards * up < 0.0 {
            up
        } else {
            self.zooms.towards + up
        };
        // However far one event goes, it is one press: some browsers turn a notch into two and a half.
        self.zooms.towards = if towards.abs() < NOTCH {
            towards
        } else {
            let key = if up > 0.0 {
                Key::WheelUp
            } else {
                Key::WheelDown
            };
            self.key(key, true);
            self.key(key, false);
            0.0
        };
    }

    /// Two fingers on a trackpad moved apart to so many times as far, or together.
    pub(crate) fn pinch(&mut self, times: f64) {
        self.physical = true;
        self.device = super::pad::Device::Keys;
        self.zooms
            .change(self.context, &self.remap.borrow(), |sources| {
                if PINCHED.iter().any(|source| has(sources, source)) {
                    times
                } else {
                    1.0
                }
            });
    }

    /// As [`Self::pinch`], on a touch screen.
    pub(super) fn pinch_fingers(&mut self, times: f64) {
        self.zooms
            .change(self.context, &self.remap.borrow(), |sources| {
                if has(sources, PINCH) { times } else { 1.0 }
            });
    }

    /// Let the keys and sticks that are held change the zooms for the picture's elapsed time.
    pub(super) fn hold_zooms(&mut self, dt: f32) {
        if self.zooms.zooms.is_empty() || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let mut zooms = std::mem::take(&mut self.zooms);
        zooms.change(self.context, &self.remap.borrow(), |sources| {
            let pushed: f64 = sources.iter().map(|source| self.pushed(source)).sum();
            HELD.powf(pushed.clamp(-1.0, 1.0) * f64::from(dt))
        });
        self.zooms = zooms;
    }

    /// How far the pair of keys or the axis of a pad that a binding names is held over.
    fn pushed(&self, binding: &str) -> f64 {
        if let Some(pad) = Pad::parse(binding) {
            return f64::from(match pad.name() {
                "DPAD_X" => self.pad.dpad()[0],
                "DPAD_Y" => self.pad.dpad()[1],
                _ => pad.axis().map_or(0.0, |axis| self.pad.axis(axis)),
            });
        }
        axis_keys(binding).map_or(0.0, |[less, more]| {
            let held = |name| Key::named(name).is_some_and(|key| self.holds(key));
            f64::from(u8::from(held(more))) - f64::from(u8::from(held(less)))
        })
    }
}
