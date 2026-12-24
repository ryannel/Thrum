//! An enum of plain names is one a player can choose from.

use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr};

/// `Choice` for an enum whose variants all stand alone, or nothing.
pub(super) fn expand(input: &DeriveInput) -> syn::Result<Tokens> {
    let Data::Enum(declared) = &input.data else {
        return Ok(Tokens::new());
    };
    let mut names = Vec::new();
    let mut labels = Vec::new();
    for variant in &declared.variants {
        let mut own = None;
        for attr in &variant.attrs {
            if attr.path().is_ident("label") {
                own = Some(attr.parse_args::<LitStr>()?.value());
            }
        }
        let name = variant.ident.to_string();
        labels.push(own.unwrap_or_else(|| words(&name)));
        names.push(name);
    }
    let plain = declared
        .variants
        .iter()
        .all(|variant| matches!(variant.fields, Fields::Unit));
    if !plain || names.is_empty() || !input.generics.params.is_empty() {
        return Ok(Tokens::new());
    }
    let name = &input.ident;
    let variants: Vec<_> = declared.variants.iter().map(|v| &v.ident).collect();
    let last = variants.last();
    let at = 0..variants.len();
    let index = at.clone();
    Ok(quote! {
        impl ::thrum::Choice for #name {
            const NAMES: &'static [&'static str] = &[#(#names),*];
            const LABELS: &'static [&'static str] = &[#(#labels),*];
            fn index(&self) -> usize {
                match self { #(Self::#variants => #index,)* }
            }
            fn at(index: usize) -> Self {
                match index { #(#at => Self::#variants,)* _ => Self::#last }
            }
        }
    })
}

/// A name in code as a player reads it: `VeryHard` and `very_hard` are both "Very hard".
pub(super) fn words(name: &str) -> String {
    let mut words = String::new();
    let mut before = ' ';
    for letter in name.trim_start_matches("r#").chars() {
        if words.is_empty() {
            words.extend(letter.to_uppercase());
        } else if letter == '_' {
            words.push(' ');
        } else if letter.is_uppercase() && !before.is_uppercase() {
            if before != '_' {
                words.push(' ');
            }
            words.extend(letter.to_lowercase());
        } else {
            words.push(letter);
        }
        before = letter;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn a_name_in_code_reads_as_words() {
        for (name, said) in [
            ("VeryHard", "Very hard"),
            ("field_of_view", "Field of view"),
            ("Easy", "Easy"),
            ("HDR", "HDR"),
            ("speed", "Speed"),
            ("Deuteranopia2", "Deuteranopia2"),
        ] {
            assert_eq!(words(name), said);
        }
    }
}
