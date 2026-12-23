//! The game's simulated tick rate, read from its source. The dev link doesn't report it.

use std::{fs, path::Path};

use syn::visit::Visit;

use crate::{Result, catalog};

/// The SDK's rate for a game that sets none.
const DEFAULT: u32 = 60;

#[derive(Default)]
struct Rates {
    literal: Vec<u32>,
    unread: bool,
}

impl<'ast> Visit<'ast> for Rates {
    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if call.method == "tick_rate" {
            let literal = match call.args.first() {
                Some(syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Int(rate),
                    ..
                })) => rate.base10_parse().ok(),
                _ => None,
            };
            match literal {
                Some(rate) if !self.literal.contains(&rate) => self.literal.push(rate),
                Some(_) => {}
                None => self.unread = true,
            }
        }
        syn::visit::visit_expr_method_call(self, call);
    }
}

/// Ticks per simulated second of the game in `directory`.
pub(crate) fn of_game(directory: &Path) -> Result<u32> {
    let mut rates = Rates::default();
    for path in catalog::files(&directory.join("src"))? {
        if path.extension().is_some_and(|kind| kind == "rs")
            && let Ok(file) = syn::parse_file(&fs::read_to_string(&path)?)
        {
            rates.visit_file(&file);
        }
    }
    match (rates.literal.as_slice(), rates.unread) {
        ([], false) => Ok(DEFAULT),
        ([one], false) => Ok(*one),
        _ => Err("the game's source doesn't settle its tick rate. Give it as tick_hz".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_comes_from_the_one_literal_and_is_never_guessed_between_two() {
        let folder = std::env::temp_dir().join(format!("thrum-tick-rate-{}", std::process::id()));
        fs::create_dir_all(folder.join("src")).expect("create game");
        let with = |body: &str| {
            fs::write(folder.join("src/lib.rs"), format!("fn game() {{ {body} }}"))
                .expect("write source");
            of_game(&folder).ok()
        };
        assert_eq!(with("Game::new(\"A\")"), Some(60));
        assert_eq!(with("Game::new(\"A\").tick_rate(30).add(x)"), Some(30));
        assert_eq!(with("Game::new(\"A\").tick_rate(RATE)"), None);
        assert_eq!(with("a().tick_rate(30); b().tick_rate(20)"), None);
        fs::remove_dir_all(&folder).expect("remove game");
    }
}
