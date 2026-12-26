//! A number, a switch or a colour written as the one that stood there was written.

use super::{Form, number_of};

/// `new` in place of `old`: with its suffix, its separators and its decimal point.
pub(super) fn number(old: &str, new: f64, whole_only: bool) -> Result<String, String> {
    if !new.is_finite() {
        return Err("it is no number that a source can say".into());
    }
    let bare = old.trim_start_matches(['-', ' ']);
    let literal =
        syn::parse_str::<syn::Lit>(bare).map_err(|_| "it is no number that can be read")?;
    let (suffix, float) = match &literal {
        syn::Lit::Int(whole) => (whole.suffix(), whole.suffix().starts_with('f')),
        syn::Lit::Float(part) => (part.suffix(), true),
        _ => return Err("the source has no number there".into()),
    };
    let digits = &bare[..bare.len() - suffix.len()];
    // `1.0_f32` keeps the line before its suffix.
    let tail = &bare[digits.trim_end_matches('_').len()..];
    let digits = digits.trim_end_matches('_');
    // Every number of a game fits an f32, and its shortest words are what somebody would write.
    let short = number_of(new);
    let whole = !short.contains('.');
    if !float && !whole && whole_only {
        return Err(format!(
            "the source has whole numbers there, and {short} is none"
        ));
    }
    let (minus, mut plain) = match short.strip_prefix('-') {
        Some(plain) => ("-", plain.to_owned()),
        None => ("", short),
    };
    if digits.contains('_') {
        plain = grouped(&plain);
    }
    // `2f32` says that it is no whole number without a point.
    if float && whole && digits.contains(['.', 'e', 'E']) {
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

/// What the source says instead of `old` for a value to be `to`.
pub(super) fn written(form: &Form, old: &str, to: &serde_json::Value) -> Result<String, String> {
    let light = || to.as_f64().ok_or_else(|| "it is no number".to_owned());
    match form {
        Form::Number { whole_only } => number(old, light()?, *whole_only),
        Form::Fresh => number("1", light()?, false),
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
            number(old, there, false)
        }
        Form::Colour {
            channel,
            light: all,
        } => {
            let mut all = *all;
            all[*channel] = light()?;
            let part = |value: f64| number("1.0", (value * 1e4).round() / 1e4, false);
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
    use super::{hex, number};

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
        ] {
            assert_eq!(number(old, new, false).unwrap(), written, "{old} to {new}");
        }
        assert!(number("8", 9.5, true).is_err());
    }

    #[test]
    fn a_hex_colour_keeps_its_other_channels_and_its_separators() {
        assert_eq!(hex("0xf0_cf_9a", 0, 1.0).unwrap(), "0xff_cf_9a");
        assert_eq!(hex("0xF0CF9A", 2, 0.0).unwrap(), "0xF0CF00");
    }
}
