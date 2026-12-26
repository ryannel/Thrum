//! Follow a value from the call that made something to the number that says it: through constants, plain
//! `let`s, a function without arguments and the row of a table that a loop goes over.

use proc_macro2::{Span, TokenStream, TokenTree};
use serde_json::Value;
use syn::{
    Block, Expr, Lit, Pat, Stmt,
    spanned::Spanned as _,
    visit::{self, Visit},
};

use super::{Form, Sources, Spot, Thing, near, number_of};

type Told<T> = Result<T, String>;

/// Where an expression stands: its file, and the function whose `let`s and loops it sees.
#[derive(Clone, Copy)]
pub(super) struct Within<'a> {
    file: usize,
    body: Option<&'a Block>,
}

impl Within<'_> {
    pub(super) const fn file(file: usize) -> Self {
        Self { file, body: None }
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

fn last(path: &syn::Path) -> String {
    path.segments
        .last()
        .map_or_default(|part| part.ident.to_string())
}

/// `Transform3d` and `at` of `Transform3d::at`.
fn two(path: &syn::Path) -> (String, String) {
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
        let of_line = (thing.of_line, "came from the same line");
        for (within, bundle) in self.spawns(thing)? {
            match self.search(within, bundle, &asked, 0)? {
                Some(Found::Said(within, said, rest)) => {
                    return self.value(within, said, &asked, rest, of_line);
                }
                Some(Found::Unsaid(within, made)) => unsaid = unsaid.or(Some((within, made))),
                None => {}
            }
        }
        if let Some(name) = &thing.prefab
            && let Some((within, bundle)) = self.prefab(name)
        {
            match self.search(within, bundle, &asked, 0)? {
                Some(Found::Said(within, said, rest)) => {
                    let others = (thing.of_prefab, "are of the same prefab");
                    return self.value(within, said, &asked, rest, others);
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
        self.addition(within, made, &asked)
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
        let field = [field.to_owned()];
        let asked = Asked {
            component,
            field: &field,
            held,
        };
        let Some((file, line)) = line else {
            return Err(format!(
                "no line of src names it. Write `{usual}` there, and it has a place"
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
        let within = Within {
            file: at,
            body: *body,
        };
        match self.search(within, said, &asked, 0)? {
            Some(Found::Said(within, said, rest)) => {
                self.value(within, said, &asked, rest, (1, ""))
            }
            Some(Found::Unsaid(within, made)) => self.addition(within, made, &asked),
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
        for (at, file) in self.files.iter().enumerate() {
            let mut calls = Calls {
                line: None,
                body: None,
                found: Vec::new(),
            };
            calls.visit_file(&file.rust);
            for (_, body, args) in calls
                .found
                .into_iter()
                .filter(|(call, ..)| call == "resource")
            {
                let within = Within { file: at, body };
                let Some(given) = args.first() else { continue };
                if let Some(Found::Said(within, said, rest)) =
                    self.search(within, given, &asked, 0)?
                {
                    return self.value(within, said, &asked, rest, (1, ""));
                }
            }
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
                found.extend(args.into_iter().map(|arg| (Within { file: at, body }, arg)));
            }
            return Ok(found);
        }
        // A player's character is made by the SDK, from what one call of the scene names.
        for (at, file) in self.files.iter().enumerate() {
            let mut calls = Calls {
                line: None,
                body: None,
                found: Vec::new(),
            };
            calls.visit_file(&file.rust);
            let players = calls
                .found
                .into_iter()
                .filter(|(name, ..)| name == "players.spawn");
            found.extend(players.flat_map(|(_, body, args)| {
                args.into_iter()
                    .map(move |arg| (Within { file: at, body }, arg))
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
            let mut calls = Calls {
                line: None,
                body: None,
                found: Vec::new(),
            };
            calls.visit_file(&file.rust);
            for (call, body, args) in calls.found {
                if call == "prefab"
                    && let [Expr::Path(path), bundle] = args[..]
                    && last(&path.path) == constant
                {
                    found.push((Within { file: at, body }, bundle));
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
                if let Some(found) = self.search(within, part, asked, depth + 1)? {
                    return Ok(Some(found));
                }
            }
            return Ok(None);
        }
        let (root, calls) = chain(expr);
        let field = asked.field.first().map_or_default(String::as_str);
        let place = matches!(asked.component, "Transform2d" | "Transform3d") && field == "position";
        // The last call has the last word.
        for call in calls.iter().rev() {
            let name = call.method.to_string();
            let args: Vec<_> = call.args.iter().collect();
            if name == "with" {
                for arg in &args {
                    if let Some(found) = self.search(within, arg, asked, depth + 1)? {
                        return Ok(Some(found));
                    }
                }
            } else if place && name == "at" {
                return Ok(axis(asked)
                    .and_then(|axis| args.get(axis))
                    .map(|arg| Found::Said(within, arg, 2)));
            } else if place && name == "at_point" {
                return Ok(args.first().map(|arg| Found::Said(within, arg, 1)));
            }
        }
        let of_component = match root {
            Expr::Call(call) => match &*call.func {
                Expr::Path(path) => {
                    let (of, name) = two(&path.path);
                    let args: Vec<_> = call.args.iter().collect();
                    if of == asked.component {
                        if let Some(set) = set_by(within, &calls, asked) {
                            return Ok(Some(set));
                        }
                        if place && name == "at" {
                            return Ok(axis(asked)
                                .and_then(|axis| args.get(axis))
                                .map(|arg| Found::Said(within, arg, 2)));
                        }
                        if place && name == "from" {
                            return Ok(args.first().map(|arg| Found::Said(within, arg, 1)));
                        }
                        let known =
                            argument(&of, &name, field).and_then(|at| args.get(at).copied());
                        if let Some(arg) = known.or_else(|| only(&args, asked)) {
                            return Ok(Some(Found::Said(within, arg, 1)));
                        }
                        true
                    } else if name == asked.component && of.is_empty() {
                        let arg = field.parse::<usize>().ok().and_then(|at| args.get(at));
                        return Ok(arg.map(|arg| Found::Said(within, arg, 1)));
                    } else if args.is_empty()
                        && let Some((within, tail)) = self.function(&name)
                    {
                        return self.search(within, tail, asked, depth + 1);
                    } else if name == "new" {
                        // `PrefabDef::new((..))` and its like hold what they are given.
                        for arg in &args {
                            if let Some(found) = self.search(within, arg, asked, depth + 1)? {
                                return Ok(Some(found));
                            }
                        }
                        false
                    } else {
                        false
                    }
                }
                _ => false,
            },
            Expr::Struct(made) if last(&made.path) == asked.component => {
                if let Some(set) = set_by(within, &calls, asked) {
                    return Ok(Some(set));
                }
                let said = made.fields.iter().find(|one| match &one.member {
                    syn::Member::Named(name) => name == field,
                    syn::Member::Unnamed(at) => at.index.to_string() == field,
                });
                if let Some(said) = said {
                    return Ok(Some(Found::Said(within, &said.expr, 1)));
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
                let name = last(&path.path);
                if let Some(set) = set_by(within, &calls, asked)
                    && self.makes(within, root, asked.component)
                {
                    return Ok(Some(set));
                }
                if let Some(said) = local(within, &name)? {
                    return self.search(within, said, asked, depth + 1);
                }
                if let Some((within, tail)) = self.function(&name) {
                    return self.search(within, tail, asked, depth + 1);
                }
                match self.constant(within, &name) {
                    Ok((within, said, _)) => return self.search(within, said, asked, depth + 1),
                    Err(_) => two(&path.path).0 == asked.component,
                }
            }
            _ => false,
        };
        Ok(of_component.then_some(Found::Unsaid(within, expr)))
    }

    /// Whether a name stands for a component of this type.
    fn makes(&self, within: Within<'_>, name: &Expr, component: &str) -> bool {
        let Expr::Path(path) = name else {
            return false;
        };
        let said = last(&path.path);
        let from = local(within, &said)
            .ok()
            .flatten()
            .or_else(|| self.constant(within, &said).ok().map(|(_, said, _)| said));
        from.is_some_and(|from| match chain(bare(from)).0 {
            Expr::Call(call) => {
                matches!(&*call.func, Expr::Path(path) if two(&path.path).0 == component)
            }
            Expr::Struct(made) => last(&made.path) == component,
            Expr::Path(path) => two(&path.path).0 == component,
            _ => false,
        })
    }

    /// The expression that a function without arguments ends with.
    fn function(&self, name: &str) -> Option<(Within<'_>, &Expr)> {
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let mut functions = Functions(Vec::new());
            functions.visit_file(&file.rust);
            let named = functions
                .0
                .into_iter()
                .filter(|one| one.sig.ident == name && one.sig.inputs.is_empty());
            found.extend(named.map(|one| (at, &*one.block)));
        }
        let [(at, body)] = found[..] else {
            return None;
        };
        let Some(Stmt::Expr(tail, None)) = body.stmts.last() else {
            return None;
        };
        Some((
            Within {
                file: at,
                body: Some(body),
            },
            tail,
        ))
    }

    /// The expression of a constant, and in how many places its name stands beside that.
    fn constant(&self, within: Within<'_>, name: &str) -> Told<(Within<'_>, &Expr, usize)> {
        let mut found = Vec::new();
        for (at, file) in self.files.iter().enumerate() {
            let mut constants = Constants {
                name,
                found: Vec::new(),
            };
            constants.visit_file(&file.rust);
            found.extend(constants.found.into_iter().map(|said| (at, said)));
        }
        if found.len() > 1 {
            found.retain(|(at, _)| *at == within.file);
        }
        let [(at, said)] = found[..] else {
            return Err(format!("no constant of src is called {name}"));
        };
        let uses = self.files.iter().map(|file| {
            let mut imports = Imports { name, count: 0 };
            imports.visit_file(&file.rust);
            let all = file.text.parse().map_or(0, |tokens| count(tokens, name));
            all - imports.count
        });
        Ok((
            Within::file(at),
            said,
            uses.sum::<usize>().saturating_sub(1),
        ))
    }

    /// Follow an expression to the number that it is.
    fn value(
        &self,
        within: Within<'_>,
        said: &Expr,
        asked: &Asked<'_>,
        followed: usize,
        others: (u64, &str),
    ) -> Told<Spot> {
        let rest = &asked.field[followed.min(asked.field.len())..];
        let mut follow = Follow {
            sources: self,
            asked,
            also: Vec::new(),
            row: false,
        };
        let mut spot = follow.to(within, said, rest, 0)?;
        let Follow { mut also, row, .. } = follow;
        if others.0 > 1 && !row {
            let (many, how) = others;
            also.push(format!(
                "{} others {how} and get it too, at the next start of the scene",
                many - 1
            ));
        }
        // What nobody can have meant is not written without a word.
        if let (Ok(says), Some(was)) = (spot.says.replace('_', "").parse::<f64>(), asked.was())
            && matches!(spot.form, Form::Number { .. })
            && !near(says, was)
        {
            also.push(format!(
                "the source says {}, and it was {} when it was taken hold of",
                spot.says,
                number_of(was)
            ));
        }
        spot.also = (!also.is_empty()).then(|| also.join(", and "));
        Ok(spot)
    }

    /// The number that an expression in a file is, for a setting.
    pub(super) fn scalar(&self, within: Within<'_>, said: &Expr) -> Told<Spot> {
        let asked = Asked {
            component: "",
            field: &[],
            held: &Value::Null,
        };
        self.value(within, said, &asked, 0, (1, ""))
    }

    /// Where a call goes that says a field which has its usual value so far.
    fn addition(&self, within: Within<'_>, made: &Expr, asked: &Asked<'_>) -> Told<Spot> {
        let field = asked.field.join(".");
        // A lamp's calls take any number, and the others an `f32`.
        let form = if asked.component.starts_with("Light") {
            Form::Fresh
        } else {
            Form::Number { whole_only: false }
        };
        let mut spot = self.at(within.file, made.span(), form);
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

/// The call of a chain that sets the field, the last one first.
fn set_by<'a>(
    within: Within<'a>,
    calls: &[&'a syn::ExprMethodCall],
    asked: &Asked<'_>,
) -> Option<Found<'a>> {
    let field = asked.field.first()?;
    calls.iter().rev().find_map(|call| {
        let at = setter(asked.component, &call.method.to_string(), field)?;
        call.args
            .iter()
            .nth(at)
            .map(|arg| Found::Said(within, arg, 1))
    })
}

/// The one written argument that is what the field was, of a call whose arguments are not known.
fn only<'a>(args: &[&'a Expr], asked: &Asked<'_>) -> Option<&'a Expr> {
    let was = asked.was().filter(|_| asked.field.len() == 1)?;
    let mut same = args
        .iter()
        .filter(|arg| number(arg).is_some_and(|value| near(value, was)));
    same.next().filter(|_| same.next().is_none()).copied()
}

struct Follow<'s, 'v> {
    sources: &'s Sources,
    asked: &'s Asked<'v>,
    also: Vec<String>,
    /// Whether it came to a row of a table, which is this thing's alone.
    row: bool,
}

impl<'s> Follow<'s, '_> {
    fn to(
        &mut self,
        within: Within<'s>,
        expr: &'s Expr,
        rest: &[String],
        depth: usize,
    ) -> Told<Spot> {
        let expr = bare(expr);
        let from = || {
            let text = &self.sources.files[within.file];
            let line = expr.span().start().line;
            format!(
                "{}:{line} works it out: {}",
                text.path.display(),
                words(expr, &text.text)
            )
        };
        if depth > 16 {
            return Err(from());
        }
        if rest.is_empty() && number(expr).is_some() {
            // A table and a field of whole numbers take no others. What the SDK's own calls take, they convert.
            let whole_only = self.row || !self.converts(within, expr);
            return Ok(self
                .sources
                .spot(within.file, expr, Form::Number { whole_only }));
        }
        if rest.is_empty()
            && let Expr::Lit(lit) = expr
            && matches!(lit.lit, Lit::Bool(_))
        {
            return Ok(self.sources.spot(within.file, expr, Form::Flag));
        }
        match expr {
            Expr::Path(path)
                if path.path.segments.len() == 1
                    || last(&path.path).chars().all(|c| !c.is_ascii_lowercase()) =>
            {
                self.named(within, path, rest, depth)
                    .unwrap_or_else(|| Err(from()))
            }
            Expr::Struct(made) => {
                let said = rest.first().and_then(|part| {
                    made.fields
                        .iter()
                        .find(|one| matches!(&one.member, syn::Member::Named(name) if name == part))
                });
                said.map_or_else(
                    || Err(from()),
                    |said| self.to(within, &said.expr, &rest[1..], depth + 1),
                )
            }
            Expr::Array(parts) => {
                let said = rest
                    .first()
                    .and_then(|part| parts.elems.iter().nth(part.parse().ok()?));
                said.map_or_else(
                    || Err(from()),
                    |said| self.to(within, said, &rest[1..], depth + 1),
                )
            }
            Expr::Call(call) => {
                let Expr::Path(path) = &*call.func else {
                    return Err(from());
                };
                let (of, name) = two(&path.path);
                let args: Vec<_> = call.args.iter().collect();
                let part = rest.first().map(String::as_str);
                match (of.as_str(), name.as_str(), part) {
                    ("", "num" | "seconds", None)
                    | ("Num", "from" | "lit", None)
                    | ("Seconds", "lit", None)
                        if args.len() == 1 =>
                    {
                        self.to(within, args[0], rest, depth + 1)
                    }
                    ("", "vec2" | "vec3", Some(part))
                    | ("Vec2" | "Vec3", "lit" | "new", Some(part)) => {
                        let axis = ["x", "y", "z"].iter().position(|name| *name == part);
                        let said = axis.and_then(|axis| args.get(axis));
                        said.map_or_else(
                            || Err(from()),
                            |said| self.to(within, said, &rest[1..], depth + 1),
                        )
                    }
                    ("Color", "rgb" | "rgba" | "srgb", Some(part)) => {
                        let said = part.parse::<usize>().ok().and_then(|at| args.get(at));
                        let mut spot = said.map_or_else(
                            || Err(from()),
                            |said| self.to(within, said, &rest[1..], depth + 1),
                        )?;
                        if name == "srgb" {
                            spot.form = Form::Curved;
                        }
                        Ok(spot)
                    }
                    ("Color", "hex", Some(part)) => {
                        let channel = part.parse::<usize>().ok().filter(|at| *at < 3);
                        let said = args
                            .first()
                            .filter(|said| matches!(bare(said), Expr::Lit(_)));
                        let (Some(channel), Some(said)) = (channel, said) else {
                            return Err(from());
                        };
                        Ok(self
                            .sources
                            .spot(within.file, bare(said), Form::Hex { channel }))
                    }
                    _ => Err(from()),
                }
            }
            _ => Err(from()),
        }
    }

    /// Whether a whole number may become another one where it is written.
    fn converts(&self, _within: Within<'_>, _expr: &Expr) -> bool {
        // The field held a fraction, or a call of the SDK converts what it is given.
        matches!(
            (
                self.asked.component,
                self.asked.field.first().map(String::as_str)
            ),
            (
                "" | "Transform2d"
                    | "Transform3d"
                    | "Light2d"
                    | "Light3d"
                    | "Sky"
                    | "Look"
                    | "Camera3d",
                _
            )
        )
    }

    fn named(
        &mut self,
        within: Within<'s>,
        path: &'s syn::ExprPath,
        rest: &[String],
        depth: usize,
    ) -> Option<Told<Spot>> {
        let name = last(&path.path);
        if path.path.segments.len() == 1 {
            match local(within, &name) {
                Ok(Some(said)) => return Some(self.to(within, said, rest, depth + 1)),
                Err(why) => return Some(Err(why)),
                Ok(None) => {}
            }
            if let Some(found) = self.row(within, &name, rest, depth) {
                return Some(found);
            }
        }
        if two(&path.path).0 == "Color" {
            let channel = rest.first()?.parse::<usize>().ok().filter(|at| *at < 3)?;
            let mut held = self.asked.held;
            for part in &self.asked.field[..self.asked.field.len() - 1] {
                held = &held[part.as_str()];
            }
            let light = [0, 1, 2].map(|at| held[at].as_f64().unwrap_or_default());
            let spot = Expr::Path(path.clone());
            return Some(Ok(self.sources.spot(
                within.file,
                &spot,
                Form::Colour { channel, light },
            )));
        }
        let Ok((there, said, uses)) = self.sources.constant(within, &name) else {
            return None;
        };
        let found = self.to(there, said, rest, depth + 1);
        if uses > 1 {
            self.also.push(format!(
                "{name} is used in {uses} places, which all change with it"
            ));
        }
        Some(found)
    }

    /// The row of the table that made this thing, where a loop over it gives the name.
    fn row(
        &mut self,
        within: Within<'s>,
        name: &str,
        rest: &[String],
        depth: usize,
    ) -> Option<Told<Spot>> {
        let mut loops = Loops(Vec::new());
        loops.visit_block(within.body?);
        let (over, at) = loops
            .0
            .into_iter()
            .find_map(|over| Some((over, bound(&over.pat, name)?)))?;
        let mut table = bare(&over.expr);
        if let Expr::MethodCall(call) = table
            && matches!(call.method.to_string().as_str(), "iter" | "into_iter")
        {
            table = bare(&call.receiver);
        }
        let mut there = within;
        let mut called = String::from("the table");
        if let Expr::Path(path) = table {
            let (file, said, _) = self.sources.constant(within, &last(&path.path)).ok()?;
            called = last(&path.path);
            (there, table) = (file, bare(said));
        }
        let Expr::Array(rows) = table else {
            return Some(Err(format!(
                "it comes from a loop over {called}, which is no list that is written out"
            )));
        };
        // Its other coordinates tell the rows apart that say the same here.
        let known: Vec<_> = self.held_by(within, &over.pat).collect();
        let fits = |row: &&'s Expr| {
            known.iter().all(|(at, was)| {
                let there = within_row(row, at).and_then(number);
                there.is_some_and(|there| near(there, *was))
            })
        };
        let same: Vec<_> = rows.elems.iter().filter(fits).collect();
        let [row] = same[..] else {
            let why = if same.is_empty() {
                "no row of it says where it was"
            } else {
                "more than one row of it says the same"
            };
            return Some(Err(format!(
                "it comes from a loop over {called}, and {why}"
            )));
        };
        if known.is_empty() {
            return Some(Err(format!(
                "it comes from a loop over {called}, and nothing says from which row"
            )));
        }
        self.row = true;
        // A table of fractions takes one, and a table of whole numbers does not.
        let said = within_row(row, &at)?;
        let mut found = self.to(there, said, rest, depth + 1);
        if let Ok(spot) = &mut found {
            spot.form = match &spot.form {
                Form::Number { .. } => Form::Number {
                    whole_only: !spot.says.contains('.'),
                },
                other => other.clone(),
            };
        }
        Some(found)
    }

    /// The numbers of the thing that the names of a loop's pattern gave it.
    fn held_by(
        &self,
        within: Within<'s>,
        pattern: &'s Pat,
    ) -> impl Iterator<Item = (Vec<usize>, f64)> {
        let place = matches!(self.asked.component, "Transform2d" | "Transform3d");
        let mut calls = Places { found: Vec::new() };
        if place && let Some(body) = within.body {
            calls.visit_block(body);
        }
        let held = self.asked.held.clone();
        let of_places = calls
            .found
            .into_iter()
            .flat_map(|args| ["x", "y", "z"].into_iter().zip(args));
        let mut known: Vec<_> = of_places
            .filter_map(move |(axis, arg)| {
                let Expr::Path(path) = bare(arg) else {
                    return None;
                };
                Some((
                    bound(pattern, &last(&path.path))?,
                    held["position"][axis].as_f64()?,
                ))
            })
            .collect();
        known.sort_by(|one, other| one.0.cmp(&other.0));
        known.dedup_by(|one, other| one.0 == other.0);
        known.into_iter()
    }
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

/// What a plain `let` gives a name, in the function it stands in.
fn local<'a>(within: Within<'a>, name: &str) -> Told<Option<&'a Expr>> {
    let Some(body) = within.body else {
        return Ok(None);
    };
    let mut locals = Locals {
        name,
        found: Vec::new(),
    };
    locals.visit_block(body);
    match locals.found[..] {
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

/// How often a name stands in some source.
fn count(tokens: TokenStream, name: &str) -> usize {
    let each = tokens.into_iter().map(|token| match token {
        TokenTree::Ident(word) => usize::from(word == name),
        TokenTree::Group(group) => count(group.stream(), name),
        _ => 0,
    });
    each.sum()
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

/// The calls of methods in a file, or on one line of it, with the function round each.
struct Calls<'a> {
    line: Option<usize>,
    body: Option<&'a Block>,
    found: Vec<(String, Option<&'a Block>, Vec<&'a Expr>)>,
}

impl Calls<'_> {
    const fn at(line: usize) -> Self {
        Self {
            line: Some(line),
            body: None,
            found: Vec::new(),
        }
    }
}

impl<'a> Calls<'a> {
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

struct Functions<'a>(Vec<&'a syn::ItemFn>);

impl<'a> Visit<'a> for Functions<'a> {
    fn visit_item_fn(&mut self, item: &'a syn::ItemFn) {
        self.0.push(item);
    }
}

struct Constants<'a, 'n> {
    name: &'n str,
    found: Vec<&'a Expr>,
}

impl<'a> Visit<'a> for Constants<'a, '_> {
    fn visit_item_const(&mut self, item: &'a syn::ItemConst) {
        if item.ident == self.name {
            self.found.push(&item.expr);
        }
    }

    fn visit_impl_item_const(&mut self, item: &'a syn::ImplItemConst) {
        if item.ident == self.name {
            self.found.push(&item.expr);
        }
    }
}

struct Imports<'n> {
    name: &'n str,
    count: usize,
}

impl<'a> Visit<'a> for Imports<'_> {
    fn visit_use_name(&mut self, item: &'a syn::UseName) {
        self.count += usize::from(item.ident == self.name);
    }
}

struct Locals<'a, 'n> {
    name: &'n str,
    /// What each `let` of the name says, or nothing for one that can change.
    found: Vec<Option<&'a Expr>>,
}

impl<'a> Visit<'a> for Locals<'a, '_> {
    fn visit_local(&mut self, item: &'a syn::Local) {
        let pattern = match &item.pat {
            Pat::Type(typed) => &typed.pat,
            other => other,
        };
        if let Pat::Ident(one) = pattern
            && one.ident == self.name
        {
            let said = item.init.as_ref().map(|init| &*init.expr);
            self.found.push(said.filter(|_| one.mutability.is_none()));
        }
        visit::visit_local(self, item);
    }
}

struct Loops<'a>(Vec<&'a syn::ExprForLoop>);

impl<'a> Visit<'a> for Loops<'a> {
    fn visit_expr_for_loop(&mut self, item: &'a syn::ExprForLoop) {
        self.0.push(item);
        visit::visit_expr_for_loop(self, item);
    }
}

/// The arguments of the calls that place something.
struct Places<'a> {
    found: Vec<Vec<&'a Expr>>,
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
