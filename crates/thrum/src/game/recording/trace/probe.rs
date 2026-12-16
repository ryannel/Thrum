use super::{Error, Raw, Result};
use crate::{Key, Pad, game::screen_events::Contact};

pub(super) fn bad() -> Error {
    Error::refused(
        "T0903",
        "trace input",
        "invalid event or viewport",
        "Use key:Space, pad:South, click:420,260 or touch:180,640 inside the viewport.",
    )
}

pub(super) fn matches(probe: &Raw, recorded: &Raw) -> bool {
    match (probe, recorded) {
        (Raw::Down(Contact::Touch(_), a), Raw::Down(Contact::Touch(_), b)) => {
            a.map(f64::to_bits) == b.map(f64::to_bits)
        }
        (Raw::Pad { buttons: a, .. }, Raw::Pad { buttons: b, .. }) => a & b != 0,
        _ => probe == recorded,
    }
}

pub(super) fn parse(text: &str, extent: [u32; 2]) -> Result<Vec<Raw>> {
    let (kind, value) = text.split_once(':').ok_or_else(bad)?;
    match kind {
        "key" => Ok(vec![Raw::Key(
            format!("{:?}", Key::named(value).ok_or_else(bad)?),
            true,
        )]),
        "pad" => {
            let pad = Pad::named(&value.to_ascii_uppercase()).ok_or_else(bad)?;
            Ok(vec![Raw::Pad {
                connected: true,
                buttons: 1 << pad.button().ok_or_else(bad)?,
                axes: [0.0; 6],
            }])
        }
        "click" | "touch" => {
            let (x, y) = value.split_once(',').ok_or_else(bad)?;
            let p = [x, y].map(|s| s.parse::<f64>().unwrap_or(f64::NAN));
            if p.iter()
                .zip(extent)
                .any(|(&n, max)| !(0.0..f64::from(max)).contains(&n))
            {
                return Err(bad());
            }
            let contact = if kind == "click" {
                Contact::Pointer(0)
            } else {
                Contact::Touch(u64::MAX)
            };
            Ok(vec![Raw::Down(contact, p), Raw::Up(contact, Some(p))])
        }
        _ => Err(bad()),
    }
}

/// Once a contact is selected at press time, follow that contact through the
/// remaining events even if it is released over a different control.
pub(super) fn same_contact(first: &Raw, next: &Raw) -> bool {
    match (first, next) {
        (
            Raw::Down(contact, _),
            Raw::Down(id, _) | Raw::Move(id, _) | Raw::Up(id, _) | Raw::Cancel(id),
        ) => contact == id,
        (Raw::Key(a, _), Raw::Key(b, _)) => a == b,
        _ => matches(first, next),
    }
}
