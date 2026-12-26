//! Follow a value from the call that made something to the number that says it: through constants, plain
//! `let`s, a function without arguments, the maker's own constructors and the row of a table that a loop
//! goes over.

use std::rc::Rc;

use proc_macro2::{TokenStream, TokenTree};
use serde_json::Value;
use syn::{Block, Expr, Lit, Pat, Stmt, Type, spanned::Spanned as _, visit::Visit};

use super::{
    Form, Sources, Spot, Thing, Whole,
    names::{Calls, Constants, Functions, Locals, Loops, Methods, Names, Places},
    near, number_of,
};

type Told<T> = Result<T, String>;

/// Where an expression stands, and what is known of how it was come to.
#[derive(Clone)]
pub(super) struct Within<'a> {
    file: usize,
    /// The function whose `let`s and loops it sees.
    body: Option<&'a Block>,
    /// What a call gave that function.
    given: Option<Rc<Given<'a>>>,
    /// What a number without a point is, where it is written just there.
    whole: Whole,
    /// What else changes with the names that led here.
    shared: Vec<String>,
    /// The other things that the line or the prefab made.
    others: Option<String>,
}

/// A call of one of the maker's own functions.
struct Given<'a> {
    /// `Health::full`
    name: String,
    parameters: Vec<(String, &'a Type)>,
    arguments: Vec<&'a Expr>,
    from: Within<'a>,
}

impl<'a> Within<'a> {
    /// The default of a slider, which any number can be.
    pub(super) const fn file(file: usize) -> Self {
        Self::new(file, None)
    }

    const fn new(file: usize, body: Option<&'a Block>) -> Self {
        Self {
            file,
            body,
            given: None,
            whole: Whole::Any,
            shared: Vec::new(),
            others: None,
        }
    }

    /// The same place, where a number without a point is this.
    fn taking(&self, whole: Whole) -> Self {
        Self {
            whole,
            ..self.clone()
        }
    }

    /// The same place, come to by a name that so many places read.
    fn by(&self, name: &str, reads: usize) -> Self {
        let mut next = self.clone();
        if reads > 1 {
            next.shared.push(format!(
                "{name} is used in {reads} places, which all change with it"
            ));
        }
        next
    }

    fn of(mut self, many: u64, how: &str) -> Self {
        self.others = (many > 1).then(|| {
            format!(
                "{} others {how} and get it too, at the next start of the scene",
                many - 1
            )
        });
        self
    }

    fn also(&self) -> Option<String> {
        let all: Vec<_> = self.shared.iter().chain(&self.others).cloned().collect();
        (!all.is_empty()).then(|| all.join(", and "))
    }
}

/// What is asked of a component: which field of it, and what the whole of it held.
struct Asked<'v> {
    component: &'v str,
    field: &'v [String],
    held: &'v Value,
}

impl Asked<'_> {
    /// What the field held.
    fn was(&self) -> Option<f64> {
        let mut at = self.held;
        for part in self.field {
            at = part
                .parse::<usize>()
                .map_or_else(|_| &at[part.as_str()], |index| &at[index]);
        }
        at.as_f64()
    }
}

/// What a search of an expression came to.
enum Found<'a> {
    /// This expression says the field, but for the parts of it that are still to follow.
    Said(Within<'a>, &'a Expr, usize),
    /// The component is made here and the field is not named, so a call can be added at its end.
    Unsaid(Within<'a>, &'a Expr),
}

/// The calls that set two numbers of a sky or a component at once, or that are named otherwise than
/// the field.
fn setter(component: &str, call: &str, field: &str) -> Option<usize> {
    match (component, call, field) {
        ("Sky", "sun", "sun_height") => Some(0),
        ("Sky", "sun", "sun_bearing") => Some(1),
        (_, call, field) if call == field => Some(0),
        _ => None,
    }
}

/// What a constructor's arguments are, for those that do not say so by their own value.
fn argument(component: &str, call: &str, field: &str) -> Option<usize> {
    match (component, call, field) {
        ("Light3d" | "Light2d", "point" | "cone", "color") | ("Light3d", "glow", "reach") => {
            Some(0)
        }
        ("Light3d", "point" | "cone", "reach") | ("Light2d", "point" | "cone", "radius") => Some(1),
        _ => None,
    }
}

/// The calls that a scene's values are set with, and that a maker would add.
fn can_add(component: &str, field: &str) -> bool {
    matches!(
        (component, field),
        ("Light3d", "lumens")
            | ("Light2d", "strength")
            | ("Sky", "sun_height" | "sun_bearing" | "haze")
            | ("Look", "exposure")
            | (
                "Camera3d",
                "distance" | "height" | "pitch" | "yaw" | "fov" | "roll"
            )
    )
}

/// `Light3d::point(WARM, 9).lumens(800)`: what a chain of calls starts with, and its calls in turn.
fn chain(mut expr: &Expr) -> (&Expr, Vec<&syn::ExprMethodCall>) {
    let mut calls = Vec::new();
    while let Expr::MethodCall(call) = expr {
        calls.push(call);
        expr = bare(&call.receiver);
    }
    calls.reverse();
    (expr, calls)
}

/// What a number without a point is, where a call that sets this component takes it.
fn taken(component: &str) -> Whole {
    let converts = matches!(
        component,
        "Transform2d" | "Transform3d" | "Light2d" | "Light3d" | "Sky" | "Look" | "Camera3d"
    );
    if converts { Whole::Any } else { Whole::ITS_OWN }
}

/// The name of the type that the numbers of this one have.
fn numbers_of(mut of: &Type) -> Whole {
    loop {
        of = match of {
            Type::Array(list) => &list.elem,
            Type::Slice(list) => &list.elem,
            Type::Reference(to) => &to.elem,
            Type::Paren(inner) => &inner.elem,
            Type::Group(inner) => &inner.elem,
            Type::Path(path) => return Whole::Of(last(&path.path)),
            // `impl Into<Num>`
            Type::ImplTrait(_) => return Whole::Any,
            _ => return Whole::unknown(),
        };
    }
}

/// The expression without its parentheses, borrows and copies.
fn bare(mut expr: &Expr) -> &Expr {
    loop {
        expr = match expr {
            Expr::Paren(inner) => &inner.expr,
            Expr::Group(inner) => &inner.expr,
            Expr::Reference(inner) => &inner.expr,
            _ => return expr,
        };
    }
}

pub(super) fn last(path: &syn::Path) -> String {
    path.segments
        .last()
        .map_or_default(|part| part.ident.to_string())
}

/// `Transform3d` and `at` of `Transform3d::at`.
pub(super) fn two(path: &syn::Path) -> (String, String) {
    let before = path.segments.iter().rev().nth(1);
    (
        before.map_or_default(|part| part.ident.to_string()),
        last(path),
    )
}

/// A number as it is written, with its sign.
fn number(expr: &Expr) -> Option<f64> {
    match bare(expr) {
        Expr::Lit(lit) => match &lit.lit {
            Lit::Int(whole) => whole.base10_parse().ok(),
            Lit::Float(part) => part.base10_parse().ok(),
            _ => None,
        },
        Expr::Unary(minus) if matches!(minus.op, syn::UnOp::Neg(_)) => {
            number(&minus.expr).map(|value| -value)
        }
        _ => None,
    }
}

fn words(expr: &Expr, text: &str) -> String {
    let said: String = text[expr.span().byte_range()]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if said.chars().count() > 60 {
        said.chars().take(59).chain(['…']).collect()
    } else {
        said
    }
}

impl Sources {
    /// The place of a component's field, from the line that spawned its entity or from its prefab.
    pub(crate) fn component(
        &self,
        thing: &Thing,
        component: &str,
        field: &[String],
        held: &Value,
    ) -> Told<Spot> {
        let asked = Asked {
            component,
            field,
            held,
        };
        let mut unsaid = None;
        let from_line = self.spawns(thing)?.into_iter();
        let from_line = from_line
            .map(|(within, made)| (within.of(thing.of_line, "came from the same line"), made));
        let prefab = thing.prefab.as_ref().and_then(|name| self.prefab(name));
        let prefab = prefab
            .map(|(within, made)| (within.of(thing.of_prefab, "are of the same prefab"), made));
        for (within, bundle) in from_line.chain(prefab) {
            match self.search(within, bundle, &asked, 0)? {
                Some(Found::Said(within, said, rest)) => {
                    return self.value(&within, said, &asked, rest);
                }
                Some(Found::Unsaid(within, made)) => unsaid = unsaid.or(Some((within, made))),
                None => {}
            }
        }
        let named = format!("{component}.{}", field.join("."));
        let Some((within, made)) = unsaid else {
            return Err(match &thing.made {
                Some((file, line)) => format!("{file}:{line} made it, and says nothing of {named}"),
                None => format!("no line of src says {named} of it"),
            });
        };
        self.addition(&within, made, &asked)
    }

    /// The place of a number of the running scene's sky, camera or look, from the line that names it.
    pub(crate) fn scene(
        &self,
        key: &str,
        line: Option<(String, usize)>,
        held: &Value,
    ) -> Told<Spot> {
        let (group, field) = key.split_once('.').ok_or("it has no field")?;
        let (component, call, usual) = match group {
            "sky" => ("Sky", "sky", "scene.sky(Sky::clear())"),
            "camera" => (
                "Camera3d",
                "camera",
                "scene.camera(Camera3d::orbiting_my_character())",
            ),
            _ => ("Look", "look", ".look(Look::standard())"),
        };
        let place = if component == "Look" {
            "to the game"
        } else {
            "to the scene"
        };
        let field = [field.to_owned()];
        let asked = Asked {
            component,
            field: &field,
            held,
        };
        let Some((file, line)) = line else {
            return Err(format!(
                "no line of src names it. Add `{usual}` {place}, and it has one"
            ));
        };
        let at = self
            .file(&file)
            .ok_or_else(|| format!("{file} is not in src"))?;
        let mut calls = Calls::at(line);
        calls.visit_file(&self.files[at].rust);
        let said = calls.found.iter().find(|(one, ..)| one == call);
        let Some((_, body, said)) =
            said.and_then(|(name, body, args)| Some((name, body, *args.first()?)))
        else {
            return Err(format!("{file}:{line} no longer has the call that says it"));
        };
        match self.search(Within::new(at, *body), said, &asked, 0)? {
            Some(Found::Said(within, said, rest)) => self.value(&within, said, &asked, rest),
            Some(Found::Unsaid(within, made)) => self.addition(&within, made, &asked),
            None => Err(format!(
                "{}:{line} says {}",
                file,
                words(said, &self.files[at].text)
            )),
        }
    }

    /// The place of a resource's field, from the line that gives it to a scene or to the game.
    pub(crate) fn resource(&self, name: &str, field: &[String], held: &Value) -> Told<Spot> {
        let asked = Asked {
            component: name,
            field,
            held,
        };
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            for (_, body, args) in Calls::all(&file.rust)
                .into_iter()
                .filter(|(call, ..)| call == "resource")
            {
                let Some(given) = args.first() else { continue };
                if let Some(Found::Said(within, said, rest)) =
                    self.search(Within::new(at, body), given, &asked, 0)?
                {
                    found.push((within, said, rest));
                }
            }
        }
        let many = found.len();
        if let Some((mut within, said, rest)) = found.into_iter().next() {
            if many > 1 {
                within.shared.push(format!(
                    "{many} lines of src give {name}, and this is the first of them"
                ));
            }
            return self.value(&within, said, &asked, rest);
        }
        Err(format!(
            "no line of src that gives {name} says {} of it",
            field.join(".")
        ))
    }

    fn file(&self, name: &str) -> Option<usize> {
        let whole = self
            .files
            .iter()
            .position(|file| self.root.join(&file.path).ends_with(name));
        whole.or_else(|| {
            self.files
                .iter()
                .position(|file| std::path::Path::new(name).ends_with(&file.path))
        })
    }

    /// What the line that made a thing gave it.
    fn spawns(&self, thing: &Thing) -> Told<Vec<(Within<'_>, &Expr)>> {
        let mut found = Vec::new();
        if let Some((file, line)) = &thing.made {
            let at = self
                .file(file)
                .ok_or_else(|| format!("{file}:{line} made it, which is not in src"))?;
            let mut calls = Calls::at(*line);
            calls.visit_file(&self.files[at].rust);
            for (_, body, args) in calls.found {
                found.extend(args.into_iter().map(|arg| (Within::new(at, body), arg)));
            }
            return Ok(found);
        }
        // A player's character is made by the SDK, from what one call of the scene names.
        for (at, file) in self.files.iter().enumerate() {
            let players = Calls::all(&file.rust)
                .into_iter()
                .filter(|(name, ..)| name == "players.spawn");
            found.extend(players.flat_map(|(_, body, args)| {
                args.into_iter()
                    .map(move |arg| (Within::new(at, body), arg))
            }));
        }
        Ok(if found.len() == 1 { found } else { Vec::new() })
    }

    /// What `game.prefab(ENEMY, ..)` says of the prefab with this name.
    fn prefab(&self, name: &str) -> Option<(Within<'_>, &Expr)> {
        let constant = self
            .files
            .iter()
            .find_map(|file| prefab_constant(&file.rust, name))?;
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            for (call, body, args) in Calls::all(&file.rust) {
                if call == "prefab"
                    && let [Expr::Path(path), bundle] = args[..]
                    && last(&path.path) == constant
                {
                    found.push((Within::new(at, body), bundle));
                }
            }
        }
        <[_; 1]>::try_from(found).ok().map(|[only]| only)
    }

    /// Find where an expression that makes an entity says one field of one component.
    fn search<'a>(
        &'a self,
        within: Within<'a>,
        expr: &'a Expr,
        asked: &Asked<'_>,
        depth: usize,
    ) -> Told<Option<Found<'a>>> {
        if depth > 16 {
            return Ok(None);
        }
        let expr = bare(expr);
        if let Expr::Tuple(parts) = expr {
            for part in &parts.elems {
                if let Some(found) = self.search(within.clone(), part, asked, depth + 1)? {
                    return Ok(Some(found));
                }
            }
            return Ok(None);
        }
        let (root, calls) = chain(expr);
        let field = asked.field.first().map_or_default(String::as_str);
        let place = matches!(asked.component, "Transform2d" | "Transform3d") && field == "position";
        let taking = within.taking(taken(asked.component));
        let said = |arg: Option<&&'a Expr>, followed| {
            Ok(arg.map(|arg| Found::Said(taking.clone(), arg, followed)))
        };
        // The last call has the last word.
        for call in calls.iter().rev() {
            let name = call.method.to_string();
            let args: Vec<_> = call.args.iter().collect();
            if name == "with" {
                for arg in &args {
                    if let Some(found) = self.search(within.clone(), arg, asked, depth + 1)? {
                        return Ok(Some(found));
                    }
                }
            } else if place && name == "at" {
                return said(axis(asked).and_then(|axis| args.get(axis)), 2);
            } else if place && name == "at_point" {
                return said(args.first(), 1);
            }
        }
        // Inside a constructor of the component, `Self` is its name.
        let is_it =
            |name: &str| name == asked.component || name == "Self" && within.given.is_some();
        let set = set_by(&calls, asked);
        let of_component = match root {
            Expr::Call(call) => {
                let Expr::Path(path) = &*call.func else {
                    return Ok(None);
                };
                let (of, name) = two(&path.path);
                let args: Vec<_> = call.args.iter().collect();
                if is_it(&of) {
                    if set.is_some() {
                        return said(set.as_ref(), 1);
                    }
                    if place && name == "at" {
                        return said(axis(asked).and_then(|axis| args.get(axis)), 2);
                    }
                    if place && name == "from" {
                        return said(args.first(), 1);
                    }
                    if let Some(at) = argument(&of, &name, field) {
                        return said(args.get(at), 1);
                    }
                    if let Some((within, tail)) = self.constructor(&within, asked, &name, &args)? {
                        let found = self.search(within.clone(), tail, asked, depth + 1)?;
                        return found.map(Some).ok_or_else(|| self.works_out(&within, tail));
                    }
                    if let Some(arg) = only(&args, asked) {
                        let mut within = taking.clone();
                        within.shared.push(format!(
                            "{} of {of}::{name} is only taken for its {field}, because it is the same number",
                            words(arg, &self.files[within.file].text)
                        ));
                        return Ok(Some(Found::Said(within, arg, 1)));
                    }
                    true
                } else if of.is_empty() && is_it(&name) {
                    let arg = field.parse::<usize>().ok().and_then(|at| args.get(at));
                    return Ok(arg.map(|arg| Found::Said(within.taking(Whole::ITS_OWN), arg, 1)));
                } else if args.is_empty()
                    && let Some((within, tail)) = self.function(&within, &name)
                {
                    return self.search(within, tail, asked, depth + 1);
                } else {
                    // `PrefabDef::new((..))` and its like hold what they are given.
                    if name == "new" {
                        for arg in &args {
                            if let Some(found) =
                                self.search(within.clone(), arg, asked, depth + 1)?
                            {
                                return Ok(Some(found));
                            }
                        }
                    }
                    false
                }
            }
            Expr::Struct(made) if is_it(&last(&made.path)) => {
                if set.is_some() {
                    return said(set.as_ref(), 1);
                }
                let own = made.fields.iter().find(|one| match &one.member {
                    syn::Member::Named(name) => name == field,
                    syn::Member::Unnamed(at) => at.index.to_string() == field,
                });
                if let Some(own) = own {
                    return Ok(Some(Found::Said(
                        within.taking(Whole::ITS_OWN),
                        &own.expr,
                        1,
                    )));
                }
                if let Some(rest) = &made.rest {
                    return Ok(match self.search(within, rest, asked, depth + 1)? {
                        // A call would go after the rest, and not after the braces.
                        Some(Found::Unsaid(within, _)) => Some(Found::Unsaid(within, rest)),
                        found => found,
                    });
                }
                false
            }
            Expr::Path(path) => {
                let behind = self.behind(&within, &path.path);
                if set.is_some()
                    && (two(&path.path).0 == asked.component
                        || matches!(&behind, Ok(Some((_, from))) if makes(from, asked.component)))
                {
                    return said(set.as_ref(), 1);
                }
                let function = || self.function(&within, &last(&path.path));
                if let Some((within, from)) = behind?.or_else(function) {
                    return self.search(within, from, asked, depth + 1);
                }
                two(&path.path).0 == asked.component
            }
            _ => false,
        };
        Ok(of_component.then_some(Found::Unsaid(within, expr)))
    }

    /// The expression that a function without arguments ends with.
    fn function<'a>(&'a self, within: &Within<'a>, name: &str) -> Option<(Within<'a>, &'a Expr)> {
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let named = Functions::all(&file.rust)
                .into_iter()
                .filter(|one| one.sig.ident == name && one.sig.inputs.is_empty());
            found.extend(named.map(|one| (at, &*one.block)));
        }
        let [(file, body)] = found[..] else {
            return None;
        };
        let there = Within {
            file,
            body: Some(body),
            given: None,
            ..within.by(name, self.names.reads(name))
        };
        Some((there, tail(body)?))
    }

    /// What the maker's own `Health::full(100)` ends with, and what this call of it gives.
    fn constructor<'a>(
        &'a self,
        within: &Within<'a>,
        asked: &Asked<'_>,
        name: &str,
        args: &[&'a Expr],
    ) -> Told<Option<(Within<'a>, &'a Expr)>> {
        let called = format!("{}::{name}", asked.component);
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let named = Methods::of(asked.component, &file.rust)
                .into_iter()
                .filter(|one| one.sig.ident == name && one.sig.receiver().is_none());
            found.extend(named.map(|one| (at, one)));
        }
        let [(file, made)] = found[..] else {
            return match found.len() {
                0 => Ok(None),
                many => Err(format!("src has {many} functions called {called}")),
            };
        };
        let parameters = made.sig.inputs.iter().filter_map(|input| match input {
            syn::FnArg::Typed(one) => match &*one.pat {
                Pat::Ident(name) if name.mutability.is_none() => {
                    Some((name.ident.to_string(), &*one.ty))
                }
                // One that is taken apart or changed is followed no further.
                _ => Some((String::new(), &*one.ty)),
            },
            syn::FnArg::Receiver(_) => None,
        });
        let reads = self.names.reads(&called) + self.names.reads(&format!("Self::{name}"));
        let there = Within {
            file,
            body: Some(&made.block),
            given: Some(Rc::new(Given {
                name: called.clone(),
                parameters: parameters.collect(),
                arguments: args.to_vec(),
                from: within.clone(),
            })),
            ..within.by(&called, reads)
        };
        let tail = tail(&made.block).ok_or_else(|| {
            let line = made.sig.ident.span().start().line;
            let file = self.files[file].path.display();
            format!("{file}:{line} works it out, in {called}")
        })?;
        Ok(Some((there, tail)))
    }

    /// What a name stands for, and where that is written: a plain `let`, what a call gave a parameter, or a
    /// constant.
    fn behind<'a>(
        &'a self,
        within: &Within<'a>,
        path: &syn::Path,
    ) -> Told<Option<(Within<'a>, &'a Expr)>> {
        let name = last(path);
        if path.segments.len() == 1
            && let Some(body) = within.body
        {
            if let Some((said, of)) = local(body, &name)? {
                let reads = Names::of_block(body).reads(&name);
                let whole = match of {
                    Some(of) => numbers_of(of),
                    // Nothing says what else reads it, so its type may be any.
                    None if reads > 1 => Whole::unknown(),
                    None => within.whole.clone(),
                };
                return Ok(Some((within.by(&name, reads).taking(whole), said)));
            }
            if let Some(given) = &within.given
                && let Some(at) = given.parameters.iter().position(|(one, _)| *one == name)
            {
                let reads = Names::of_block(body).reads(&name);
                let there = given.from.by(&format!("{name} of {}", given.name), reads);
                let whole = numbers_of(given.parameters[at].1);
                let said = given.arguments.get(at).copied();
                return Ok(said.map(|said| (there.taking(whole), said)));
            }
        }
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let constants = Constants::called(&name, &file.rust);
            found.extend(constants.into_iter().map(|(said, of)| (at, said, of)));
        }
        if found.len() > 1 {
            found.retain(|(at, ..)| *at == within.file);
        }
        let [(file, said, of)] = found[..] else {
            return Ok(None);
        };
        if self.names.is_a_length(&name) {
            return Err(format!(
                "it comes from {name}, which is the length of a list as well"
            ));
        }
        let there = Within {
            file,
            body: None,
            given: None,
            whole: numbers_of(of),
            ..within.by(&name, self.names.reads(&name))
        };
        Ok(Some((there, said)))
    }

    /// Follow an expression to the number that it is.
    fn value<'a>(
        &'a self,
        within: &Within<'a>,
        said: &'a Expr,
        asked: &Asked<'_>,
        followed: usize,
    ) -> Told<Spot> {
        let rest = &asked.field[followed.min(asked.field.len())..];
        let mut spot = self.to(within, said, asked, rest, 0)?;
        // What nobody can have meant is not written without a word.
        if let (Ok(says), Some(was)) = (spot.says.replace('_', "").parse::<f64>(), asked.was())
            && matches!(spot.form, Form::Number { .. })
            && !near(says, was)
        {
            let differs = format!(
                "the source says {}, and it was {} when it was taken hold of",
                spot.says,
                number_of(was)
            );
            let also = spot.also.take().into_iter().chain([differs]);
            spot.also = Some(also.collect::<Vec<_>>().join(", and "));
        }
        Ok(spot)
    }

    /// The number that an expression in a file is, for a setting.
    pub(super) fn scalar<'a>(&'a self, within: &Within<'a>, said: &'a Expr) -> Told<Spot> {
        let asked = Asked {
            component: "",
            field: &[],
            held: &Value::Null,
        };
        self.value(within, said, &asked, 0)
    }

    fn found(&self, within: &Within<'_>, said: &Expr, form: Form) -> Spot {
        Spot {
            also: within.also(),
            ..self.spot(within.file, said, form)
        }
    }

    /// Why an expression is no number that another can take the place of.
    fn works_out(&self, within: &Within<'_>, expr: &Expr) -> String {
        let text = &self.files[within.file];
        let line = expr.span().start().line;
        let (path, said) = (text.path.display(), words(expr, &text.text));
        if matches!(expr, Expr::Lit(lit) if matches!(lit.lit, Lit::Str(_))) {
            return format!("{path}:{line} says {said}, and Keep writes no text");
        }
        format!("{path}:{line} works it out: {said}")
    }

    /// Where a call goes that says a field which has its usual value so far.
    fn addition(&self, within: &Within<'_>, made: &Expr, asked: &Asked<'_>) -> Told<Spot> {
        let field = asked.field.join(".");
        // A lamp's calls take any number, and the others an `f32`.
        let form = if asked.component.starts_with("Light") {
            Form::Fresh
        } else {
            Form::Number { whole: Whole::Any }
        };
        let mut spot = self.found(within, made, form);
        if !can_add(asked.component, &field) {
            return Err(format!(
                "{} says nothing of {field}, so it has the usual one",
                spot.at()
            ));
        }
        let text = &self.files[within.file].text;
        let (_, calls) = chain(made);
        // A chain that has a line for each call gets another line.
        let line = calls.last().map(|call| {
            let dot = call.dot_token.span().byte_range().start;
            let start = text[..dot].rfind('\n').map_or(0, |at| at + 1);
            &text[start..dot]
        });
        let line = line.filter(|before| before.trim().is_empty());
        let before = line.map_or_default(|indent| format!("\n{indent}"));
        let held = |name: &str| asked.held[name].as_f64().map_or_default(number_of);
        spot.around = match field.as_str() {
            "sun_height" => [
                format!("{before}.sun("),
                format!(", {})", point(&held("sun_bearing"))),
            ],
            "sun_bearing" => [
                format!("{before}.sun({}, ", point(&held("sun_height"))),
                ")".into(),
            ],
            _ => [format!("{before}.{field}("), ")".into()],
        };
        spot.line = made.span().end().line;
        spot.range = spot.range.end..spot.range.end;
        spot.says = String::new();
        Ok(spot)
    }
}

/// A number that an `f32` is written with.
fn point(number: &str) -> String {
    if number.contains('.') {
        number.to_owned()
    } else {
        format!("{number}.0")
    }
}

/// Which of x, y and z a field of a place is.
fn axis(asked: &Asked<'_>) -> Option<usize> {
    ["x", "y", "z"]
        .iter()
        .position(|name| asked.field.get(1).is_some_and(|field| field == name))
}

/// What the call of a chain that sets the field is given, the last one first.
fn set_by<'a>(calls: &[&'a syn::ExprMethodCall], asked: &Asked<'_>) -> Option<&'a Expr> {
    let field = asked.field.first()?;
    calls.iter().rev().find_map(|call| {
        let at = setter(asked.component, &call.method.to_string(), field)?;
        call.args.iter().nth(at)
    })
}

/// Whether an expression starts with a component of this type.
fn makes(from: &Expr, component: &str) -> bool {
    match chain(bare(from)).0 {
        Expr::Call(call) => {
            matches!(&*call.func, Expr::Path(path) if two(&path.path).0 == component)
        }
        Expr::Struct(made) => last(&made.path) == component,
        Expr::Path(path) => two(&path.path).0 == component,
        _ => false,
    }
}

/// The expression that a function ends with.
fn tail(body: &Block) -> Option<&Expr> {
    match body.stmts.last() {
        Some(Stmt::Expr(tail, None)) => Some(tail),
        _ => None,
    }
}

/// The one written argument that is what the field was, of a call whose arguments are not known.
fn only<'a>(args: &[&'a Expr], asked: &Asked<'_>) -> Option<&'a Expr> {
    let was = asked.was().filter(|_| asked.field.len() == 1)?;
    let mut same = args
        .iter()
        .filter(|arg| number(arg).is_some_and(|value| near(value, was)));
    same.next().filter(|_| same.next().is_none()).copied()
}

impl Sources {
    fn to<'a>(
        &'a self,
        within: &Within<'a>,
        expr: &'a Expr,
        asked: &Asked<'_>,
        rest: &[String],
        depth: usize,
    ) -> Told<Spot> {
        let expr = bare(expr);
        let refused = || self.works_out(within, expr);
        if depth > 16 {
            return Err(refused());
        }
        if rest.is_empty() && number(expr).is_some() {
            let whole = within.whole.clone();
            return Ok(self.found(within, expr, Form::Number { whole }));
        }
        if rest.is_empty()
            && let Expr::Lit(lit) = expr
            && matches!(lit.lit, Lit::Bool(_))
        {
            return Ok(self.found(within, expr, Form::Flag));
        }
        let part = rest.first().map(String::as_str);
        // One part of it is what is asked for, which stands where a number without a point is this.
        let on = |said: Option<&'a Expr>, whole: Whole| match said {
            Some(said) => self.to(&within.taking(whole), said, asked, &rest[1..], depth + 1),
            None => Err(refused()),
        };
        match expr {
            Expr::Path(path)
                if path.path.segments.len() == 1
                    || last(&path.path).chars().all(|c| !c.is_ascii_lowercase()) =>
            {
                if two(&path.path).0 == "Color" {
                    let form = colour(asked, part).ok_or_else(refused)?;
                    return Ok(self.found(within, expr, form));
                }
                if let Some((there, said)) = self.behind(within, &path.path)? {
                    return self.to(&there, said, asked, rest, depth + 1);
                }
                self.row(within, &last(&path.path), asked, rest, depth)
                    .unwrap_or_else(|| Err(refused()))
            }
            Expr::Struct(made) => {
                let named = |one: &&syn::FieldValue| matches!(&one.member, syn::Member::Named(name) if part.is_some_and(|part| name == part));
                let said = made.fields.iter().find(named);
                on(said.map(|said| &said.expr), Whole::ITS_OWN)
            }
            Expr::Array(parts) => {
                let said = part.and_then(|part| parts.elems.iter().nth(part.parse().ok()?));
                on(said, within.whole.clone())
            }
            Expr::Call(call) => {
                let Expr::Path(path) = &*call.func else {
                    return Err(refused());
                };
                let (of, name) = two(&path.path);
                let at = |at: Option<usize>| call.args.iter().nth(at?);
                match (of.as_str(), name.as_str(), part) {
                    ("", "num" | "seconds", None)
                    | ("Num", "from" | "lit", None)
                    | ("Seconds", "lit", None)
                        if call.args.len() == 1 =>
                    {
                        let there = within.taking(Whole::Any);
                        self.to(&there, &call.args[0], asked, rest, depth + 1)
                    }
                    ("", "vec2" | "vec3", Some(part))
                    | ("Vec2" | "Vec3", "lit" | "new", Some(part)) => {
                        let axis = ["x", "y", "z"].iter().position(|name| *name == part);
                        on(at(axis), Whole::Any)
                    }
                    ("Color", "rgb" | "rgba" | "srgb", Some(part)) => {
                        let mut spot = on(at(part.parse().ok()), Whole::Any)?;
                        if name == "srgb" {
                            spot.form = Form::Curved;
                        }
                        Ok(spot)
                    }
                    ("Color", "hex", Some(part)) => {
                        let channel = part.parse::<usize>().ok().filter(|at| *at < 3);
                        let said = at(Some(0)).filter(|said| matches!(bare(said), Expr::Lit(_)));
                        let (Some(channel), Some(said)) = (channel, said) else {
                            return Err(refused());
                        };
                        Ok(self.found(within, bare(said), Form::Hex { channel }))
                    }
                    _ => Err(refused()),
                }
            }
            Expr::MethodCall(call) if call.method == "into" => {
                let there = within.taking(Whole::Any);
                self.to(&there, &call.receiver, asked, rest, depth + 1)
            }
            _ => Err(refused()),
        }
    }

    /// The row of the table that made this thing, where a loop over it gives the name.
    fn row<'a>(
        &'a self,
        within: &Within<'a>,
        name: &str,
        asked: &Asked<'_>,
        rest: &[String],
        depth: usize,
    ) -> Option<Told<Spot>> {
        let (over, at) = Loops::of(within.body?)
            .into_iter()
            .find_map(|over| Some((over, bound(&over.pat, name)?)))?;
        let mut table = bare(&over.expr);
        if let Expr::MethodCall(call) = table
            && matches!(call.method.to_string().as_str(), "iter" | "into_iter")
        {
            table = bare(&call.receiver);
        }
        // The numbers of a table are of one type, so one with a point has no place among whole ones.
        let mut there = within.taking(Whole::ITS_OWN);
        let mut called = String::from("the table");
        if let Expr::Path(path) = table {
            let (file, said) = match self.behind(&there, &path.path) {
                Ok(found) => found?,
                Err(why) => return Some(Err(why)),
            };
            called = last(&path.path);
            (there, table) = (file, bare(said));
        }
        let refused = |why: &str| Some(Err(format!("it comes from a loop over {called}, {why}")));
        let Expr::Array(rows) = table else {
            return refused("which is no list that is written out");
        };
        // Its other coordinates tell the rows apart that say the same here.
        let known = held_by(within.body, asked, &over.pat);
        let fits = |row: &&'a Expr| {
            known.iter().all(|(at, was)| {
                let there = within_row(row, at).and_then(number);
                there.is_some_and(|there| near(there, *was))
            })
        };
        let same: Vec<_> = rows.elems.iter().filter(fits).collect();
        let row = match same[..] {
            _ if known.is_empty() => return refused("and nothing says from which row"),
            [row] => row,
            [] => return refused("and no row of it says where it was"),
            _ => return refused("and more than one row of it says the same"),
        };
        // The row is this thing's alone, whatever else the line made.
        there.others = None;
        Some(self.to(&there, within_row(row, &at)?, asked, rest, depth + 1))
    }
}

/// A colour by its name, which another one takes the place of.
fn colour(asked: &Asked<'_>, part: Option<&str>) -> Option<Form> {
    let channel = part?.parse::<usize>().ok().filter(|at| *at < 3)?;
    let mut held = asked.held;
    for part in &asked.field[..asked.field.len() - 1] {
        held = &held[part.as_str()];
    }
    let light = [0, 1, 2].map(|at| held[at].as_f64().unwrap_or_default());
    Some(Form::Colour { channel, light })
}

/// The numbers of the thing that the names of a loop's pattern gave it.
fn held_by(body: Option<&Block>, asked: &Asked<'_>, pattern: &Pat) -> Vec<(Vec<usize>, f64)> {
    let place = matches!(asked.component, "Transform2d" | "Transform3d");
    let calls = body.filter(|_| place).map_or_default(Places::of);
    let of_places = calls
        .into_iter()
        .flat_map(|args| ["x", "y", "z"].into_iter().zip(args));
    let mut known: Vec<_> = of_places
        .filter_map(|(axis, arg)| {
            let Expr::Path(path) = bare(arg) else {
                return None;
            };
            Some((
                bound(pattern, &last(&path.path))?,
                asked.held["position"][axis].as_f64()?,
            ))
        })
        .collect();
    known.sort_by(|one, other| one.0.cmp(&other.0));
    known.dedup_by(|one, other| one.0 == other.0);
    known
}

/// Where a pattern binds a name: the place in the tuple or the list, from the outside in.
fn bound(pattern: &Pat, name: &str) -> Option<Vec<usize>> {
    let of = |parts: &syn::punctuated::Punctuated<Pat, syn::Token![,]>| {
        parts.iter().enumerate().find_map(|(at, part)| {
            let mut inner = bound(part, name)?;
            inner.insert(0, at);
            Some(inner)
        })
    };
    match pattern {
        Pat::Ident(one) => (one.ident == name).then(Vec::new),
        Pat::Tuple(parts) => of(&parts.elems),
        Pat::Slice(parts) => of(&parts.elems),
        Pat::Reference(inner) => bound(&inner.pat, name),
        Pat::Paren(inner) => bound(&inner.pat, name),
        _ => None,
    }
}

fn within_row<'a>(mut row: &'a Expr, at: &[usize]) -> Option<&'a Expr> {
    for &part in at {
        row = match bare(row) {
            Expr::Tuple(parts) => parts.elems.iter().nth(part)?,
            Expr::Array(parts) => parts.elems.iter().nth(part)?,
            _ => return None,
        };
    }
    Some(row)
}

/// What a plain `let` gives a name in this function, and the type that it writes for it.
fn local<'a>(body: &'a Block, name: &str) -> Told<Option<(&'a Expr, Option<&'a Type>)>> {
    match Locals::called(name, body)[..] {
        [] => Ok(None),
        [Some(said)] => Ok(Some(said)),
        [None] => Err(format!(
            "it comes from {name}, which the function changes as it goes"
        )),
        _ => Err(format!(
            "it comes from {name}, which the function says more than once"
        )),
    }
}

/// The constant that a `prefabs!` list gives a prefab.
fn prefab_constant(file: &syn::File, name: &str) -> Option<String> {
    fn search(tokens: TokenStream, name: &str) -> Option<String> {
        let mut constant = None;
        let mut after = false;
        for token in tokens {
            match token {
                TokenTree::Ident(word) if word == "const" => after = true,
                TokenTree::Ident(word) if after => {
                    (constant, after) = (Some(word.to_string()), false);
                }
                TokenTree::Literal(said) => {
                    if said.to_string().trim_matches('"') == name {
                        return constant;
                    }
                }
                TokenTree::Group(group) => {
                    if let Some(found) = search(group.stream(), name) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    file.items.iter().find_map(|item| match item {
        syn::Item::Macro(list) if list.mac.path.is_ident("prefabs") => {
            search(list.mac.tokens.clone(), name)
        }
        _ => None,
    })
}
