//! Layer names that only one side of a game uses: a collider's layer that nothing asks for, and a
//! query for a layer that nothing is on.
//!
//! A `Layer` keeps no name while the game runs, so the names are read from the game's source and
//! its content. A use that this reading cannot follow, such as a layer handed to a function, may be
//! on either side, and then the layer is not told of.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use proc_macro2::{TokenStream, TokenTree};
use serde_json::Value;
use syn::{Attribute, Expr, ExprLit, ExprMethodCall, Lit, visit::Visit};

use super::{Cargo, read_sources};
use crate::{Result, catalog};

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

/// What nothing on the other side of a game's layers uses, in a sentence each.
pub(crate) fn notes(cargo: &Cargo<'_>) -> Result<Vec<String>> {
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
                    .is_some_and(|name| !name.starts_with("thrum-"))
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
}

fn uses(files: &BTreeMap<String, String>) -> Uses {
    let parsed: Vec<_> = files
        .iter()
        .filter_map(|(path, text)| Some((path, syn::parse_file(text).ok()?)))
        .collect();
    let mut constants = Constants::default();
    for (_, file) in &parsed {
        constants.visit_file(file);
    }
    let mut found = Uses::default();
    for (path, file) in &parsed {
        let mut reading = Reading {
            path,
            constants: &constants.0,
            side: None,
            found: &mut found,
        };
        reading.visit_file(file);
    }
    found
}

/// The names each constant of a layer may have, by the constant's own name.
#[derive(Default)]
struct Constants(BTreeMap<String, BTreeSet<String>>);

impl Constants {
    fn add(&mut self, constant: &syn::Ident, value: &Expr) {
        if let Some((name, _)) = written(value) {
            self.0.entry(constant.to_string()).or_default().insert(name);
        }
    }
}

impl<'ast> Visit<'ast> for Constants {
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.add(&item.ident, &item.expr);
    }
    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.add(&item.ident, &item.expr);
    }
}

/// The name in `Layer::new("name")`, and its line.
fn written(value: &Expr) -> Option<(String, usize)> {
    let Expr::Call(call) = value else {
        return None;
    };
    let Expr::Path(path) = call.func.as_ref() else {
        return None;
    };
    let mut last = path.path.segments.iter().rev();
    if last.next()?.ident != "new" || last.next()?.ident != "Layer" {
        return None;
    }
    match call.args.first()? {
        Expr::Lit(ExprLit {
            lit: Lit::Str(name),
            ..
        }) => Some((name.value(), name.span().start().line)),
        _ => None,
    }
}

struct Reading<'a> {
    path: &'a str,
    constants: &'a BTreeMap<String, BTreeSet<String>>,
    side: Option<Side>,
    found: &'a mut Uses,
}

impl Reading<'_> {
    fn add(&mut self, name: String, written: bool, line: usize) {
        self.found.layers.push(Use {
            name,
            side: self.side,
            written,
            at: format!("{}:{line}", self.path),
        });
    }

    fn constant(&mut self, name: &syn::Ident) {
        let constants = self.constants;
        for layer in constants.get(&name.to_string()).into_iter().flatten() {
            self.add(layer.clone(), false, name.span().start().line);
        }
    }

    /// Read an expression whose layers are on this side.
    fn on(&mut self, side: Option<Side>, value: &Expr) {
        let outer = std::mem::replace(&mut self.side, side);
        self.visit_expr(value);
        self.side = outer;
    }

    /// Every layer that a macro's own words name, on whichever side.
    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<_> = stream.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            match token {
                TokenTree::Group(group) => self.tokens(group.stream()),
                TokenTree::Ident(name) if name == "Layer" => {
                    if let Some(TokenTree::Group(group)) = tokens.get(index + 4)
                        && let Ok(name) = syn::parse2::<syn::LitStr>(group.stream())
                    {
                        self.add(name.value(), true, name.span().start().line);
                    }
                }
                TokenTree::Ident(name) => self.constant(name),
                _ => {}
            }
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

/// Whether a method looks for what is in the world.
fn asks(call: &ExprMethodCall) -> bool {
    match call.method.to_string().as_str() {
        "nearest" | "in_rect" | "ray" | "sweep" | "sweep_circle" | "sweep_sphere"
        | "move_shape" | "motion_of" | "touching" => true,
        "within" => call.args.len() == 2,
        _ => false,
    }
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
        if written(&item.expr).is_none() {
            self.on(None, &item.expr);
        }
    }

    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        if written(&item.expr).is_none() {
            self.on(None, &item.expr);
        }
    }

    fn visit_expr(&mut self, value: &'ast Expr) {
        if let Some((name, line)) = written(value) {
            self.add(name, true, line);
            return;
        }
        match value {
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
/// as `crate1` and `crate2`, are two names.
fn near(a: &str, b: &str) -> bool {
    let words = |name: &str| name.replace(|letter: char| letter.is_ascii_digit(), "");
    let far = match a.len().min(b.len()) {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };
    a != b
        && (a.eq_ignore_ascii_case(b)
            || swapped(a, b)
            || words(a) != words(b) && distance(a, b) <= far)
}

/// Whether two letters beside each other are all that tells two names apart.
fn swapped(a: &str, b: &str) -> bool {
    let differ: Vec<_> = (0..)
        .zip(a.chars().zip(b.chars()))
        .filter(|(_, (a, b))| a != b)
        .collect();
    a.len() == b.len()
        && matches!(differ[..], [(x, (a, b)), (y, (c, d))] if y == x + 1 && a == d && b == c)
}

fn distance(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.chars().count()).collect();
    for (y, a) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = y + 1;
        for (x, b) in b.chars().enumerate() {
            let above = row[x + 1];
            row[x + 1] = (diagonal + usize::from(a != b))
                .min(above + 1)
                .min(row[x] + 1);
            diagonal = above;
        }
    }
    row[row.len() - 1]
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
        ] {
            assert_eq!(notes(kept), [""; 0], "{kept}");
        }
    }
}
