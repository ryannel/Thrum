//! The keys and the mouse's buttons as a window names them, and as a game does.

use thrum_app::KeyCode as K;

use crate::Key;

const KEYS: [(K, Key); 58] = [
    (K::KeyA, Key::A),
    (K::KeyB, Key::B),
    (K::KeyC, Key::C),
    (K::KeyD, Key::D),
    (K::KeyE, Key::E),
    (K::KeyF, Key::F),
    (K::KeyG, Key::G),
    (K::KeyH, Key::H),
    (K::KeyI, Key::I),
    (K::KeyJ, Key::J),
    (K::KeyK, Key::K),
    (K::KeyL, Key::L),
    (K::KeyM, Key::M),
    (K::KeyN, Key::N),
    (K::KeyO, Key::O),
    (K::KeyP, Key::P),
    (K::KeyQ, Key::Q),
    (K::KeyR, Key::R),
    (K::KeyS, Key::S),
    (K::KeyT, Key::T),
    (K::KeyU, Key::U),
    (K::KeyV, Key::V),
    (K::KeyW, Key::W),
    (K::KeyX, Key::X),
    (K::KeyY, Key::Y),
    (K::KeyZ, Key::Z),
    (K::Space, Key::Space),
    (K::Enter, Key::Enter),
    (K::ArrowLeft, Key::Left),
    (K::ArrowRight, Key::Right),
    (K::ArrowUp, Key::Up),
    (K::ArrowDown, Key::Down),
    (K::Escape, Key::Escape),
    (K::Tab, Key::Tab),
    (K::F1, Key::F1),
    (K::F2, Key::F2),
    (K::F3, Key::F3),
    (K::F4, Key::F4),
    (K::F5, Key::F5),
    (K::F6, Key::F6),
    (K::F7, Key::F7),
    (K::F8, Key::F8),
    (K::F9, Key::F9),
    (K::F10, Key::F10),
    (K::F11, Key::F11),
    (K::F12, Key::F12),
    // Either one, as a hand reaches for the nearer.
    (K::ShiftLeft, Key::Shift),
    (K::ShiftRight, Key::Shift),
    (K::Digit1, Key::Digit1),
    (K::Digit2, Key::Digit2),
    (K::Digit3, Key::Digit3),
    (K::Digit4, Key::Digit4),
    (K::Digit5, Key::Digit5),
    (K::Digit6, Key::Digit6),
    (K::Digit7, Key::Digit7),
    (K::Digit8, Key::Digit8),
    (K::Digit9, Key::Digit9),
    (K::Digit0, Key::Digit0),
];

pub(super) fn key(code: K) -> Option<Key> {
    let mut keys = KEYS.iter();
    keys.find(|(known, _)| *known == code).map(|(_, key)| *key)
}

#[cfg(feature = "ui")]
pub(super) fn key_code(key: Key) -> Option<K> {
    let mut keys = KEYS.iter();
    keys.find(|(_, known)| *known == key).map(|(code, _)| *code)
}

pub(super) fn mouse_key(button: usize) -> Option<Key> {
    [Key::MouseLeft, Key::MouseRight, Key::MouseMiddle]
        .get(button)
        .copied()
}
