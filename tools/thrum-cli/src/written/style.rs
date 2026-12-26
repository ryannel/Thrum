//! A number, a switch or a colour written as the one that stood there was written.

use serde_json::Value;

use super::{Form, Whole, number_of};

const SUFFIXES: [&str; 14] = [
    "f32", "f64", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128",
    "isize",
];

/// Whether a whole number is one that the integer type of this name holds.
fn fits(number: &str, of: &str) -> bool {
    let Ok(number) = number.parse::<i128>() else {
        return false;
    };
    let (least, most) = match of {
        "" | "i128" => return true,
        "i8" => (i8::MIN.into(), i8::MAX.into()),
        "i16" => (i16::MIN.into(), i16::MAX.into()),
        "i32" => (i32::MIN.into(), i32::MAX.into()),
        "i64" | "isize" => (i64::MIN.into(), i64::MAX.into()),
        "u8" => (0, u8::MAX.into()),
        "u16" => (0, u16::MAX.into()),
        "u32" => (0, u32::MAX.into()),
        "u64" | "usize" => (0, u64::MAX.into()),
        "u128" => (0, i128::MAX),
        // What every one of the usual types holds.
        _ => (0, i32::MAX.into()),
    };
    (least..=most).contains(&number)
}

/// `new` in place of `old`: with its suffix, its separators and its decimal point.
fn number(old: &str, new: &str, whole: &Whole) -> Result<String, String> {
    let bare = old.trim_start_matches(['-', ' ']);
    // It is read by hand and not as Rust, whose reader keeps every text that it is given.
    let of_two = bare
        .get(..2)
        .is_some_and(|start| matches!(start, "0x" | "0b" | "0o"));
    let suffix = SUFFIXES
        .into_iter()
        .find(|suffix| !(of_two && suffix.starts_with('f')) && bare.ends_with(suffix))
        .unwrap_or_default();
    let digits = &bare[..bare.len() - suffix.len()];
    // `1.0_f32` keeps the line before its suffix.
    let tail = &bare[digits.trim_end_matches('_').len()..];
    let digits = digits.trim_end_matches('_');
    let float = suffix.starts_with('f') || !of_two && digits.contains(['.', 'e', 'E']);
    let point = new.contains('.');
    let of = match whole {
        _ if float => None,
        // `7u32` says itself what it is.
        _ if !suffix.is_empty() => Some(suffix),
        Whole::Of(of) => Some(of.as_str()),
        Whole::Any => None,
    };
    if let Some(of) = of {
        if point {
            return Err(format!(
                "the source has a whole number there, and {new} is none"
            ));
        }
        if !fits(new, of) {
            let of = if of == "_" { "whole number" } else { of };
            return Err(format!(
                "the source has a {of} there, which may not be {new}"
            ));
        }
    }
    // Without a type of its own, a whole number is an `i32`.
    let long = of.is_none() && !float && !point && !fits(new, "i32");
    let (minus, mut plain) = match new.strip_prefix('-') {
        Some(plain) => ("-", plain.to_owned()),
        None => ("", new.to_owned()),
    };
    if digits.contains('_') {
        plain = grouped(&plain);
    }
    // `2f32` says that it is no whole number without a point.
    if !point && (long || float && digits.contains(['.', 'e', 'E'])) {
        plain.push_str(".0");
    }
    Ok(format!("{minus}{plain}{tail}"))
}

/// `12500` as `12_500`.
fn grouped(plain: &str) -> String {
    let (whole, rest) = plain.split_at(plain.find('.').unwrap_or(plain.len()));
    let mut out = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            out.push('_');
        }
        out.push(digit);
    }
    out + rest
}

/// The light of a channel as the screen's curve has it, from 0 to 1.
fn curved(linear: f64) -> f64 {
    let linear = linear.clamp(0.0, 1.0);
    if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// `0xf0cf9a` with one channel changed, in the case and with the separators it has.
fn hex(old: &str, channel: usize, light: f64) -> Result<String, String> {
    let digits: String = old
        .trim_start_matches("0x")
        .chars()
        .filter(|c| *c != '_')
        .collect();
    let value = u32::from_str_radix(&digits, 16).map_err(|_| "it is no colour that can be read")?;
    let shift = 16 - 8 * u32::try_from(channel).map_err(|_| "it has three channels")?;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "it is from 0 to 255"
    )]
    let byte = (curved(light) * 255.0).round() as u32;
    let value = value & !(0xff << shift) | byte << shift;
    let upper = digits.contains(|c: char| c.is_ascii_uppercase());
    let fresh = if upper {
        format!("{value:06X}")
    } else {
        format!("{value:06x}")
    };
    let mut fresh = fresh.chars();
    let mut out = String::from("0x");
    for old in old[2..].chars() {
        out.extend(if old == '_' { Some('_') } else { fresh.next() });
    }
    out.extend(fresh);
    Ok(out)
}

/// The words for a number of the game. A whole one has all its digits.
fn said(to: &Value) -> Result<String, String> {
    if to.is_i64() || to.is_u64() {
        return Ok(to.to_string());
    }
    to.as_f64()
        .map(number_of)
        .ok_or_else(|| "Keep writes numbers, switches and choices, and this is none".into())
}

/// What the source says instead of `old` for a value to be `to`.
pub(super) fn written(form: &Form, old: &str, to: &Value) -> Result<String, String> {
    let light = || to.as_f64().ok_or_else(|| "it is no number".to_owned());
    match form {
        Form::Number { whole } => number(old, &said(to)?, whole),
        Form::Fresh => number("1", &said(to)?, &Whole::Any),
        Form::Flag => to
            .as_bool()
            .map(|on| on.to_string())
            .ok_or_else(|| "it is no switch".into()),
        Form::Named { path, choices } => {
            let at = to.as_str().and_then(|to| {
                choices
                    .iter()
                    .position(|choice| choice.iter().any(|name| name == to))
            });
            let at = at.or_else(|| to.as_u64().and_then(|at| usize::try_from(at).ok()));
            let choice = at
                .and_then(|at| choices.get(at))
                .ok_or("it is none of the choices")?;
            Ok(format!("{path}::{}", choice[0]))
        }
        Form::Hex { channel } => hex(old, *channel, light()?),
        Form::Curved => {
            let there = (curved(light()?) * 1e4).round() / 1e4;
            number(old, &number_of(there), &Whole::Any)
        }
        Form::Colour {
            channel,
            light: all,
        } => {
            let mut all = *all;
            all[*channel] = light()?;
            let part =
                |value: f64| number("1.0", &number_of((value * 1e4).round() / 1e4), &Whole::Any);
            Ok(format!(
                "Color::rgb({}, {}, {})",
                part(all[0])?,
                part(all[1])?,
                part(all[2])?
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Whole, hex, number, number_of};

    #[test]
    fn a_number_is_written_as_the_one_before_it() {
        for (old, new, written) in [
            ("8.0", 9.5, "9.5"),
            ("8.0", 12.0, "12.0"),
            ("8", 9.0, "9"),
            ("8", 9.5, "9.5"),
            ("-6", 3.0, "3"),
            ("3.25", -0.1, "-0.1"),
            ("1_000", 12_500.0, "12_500"),
            ("2.0_f32", 3.0, "3.0_f32"),
            ("2f32", 3.0, "3f32"),
            ("7u32", 9.0, "9u32"),
            ("8.0", 8.100_000_000_000_001, "8.1"),
            ("5", 20_000_001.0, "20000001"),
        ] {
            let new = number_of(new);
            assert_eq!(
                number(old, &new, &Whole::Any).unwrap(),
                written,
                "{old} to {new}"
            );
        }
    }

    #[test]
    fn a_whole_number_takes_only_what_its_type_holds() {
        let of = |old: &str, new: &str, of: &str| number(old, new, &Whole::Of(of.into())).is_ok();
        assert!(of("8", "-9", "i32") && of("8", "-9", "") && of("8.0", "9.5", "f32"));
        for (old, new, name) in [
            ("8", "9.5", "i32"),
            ("8", "9.5", ""),
            ("8", "-1", "u32"),
            ("8", "300", "u8"),
            // Another place may read it as a `usize`.
            ("8", "-1", "_"),
        ] {
            assert!(!of(old, new, name), "{old} to {new} as {name}");
        }
        let any = |old: &str, new: &str| number(old, new, &Whole::Any);
        assert!(any("7u32", "9.5").is_err() && any("7u8", "300").is_err());
        assert_eq!(any("8", "3000000000").unwrap(), "3000000000.0");
    }

    #[test]
    fn a_hex_colour_keeps_its_other_channels_and_its_separators() {
        assert_eq!(hex("0xf0_cf_9a", 0, 1.0).unwrap(), "0xff_cf_9a");
        assert_eq!(hex("0xF0CF9A", 2, 0.0).unwrap(), "0xF0CF00");
    }
}
