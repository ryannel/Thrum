//! The input sources `#[bind(..)]` can name. The screen matches a binding by its spelling, so a source it
//! does not know would compile and never fire. This refuses it where it is written.

use quote::quote;
use syn::{Expr, spanned::Spanned};

/// Each family's sources, as a binding spells them. A test in the SDK holds the keys and pad controls to its own.
pub(crate) const SOURCES: &[(&str, &[&str])] = &[
    (
        "Key",
        &[
            "A",
            "B",
            "C",
            "D",
            "E",
            "F",
            "G",
            "H",
            "I",
            "J",
            "K",
            "L",
            "M",
            "N",
            "O",
            "P",
            "Q",
            "R",
            "S",
            "T",
            "U",
            "V",
            "W",
            "X",
            "Y",
            "Z",
            "Left",
            "Right",
            "Up",
            "Down",
            "Escape",
            "Space",
            "Enter",
            "Tab",
            "MouseLeft",
            "MouseRight",
            "MouseMiddle",
            "WheelUp",
            "WheelDown",
            "F1",
            "F2",
            "F3",
            "F4",
            "F5",
            "F6",
            "F7",
            "F8",
            "F9",
            "F10",
            "F11",
            "F12",
            "Shift",
            "Digit1",
            "Digit2",
            "Digit3",
            "Digit4",
            "Digit5",
            "Digit6",
            "Digit7",
            "Digit8",
            "Digit9",
            "Digit0",
        ],
    ),
    (
        "Keys",
        &["WASD", "ARROWS", "A_D", "LEFT_RIGHT", "W_S", "UP_DOWN"],
    ),
    (
        "Mouse",
        &[
            "LEFT",
            "RIGHT",
            "MIDDLE",
            "WHEEL_UP",
            "WHEEL_DOWN",
            "look_x()",
            "look()",
            "wheel()",
        ],
    ),
    (
        "Pad",
        &[
            "SOUTH",
            "EAST",
            "WEST",
            "NORTH",
            "LEFT_SHOULDER",
            "RIGHT_SHOULDER",
            "LEFT_TRIGGER",
            "RIGHT_TRIGGER",
            "START",
            "SELECT",
            "DPAD_UP",
            "DPAD_DOWN",
            "DPAD_LEFT",
            "DPAD_RIGHT",
            "LEFT_STICK",
            "RIGHT_STICK",
            "DPAD",
            "LEFT_STICK_X",
            "LEFT_STICK_Y",
            "RIGHT_STICK_X",
            "RIGHT_STICK_Y",
            "DPAD_X",
            "DPAD_Y",
        ],
    ),
    (
        "Touch",
        &[
            "stick()",
            "stick_x()",
            "drag_x()",
            "look_x()",
            "look()",
            "tap()",
            "pinch()",
            "button(\"Label\")",
        ],
    ),
    ("Pointer", &["LOOK"]),
];

/// Other names people know a source by, so the error can name the SDK's.
const ALSO_CALLED: &[(&str, &str, &str)] = &[
    ("return", "Key", "Enter"),
    ("esc", "Key", "Escape"),
    ("spacebar", "Key", "Space"),
    ("arrowleft", "Key", "Left"),
    ("arrowright", "Key", "Right"),
    ("arrowup", "Key", "Up"),
    ("arrowdown", "Key", "Down"),
];

/// The names a pad's face buttons, shoulders and triggers have on their own makers' pads.
const PAD_ALSO_CALLED: &[(&[&str], &str)] = &[
    (&["a", "cross"], "SOUTH"),
    (&["b", "circle"], "EAST"),
    (&["x", "square"], "WEST"),
    (&["y", "triangle"], "NORTH"),
    (&["lb", "l1"], "LEFT_SHOULDER"),
    (&["rb", "r1"], "RIGHT_SHOULDER"),
    (&["lt", "l2"], "LEFT_TRIGGER"),
    (&["rt", "r2"], "RIGHT_TRIGGER"),
];

/// The source as the screen spells it, without the path its family was named through. A source the screen would
/// not recognise is refused, naming the nearest one it would.
pub(crate) fn spelled(binding: &Expr) -> syn::Result<String> {
    let Some((family, name)) = source(binding) else {
        return Err(refuse(
            binding,
            "Name a source such as Key::Space or Pad::SOUTH.",
        ));
    };
    let known = SOURCES
        .iter()
        .find(|(head, _)| *head == family)
        .map(|(_, names)| *names);
    if known.is_some_and(|names| names.contains(&name.as_str())) {
        let arguments = match binding {
            Expr::Call(call) => {
                let arguments = &call.args;
                format!("({})", quote!(#arguments))
            }
            _ => String::new(),
        };
        let name = name.split('(').next().unwrap_or_default();
        return Ok(format!("{family}::{name}{arguments}"));
    }
    let remedy = match (nearest(&family, &name), known) {
        (Some((family, name)), _) => format!("Did you mean {family}::{name}?"),
        (None, Some(names)) => format!("{family} has {}.", names.join(", ")),
        (None, None) => "A source starts with Key, Keys, Mouse, Pad or Touch.".to_owned(),
    };
    Err(refuse(binding, &remedy))
}

/// The kinds of action a source fills, in the bits of `thrum::__derive::BoundField::KIND`, and their names. A source
/// that only an `Aim` takes has none: the map's looks answer for it.
pub(crate) fn fills(source: &str) -> (u8, &'static str) {
    const BUTTON: u8 = 1;
    const AXIS: u8 = 2;
    const STICK: u8 = 4;
    const HEADING: u8 = 8;
    const PULL: u8 = 32;
    const ZOOM: u8 = 64;
    let (family, name) = source.split_once("::").unwrap_or_default();
    match (family, name) {
        ("Mouse" | "Touch", "look()") => (0, "an Aim"),
        ("Mouse", "wheel()") | ("Touch", "pinch()") => (ZOOM, "a Zoom"),
        ("Mouse" | "Touch", "look_x()") | ("Pointer", _) => (HEADING, "a Heading"),
        ("Keys", "WASD" | "ARROWS") | ("Pad", "DPAD") | ("Touch", "stick()") => (STICK, "a Stick"),
        ("Pad", "LEFT_STICK" | "RIGHT_STICK") => (STICK, "a Stick or an Aim"),
        ("Keys", _) | ("Pad", "DPAD_X" | "DPAD_Y") => (AXIS | ZOOM, "an Axis or a Zoom"),
        ("Touch", "stick_x()" | "drag_x()") => (AXIS, "an Axis"),
        ("Pad", "LEFT_TRIGGER" | "RIGHT_TRIGGER") => {
            (AXIS | BUTTON | PULL, "an Axis, a Pull or a Button")
        }
        ("Pad", name) if name.ends_with("_X") || name.ends_with("_Y") => {
            (AXIS | HEADING | ZOOM, "an Axis, a Heading or a Zoom")
        }
        _ => (BUTTON | PULL, "a Button or a Pull"),
    }
}

fn refuse(binding: &Expr, remedy: &str) -> syn::Error {
    let written = quote!(#binding).to_string().replace(' ', "");
    syn::Error::new(
        binding.span(),
        format!(
            "T0244: {written} is not an input source, so this action would never fire. {remedy}"
        ),
    )
}

/// The family and name a binding spells, whatever path its family is written through.
fn source(binding: &Expr) -> Option<(String, String)> {
    let (path, call) = match binding {
        Expr::Path(path) => (path, None),
        Expr::Call(call) => match &*call.func {
            Expr::Path(path) => (path, Some(&call.args)),
            _ => return None,
        },
        _ => return None,
    };
    let mut segments = path
        .path
        .segments
        .iter()
        .rev()
        .map(|part| part.ident.to_string());
    let mut name = segments.next()?;
    let family = segments.next()?;
    if let Some(arguments) = call {
        let label = arguments.len() == 1
            && matches!(&arguments[0], Expr::Lit(value) if matches!(value.lit, syn::Lit::Str(_)));
        name.push_str(if arguments.is_empty() {
            "()"
        } else if label {
            "(\"Label\")"
        } else {
            "(..)"
        });
    }
    Some((family, name))
}

fn nearest(family: &str, name: &str) -> Option<(&'static str, &'static str)> {
    let plain = |name: &str| -> String {
        let name = name.split_once('(').map_or(name, |(name, _)| name);
        name.replace('_', "").to_lowercase()
    };
    let wanted = plain(name);
    if family == "Pad"
        && let Some(&(_, name)) = PAD_ALSO_CALLED
            .iter()
            .find(|(others, _)| others.contains(&wanted.as_str()))
    {
        return Some(("Pad", name));
    }
    if let Some(&(_, family, name)) = ALSO_CALLED.iter().find(|(other, ..)| *other == wanted) {
        return Some((family, name));
    }
    // One slip in a name of the family written is nearer than the same name in another.
    let (off, family, name) = SOURCES
        .iter()
        .flat_map(|(head, names)| names.iter().map(move |name| (*head, *name)))
        .map(|(head, name)| (distance(&wanted, &plain(name)), head, name))
        .min_by_key(|(off, head, _)| 2 * off + 3 * usize::from(*head != family))?;
    let slips = if wanted.len() == 1 {
        0
    } else {
        (wanted.len() / 3).max(1)
    };
    (off <= slips).then_some((family, name))
}

/// How many single-letter slips part two names: a letter added, lost or changed, or two swapped.
fn distance(left: &str, right: &str) -> usize {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let mut rows = vec![(0..=right.len()).collect::<Vec<_>>()];
    for (at, &letter) in left.iter().enumerate() {
        let mut row = vec![at + 1];
        for (other, &against) in right.iter().enumerate() {
            let above = &rows[at];
            let mut least = (above[other] + usize::from(letter != against))
                .min(above[other + 1] + 1)
                .min(row[other] + 1);
            if at > 0 && other > 0 && letter == right[other - 1] && left[at - 1] == against {
                least = least.min(rows[at - 1][other - 1] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[left.len()][right.len()]
}

#[cfg(test)]
mod tests {
    use super::spelled;

    /// The spelling, or the error.
    fn error(binding: &str) -> String {
        let binding = syn::parse_str(binding).unwrap();
        spelled(&binding).unwrap_or_else(|error| error.to_string())
    }

    #[test]
    fn a_misspelt_source_names_the_one_meant() {
        for (written, meant) in [
            ("Key::Spcae", "Key::Space?"),
            ("Key::space", "Key::Space?"),
            ("Key::Spacebar", "Key::Space?"),
            ("Key::ArrowLeft", "Key::Left?"),
            ("Keys::SPACE", "Key::Space?"),
            ("Keys::AD", "Keys::A_D?"),
            ("Keys::WSAD", "Keys::WASD?"),
            ("Pad::SUOTH", "Pad::SOUTH?"),
            ("Pad::A", "Pad::SOUTH?"),
            ("Pad::R2", "Pad::RIGHT_TRIGGER?"),
            ("Mouse::Left", "Mouse::LEFT?"),
            ("Mouse::lok()", "Mouse::look()?"),
            ("Mouse::wheel", "Mouse::wheel()?"),
            ("Touch::pich()", "Touch::pinch()?"),
            ("Touch::stik()", "Touch::stick()?"),
            ("Touch::stick", "Touch::stick()?"),
            ("Touch::button(JUMP)", "Touch::button(\"Label\")?"),
        ] {
            let error = error(written);
            assert!(error.starts_with("T0244"), "{error}");
            assert!(error.contains(meant), "{written}: {error}");
        }
        assert!(error("Key::Hyper").contains("Key has A, B"));
        assert!(error("Gamepad::Bumper").contains("starts with Key"));
        assert!(error("5").contains("such as Key::Space"));
    }

    #[test]
    fn a_source_is_spelled_as_the_screen_reads_it() {
        for (written, read) in [
            ("Key::Space", "Key::Space"),
            ("crate::Key::F", "Key::F"),
            ("::thrum::Pad::DPAD_X", "Pad::DPAD_X"),
            ("Mouse::look_x()", "Mouse::look_x()"),
            ("Touch::button(\"Jump\")", "Touch::button(\"Jump\")"),
        ] {
            assert_eq!(error(written), read);
        }
    }
}
