//! Where the maker's own source says a value that somebody tuned, and how to write another there.
//!
//! The source is read as Rust, so that what is written lands on that one number, whatever the line
//! looks like, and nothing else in the file moves. A value that no single number of the source gives
//! is refused with the place where it comes from.

mod names;
mod style;
#[cfg(test)]
mod tests;
mod value;

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use serde_json::Value;
use syn::{Attribute, Expr, Fields, Meta, Token, spanned::Spanned as _, visit::Visit};

use crate::{Result, catalog, fs};

/// A game's own Rust files.
pub(crate) struct Sources {
    root: PathBuf,
    files: Vec<File>,
    /// How often each name is read in all of them. It is counted once, since a list of changes is asked
    /// for several times a second.
    names: names::Names,
    /// A file that is no Rust just now, such as one in the middle of an edit.
    pub(crate) broken: Option<PathBuf>,
}

struct File {
    /// Relative to the game.
    path: PathBuf,
    text: String,
    rust: syn::File,
}

/// The mark that some editors put before a text, and the text, which is all that a place in it counts.
fn marked(text: &str) -> (&str, &str) {
    text.split_at(if text.starts_with('\u{feff}') { 3 } else { 0 })
}

/// The place in a source that says a value.
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    /// The file, relative to the game.
    pub(crate) file: PathBuf,
    pub(crate) line: usize,
    range: Range<usize>,
    /// What is written there. Nothing, where the value is the usual one and nobody wrote it.
    pub(crate) says: String,
    form: Form,
    /// What a call needs round it that is not written yet.
    around: [String; 2],
    /// What else changes with it, or why it may not be what somebody means.
    pub(crate) also: Option<String>,
}

#[derive(Clone, Debug)]
enum Form {
    Number {
        whole: Whole,
    },
    /// One that a new call is given, whole or not.
    Fresh,
    Flag,
    /// A variant of an enum, by its name and the words that a player reads.
    Named {
        path: String,
        choices: Vec<[String; 2]>,
    },
    /// One channel of `0xf0cf9a`.
    Hex {
        channel: usize,
    },
    /// One channel as a screen has it, such as those of `Color::srgb`.
    Curved,
    /// A colour that has a name, which another one takes the place of.
    Colour {
        channel: usize,
        light: [f64; 3],
    },
}

/// What may stand where a number is written without a point.
#[derive(Clone, Debug, PartialEq)]
enum Whole {
    /// Any number, because the call that takes it converts it.
    Any,
    /// A whole one that this type holds.
    Of(String),
}

impl Whole {
    /// One of the type that the game holds it in, so whatever the game took fits.
    const ITS_OWN: Self = Self::Of(String::new());

    /// One of a type that the source does not name there.
    fn unknown() -> Self {
        Self::Of("_".into())
    }
}

/// What is known of the entity whose component was changed.
#[derive(Clone, Debug, Default)]
pub(crate) struct Thing {
    /// The line that made it.
    pub(crate) made: Option<(String, usize)>,
    /// How many things that line made.
    pub(crate) of_line: u64,
    pub(crate) prefab: Option<String>,
    pub(crate) of_prefab: u64,
}

impl Spot {
    /// `src/rules.rs:33`.
    pub(crate) fn at(&self) -> String {
        format!("{}:{}", self.file.display(), self.line)
    }

    /// What it says for the value to be `to`.
    pub(crate) fn write(&self, to: &Value) -> std::result::Result<String, String> {
        let old = if self.says.is_empty() {
            "1.0"
        } else {
            &self.says
        };
        let new = style::written(&self.form, old, to)?;
        Ok(format!("{}{new}{}", self.around[0], self.around[1]))
    }
}

/// Whether two numbers are one: a game's fixed-point number is not quite what was written.
pub(crate) fn near(one: f64, other: f64) -> bool {
    (one - other).abs() <= 1e-4 + 1e-6 * one.abs()
}

/// The shortest words for a number, as a person would write it.
fn number_of(value: f64) -> String {
    if value.fract() == 0.0 && value != 0.0 {
        return format!("{value:.0}");
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a game's numbers fit an f32"
    )]
    let short = value as f32;
    if short == 0.0 {
        "0".into()
    } else {
        short.to_string()
    }
}

impl Sources {
    pub(crate) fn read(game: &Path) -> Result<Self> {
        let (mut files, mut broken) = (Vec::new(), None);
        let mut names = names::Names::default();
        for path in catalog::files(&game.join("src"))? {
            if path.extension().is_none_or(|kind| kind != "rs") || path.ends_with("src/art.rs") {
                continue;
            }
            let text = marked(&fs::read_to_string(&path)?).1.to_owned();
            let path = path.strip_prefix(game).unwrap_or(&path).to_owned();
            match syn::parse_file(&text) {
                Ok(rust) => {
                    names.visit_file(&rust);
                    files.push(File { path, text, rust });
                }
                Err(_) => broken = Some(path),
            }
        }
        Ok(Self {
            root: game.to_owned(),
            files,
            names,
            broken,
        })
    }

    /// The text of every file, by its name.
    pub(crate) fn texts(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.files.iter().map(|file| (&*file.path, &*file.text))
    }

    /// The place of a setting's default, by the key that the tools have for it.
    pub(crate) fn setting(&self, key: &str, control: &Value) -> std::result::Result<Spot, String> {
        let (group, field) = key.split_once('.').ok_or("it has no field")?;
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let mut structs = Structs(Vec::new());
            structs.visit_file(&file.rust);
            let of_group = |item: &&&syn::ItemStruct| {
                item.ident.to_string().to_ascii_lowercase() == group
                    && derives(&item.attrs, "Settings")
            };
            found.extend(structs.0.iter().filter(of_group).map(|item| (at, *item)));
        }
        let [(at, item)] = found[..] else {
            return Err(match found.len() {
                0 => format!("no struct in src that derives Settings gives {group}"),
                many => format!("{many} structs in src give {group}, so it may be any of them"),
            });
        };
        let Fields::Named(fields) = &item.fields else {
            return Err(format!("{} has no named fields", item.ident));
        };
        let field = fields
            .named
            .iter()
            .find(|one| one.ident.as_ref().is_some_and(|name| name == field));
        let field = field.ok_or_else(|| format!("{} has no field {key}", item.ident))?;
        let kinds = ["slider", "toggle", "choice"];
        let attr = field
            .attrs
            .iter()
            .find(|attr| kinds.iter().any(|kind| attr.path().is_ident(kind)));
        let attr = attr.ok_or_else(|| format!("{key} is shown and not set"))?;
        let form = if attr.path().is_ident("slider") {
            Form::Number { whole: Whole::Any }
        } else if attr.path().is_ident("toggle") {
            Form::Flag
        } else {
            self.choices(&field.ty, control)?
        };
        let Some(default) = default_of(attr)? else {
            return Ok(self.unsaid(at, attr, form));
        };
        if !attr.path().is_ident("slider") {
            return Ok(self.spot(at, &default, form));
        }
        self.scalar(&value::Within::file(at), &default)
    }

    /// Where a `default = ..` goes in an attribute that has none.
    fn unsaid(&self, file: usize, attr: &Attribute, form: Form) -> Spot {
        let (place, around) = match &attr.meta {
            Meta::List(list) => {
                let open = list.delimiter.span().open().byte_range().end;
                (open, ["default = ".into(), ", ".into()])
            }
            other => (
                other.span().byte_range().end,
                ["(default = ".into(), ")".into()],
            ),
        };
        Spot {
            around,
            range: place..place,
            says: String::new(),
            ..self.at(file, attr.span(), form)
        }
    }

    fn at(&self, file: usize, span: proc_macro2::Span, form: Form) -> Spot {
        let range = span.byte_range();
        Spot {
            file: self.files[file].path.clone(),
            line: span.start().line,
            says: self.files[file].text[range.clone()].to_owned(),
            range,
            form,
            around: Default::default(),
            also: None,
        }
    }

    fn spot(&self, file: usize, said: &Expr, form: Form) -> Spot {
        self.at(file, said.span(), form)
    }

    /// The variants of the enum that a `#[choice]` holds, in their order, with what the page shows.
    fn choices(&self, of: &syn::Type, control: &Value) -> std::result::Result<Form, String> {
        let syn::Type::Path(path) = of else {
            return Err("its type is no enum of the game".into());
        };
        let name = &path
            .path
            .segments
            .last()
            .ok_or("its type has no name")?
            .ident;
        let mut enums = Enums(Vec::new());
        for file in &self.files {
            enums.visit_file(&file.rust);
        }
        let found = enums.0.iter().find(|one| one.ident == *name);
        let found = found.ok_or_else(|| format!("no enum in src is called {name}"))?;
        let shown = control["choices"].as_array();
        let choices = found.variants.iter().enumerate().map(|(at, variant)| {
            let label = shown.and_then(|shown| shown.get(at)?.as_str());
            [
                variant.ident.to_string(),
                label.unwrap_or_default().to_owned(),
            ]
        });
        Ok(Form::Named {
            path: quote_path(&path.path),
            choices: choices.collect(),
        })
    }

    /// Put `new` where the spot is, if the file still says what it said, and leave the rest alone.
    pub(crate) fn put(&self, spot: &Spot, new: &str) -> Result<()> {
        let path = self.root.join(&spot.file);
        // An editor that writes through a link keeps the link.
        let path = fs::canonicalize(&path)?;
        let all = fs::read_to_string(&path)?;
        let (mark, text) = marked(&all);
        let known = self.files.iter().find(|file| file.path == spot.file);
        if known.is_none_or(|known| known.text != text) {
            return Err(format!(
                "{} was saved while this was written. Keep it once more",
                spot.file.display()
            )
            .into());
        }
        let after = [
            mark,
            &text[..spot.range.start],
            new,
            &text[spot.range.end..],
        ]
        .concat();
        syn::parse_file(&after)
            .map_err(|why| format!("{} would not be Rust with {new}: {why}", spot.at()))?;
        let staged = path.with_extension(format!("rs-{}", std::process::id()));
        fs::write(&staged, &after)?;
        let same = fs::set_permissions(&staged, fs::metadata(&path)?.permissions());
        let put = same.and_then(|()| fs::rename(&staged, &path));
        if put.is_err() {
            drop(fs::remove_file(&staged));
        }
        Ok(put?)
    }
}

fn quote_path(path: &syn::Path) -> String {
    let parts: Vec<_> = path
        .segments
        .iter()
        .map(|part| part.ident.to_string())
        .collect();
    parts.join("::")
}

fn derives(attrs: &[Attribute], name: &str) -> bool {
    let list = |attr: &&Attribute| attr.path().is_ident("derive");
    attrs.iter().filter(list).any(|attr| {
        let paths = attr
            .parse_args_with(syn::punctuated::Punctuated::<syn::Path, Token![,]>::parse_terminated);
        paths.is_ok_and(|paths| {
            paths
                .iter()
                .any(|path| path.segments.last().is_some_and(|part| part.ident == name))
        })
    })
}

/// The expression after `default =` in `#[slider(4.0..=14.0, default = 8.0)]`.
fn default_of(attr: &Attribute) -> std::result::Result<Option<Expr>, String> {
    use proc_macro2::{TokenStream, TokenTree};
    let Meta::List(list) = &attr.meta else {
        return Ok(None);
    };
    let is = |token: &TokenTree, mark| matches!(token, TokenTree::Punct(punct) if punct.as_char() == mark);
    let mut tokens = list.tokens.clone().into_iter().peekable();
    while let Some(token) = tokens.next() {
        if matches!(&token, TokenTree::Ident(word) if word == "default")
            && tokens.next_if(|next| is(next, '=')).is_some()
        {
            let mut said = Vec::new();
            while let Some(token) = tokens.next_if(|next| !is(next, ',')) {
                said.push(token);
            }
            let said = syn::parse2(said.into_iter().collect::<TokenStream>());
            return said.map(Some).map_err(|why| why.to_string());
        }
    }
    Ok(None)
}

struct Structs<'a>(Vec<&'a syn::ItemStruct>);

impl<'a> Visit<'a> for Structs<'a> {
    fn visit_item_struct(&mut self, item: &'a syn::ItemStruct) {
        self.0.push(item);
    }
}

struct Enums<'a>(Vec<&'a syn::ItemEnum>);

impl<'a> Visit<'a> for Enums<'a> {
    fn visit_item_enum(&mut self, item: &'a syn::ItemEnum) {
        self.0.push(item);
    }
}
