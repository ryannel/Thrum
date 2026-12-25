//! The looks an action map declares: the limits of an `Aim`, the devices that turn each look, and whether each source
//! fills the kind of action it is bound to.
//! A mistake is refused where the map is compiled, by a check that knows each field's real type.

use proc_macro2::{Ident, TokenStream as Tokens};
use quote::{ToTokens, quote, quote_spanned};
use syn::{Field, Token, parse::ParseStream, spanned::Spanned};

/// The pitch limits a field's `#[aim(pitch = low..=high)]` gives, or the default ones.
pub(super) fn limits(map: &Ident, field: &Field, sent: bool) -> syn::Result<Tokens> {
    let mut attributes = field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("aim"));
    let Some(attribute) = attributes.next() else {
        return Ok(quote!(::thrum::__derive::AimLimits::DEFAULT));
    };
    let name = field.ident.as_ref().expect("named field");
    let refuse = |span, problem: &str| {
        syn::Error::new(
            span,
            format!(
                "T0242: {map}::{name} {problem} Write #[aim(pitch = -80.0..=80.0)], in degrees from the lowest to the highest look."
            ),
        )
    };
    if let Some(second) = attributes.next() {
        return Err(refuse(
            second.span(),
            "has two #[aim] attributes. Keep one.",
        ));
    }
    if sent {
        return Err(syn::Error::new(
            attribute.span(),
            format!(
                "T0242: {map}::{name} is #[sent], so no device turns it. Remove #[aim], or replace #[sent] with #[bind(..)]."
            ),
        ));
    }
    let [low, high] = attribute
        .parse_args_with(|input: ParseStream<'_>| {
            let key: Ident = input.parse()?;
            if key != "pitch" {
                return Err(syn::Error::new(key.span(), ""));
            }
            input.parse::<Token![=]>()?;
            let low = degrees(input)?;
            input.parse::<Token![..=]>()?;
            let high = degrees(input)?;
            input.parse::<Option<Token![,]>>()?;
            Ok([low, high])
        })
        .map_err(|error| {
            refuse(
                error.span(),
                "has no pitch range the SDK can read, which takes numbers and no constants.",
            )
        })?;
    if low >= high {
        return Err(refuse(
            attribute.span(),
            &format!("has a pitch range out of order, from {low} to {high}."),
        ));
    }
    if low < -90.0 || high > 90.0 {
        return Err(refuse(
            attribute.span(),
            &format!(
                "has a pitch range past straight up or down, from {low} to {high}. Keep it from -90 to 90."
            ),
        ));
    }
    Ok(quote!(::thrum::__derive::AimLimits::new(#low, #high)))
}

/// The limits a field's `#[zoom(least..=most)]` gives, or the default ones.
pub(super) fn zoom_limits(map: &Ident, field: &Field, sent: bool) -> syn::Result<Tokens> {
    let mut attributes = field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("zoom"));
    let Some(attribute) = attributes.next() else {
        return Ok(quote!(::thrum::__derive::ZoomLimits::DEFAULT));
    };
    let name = field.ident.as_ref().expect("named field");
    let refuse = |span, problem: &str| {
        syn::Error::new(
            span,
            format!(
                "T0242: {map}::{name} {problem} Write #[zoom(0.5..=4.0)], in times as large, from the furthest out to the furthest in."
            ),
        )
    };
    if let Some(second) = attributes.next() {
        return Err(refuse(
            second.span(),
            "has two #[zoom] attributes. Keep one.",
        ));
    }
    if sent {
        return Err(syn::Error::new(
            attribute.span(),
            format!(
                "T0242: {map}::{name} is #[sent], so no device changes it. Remove #[zoom], or replace #[sent] with #[bind(..)]."
            ),
        ));
    }
    let [low, high] = attribute
        .parse_args_with(|input: ParseStream<'_>| {
            let low = degrees(input)?;
            input.parse::<Token![..=]>()?;
            Ok([low, degrees(input)?])
        })
        .map_err(|error| {
            refuse(
                error.span(),
                "has no zoom range the SDK can read, which takes numbers and no constants.",
            )
        })?;
    if low >= high {
        return Err(refuse(
            attribute.span(),
            &format!("has a zoom range out of order, from {low} to {high}."),
        ));
    }
    if low < 1.0 / 256.0 || high > 256.0 {
        return Err(refuse(
            attribute.span(),
            &format!(
                "has a zoom range past what is drawn, from {low} to {high}. Keep it from 1/256 to 256."
            ),
        ));
    }
    Ok(quote!(::thrum::__derive::ZoomLimits::new(#low, #high)))
}

fn degrees(input: ParseStream<'_>) -> syn::Result<f32> {
    let minus = input.parse::<Option<Token![-]>>()?.is_some();
    let value = match input.parse::<syn::Lit>()? {
        syn::Lit::Int(value) => value.base10_parse::<f32>()?,
        syn::Lit::Float(value) => value.base10_parse::<f32>()?,
        other => return Err(syn::Error::new(other.span(), "")),
    };
    Ok(if minus { -value } else { value })
}

/// A device a binding turns a look with, and whether it gives the pitch as well.
fn device(source: &str) -> Option<(&'static str, bool)> {
    Some(match source {
        "Mouse::look()" => ("the mouse", true),
        "Touch::look()" => ("a finger", true),
        "Touch::look_x()" => ("a finger", false),
        "Pad::LEFT_STICK" => ("the left stick", true),
        "Pad::RIGHT_STICK" => ("the right stick", true),
        "Pad::LEFT_STICK_X" | "Pad::LEFT_STICK_Y" => ("the left stick", false),
        "Pad::RIGHT_STICK_X" | "Pad::RIGHT_STICK_Y" => ("the right stick", false),
        source if source.starts_with("Mouse::look") || source == "Pointer::LOOK" => {
            ("the mouse", false)
        }
        _ => return None,
    })
}

/// The checks of a map's looks, as constants of the compiled map.
pub(super) struct Looks<'a> {
    map: &'a Ident,
    bound: Vec<(&'static str, &'a Field)>,
    checks: Vec<Tokens>,
}

impl<'a> Looks<'a> {
    pub(super) fn new(map: &'a Ident) -> Self {
        Self {
            map,
            bound: Vec::new(),
            checks: Vec::new(),
        }
    }

    pub(super) fn field(&mut self, field: &'a Field, bindings: &[&syn::Expr], sources: &[String]) {
        let map = self.map;
        let name = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let turns = |field: &Field| {
            let ty = &field.ty;
            quote!(<#ty as ::thrum::__derive::BoundField>::TURNS)
        };
        let aims = |field: &Field| {
            let ty = &field.ty;
            quote!(<#ty as ::thrum::__derive::BoundField>::AIMS)
        };
        let this_aims = aims(field);
        if field.attrs.iter().any(|attr| attr.path().is_ident("aim")) {
            self.check(
                ty.span(),
                &this_aims,
                &format!(
                    "T0242: {map}::{name} is not an Aim, so it has no pitch to limit. Remove #[aim], or make the field an Aim."
                ),
            );
        }
        if field.attrs.iter().any(|attr| attr.path().is_ident("zoom")) {
            self.check(
                ty.span(),
                &quote!(<#ty as ::thrum::__derive::BoundField>::KIND == 64),
                &format!(
                    "T0242: {map}::{name} is not a Zoom, so it has nothing to limit. Remove #[zoom], or make the field a Zoom."
                ),
            );
        }
        for (binding, source) in bindings.iter().zip(sources) {
            let (kinds, filled) = crate::bindings::fills(source);
            if kinds != 0 {
                self.check(
                    binding.span(),
                    &quote!(#this_aims || <#ty as ::thrum::__derive::BoundField>::KIND & #kinds != 0),
                    &format!(
                        "T0244: {source} fills {filled}, and {map}::{name} is another kind of action, so it would never move. Make the field {filled}, or bind a source of its own kind."
                    ),
                );
            }
            let device = device(source);
            let whole = device.is_some_and(|(_, whole)| whole);
            if !whole {
                self.check(
                    binding.span(),
                    &quote!(!#this_aims),
                    &format!(
                        "T0242: {map}::{name} is an Aim, which `{source}` cannot turn both ways. Bind Mouse::look(), Touch::look(), Pad::RIGHT_STICK or Pad::LEFT_STICK."
                    ),
                );
            } else if source.ends_with("::look()") {
                self.check(
                    binding.span(),
                    &this_aims,
                    &format!(
                        "T0242: {map}::{name} binds `{source}`, which turns an Aim. Make the field an Aim, or bind look_x() for a Heading."
                    ),
                );
            }
            let Some((device, _)) = device else { continue };
            for (used, other) in &self.bound {
                if *used != device {
                    continue;
                }
                let theirs = other.ident.as_ref().expect("named field");
                let (their_turns, their_aims) = (turns(other), aims(other));
                let this_turns = turns(field);
                let who = if theirs == name {
                    format!("{map}::{name} names two looks for one device: {device}.")
                } else {
                    format!("{map}::{theirs} and {map}::{name} both turn with {device}.")
                };
                self.checks.push(assertion(
                    binding.span(),
                    &quote!(!(#this_turns && #their_turns && (#this_aims || #their_aims))),
                    &format!("T0243: {who} Keep one look on each device, or give the second its own action map and context."),
                ));
            }
            self.bound.push((device, field));
        }
    }

    fn check(&mut self, span: proc_macro2::Span, holds: &Tokens, problem: &str) {
        self.checks.push(assertion(span, holds, problem));
    }
}

fn assertion(span: proc_macro2::Span, holds: &Tokens, problem: &str) -> Tokens {
    quote_spanned!(span=> const _: () = ::core::assert!(#holds, #problem);)
}

impl ToTokens for Looks<'_> {
    fn to_tokens(&self, tokens: &mut Tokens) {
        tokens.extend(self.checks.iter().cloned());
    }
}
