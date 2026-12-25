//! Layer names that only one side of a game uses: a collider's layer that nothing asks for, and a
//! query for a layer that nothing is on.
//!
//! A `Layer` keeps no name while the game runs, so the names are read from the game's source and
//! its content. A use that this reading cannot follow, such as a layer handed to a function, may be
//! on either side, and then the layer is not told of. A layer whose name is worked out while the game
//! runs may be any layer, and then nothing is said to be missing from the side it is on.

use crate::fs;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use proc_macro2::{TokenStream, TokenTree};
use serde_json::Value;
use syn::{
    Attribute, Expr, ExprLit, ExprMethodCall, ExprPath, Lit, Type, spanned::Spanned, visit::Visit,
};

use super::{Cargo, read_sources};
use crate::{Result, catalog, refusal::edit_distance};

/// The layer of a collider that names none.
const DEFAULT: &str = "default";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// A collider or a piece of a level is put on the layer.
    Put,
    /// A query asks for the layer.
    Ask,
}

/// One place that names a layer.
struct Use {
    name: String,
    /// Which side it is, or none where that cannot be read.
    side: Option<Side>,
    /// Whether the name is written there, and not kept in a constant.
    written: bool,
    at: String,
}

/// The source of the game and of the packages of its own, by path.
pub(super) fn own_sources(cargo: &Cargo<'_>) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for package in packages(cargo) {
        let Some(root) = package["manifest_path"]
            .as_str()
            .and_then(|path| Path::new(path).parent())
        else {
            continue;
        };
        let source = root.join("src");
        if source.is_dir() {
            read_sources(root.parent().unwrap_or(root), &source, &mut files)?;
        }
    }
    Ok(files)
}

/// What nothing on the other side of a game's layers uses, in a sentence each.
pub(crate) fn notes(cargo: &Cargo<'_>) -> Result<Vec<String>> {
    let files = own_sources(cargo)?;
    let mut kept = BTreeSet::from([DEFAULT.to_owned()]);
    let content = cargo.directory.join("assets/content");
    if content.is_dir() {
        for path in catalog::files(&content)? {
            let text = fs::read_to_string(&path).unwrap_or_default();
            kept.extend(text.split('"').skip(1).step_by(2).map(str::to_owned));
        }
    }
    Ok(told(&uses(&files), &kept))
}

/// The game and the packages of its own that it is built from. The engine names no layer.
fn packages<'a>(cargo: &Cargo<'a>) -> Vec<&'a Value> {
    let graph: &'a Value = cargo.metadata;
    let array = |value: &'a Value| value.as_array().into_iter().flatten();
    let mut reached = BTreeSet::new();
    let mut waiting: Vec<_> = cargo.game["id"].as_str().into_iter().collect();
    while let Some(id) = waiting.pop() {
        let own = array(&graph["packages"]).any(|package| {
            package["id"] == id
                && package["source"].is_null()
                && package["name"]
                    .as_str()
                    .is_some_and(|name| name != "thrum" && !name.starts_with("thrum-"))
        });
        if own && reached.insert(id) {
            let node = array(&graph["resolve"]["nodes"]).find(|node| node["id"] == id);
            let edges = node.map(|node| array(&node["deps"])).into_iter().flatten();
            waiting.extend(edges.filter_map(|edge| edge["pkg"].as_str()));
        }
    }
    array(&graph["packages"])
        .filter(|package| {
            package["id"]
                .as_str()
                .is_some_and(|id| reached.contains(id))
        })
        .collect()
}

/// Every use of a layer, and whether some query names none and so asks for all of them.
#[derive(Default)]
struct Uses {
    layers: Vec<Use>,
    /// Queries read so far, less those that name their layers.
    open: isize,
    /// Whether something is put on a layer whose name could not be read.
    any_put: bool,
    /// Whether a layer whose name could not be read is asked for.
    any_asked: bool,
}

fn uses(files: &BTreeMap<String, String>) -> Uses {
    let parsed: Vec<_> = files
        .iter()
        .filter_map(|(path, text)| Some((path, syn::parse_file(text).ok()?)))
        .collect();
    let mut names = Names {
        types: BTreeSet::from(["Layer".to_owned()]),
        ..Names::default()
    };
    // One name may stand for another, and a layer's constant for a text's.
    let mut known = 0;
    while known < names.types.len() {
        known = names.types.len();
        for (_, file) in &parsed {
            names.visit_file(file);
        }
    }
    let mut layers = Constants {
        names: &names,
        layers: BTreeMap::new(),
    };
    for (_, file) in &parsed {
        layers.visit_file(file);
    }
    let constants = layers.layers;
    let mut found = Uses::default();
    for (path, file) in &parsed {
        let mut reading = Reading {
            path,
            names: &names,
            constants: &constants,
            side: None,
            found: &mut found,
        };
        reading.visit_file(file);
    }
    found
}

/// What the game calls the engine's `Layer`, and the texts its constants hold.
#[derive(Default)]
struct Names {
    types: BTreeSet<String>,
    /// None where the text cannot be read, or where constants of one name hold different ones.
    texts: BTreeMap<String, Option<String>>,
}

impl Names {
    fn text(&mut self, constant: &syn::Ident, value: &Expr) {
        let text = literal(value).map(syn::LitStr::value);
        self.texts
            .entry(constant.to_string())
            .and_modify(|held| {
                if *held != text {
                    *held = None;
                }
            })
            .or_insert_with(|| text.clone());
    }

    /// Whether this is the path of `Layer::new`.
    fn makes(&self, path: &ExprPath) -> bool {
        let mut last = path.path.segments.iter().rev();
        let new = last.next().is_some_and(|name| name.ident == "new");
        let kind = match (
            last.next(),
            path.qself.as_ref().map(|kind| kind.ty.as_ref()),
        ) {
            (Some(name), _) => Some(name),
            (None, Some(Type::Path(kind))) => kind.path.segments.last(),
            _ => None,
        };
        new && kind.is_some_and(|kind| self.types.contains(&kind.ident.to_string()))
    }

    /// The name that a layer is given here, and whether it is written on the spot.
    fn read(&self, name: &Expr) -> Option<(String, bool)> {
        if let Some(name) = literal(name) {
            return Some((name.value(), true));
        }
        match name {
            Expr::Paren(inner) => self.read(&inner.expr),
            Expr::Group(inner) => self.read(&inner.expr),
            Expr::Reference(inner) => self.read(&inner.expr),
            Expr::Path(path) => {
                let constant = path.path.segments.last()?.ident.to_string();
                Some((self.texts.get(&constant)?.clone()?, false))
            }
            _ => None,
        }
    }

    /// What `Layer::new(..)` is given for the layer's name.
    fn given<'e>(&self, value: &'e Expr) -> Option<&'e Expr> {
        let Expr::Call(call) = value else {
            return None;
        };
        let Expr::Path(path) = call.func.as_ref() else {
            return None;
        };
        call.args.first().filter(|_| self.makes(path))
    }
}

fn literal(value: &Expr) -> Option<&syn::LitStr> {
    match value {
        Expr::Lit(ExprLit {
            lit: Lit::Str(name),
            ..
        }) => Some(name),
        _ => None,
    }
}

impl<'ast> Visit<'ast> for Names {
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.text(&item.ident, &item.expr);
    }
    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.text(&item.ident, &item.expr);
    }
    fn visit_use_rename(&mut self, name: &'ast syn::UseRename) {
        if self.types.contains(&name.ident.to_string()) {
            self.types.insert(name.rename.to_string());
        }
    }
    fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
        if let Type::Path(kind) = item.ty.as_ref()
            && let Some(kind) = kind.path.segments.last()
            && self.types.contains(&kind.ident.to_string())
        {
            self.types.insert(item.ident.to_string());
        }
    }
}

/// The names each constant of a layer may have, by the constant's own name.
struct Constants<'a> {
    names: &'a Names,
    layers: BTreeMap<String, BTreeSet<String>>,
}

impl Constants<'_> {
    fn add(&mut self, constant: &syn::Ident, value: &Expr) {
        let given = self.names.given(value);
        if let Some((name, _)) = given.and_then(|name| self.names.read(name)) {
            self.layers
                .entry(constant.to_string())
                .or_default()
                .insert(name);
        }
    }
}

impl<'ast> Visit<'ast> for Constants<'_> {
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.add(&item.ident, &item.expr);
    }
    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.add(&item.ident, &item.expr);
    }
}

struct Reading<'a> {
    path: &'a str,
    names: &'a Names,
    constants: &'a BTreeMap<String, BTreeSet<String>>,
    side: Option<Side>,
    found: &'a mut Uses,
}

impl Reading<'_> {
    /// A layer made here, or none for one that may have any name.
    fn add(&mut self, layer: Option<(String, bool)>, line: usize) {
        if let Some((name, written)) = layer {
            self.found.layers.push(Use {
                name,
                side: self.side,
                written,
                at: format!("{}:{line}", self.path),
            });
        } else {
            self.found.any_put |= self.side != Some(Side::Ask);
            self.found.any_asked |= self.side != Some(Side::Put);
        }
    }

    fn constant(&mut self, name: &syn::Ident) {
        let constants = self.constants;
        let Some(layers) = constants.get(&name.to_string()) else {
            return;
        };
        let line = name.span().start().line;
        // Of several constants with this name, which one is meant is not known.
        let side = self.side.filter(|_| layers.len() == 1);
        let outer = std::mem::replace(&mut self.side, side);
        for layer in layers {
            self.add(Some((layer.clone(), false)), line);
        }
        self.side = outer;
    }

    /// A constant that is a layer is read where it is used.
    fn kept(&mut self, value: &Expr) {
        let given = self.names.given(value);
        if given.and_then(|name| self.names.read(name)).is_none() {
            self.on(None, value);
        }
    }

    /// Read an expression whose layers are on this side.
    fn on(&mut self, side: Option<Side>, value: &Expr) {
        let outer = std::mem::replace(&mut self.side, side);
        self.visit_expr(value);
        self.side = outer;
    }

    /// Every layer that a macro's own words name, on whichever side, and every query in them.
    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<_> = stream.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            let name = match token {
                TokenTree::Group(group) => {
                    self.tokens(group.stream());
                    continue;
                }
                TokenTree::Ident(name) => name,
                _ => continue,
            };
            let text = name.to_string();
            let new = |token: &TokenTree| matches!(token, TokenTree::Ident(new) if new == "new");
            if self.names.types.contains(&text) && tokens.get(index + 3).is_some_and(new) {
                let layer = match tokens.get(index + 4) {
                    Some(TokenTree::Group(group)) => syn::parse2::<Expr>(group.stream())
                        .ok()
                        .and_then(|layer| self.names.read(&layer)),
                    _ => None,
                };
                self.add(layer, name.span().start().line);
            } else if QUERIES.contains(&text.as_str())
                && matches!(tokens.get(index + 1), Some(TokenTree::Group(_)))
            {
                self.found.open += 1;
            }
            self.constant(name);
        }
    }
}

/// Whether an item is compiled for tests alone.
fn test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("test")
            || attribute.path().is_ident("cfg")
                && attribute
                    .parse_args::<syn::Path>()
                    .is_ok_and(|path| path.is_ident("test"))
    })
}

fn attributes(item: &syn::Item) -> &[Attribute] {
    match item {
        syn::Item::Const(item) => &item.attrs,
        syn::Item::Fn(item) => &item.attrs,
        syn::Item::Impl(item) => &item.attrs,
        syn::Item::Mod(item) => &item.attrs,
        _ => &[],
    }
}

/// What a method's layers are: what it puts something on, or what it asks for.
fn method(call: &ExprMethodCall) -> Option<Side> {
    match (call.method.to_string().as_str(), call.args.len()) {
        ("on", 1) => chain(&call.receiver),
        ("solid" | "one_way" | "add_rect" | "load", 2) | ("add_segment" | "add" | "add_box", 3) => {
            Some(Side::Put)
        }
        ("walls" | "with" | "without", 1) => Some(Side::Ask),
        _ => None,
    }
}

/// The methods that look for what is in the world.
const QUERIES: [&str; 9] = [
    "nearest",
    "in_rect",
    "ray",
    "sweep",
    "sweep_circle",
    "sweep_sphere",
    "move_shape",
    "motion_of",
    "touching",
];

/// Whether a method looks for what is in the world.
fn asks(call: &ExprMethodCall) -> bool {
    let name = call.method.to_string();
    QUERIES.contains(&name.as_str()) || name == "within" && call.args.len() == 2
}

/// Whether a chain of calls looks for what is in the world.
fn queries(value: &Expr) -> bool {
    match value {
        Expr::MethodCall(call) => asks(call) || queries(&call.receiver),
        _ => false,
    }
}

/// What `.on(..)` means at the end of this chain of calls.
fn chain(mut value: &Expr) -> Option<Side> {
    if queries(value) {
        return Some(Side::Ask);
    }
    loop {
        match value {
            Expr::MethodCall(call) => value = &call.receiver,
            Expr::Paren(inner) => value = &inner.expr,
            Expr::Call(call) => {
                let Expr::Path(path) = call.func.as_ref() else {
                    return None;
                };
                let kind = path.path.segments.iter().rev().nth(1)?.ident.to_string();
                return match kind.as_str() {
                    "Collider2d" | "Collider3d" | "Ground" => Some(Side::Put),
                    "Figure" => Some(Side::Ask),
                    _ => None,
                };
            }
            _ => return None,
        }
    }
}

impl<'ast> Visit<'ast> for Reading<'_> {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        if !test_only(attributes(item)) {
            syn::visit::visit_item(self, item);
        }
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.kept(&item.expr);
    }

    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.kept(&item.expr);
    }

    fn visit_expr(&mut self, value: &'ast Expr) {
        if let Some(name) = self.names.given(value) {
            self.add(self.names.read(name), name.span().start().line);
            return;
        }
        match value {
            // Handed on to be called with names from elsewhere.
            Expr::Path(path) if self.names.makes(path) => {
                self.add(None, 0);
            }
            Expr::Path(path) => {
                let names = &path.path.segments;
                if let Some(last) = names.last() {
                    self.constant(&last.ident);
                    // Bodies meet whatever layer each is on.
                    let steps = |name: &syn::PathSegment| {
                        name.ident == "physics" || name.ident == "physics3d"
                    };
                    if last.ident == "step" && names.iter().rev().nth(1).is_some_and(steps) {
                        self.found.open += 1;
                    }
                }
            }
            // A layer in any of these is on the side of the whole.
            Expr::Tuple(_)
            | Expr::Array(_)
            | Expr::Paren(_)
            | Expr::Reference(_)
            | Expr::Group(_) => syn::visit::visit_expr(self, value),
            Expr::MethodCall(call) => {
                self.on(None, &call.receiver);
                let side = method(call);
                if asks(call) {
                    self.found.open += 1;
                } else if call.method == "on" && queries(&call.receiver) {
                    self.found.open -= 1;
                }
                for argument in &call.args {
                    self.on(side, argument);
                }
            }
            Expr::Call(call) => {
                let side = match call.func.as_ref() {
                    Expr::Path(path) => {
                        let names = &path.path.segments;
                        let last = names.last().map(|name| name.ident.to_string());
                        let kind = names.iter().rev().nth(1).map(|name| name.ident.to_string());
                        match (kind.as_deref(), last.as_deref()) {
                            (Some("Layers"), Some("of")) => Some(Side::Ask),
                            (None, Some("Some")) => self.side,
                            _ => None,
                        }
                    }
                    _ => None,
                };
                self.on(None, &call.func);
                for argument in &call.args {
                    self.on(side, argument);
                }
            }
            // What was found is held against the layer.
            Expr::Binary(both) if matches!(both.op, syn::BinOp::Eq(_) | syn::BinOp::Ne(_)) => {
                self.on(Some(Side::Ask), &both.left);
                self.on(Some(Side::Ask), &both.right);
            }
            _ => {
                let outer = self.side.take();
                syn::visit::visit_expr(self, value);
                self.side = outer;
            }
        }
    }

    fn visit_pat_ident(&mut self, name: &'ast syn::PatIdent) {
        self.constant(&name.ident);
        syn::visit::visit_pat_ident(self, name);
    }

    fn visit_macro(&mut self, invocation: &'ast syn::Macro) {
        let outer = self.side.take();
        self.tokens(invocation.tokens.clone());
        self.side = outer;
    }
}

/// Whether two names are so near that one of them is misspelt. Names that differ in a number, such
/// as `crate1` and `crate2`, are two names, and so are short ones that differ in a letter, such as
/// `dock` and `rock`: there it takes a letter too many or two that changed places.
fn near(a: &str, b: &str) -> bool {
    let words = |name: &str| name.replace(|letter: char| letter.is_ascii_digit(), "");
    let letters = |name: &str| {
        let mut letters: Vec<_> = name.chars().collect();
        letters.sort_unstable();
        letters
    };
    let slip = match a.len().min(b.len()) {
        0..=2 => false,
        3..=5 => edit_distance(a, b) == 1 && (a.len() != b.len() || letters(a) == letters(b)),
        _ => edit_distance(a, b) <= 2,
    };
    a != b && (a.eq_ignore_ascii_case(b) || words(a) != words(b) && slip)
}

fn told(uses: &Uses, kept: &BTreeSet<String>) -> Vec<String> {
    let mut names = BTreeMap::<&str, Vec<&Use>>::new();
    for found in &uses.layers {
        names.entry(&found.name).or_default().push(found);
    }
    let one_sided = |found: &[&Use]| {
        let side = found[0].side?;
        found
            .iter()
            .all(|other| other.side == Some(side))
            .then_some(side)
    };
    let mut notes = Vec::new();
    for (name, found) in &names {
        let Some(side) = one_sided(found).filter(|_| !kept.contains(*name)) else {
            continue;
        };
        // A layer of any name may be this one.
        if match side {
            Side::Ask => uses.any_put,
            Side::Put => uses.any_asked,
        } {
            continue;
        }
        // The name most used is the one that was meant.
        let meant = names
            .iter()
            .filter(|(other, uses)| {
                near(name, other) && uses.iter().any(|other| other.side != Some(side))
            })
            .max_by_key(|(_, uses)| uses.len())
            .map(|(other, _)| *other);
        let asked = |name: &str| one_sided(&names[name]) == Some(Side::Ask);
        if side == Side::Put && meant.is_some_and(asked) {
            // The note of that name says it.
            continue;
        }
        let at = &found[0].at;
        let told = match side {
            Side::Ask => format!(
                "layer {name:?} is asked for at {at}, and nothing in the game is put on it, so nothing is found there."
            ),
            // A constant is how a game keeps a layer that nothing asks for yet.
            Side::Put
                if meant.is_some() || uses.open == 0 && found.iter().any(|found| found.written) =>
            {
                format!("layer {name:?} is put on a collider at {at}, and nothing asks for it.")
            }
            Side::Put => continue,
        };
        let remedy = match (meant, side) {
            (Some(meant), _) => format!("{meant:?} is nearly the same name."),
            (None, Side::Ask) => {
                format!("Put a collider on it with .on(Layer::new({name:?})), or take it out.")
            }
            (None, Side::Put) => format!(
                "Ask for it with .on(Layer::new({name:?})) in a query, or keep it for later in a constant."
            ),
        };
        notes.push(format!("{told} {remedy}"));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, BTreeSet, DEFAULT, told, uses};

    fn notes(source: &str) -> Vec<String> {
        let files = BTreeMap::from([("rules/src/lib.rs".to_owned(), source.to_owned())]);
        let kept = BTreeSet::from([DEFAULT.to_owned(), "reef".to_owned()]);
        told(&uses(&files), &kept)
    }

    #[test]
    fn a_misspelt_layer_is_told_of_on_the_side_that_misspells_it() {
        let lines = notes(
            r#"
            const COINS: Layer = Layer::new("coins");
            fn build(mut entities: Entities) {
                entities.spawn((Coin, Collider2d::circle(0.3).trigger().on(COINS)));
            }
            fn take(space: Space2d) {
                let _ = space.nearest(Vec2::ZERO).within(2).on(Layer::new("coin")).first();
            }
            "#,
        );
        assert_eq!(
            lines,
            [
                "layer \"coin\" is asked for at rules/src/lib.rs:7, and nothing in the game is put on it, so nothing is found there. \"coins\" is nearly the same name.",
            ]
        );
        let lines = notes(
            r#"
            const SOLID: Layer = Layer::new("solid");
            fn build(mut level: LevelMut3d) {
                level.add_box(Vec3::ZERO, vec3(9, 1, 9), Layer::new("soild"));
                level.add(Model::cuboid(1, 1, 1), at, SOLID);
            }
            fn walk(space: Space3d) { space.motion_of(me).step_up(0.3).on((SOLID, SOLID)); }
            "#,
        );
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("\"soild\" is put on a collider at rules/src/lib.rs:4"));
        assert!(lines[0].contains("\"solid\" is nearly the same name"));
    }

    #[test]
    fn a_layer_with_one_side_is_told_of_where_no_name_is_near() {
        let lines = notes(
            r#"fn see(space: Space3d) { space.ray(a, b).on(Layers::of(Layer::new("glass"))); }"#,
        );
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("Put a collider on it"), "{lines:?}");
        let lines = notes(
            r#"fn build(e: Entities) { e.spawn(Collider3d::sphere(1).on(Layer::new("mud"))); }"#,
        );
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("in a constant"), "{lines:?}");
    }

    #[test]
    fn a_layer_is_told_of_whatever_its_name_is_written_through() {
        for source in [
            r#"const GEM: &str = "gem"; fn f() { s.ray(a, b).on(Layer::new(GEM)); }"#,
            r#"use thrum::{Layer as L}; fn f() { s.ray(a, b).on(L::new("gem")); }"#,
            // What nothing is on stays so, whichever layers are asked for by a name of the moment.
            r#"fn f() { s.ray(a, b).on(Layer::new("gem")); s.ray(a, b).on(Layer::new(kind)); }"#,
        ] {
            let lines = notes(source);
            assert_eq!(lines.len(), 1, "{source}: {lines:?}");
            assert!(lines[0].contains("\"gem\" is asked for"), "{lines:?}");
        }
    }

    #[test]
    fn a_layer_that_a_game_keeps_is_not_told_of() {
        for kept in [
            // Both sides, on different lines and through a comparison.
            r#"const A: Layer = Layer::new("a1"); fn f() { Collider2d::circle(1).on(A); if hit.layer == Some(A) {} }"#,
            r#"fn f() { x.add_rect(r, Layer::new("wall")); s.ray(a, b).on(Layer::new("wall")); }"#,
            // A query with no layer asks for all, and bodies meet on every layer.
            r#"fn f() { t.solid('#', Layer::new("roof")); s.motion_of(me).step_up(1).go(d); }"#,
            r#"fn f() { scene.rules(physics::step); g.add_rect(r, Layer::new("roof")); }"#,
            // A constant that a later rule will ask for.
            r#"const DOOR: Layer = Layer::new("door"); fn f() { Collider2d::circle(1).on(DOOR); }"#,
            // Uses that cannot be followed: a helper, a macro, a table, a pattern.
            r#"fn f() { rock(Layer::new("rock")); }"#,
            r#"const T: Layer = Layer::new("tide"); fn f() { s.ray(a, b).on(T); assert!(layers.contains(&T)); }"#,
            r#"const T: Layer = Layer::new("tide"); const ALL: [Layer; 1] = [T]; fn f() { s.ray(a, b).on(T); }"#,
            // A record names it, and the layer of a collider that names none.
            r#"fn f() { s.ray(a, b).on(Layer::new("reef")); s.ray(a, b).on(Layer::new("default")); }"#,
            // Tests are not the game.
            r#"#[cfg(test)] mod tests { fn f() { s.ray(a, b).on(Layer::new("none")); } }"#,
            // Two names that count.
            r#"const A: Layer = Layer::new("team1"); const B: Layer = Layer::new("team2");
               fn f() { Collider2d::circle(1).on(A); Collider2d::circle(1).on(B); s.ray(a, b).on(B); }"#,
            // A name worked out while the game runs may be any: from a list, by a helper, in a macro.
            r#"fn f() { for kind in ["ruby", "opal"] { Collider3d::sphere(1).on(Layer::new(kind)); }
               s.ray(a, b).on(Layer::new("ruby")); }"#,
            r#"fn layer(kind: &'static str) -> Layer { Layer::new(kind) }
               fn f() { Collider3d::sphere(1).on(layer("ruby")); s.ray(a, b).on(Layer::new("ruby")); }"#,
            r#"fn f() { x.on(names.map(Layer::new)); s.ray(a, b).on(Layer::new("ruby")); }"#,
            r#"macro_rules! gem { ($kind:expr) => { Collider3d::sphere(1).on(Layer::new($kind)) } }
               fn f() { gem!("ruby"); s.ray(a, b).on(Layer::new("ruby")); }"#,
            r#"fn f() { x.add_rect(r, Layer::new("mud")); for kind in KINDS { s.ray(a, b).on(Layer::new(kind)); } }"#,
            r#"const GEM: &str = env!("GEM"); fn f() { Collider3d::sphere(1).on(Layer::new(GEM)); s.ray(a, b).on(Layer::new("ruby")); }"#,
            // A name kept in a constant of its own, and the engine's type under another name.
            r#"const RUBY: &str = "ruby"; fn f() { Collider3d::sphere(1).on(Layer::new(RUBY)); s.ray(a, b).on(Layer::new("ruby")); }"#,
            r#"const RUBY: &str = "ruby"; const GEM: Layer = Layer::new(names::RUBY);
               fn f() { Collider3d::sphere(1).on(GEM); s.ray(a, b).on(Layer::new("ruby")); }"#,
            r#"use thrum::Layer as L; fn f() { Collider3d::sphere(1).on(L::new("ruby")); s.ray(a, b).on(L::new("ruby")); }"#,
            r#"type L = thrum::Layer; const RUBY: L = L::new("ruby");
               fn f() { Collider3d::sphere(1).on(RUBY); s.ray(a, b).on(Layer::new("ruby")); }"#,
            // Two constants of one name, of which only one is meant.
            r#"mod a { const GEM: Layer = Layer::new("ruby"); } mod b { const GEM: Layer = Layer::new("opal"); }
               fn f() { Collider3d::sphere(1).on(a::GEM); s.ray(a, b).on(a::GEM); s.ray(a, b).on(b::GEM); }"#,
            // A short name that differs in one letter is another name.
            r#"const DOCK: Layer = Layer::new("dock"); const ROCK: Layer = Layer::new("rock");
               fn f() { Collider2d::circle(1).on(DOCK); Collider2d::circle(1).on(ROCK); s.ray(a, b).on(ROCK); }"#,
        ] {
            assert_eq!(notes(kept), [""; 0], "{kept}");
        }
    }
}
