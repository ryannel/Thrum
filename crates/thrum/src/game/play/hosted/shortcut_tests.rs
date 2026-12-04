use std::time::Duration;

use thrum_app::{Game as _, KeyCode, KeyResponse, PointerEvent};
use thrum_ui::{Contact, Event};

use super::{Assets, DeviceEvent, Hosted, Key};

fn hosted(binding: Option<Key>) -> Hosted {
    let game = crate::Game::new("Tools shortcut")
        .scene(|_: &mut crate::Scene| {})
        .test()
        .expect("valid game");
    let mut hosted = Hosted::new(game, Assets::default(), None).expect("hosted game");
    hosted.tools_key = binding.map(|key| (key, false));
    hosted
}

#[test]
fn desktop_keyboard_and_pointer_routes_open_once_per_press() {
    let mut keyboard = hosted(Some(Key::F2));
    assert!(!keyboard.shortcut_key(KeyCode::F1, true, false));
    for _ in 0..2 {
        assert!(keyboard.shortcut_key(KeyCode::F2, true, false));
        assert!(keyboard.shortcut_key(KeyCode::F2, true, true));
        assert!(keyboard.shortcut_key(KeyCode::F2, false, false));
    }
    let events = keyboard.input.lock().expect("keyboard events");
    assert!(matches!(
        events.as_slice(),
        [DeviceEvent::OpenTools, DeviceEvent::OpenTools]
    ));

    // A native window with interface input sends Contacts; a window without
    // it sends PointerEvents. Both paths use the same shortcut and held state.
    let mut pointer = hosted(Some(Key::MouseLeft));
    assert!(!pointer.shortcut_key(KeyCode::F1, true, false));
    let contact = Contact::Pointer(0);
    for pressed in [true, true, false] {
        let event = if pressed {
            Event::Press {
                contact,
                position: None,
                intent: None,
            }
        } else {
            Event::Release(contact, None)
        };
        assert!(matches!(
            pointer.interface_input(event, Duration::ZERO),
            Ok(KeyResponse::Input)
        ));
    }
    for pressed in [true, true, false] {
        pointer.pointer_event(PointerEvent::Button(0, pressed));
    }
    let events = pointer.input.lock().expect("pointer events");
    assert!(matches!(
        events.as_slice(),
        [DeviceEvent::OpenTools, DeviceEvent::OpenTools]
    ));

    let mut disabled = hosted(None);
    assert!(!disabled.shortcut_key(KeyCode::F1, true, false));
    disabled.pointer_event(PointerEvent::Button(0, true));
    let events = disabled.input.lock().expect("disabled events");
    assert!(matches!(events.as_slice(), [DeviceEvent::Pointer(_)]));
}
