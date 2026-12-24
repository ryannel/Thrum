//! The Mac shell's gamepad route: every connected extended gamepad through Apple's
//! GameController framework, and rumble through its Core Haptics engine.
#![expect(
    unsafe_code,
    reason = "GameController and Core Haptics are Objective-C frameworks reached through messages"
)]

use std::cell::OnceCell;

use objc2::{
    class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_foundation::{NSArray, NSString};

#[link(name = "GameController", kind = "framework")]
unsafe extern "C" {
    static GCHapticsLocalityDefault: &'static NSString;
}

#[link(name = "CoreHaptics", kind = "framework")]
unsafe extern "C" {
    static CHHapticEventTypeHapticContinuous: &'static NSString;
    static CHHapticEventParameterIDHapticIntensity: &'static NSString;
    static CHHapticEventParameterIDHapticSharpness: &'static NSString;
}

/// One reading of a gamepad: held buttons and the analogue axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadReading {
    /// One bit per button, in the order `A/south, B/east, X/west, Y/north, left shoulder,
    /// right shoulder, left trigger, right trigger, menu, options, D-pad up, down, left, right`.
    pub buttons: u16,
    /// Left stick x and y, right stick x and y (up and right positive), then each trigger's travel.
    pub axes: [f32; 6],
}

/// The gamepads the Mac sees.
#[derive(Default)]
pub struct Gamepads {
    /// Every pad that is plugged in, in the order they came.
    known: Vec<Known>,
    made: u64,
}

struct Known {
    id: u64,
    controller: Retained<AnyObject>,
    /// Its haptics, once a pulse has asked for them. A pad without any keeps nothing.
    engine: OnceCell<Option<Retained<AnyObject>>>,
}

// SAFETY: the state is controllers, whose inputs GameController lets any thread read, and Core
// Haptics engines, which Core Haptics documents as safe to use from any thread.
unsafe impl Send for Gamepads {}

impl Gamepads {
    /// Read every connected extended gamepad, each with a number that is its own until it goes. A
    /// pad that comes back has another.
    #[must_use]
    pub fn read(&mut self) -> Vec<(u64, GamepadReading)> {
        // SAFETY: `+[GCController controllers]` returns an array of controllers.
        let controllers: Retained<NSArray<AnyObject>> =
            unsafe { msg_send![class!(GCController), controllers] };
        let same = |known: &Known, controller: &Retained<AnyObject>| {
            Retained::as_ptr(&known.controller) == Retained::as_ptr(controller)
        };
        self.known
            .retain(|known| controllers.iter().any(|here| same(known, &here)));
        for controller in &controllers {
            if !self.known.iter().any(|known| same(known, &controller)) {
                self.made += 1;
                self.known.push(Known {
                    id: self.made,
                    controller,
                    engine: OnceCell::new(),
                });
            }
        }
        let read = |known: &Known| {
            let pad = property(&known.controller, sel!(extendedGamepad))?;
            Some((known.id, read_gamepad(&pad)))
        };
        self.known.iter().filter_map(read).collect()
    }

    /// Play a rumble pulse on one gamepad. Returns whether its haptics took it.
    pub fn rumble(&self, id: u64, strength: f32, seconds: f32) -> bool {
        let Some(known) = self.known.iter().find(|known| known.id == id) else {
            return false;
        };
        let engine = known.engine.get_or_init(|| start_engine(&known.controller));
        engine.as_ref().is_some_and(|engine| {
            play(
                engine,
                strength.clamp(0.0, 1.0),
                f64::from(seconds.clamp(0.0, 5.0)),
            )
        })
    }
}

/// Send a property getter that returns an object or nil.
fn property(receiver: &AnyObject, getter: Sel) -> Option<Retained<AnyObject>> {
    // SAFETY: every caller passes a getter the receiver's class declares as returning an object
    // or nil, and `performSelector:` returns that object.
    unsafe { msg_send![receiver, performSelector: getter] }
}

fn pressed(button: Option<Retained<AnyObject>>) -> bool {
    // SAFETY: a `GCControllerButtonInput` answers `isPressed`.
    button.is_some_and(|button| unsafe { msg_send![&*button, isPressed] })
}

fn value(input: Option<Retained<AnyObject>>) -> f32 {
    // SAFETY: a `GCControllerButtonInput` or `GCControllerAxisInput` answers `value`.
    input.map_or(0.0, |input| unsafe { msg_send![&*input, value] })
}

fn direction(pad: &AnyObject, stick: Sel) -> [f32; 2] {
    let Some(direction) = property(pad, stick) else {
        return [0.0; 2];
    };
    [
        value(property(&direction, sel!(xAxis))),
        value(property(&direction, sel!(yAxis))),
    ]
}

fn read_gamepad(pad: &AnyObject) -> GamepadReading {
    let mut reading = GamepadReading::default();
    let buttons = [
        sel!(buttonA),
        sel!(buttonB),
        sel!(buttonX),
        sel!(buttonY),
        sel!(leftShoulder),
        sel!(rightShoulder),
        sel!(leftTrigger),
        sel!(rightTrigger),
        sel!(buttonMenu),
        sel!(buttonOptions),
    ];
    for (bit, button) in buttons.into_iter().enumerate() {
        if pressed(property(pad, button)) {
            reading.buttons |= 1 << bit;
        }
    }
    if let Some(dpad) = property(pad, sel!(dpad)) {
        for (bit, arm) in (10..).zip([sel!(up), sel!(down), sel!(left), sel!(right)]) {
            if pressed(property(&dpad, arm)) {
                reading.buttons |= 1 << bit;
            }
        }
    }
    let [lx, ly] = direction(pad, sel!(leftThumbstick));
    let [rx, ry] = direction(pad, sel!(rightThumbstick));
    reading.axes = [
        lx,
        ly,
        rx,
        ry,
        value(property(pad, sel!(leftTrigger))),
        value(property(pad, sel!(rightTrigger))),
    ];
    reading
}

fn start_engine(controller: &AnyObject) -> Option<Retained<AnyObject>> {
    let haptics = property(controller, sel!(haptics))?;
    // SAFETY: GameController exports its locality names as constant strings.
    let locality = unsafe { GCHapticsLocalityDefault };
    // SAFETY: `createEngineWithLocality:` returns a Core Haptics engine or nil.
    let engine: Option<Retained<AnyObject>> =
        unsafe { msg_send![&*haptics, createEngineWithLocality: locality] };
    let engine = engine?;
    let no_error = std::ptr::null_mut::<*mut AnyObject>();
    // SAFETY: `startAndReturnError:` takes an optional error out-pointer, here none.
    let started: bool = unsafe { msg_send![&*engine, startAndReturnError: no_error] };
    started.then_some(engine)
}

fn parameter(id: &NSString, value: f32) -> Option<Retained<AnyObject>> {
    // SAFETY: allocating a `CHHapticEventParameter` has no preconditions.
    let allocated: Allocated<AnyObject> =
        unsafe { msg_send![class!(CHHapticEventParameter), alloc] };
    // SAFETY: the parameter is initialised from a parameter identifier and a float value.
    unsafe { msg_send![allocated, initWithParameterID: id, value: value] }
}

fn play(engine: &AnyObject, strength: f32, seconds: f64) -> bool {
    // SAFETY: Core Haptics exports its identifiers as constant strings.
    let intensity_id = unsafe { CHHapticEventParameterIDHapticIntensity };
    // SAFETY: as above.
    let sharpness_id = unsafe { CHHapticEventParameterIDHapticSharpness };
    // SAFETY: as above.
    let continuous = unsafe { CHHapticEventTypeHapticContinuous };
    let (Some(intensity), Some(sharpness)) = (
        parameter(intensity_id, strength),
        parameter(sharpness_id, 0.5),
    ) else {
        return false;
    };
    let parameters = NSArray::from_retained_slice(&[intensity, sharpness]);
    let no_error = std::ptr::null_mut::<*mut AnyObject>();
    // SAFETY: allocating a `CHHapticEvent` has no preconditions.
    let allocated: Allocated<AnyObject> = unsafe { msg_send![class!(CHHapticEvent), alloc] };
    // SAFETY: a continuous event takes its type, parameters, start and duration.
    let event: Option<Retained<AnyObject>> = unsafe {
        msg_send![
            allocated,
            initWithEventType: continuous,
            parameters: &*parameters,
            relativeTime: 0.0_f64,
            duration: seconds
        ]
    };
    let Some(event) = event else {
        return false;
    };
    let events = NSArray::from_retained_slice(&[event]);
    let none = NSArray::<AnyObject>::new();
    // SAFETY: allocating a `CHHapticPattern` has no preconditions.
    let allocated: Allocated<AnyObject> = unsafe { msg_send![class!(CHHapticPattern), alloc] };
    // SAFETY: a pattern takes its events, its dynamic parameters and an optional error out-pointer.
    let pattern: Option<Retained<AnyObject>> = unsafe {
        msg_send![allocated, initWithEvents: &*events, parameters: &*none, error: no_error]
    };
    let Some(pattern) = pattern else {
        return false;
    };
    // SAFETY: the engine makes a player for a pattern, with an optional error out-pointer.
    let player: Option<Retained<AnyObject>> =
        unsafe { msg_send![engine, createPlayerWithPattern: &*pattern, error: no_error] };
    let Some(player) = player else {
        return false;
    };
    // SAFETY: a player starts at a time, with an optional error out-pointer.
    unsafe { msg_send![&*player, startAtTime: 0.0_f64, error: no_error] }
}
