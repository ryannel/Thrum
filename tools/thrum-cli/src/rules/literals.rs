//! Arithmetic between written numbers, such as `num(5.0 / 7.0)`, which is the same on every machine.
//!
//! Clippy's lint against float arithmetic refuses it with the rest. The copy of the rules that
//! Clippy reads has one number in its place, so every other finding keeps its line and column.
use std::ops::Range;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::{spanned::Spanned as _, visit::Visit};

/// The source with one number wherever only written numbers are worked out together.
pub(super) fn worked_out(source: &str) -> String {
    let (Ok(file), Ok(tokens)) = (syn::parse_file(source), source.parse::<TokenStream>()) else {
        return source.to_owned();
    };
    let mut constants = Constants(Vec::new());
    constants.visit_file(&file);
    let mut found = Vec::new();
    search(tokens, &mut found);
    let mut text = source.to_owned();
    for range in found {
        let constant = |known: &Range<usize>| known.start <= range.start && range.end <= known.end;
        if constants.0.iter().any(constant) {
            continue;
        }
        let written = &source[range.clone()];
        // The shortest arithmetic there is, `1./2.`, still has room for a number.
        let mut number = "1.0".chars();
        let mut blank = String::with_capacity(written.len());
        for byte in written.bytes() {
            // A line break stays where it is, and the number never spans one.
            blank.push(match (byte, number.as_str().is_empty()) {
                (b'\n', _) => '\n',
                (_, false) => number.next().unwrap_or(' '),
                _ => ' ',
            });
        }
        if number.as_str().is_empty() && !blank.trim().contains('\n') {
            text.replace_range(range, &blank);
        }
    }
    text
}

/// The compiler's text of an error with the lines it quotes as their maker wrote them, which it read
/// in the copy above. `own` gives the source of a file that the compiler names.
pub(super) fn quoted(rendered: &str, own: impl Fn(&str) -> Option<String>) -> String {
    let mut files: Option<(String, String)> = None;
    let mut text = String::with_capacity(rendered.len());
    for line in rendered.split_inclusive('\n') {
        if let Some((_, place)) = line.split_once("--> ").or_else(|| line.split_once("::: ")) {
            let name = place.split(':').next().unwrap_or_default();
            files = own(name).map(|source| (worked_out(&source), source));
        }
        let number = line.trim_start();
        let digits = number.trim_start_matches(|letter: char| letter.is_ascii_digit());
        let number = number[..number.len() - digits.len()].parse::<usize>();
        let lines = files.as_ref().zip(number.ok()).and_then(|(files, number)| {
            let of = |source: &'_ str| {
                source
                    .lines()
                    .nth(number.checked_sub(1)?)
                    .map(str::to_owned)
            };
            Some((of(&files.0)?, of(&files.1)?))
        });
        match lines {
            Some((read, written)) if read != written => {
                text.push_str(&as_written(line, &read, &written));
            }
            _ => text.push_str(line),
        }
    }
    text
}

/// One quoted line, whose source stands after the gutter and the marks of an error over several lines.
fn as_written(line: &str, read: &str, written: &str) -> String {
    // The compiler prints a tab as four spaces.
    let [read, written] = [read, written].map(|source| source.replace('\t', "    "));
    let (line, end) = line
        .strip_suffix('\n')
        .map_or((line, ""), |line| (line, "\n"));
    let before = line
        .strip_suffix(&*read)
        .or_else(|| line.trim_end().strip_suffix(read.trim_end()));
    match before {
        // Nothing is left of a source line whose sum the number above took in.
        Some(before) if before == line.trim_end() => format!("{before} {written}{end}"),
        Some(before) => format!("{before}{written}{end}"),
        // A line too long to quote whole.
        None => format!("{line}{end}"),
    }
}

/// Where a value is worked out while the game compiles. Clippy leaves it alone, and it may be the
/// length of an array.
struct Constants(Vec<Range<usize>>);

impl<'ast> Visit<'ast> for Constants {
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.0.push(item.span().byte_range());
    }

    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.0.push(item.span().byte_range());
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        self.0.push(item.span().byte_range());
    }

    fn visit_expr_const(&mut self, block: &'ast syn::ExprConst) {
        self.0.push(block.span().byte_range());
    }

    fn visit_type_array(&mut self, array: &'ast syn::TypeArray) {
        self.0.push(array.len.span().byte_range());
        syn::visit::visit_type_array(self, array);
    }

    fn visit_expr_repeat(&mut self, array: &'ast syn::ExprRepeat) {
        self.0.push(array.len.span().byte_range());
        self.visit_expr(&array.expr);
    }
}

fn search(tokens: TokenStream, found: &mut Vec<Range<usize>>) {
    let tokens: Vec<_> = tokens.into_iter().collect();
    let mut at = 0;
    while at < tokens.len() {
        // `pair.0.5` names a field of a field, and not a number.
        let field = at > 0 && punct(&tokens[at - 1]) == Some('.');
        let arguments = at > 0 && called(&tokens[at - 1], &tokens[at]);
        if !field
            && !arguments
            && let Some(end) = sum(&tokens, at)
        {
            let last = tokens[end - 1].span().byte_range();
            found.push(tokens[at].span().byte_range().start..last.end);
            at = end;
            continue;
        }
        if let TokenTree::Group(group) = &tokens[at] {
            search(group.stream(), found);
        }
        at += 1;
    }
}

/// Whether a parenthesis holds the arguments of what stands before it, as in `num(0.5) * 2.0`.
fn called(before: &TokenTree, token: &TokenTree) -> bool {
    let holds =
        matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis);
    holds
        && match before {
            TokenTree::Ident(word) => !matches!(
                word.to_string().as_str(),
                "return" | "in" | "if" | "while" | "match" | "else" | "break"
            ),
            TokenTree::Punct(mark) => matches!(mark.as_char(), '>' | '!' | '?'),
            TokenTree::Group(group) => group.delimiter() != Delimiter::Brace,
            TokenTree::Literal(_) => false,
        }
}

fn punct(token: &TokenTree) -> Option<char> {
    match token {
        TokenTree::Punct(mark) => Some(mark.as_char()),
        _ => None,
    }
}

/// The end of the arithmetic that starts here between written numbers alone.
fn sum(tokens: &[TokenTree], start: usize) -> Option<usize> {
    let mut ends = vec![number(tokens, start)?];
    while let Some(&end) = ends.last()
        && let Some(operator) = tokens.get(end)
        && matches!(punct(operator), Some('+' | '-' | '*' | '/'))
    {
        let minus = tokens.get(end + 1).and_then(punct) == Some('-');
        let Some(next) = number(tokens, end + 1 + usize::from(minus)) else {
            break;
        };
        ends.push(next);
    }
    // A call or a cast takes the last number for itself.
    let after = tokens.get(*ends.last()?);
    if after.is_some_and(|token| {
        punct(token) == Some('.') || matches!(token, TokenTree::Ident(word) if word == "as")
    }) {
        ends.pop();
    }
    (ends.len() > 1).then(|| ends.last().copied())?
}

/// The end of one written number, or of a parenthesis that holds nothing else.
fn number(tokens: &[TokenTree], at: usize) -> Option<usize> {
    let written = match tokens.get(at)? {
        TokenTree::Literal(literal) => matches!(
            syn::Lit::new(literal.clone()),
            syn::Lit::Float(float) if matches!(float.suffix(), "" | "f32")
        ),
        TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis => {
            let inside: Vec<_> = group.stream().into_iter().collect();
            sum(&inside, 0) == Some(inside.len())
        }
        _ => false,
    };
    written.then_some(at + 1)
}

#[cfg(test)]
mod tests {
    use super::{quoted, worked_out};

    #[test]
    fn an_error_quotes_the_line_that_was_written() {
        let source =
            "fn hall() {\n    dress(level, -12.1 + 0.2, z * 0.5);\n    lit(2.0 * 3.0);\n}\n";
        let read = worked_out(source);
        let line = read.lines().nth(1).unwrap();
        assert!(line.contains("-1.0       ,"), "{line}");
        let excerpt = |line: &str| {
            format!(
                "error: floating-point arithmetic detected\n --> src/lib.rs:2:30\n  |\n2 | {line}\n  |                              ^^^^^^^\n"
            )
        };
        let own = |name: &str| (name == "src/lib.rs").then(|| source.to_owned());
        let told = quoted(&excerpt(line), own);
        assert_eq!(told, excerpt(source.lines().nth(1).unwrap()));
        assert_eq!(quoted(&excerpt(line), |_| None), excerpt(line));
    }

    #[test]
    fn an_error_over_several_lines_quotes_each_of_them() {
        let source = "fn hall(z: f32) {\n    let sum = 1.0\n        + 2.0 * 0.5\n        + z;\n\tlit(2.0 / 4.0 * z);\n}\n";
        let read = worked_out(source);
        assert_eq!(read.lines().nth(2).map(str::trim), Some(""));
        let own = |_: &str| Some(source.to_owned());
        // Trailing spaces are printed by some versions of the compiler and left out by others.
        for cut in [false, true] {
            let excerpt = |of: &str| {
                let line = |number: usize, marks: &str| {
                    let source = of.lines().nth(number - 1).unwrap().replace('\t', "    ");
                    let line = format!("{number} | {marks}{source}");
                    if cut {
                        line.trim_end().to_owned()
                    } else {
                        line
                    }
                };
                format!(
                    " --> src/lib.rs:2:15\n  |\n{}\n  |  _______________^\n{}\n{}\n  | |___________^\n...\n{}\n",
                    line(2, "  "),
                    line(3, "| "),
                    line(4, "| "),
                    line(5, "  ")
                )
            };
            assert_eq!(quoted(&excerpt(&read), own), excerpt(source));
        }
    }

    #[test]
    fn written_numbers_are_worked_out_in_place_and_nothing_else_is() {
        for (source, read) in [
            ("num(5.0 / 7.0)", "num(1.0      )"),
            ("num(-(5.0 / 7.0) * x)", "num(-(1.0      ) * x)"),
            ("a(2.0*(1.0 - 0.5), y)", "a(1.0            , y)"),
            (
                "num(5.0 / 7.0) * 2.0 - a::<b>(0.5) * 0.5",
                "num(1.0      ) * 2.0 - a::<b>(0.5) * 0.5",
            ),
            ("vec![num(1.0 / -3.0_f32)]", "vec![num(1.0           )]"),
        ] {
            let of = |body: &str| format!("fn f() {{ {body}; }}");
            assert_eq!(worked_out(&of(source)), of(read));
        }
        for kept in [
            "fn f(x: f32) { x * 5.0; 5.0 * x; pair.0.5 * 2.0; }",
            "fn f() { 5.0 / 7.0_f64; 5 / 7; 5.0 / 7.0.max(x); 5.0 / 7.0 as f32; }",
            "const N: [u8; (8.0 / 2.0) as usize] = [0; 4]; fn f() -> [u8; (8.0 / 2.0) as usize] {}",
            "impl A { const N: f32 = 8.0 / 2.0; }",
        ] {
            assert_eq!(worked_out(kept), kept);
        }
        let split = "fn f() { num(5.0\n / 7.0); }";
        assert_eq!(worked_out(split), "fn f() { num(1.0\n      ); }");
    }
}
