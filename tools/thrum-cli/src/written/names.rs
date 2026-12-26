//! What the source has by a name: its calls, functions, constants, `let`s and loops, and how often each
//! name is read.

use std::collections::{HashMap, HashSet};

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::{
    Block, Expr, Meta, Pat, Type,
    visit::{self, Visit},
};

use super::value::{last, two};

/// How often each name is read: where a path ends with it, and in a macro or an attribute. `Health::full` counts
/// for both words and for `full`. The place that gives a name its value reads nothing, and neither does a
/// `use`, but for one that gives it another name.
#[derive(Default)]
pub(super) struct Names {
    reads: HashMap<String, usize>,
    /// Those that a type gives as a list's length.
    lengths: HashSet<String>,
}

impl Names {
    pub(super) fn of_block(block: &Block) -> Self {
        let mut names = Self::default();
        names.visit_block(block);
        names
    }

    pub(super) fn reads(&self, name: &str) -> usize {
        self.reads.get(name).copied().unwrap_or_default()
    }

    pub(super) fn is_a_length(&self, name: &str) -> bool {
        self.lengths.contains(name)
    }

    fn read(&mut self, of: &str, name: String) {
        if !of.is_empty() {
            *self.reads.entry(format!("{of}::{name}")).or_default() += 1;
        }
        *self.reads.entry(name).or_default() += 1;
    }

    fn tokens(&mut self, tokens: TokenStream) {
        let (mut of, mut colons) = (String::new(), 0);
        for token in tokens {
            match token {
                TokenTree::Ident(word) => {
                    let word = word.to_string();
                    self.read(if colons == 2 { &of } else { "" }, word.clone());
                    (of, colons) = (word, 0);
                }
                TokenTree::Punct(mark) if mark.as_char() == ':' => colons += 1,
                TokenTree::Group(group) => {
                    self.tokens(group.stream());
                    colons = 0;
                }
                _ => colons = 0,
            }
        }
    }
}

impl<'a> Visit<'a> for Names {
    fn visit_path(&mut self, path: &'a syn::Path) {
        let (of, name) = two(path);
        self.read(&of, name);
        visit::visit_path(self, path);
    }

    fn visit_pat_ident(&mut self, item: &'a syn::PatIdent) {
        // `HIGH => ..` reads a constant, and `high => ..` gives a name.
        let name = item.ident.to_string();
        if !name.contains(|c: char| c.is_ascii_lowercase()) {
            self.read("", name);
        }
        visit::visit_pat_ident(self, item);
    }

    fn visit_use_rename(&mut self, item: &'a syn::UseRename) {
        self.read("", item.ident.to_string());
    }

    fn visit_macro(&mut self, item: &'a syn::Macro) {
        self.tokens(item.tokens.clone());
    }

    fn visit_attribute(&mut self, attribute: &'a syn::Attribute) {
        if let Meta::List(list) = &attribute.meta {
            self.tokens(list.tokens.clone());
        }
    }

    fn visit_type_array(&mut self, list: &'a syn::TypeArray) {
        let mut length = Self::default();
        length.visit_expr(&list.len);
        self.lengths.extend(length.reads.into_keys());
        visit::visit_type_array(self, list);
    }
}

/// The calls of methods in a file, or on one line of it, with the function round each.
#[derive(Default)]
pub(super) struct Calls<'a> {
    line: Option<usize>,
    body: Option<&'a Block>,
    pub(super) found: Vec<Call<'a>>,
}

/// Its name, the function round it and what it is given.
type Call<'a> = (String, Option<&'a Block>, Vec<&'a Expr>);

impl Calls<'_> {
    pub(super) const fn at(line: usize) -> Self {
        Self {
            line: Some(line),
            body: None,
            found: Vec::new(),
        }
    }
}

impl<'a> Calls<'a> {
    pub(super) fn all(file: &'a syn::File) -> Vec<Call<'a>> {
        let mut calls = Self::default();
        calls.visit_file(file);
        calls.found
    }

    fn inside(&mut self, body: &'a Block, visit: impl FnOnce(&mut Self)) {
        let outer = self.body.replace(body);
        visit(self);
        self.body = outer;
    }
}

impl<'a> Visit<'a> for Calls<'a> {
    fn visit_item_fn(&mut self, item: &'a syn::ItemFn) {
        self.inside(&item.block, |calls| visit::visit_item_fn(calls, item));
    }

    fn visit_impl_item_fn(&mut self, item: &'a syn::ImplItemFn) {
        self.inside(&item.block, |calls| visit::visit_impl_item_fn(calls, item));
    }

    fn visit_expr_method_call(&mut self, call: &'a syn::ExprMethodCall) {
        let line = |span: Span| span.start().line;
        if self
            .line
            .is_none_or(|wanted| wanted == line(call.method.span()))
        {
            let of_players =
                matches!(&*call.receiver, Expr::MethodCall(inner) if inner.method == "players");
            let name = if of_players {
                format!("players.{}", call.method)
            } else {
                call.method.to_string()
            };
            self.found
                .push((name, self.body, call.args.iter().collect()));
        }
        visit::visit_expr_method_call(self, call);
    }
}

pub(super) struct Functions<'a>(Vec<&'a syn::ItemFn>);

impl<'a> Functions<'a> {
    pub(super) fn all(file: &'a syn::File) -> Vec<&'a syn::ItemFn> {
        let mut functions = Self(Vec::new());
        functions.visit_file(file);
        functions.0
    }
}

impl<'a> Visit<'a> for Functions<'a> {
    fn visit_item_fn(&mut self, item: &'a syn::ItemFn) {
        self.0.push(item);
    }
}

/// The functions of a type.
pub(super) struct Methods<'a, 'n> {
    of: &'n str,
    found: Vec<&'a syn::ImplItemFn>,
}

impl<'a, 'n> Methods<'a, 'n> {
    pub(super) fn of(of: &'n str, file: &'a syn::File) -> Vec<&'a syn::ImplItemFn> {
        let mut methods = Self {
            of,
            found: Vec::new(),
        };
        methods.visit_file(file);
        methods.found
    }
}

impl<'a> Visit<'a> for Methods<'a, '_> {
    fn visit_item_impl(&mut self, item: &'a syn::ItemImpl) {
        if matches!(&*item.self_ty, Type::Path(path) if last(&path.path) == self.of) {
            self.found
                .extend(item.items.iter().filter_map(|item| match item {
                    syn::ImplItem::Fn(function) => Some(function),
                    _ => None,
                }));
        }
        visit::visit_item_impl(self, item);
    }
}

/// The constants with a name, and the type of each.
pub(super) struct Constants<'a, 'n> {
    name: &'n str,
    found: Vec<(&'a Expr, &'a Type)>,
}

impl<'a, 'n> Constants<'a, 'n> {
    pub(super) fn called(name: &'n str, file: &'a syn::File) -> Vec<(&'a Expr, &'a Type)> {
        let mut constants = Self {
            name,
            found: Vec::new(),
        };
        constants.visit_file(file);
        constants.found
    }
}

impl<'a> Visit<'a> for Constants<'a, '_> {
    fn visit_item_const(&mut self, item: &'a syn::ItemConst) {
        if item.ident == self.name {
            self.found.push((&item.expr, &item.ty));
        }
    }

    fn visit_impl_item_const(&mut self, item: &'a syn::ImplItemConst) {
        if item.ident == self.name {
            self.found.push((&item.expr, &item.ty));
        }
    }
}

pub(super) struct Locals<'a, 'n> {
    name: &'n str,
    found: Vec<Let<'a>>,
}

/// What a `let` says and the type that it writes, or nothing for one that can change.
type Let<'a> = Option<(&'a Expr, Option<&'a Type>)>;

impl<'a, 'n> Locals<'a, 'n> {
    pub(super) fn called(name: &'n str, body: &'a Block) -> Vec<Let<'a>> {
        let mut locals = Self {
            name,
            found: Vec::new(),
        };
        locals.visit_block(body);
        locals.found
    }
}

impl<'a> Visit<'a> for Locals<'a, '_> {
    fn visit_local(&mut self, item: &'a syn::Local) {
        let (pattern, of) = match &item.pat {
            Pat::Type(typed) => (&*typed.pat, Some(&*typed.ty)),
            other => (other, None),
        };
        if let Pat::Ident(one) = pattern
            && one.ident == self.name
        {
            let said = item.init.as_ref().map(|init| (&*init.expr, of));
            self.found.push(said.filter(|_| one.mutability.is_none()));
        }
        visit::visit_local(self, item);
    }
}

pub(super) struct Loops<'a>(Vec<&'a syn::ExprForLoop>);

impl<'a> Loops<'a> {
    pub(super) fn of(body: &'a Block) -> Vec<&'a syn::ExprForLoop> {
        let mut loops = Self(Vec::new());
        loops.visit_block(body);
        loops.0
    }
}

impl<'a> Visit<'a> for Loops<'a> {
    fn visit_expr_for_loop(&mut self, item: &'a syn::ExprForLoop) {
        self.0.push(item);
        visit::visit_expr_for_loop(self, item);
    }
}

/// The arguments of the calls that place something.
pub(super) struct Places<'a> {
    found: Vec<Vec<&'a Expr>>,
}

impl<'a> Places<'a> {
    pub(super) fn of(body: &'a Block) -> Vec<Vec<&'a Expr>> {
        let mut places = Self { found: Vec::new() };
        places.visit_block(body);
        places.found
    }
}

impl<'a> Visit<'a> for Places<'a> {
    fn visit_expr_call(&mut self, call: &'a syn::ExprCall) {
        if let Expr::Path(path) = &*call.func
            && let (of, name) = two(&path.path)
            && (of.starts_with("Transform") && name == "at"
                || matches!(name.as_str(), "vec2" | "vec3"))
        {
            self.found.push(call.args.iter().collect());
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'a syn::ExprMethodCall) {
        if call.method == "at" {
            self.found.push(call.args.iter().collect());
        }
        visit::visit_expr_method_call(self, call);
    }
}
