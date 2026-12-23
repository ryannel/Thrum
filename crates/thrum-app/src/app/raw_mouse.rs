//! The captured mouse's movement before macOS applies pointer acceleration.
#![expect(
    unsafe_code,
    reason = "the unaccelerated movement is a Core Graphics event field with no safe binding here"
)]

use objc2::{Encoding, RefEncode, class, msg_send, rc::Retained, runtime::AnyObject};

/// `kCGEventUnacceleratedPointerMovementX` and `Y`.
const UNACCELERATED: [u32; 2] = [170, 171];
/// `NSEventTypeMouseMoved` and the drags of the left, right and other buttons.
const MOVES: [usize; 4] = [5, 6, 7, 27];

/// An opaque Core Graphics event.
#[repr(C)]
struct CGEvent {
    opaque: [u8; 0],
}

// SAFETY: a `CGEventRef` is a pointer to the opaque `__CGEvent` structure.
unsafe impl RefEncode for CGEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventGetDoubleValueField(event: *const CGEvent, field: u32) -> f64;
}

/// The raw movement of the event the window is handling, whose accelerated movement is `delta`.
/// An event with none, such as one a remote desktop sends, keeps `delta`.
pub(super) fn movement(delta: [f64; 2]) -> [f64; 2] {
    // SAFETY: the class answers the shared application. Window events arrive on the main thread,
    // the only one that may ask.
    let app: Option<Retained<AnyObject>> =
        unsafe { msg_send![class!(NSApplication), sharedApplication] };
    let event: Option<Retained<AnyObject>> =
        // SAFETY: an application answers `currentEvent` with an event or nil.
        app.and_then(|app| unsafe { msg_send![&*app, currentEvent] });
    event.map_or(delta, |event| raw(&event, delta))
}

/// Read the raw movement of an `NSEvent`, if it is the mouse movement `delta` came from.
fn raw(event: &AnyObject, delta: [f64; 2]) -> [f64; 2] {
    // SAFETY: every `NSEvent` answers `type`.
    let kind: usize = unsafe { msg_send![event, type] };
    if !MOVES.contains(&kind) {
        return delta;
    }
    // SAFETY: a mouse movement answers `deltaX`.
    let right: f64 = unsafe { msg_send![event, deltaX] };
    // SAFETY: a mouse movement answers `deltaY`.
    let down: f64 = unsafe { msg_send![event, deltaY] };
    // SAFETY: an `NSEvent` answers `CGEvent` with an event that lives as long as it, or null.
    let source: *const CGEvent = unsafe { msg_send![event, CGEvent] };
    if [right, down].map(f64::to_bits) != delta.map(f64::to_bits) || source.is_null() {
        return delta;
    }
    // SAFETY: `source` is a live event, and a field it lacks reads as zero.
    let raw = UNACCELERATED.map(|field| unsafe { CGEventGetDoubleValueField(source, field) });
    if raw.iter().all(|counts| *counts == 0.0) || !raw.iter().all(|counts| counts.is_finite()) {
        delta
    } else {
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }

    unsafe extern "C" {
        fn CGEventCreateMouseEvent(
            source: *const CGEvent,
            kind: u32,
            at: Point,
            button: u32,
        ) -> *const CGEvent;
        fn CGEventSetDoubleValueField(event: *const CGEvent, field: u32, value: f64);
        fn CGEventSetIntegerValueField(event: *const CGEvent, field: u32, value: i64);
        fn CFRelease(object: *const CGEvent);
    }

    /// A mouse event that is only read here, and never posted.
    fn event(kind: u32, delta: [i64; 2], raw: [f64; 2]) -> Retained<AnyObject> {
        let at = Point { x: 0.0, y: 0.0 };
        // SAFETY: a null source makes an event of its own, which this function owns.
        let source = unsafe { CGEventCreateMouseEvent(std::ptr::null(), kind, at, 0) };
        for (field, value) in [4, 5].into_iter().zip(delta) {
            // SAFETY: `source` is a live event and the fields are its integer movement.
            unsafe { CGEventSetIntegerValueField(source, field, value) };
        }
        for (field, value) in UNACCELERATED.into_iter().zip(raw) {
            // SAFETY: `source` is a live event and the fields are its raw movement.
            unsafe { CGEventSetDoubleValueField(source, field, value) };
        }
        // SAFETY: the class makes an `NSEvent` that retains the live `source`.
        let event = unsafe { msg_send![class!(NSEvent), eventWithCGEvent: source] };
        // SAFETY: this function owns the one reference it created.
        unsafe { CFRelease(source) };
        event
    }

    #[test]
    fn a_captured_movement_is_read_before_acceleration() {
        let moved = event(5, [9, -4], [3.0, -2.0]);
        assert_eq!(raw(&moved, [9.0, -4.0]), [3.0, -2.0]);
        // Another movement's event, one with no raw movement and a press keep what was given.
        assert_eq!(raw(&moved, [1.0, 1.0]), [1.0, 1.0]);
        assert_eq!(raw(&event(5, [9, 0], [0.0; 2]), [9.0, 0.0]), [9.0, 0.0]);
        assert_eq!(raw(&event(1, [0, 0], [3.0; 2]), [0.0; 2]), [0.0; 2]);
    }
}
