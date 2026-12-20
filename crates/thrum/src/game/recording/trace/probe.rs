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

pub(super) fn select<'a>(
    probe: &'a [Raw],
    recorded: &'a [super::Observation],
    mut held: u16,
) -> Option<&'a Raw> {
    if let Raw::Pad { buttons, .. } = &probe[0] {
        for event in recorded {
            if let Some(reading) = event.event.pad_reading() {
                let next = reading.conditioned().buttons;
                if next & !held & buttons != 0 {
                    return Some(&probe[0]);
                }
                held = next;
            }
        }
        None
    } else {
        recorded
            .iter()
            .find(|o| matches(&probe[0], &o.event))
            .map(|o| &o.event)
    }
}

pub(super) fn pad_mask(raw: &Raw) -> Option<u16> {
    if let Raw::Pad { buttons, .. } = raw {
        Some(*buttons)
    } else {
        None
    }
}

pub(super) fn with_held(raw: &Raw, previous: crate::__derive::PadReading) -> Option<Raw> {
    let sample = raw.pad_reading()?;
    let mut axes = previous.axes;
    for (axis, value) in axes.iter_mut().zip(sample.axes) {
        if value > 0.0 {
            *axis = value;
        }
    }
    Some(Raw::Pad {
        connected: true,
        buttons: sample.buttons | previous.buttons,
        axes,
    })
}

fn matches(probe: &Raw, recorded: &Raw) -> bool {
    match (probe, recorded) {
        (Raw::Down(Contact::Touch(_), a), Raw::Down(Contact::Touch(_), b)) => {
            a.map(f64::to_bits) == b.map(f64::to_bits)
        }
        (Raw::Pad { .. }, Raw::Pad { .. }) => true,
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
            let mut axes = [0.0; 6];
            if let Some(i) = pad.axis() {
                axes[i] = 1.0;
            }
            Ok(vec![Raw::Pad {
                connected: true,
                buttons: 1 << pad.button().ok_or_else(bad)?,
                axes,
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

// An alternative contact replaces only what the displaced frames queued.
// Keep direct TestGame commands, edits and earlier screen input. Solo input
// admission appends the first fresh outbox message after direct commands.
pub(super) fn replace_outputs(
    game: &mut super::TestGame,
    input: &mut super::TickInputs,
    events: &[super::Observation],
) -> Result<usize> {
    let mut queued = game
        .screen
        .outbox
        .get_mut()
        .front()
        .filter(|message| input.commands.last() == Some(*message))
        .map(|message| message.player.seat());
    for event in events.iter().rev() {
        let Raw::Queued {
            command,
            replies,
            scene,
            pause,
            hold,
        } = &event.event
        else {
            continue;
        };
        if *scene {
            input.scene = None;
        }
        for ask in [
            pause.map(crate::runtime::PauseAsk::Switch),
            hold.map(crate::runtime::PauseAsk::Hold),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(at) = input.pause.iter().rposition(|request| request.ask == ask) {
                input.pause.remove(at);
            }
        }
        queued = queued.or(*command);
        // Ranges describe the positions at emission, so erase them from
        // the end first. A recording can come from an untrusted file.
        if !replies.is_empty() {
            if replies.end > input.replies.len() {
                return Err(super::incompatible());
            }
            input.replies.drain(replies.clone());
        }
    }
    if let Some(seat) = queued
        && input
            .frames
            .get(seat)
            .ok_or_else(super::incompatible)?
            .fresh()
        && input
            .commands
            .last()
            .is_some_and(|message| message.player.seat() == seat)
    {
        input.commands.pop();
    }
    Ok(game.screen.replies.get_mut().len())
}
