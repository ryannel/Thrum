//! Lines of a game that print, which nobody sees when it runs in a page.

use std::collections::BTreeMap;

use syn::{Attribute, Macro, spanned::Spanned as _, visit::Visit};

use super::{Cargo, layers};
use crate::Result;

const PRINTS: [&str; 5] = ["println", "print", "eprintln", "eprint", "dbg"];

/// The most lines that a note names.
const NAMED: usize = 3;

/// Which of a game's lines print, if one does.
pub(crate) fn note(cargo: &Cargo<'_>) -> Result<Option<String>> {
    Ok(told(&layers::own_sources(cargo)?))
}

fn told(files: &BTreeMap<String, String>) -> Option<String> {
    let mut found = Vec::new();
    for (path, text) in files {
        if let Ok(file) = syn::parse_file(text) {
            let mut prints = Prints { path, found };
            prints.visit_file(&file);
            found = prints.found;
        }
    }
    let first = found.first()?;
    let more = match found.len() {
        1 => String::new(),
        lines => format!(
            " So do {}{}.",
            found[1..lines.min(NAMED)].join(", "),
            if lines > NAMED { " and others" } else { "" }
        ),
    };
    Some(format!(
        "{first} prints, and a page shows that nowhere.{more} Say it with `log!`, which every place shows."
    ))
}

struct Prints<'a> {
    path: &'a str,
    found: Vec<String>,
}

/// Whether this is left out of the game, as a test is.
fn tests(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("test")
            || attribute.path().is_ident("cfg")
                && attribute
                    .parse_args::<syn::Path>()
                    .is_ok_and(|only| only.is_ident("test"))
    })
}

impl<'ast> Visit<'ast> for Prints<'_> {
    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        if !tests(&item.attrs) {
            syn::visit::visit_item_mod(self, item);
        }
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        if !tests(&item.attrs) {
            syn::visit::visit_item_fn(self, item);
        }
    }

    fn visit_macro(&mut self, call: &'ast Macro) {
        let name = call.path.segments.last();
        if name.is_some_and(|name| PRINTS.iter().any(|prints| name.ident == prints)) {
            let line = call.path.span().start().line;
            self.found.push(format!("{}:{line}", self.path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_prints_is_named_and_a_test_may_print() {
        let read = |text: &str| told(&BTreeMap::from([("src/rules.rs".into(), text.into())]));
        assert_eq!(read("fn walk() { log!(\"here\"); }"), None);
        assert_eq!(read("#[cfg(test)] mod tests { fn a() { dbg!(1); } }"), None);
        assert_eq!(read("#[test] fn a() { println!(); }"), None);
        let one = read("fn walk() {\n    dbg!(1);\n}").unwrap();
        assert!(
            one.starts_with("src/rules.rs:2 prints, and a page shows that nowhere. Say it"),
            "{one}"
        );
        let four =
            read("fn a() { dbg!(1);\nprint!(\"\");\nprintln!();\nstd::eprintln!(); }").unwrap();
        assert!(
            four.contains(" So do src/rules.rs:2, src/rules.rs:3 and others."),
            "{four}"
        );
    }
}
