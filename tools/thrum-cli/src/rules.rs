mod check;
pub(crate) mod layers;
mod literals;
pub(crate) mod package;
pub(crate) mod prints;
pub(crate) mod probe;
pub(crate) mod warm;

use crate::fs::{self, Run as _};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

use serde_json::Value;
use syn::{Attribute, Item, Macro, spanned::Spanned, visit::Visit};

use crate::{
    Result,
    catalog::{self, Assets},
    direct,
    engine::{self, Stage},
    own, source,
};

const PROFILE: &[u8] = include_bytes!("../support/portable-profile.toml");
use thrum_build_id::rules::{LINTS, fingerprint};
const STATE: &str =
    "Keep changing state in game components or pass precomputed data into the rule.";
const SAFE: &str = "Use safe Rust and pass state into the rule.";
const FLOAT: &str =
    "a rule keeps a Num; call .f32() only in a frame function. Use thrum::Num for portable maths.";
const BRINGS: &str = "Take that trait out of the derive. Component, Resource, Event, Scene, Phase, Command, Save and Data each bring Clone, PartialEq and Debug, and Component brings Copy.";
const ATTR: &str = "build choices and lint suppressions do not belong in rules. Use the same rule source on every target.";

#[derive(Clone)]
pub(crate) struct Cargo<'a> {
    pub(crate) directory: &'a Path,
    pub(crate) game: &'a Value,
    pub(crate) metadata: &'a Value,
    pub(crate) assets: &'a Assets,
    pub(crate) legacy: Option<&'a Path>,
    pub(crate) structured_findings: bool,
    /// An agent's session asks, which reads nothing but the answer and can ask again.
    pub(crate) agent: bool,
    pub(crate) launch_jobs: Option<usize>,
    pub(crate) web: Option<crate::web_tool::Tool>,
    pub(crate) compiler: std::ffi::OsString,
    pub(crate) path: Option<std::ffi::OsString>,
    pub(crate) engine: engine::Settings,
}

impl Cargo<'_> {
    fn cargo_command(&self) -> Command {
        // The prepared PATH starts with the selected compiler's directory.
        // On macOS an overridden PATH plus a bare program forces std to fork.
        // A replay hit a libnotify abort in that child before exec. Supplying
        // the same executable by absolute path lets std use posix_spawn.
        #[cfg(target_os = "macos")]
        if let Some(path) = &self.path
            && let Some(bin) = std::env::split_paths(path).next()
        {
            use std::os::unix::fs::PermissionsExt;
            let cargo = bin.join("cargo");
            if cargo.is_absolute()
                && fs::metadata(&cargo)
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            {
                return Command::new(cargo);
            }
        }
        Command::new("cargo")
    }

    pub(crate) fn command(&self, subcommand: &str) -> Command {
        let mut command = self.cargo_command();
        command
            .current_dir(self.directory)
            .arg(subcommand)
            .env("RUSTC", &self.compiler);
        if let Some(jobs) = self.launch_jobs
            && matches!(subcommand, "build" | "rustc" | "clippy")
        {
            command.arg(format!("--jobs={jobs}"));
        }
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        if self.legacy.is_some() {
            command.arg("--offline");
        }
        command
    }
}

/// The compiler of the game in `directory`: the one its `rust-toolchain.toml` names, which rustup
/// installs when it is missing, saying so. Without rustup it is the `rustc` on PATH.
pub(crate) fn compiler(
    explicit: Option<std::ffi::OsString>,
    directory: &Path,
) -> Result<std::ffi::OsString> {
    if let Some(compiler) = explicit {
        return Ok(compiler);
    }
    let which = || {
        // To install one here is something that rustup is going to stop doing.
        Command::new("rustup")
            .args(["which", "rustc"])
            .env("RUSTUP_AUTO_INSTALL", "0")
            .current_dir(directory)
            .run_and_read()
    };
    let Ok(mut found) = which() else {
        return Ok("rustc".into());
    };
    if !found.status.success() {
        let installed = Command::new("rustup")
            .args(["toolchain", "install"])
            .current_dir(directory)
            .stdout(std::process::Stdio::null())
            .run();
        if installed.is_ok_and(|ended| ended.success()) {
            found = which()?;
        }
    }
    if !found.status.success() {
        return Err(crate::refusal::Refusal::new(
            "missing-tool",
            "rustup has no compiler for this game; it says why above. rust-toolchain.toml names the one this engine \
             was tested with. Install it with rustup toolchain install",
        )
        .into());
    }
    Ok(String::from_utf8(found.stdout)?.trim().into())
}

impl Cargo<'_> {
    pub(crate) fn rules_package(&self) -> Result<Option<(&Value, &Value)>> {
        let marked = |package: &Value| package["metadata"]["thrum"]["rules"] == true;
        let dependencies = self.metadata["resolve"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|node| node["id"] == self.game["id"])
            .ok_or("missing game resolution")?;
        let rule_deps: Vec<_> = dependencies["deps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|edge| {
                self.metadata["packages"]
                    .as_array()?
                    .iter()
                    .find(|package| package["id"] == edge["pkg"] && marked(package))
                    .map(|package| (edge, package))
            })
            .collect();
        if rule_deps.len() > 1 {
            return Err("mark one direct dependency as the game's rules package".into());
        }
        Ok(rule_deps.first().copied())
    }
}

/// What a passing check says of the rules it read.
pub(crate) struct Checked {
    pub(crate) digest: String,
    /// The source identity that a game compiled from these rules records in its runs.
    pub(crate) source: String,
    /// What the game describes that nothing in it uses, a sentence each.
    pub(crate) notes: Vec<String>,
}

/// Write a check's notes where the maker reads them.
pub(crate) fn tell(notes: &[String]) {
    let mut stderr = std::io::stderr().lock();
    for note in notes {
        // A closed terminal has nobody to tell.
        drop(writeln!(stderr, "note: {note}"));
    }
}

pub(crate) fn check(cargo: &Cargo<'_>, output: &Path) -> Result<String> {
    check_saved(cargo, output, None)
}

pub(crate) fn check_saved(
    cargo: &Cargo<'_>,
    output: &Path,
    inputs: Option<&package::Inputs>,
) -> Result<String> {
    let checked = check_saved_identities(cargo, output, inputs)?;
    tell(&checked.notes);
    Ok(checked.digest)
}

/// Check the saved rules, and leave it to the caller to tell the notes.
pub(crate) fn check_saved_identities(
    cargo: &Cargo<'_>,
    output: &Path,
    inputs: Option<&package::Inputs>,
) -> Result<Checked> {
    let selection = check::Selection::read(cargo, output)?;
    let digest = selection.digest.clone();
    let source = selection.source.clone();
    let expected = selection.expected.clone();
    selection.isolate(cargo, output)?;
    let probe = build_probe(cargo, output, inputs)?;
    let notes = validate_probe(cargo, &probe, &expected, &digest)?;
    check::publish(cargo, &digest)?;
    Ok(Checked {
        digest,
        source,
        notes,
    })
}

fn build_probe(
    cargo: &Cargo<'_>,
    output: &Path,
    inputs: Option<&package::Inputs>,
) -> Result<own::Program> {
    let target = target(cargo.game)?;
    probe::build(cargo, target, output, inputs, &probe::Program::rules())
}

/// The name a checked game gives itself and its interface's colours, for a page that shows them
/// before the game runs.
pub(crate) fn face(cargo: &Cargo<'_>, output: &Path) -> Result<Value> {
    let probe = build_probe(cargo, output, None)?;
    let (face, _) = probe::run(cargo, &probe, Some("face"))?;
    Ok(serde_json::from_str(&face)?)
}

fn validate_probe(
    cargo: &Cargo<'_>,
    probe: &Path,
    expected: &str,
    digest: &str,
) -> Result<Vec<String>> {
    let root = Path::new(text(target(cargo.game)?, "src_path")?);
    let (result, _) = probe::run(cargo, probe, None)?;
    let (declared, compiled) = result.trim_end().split_once('\n').unwrap_or((&result, ""));
    if declared != expected {
        return Err(format!("{}: checked rules need a matching rules module declaration. Add .add(rules_module!({expected})).", root.display()).into());
    }
    if digest != compiled {
        return Err(
            "checked rules do not match the compiled digest. Run thrum check again.".into(),
        );
    }
    let (_, mut notes) = probe::run(cargo, probe, Some("validate"))?;
    notes.extend(layers::notes(cargo)?);
    Ok(notes)
}

fn validate_package(package: &Value) -> Result<()> {
    if package["features"]
        .as_object()
        .is_some_and(|features| !features.is_empty())
    {
        return Err("a rules package cannot declare features".into());
    }
    if package["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|dep| {
            let whole = dep["uses_default_features"] == true
                || dep["features"]
                    .as_array()
                    .is_some_and(|features| !features.is_empty());
            !source::is_sdk(&dep["name"])
                || !dep["kind"].is_null()
                || dep["name"] == source::SDK && whole
        })
    {
        return Err("the rules package depends on thrum alone".into());
    }
    Ok(())
}

/// The Rust in `source`, which came from `path`, or the place in it that nothing can read.
fn parsed(path: &Path, source: &str) -> Result<syn::File> {
    syn::parse_file(source).map_err(|error| {
        let at = error.span().start();
        let place = format!("{}:{}:{}", path.display(), at.line, at.column + 1);
        // What the parser says of a bracket is about itself.
        let why = match error.to_string().as_str() {
            "cannot parse string into token stream" => {
                "a bracket or a quote here has no partner".to_owned()
            }
            why => why.to_owned(),
        };
        format!("{place}: {why}").into()
    })
}

fn read_local(
    root: &Path,
    source: &str,
    files: &mut BTreeMap<String, String>,
    digest_files: &mut BTreeMap<String, String>,
) -> Result<bool> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let parsed = parsed(root, source)?;
    let expanded_root = parsed.items.iter().any(root_can_expand);
    let mut modules = parsed.items.iter().filter_map(|item| match item {
        Item::Mod(module) if module.ident == "rules" => Some(module),
        _ => None,
    });
    let module = modules.next().ok_or_else(|| {
        format!(
            "{}: define mod rules in the game and add .add(rules_module!(crate::rules)).",
            root.display()
        )
    })?;
    if modules.next().is_some() {
        return Err(format!("{}: declare one rules module", root.display()).into());
    }
    if module.attrs.iter().any(|attr| {
        !["doc", "deprecated", "warn", "deny", "forbid"]
            .iter()
            .any(|name| attr.path().is_ident(name))
    }) {
        return Err(format!(
            "{}:{}: attributes cannot change the rules declaration",
            root.display(),
            module.span().start().line
        )
        .into());
    }
    for item in &parsed.items {
        let name = match item {
            Item::Fn(item) => &item.sig.ident,
            Item::Const(item) => &item.ident,
            Item::Static(item) => &item.ident,
            _ => continue,
        };
        if name == "rules" {
            return Err(format!(
                "{}:{}: root item rules conflicts with the rules module. Give it another name.",
                root.display(),
                name.span().start().line
            )
            .into());
        }
    }
    if let Some((brace, _)) = &module.content {
        let start = brace.span.open().byte_range().end;
        let end = brace.span.close().byte_range().start;
        let line = brace.span.open().end().line;
        let body = &source[start..end];
        digest_files.insert("lib.rs".to_owned(), body.to_owned());
        files.insert(
            "lib.rs".to_owned(),
            format!("pub mod rules {{{}{body}}}", "\n".repeat(line - 1)),
        );
    } else {
        let directory = root.parent().ok_or("game source has no folder")?;
        read_sources(directory, &directory.join("rules"), files)?;
        if let Ok(bytes) = fs::read_to_string(directory.join("rules.rs")) {
            files.insert("rules.rs".to_owned(), bytes);
        } else if !files.contains_key("rules/mod.rs") {
            return Err(format!(
                "{}: define mod rules in rules.rs or rules/mod.rs",
                root.display()
            )
            .into());
        }
        digest_files.clone_from(files);
        files.insert("lib.rs".to_owned(), "pub mod rules;\n".to_owned());
    }
    Ok(expanded_root)
}

/// The identity that a game compiled from these saved rules records in its runs, read from the files
/// alone. `library` is the root of the crate that holds them, and `package` says that it is a
/// package of rules.
pub(crate) fn saved_identity(library: &Path, package: bool) -> Result<String> {
    let mut selected = BTreeMap::new();
    if package {
        let folder = library.parent().ok_or("rules target has no folder")?;
        read_sources(folder, folder, &mut selected)?;
    } else {
        read_local(
            library,
            &fs::read_to_string(library)?,
            &mut BTreeMap::new(),
            &mut selected,
        )?;
    }
    Ok(source_identity(&selected))
}

// Trust built-ins and the SDK's inert derives. An arbitrary derive or
// attribute can introduce root items, just like a macro invocation.
fn passive(attr: &Attribute) -> bool {
    let path = attr.path();
    if path.is_ident("derive") {
        return attr
            .parse_args_with(
                syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
            )
            .is_ok_and(|paths| {
                paths.iter().all(|derive| {
                    let Some(last) = derive.segments.last() else {
                        return false;
                    };
                    let name = last.ident.to_string();
                    let prefix = derive.segments.first().map(|s| s.ident.to_string());
                    let own = derive.segments.len() == 1
                        || derive.segments.len() == 2 && prefix.as_deref() == Some("thrum");
                    own && matches!(
                        name.as_str(),
                        "Clone"
                            | "Copy"
                            | "Debug"
                            | "Default"
                            | "PartialEq"
                            | "Eq"
                            | "PartialOrd"
                            | "Ord"
                            | "Hash"
                            | "Data"
                            | "Component"
                            | "Resource"
                            | "Save"
                            | "Event"
                            | "Command"
                            | "Scene"
                            | "Phase"
                            | "Actions"
                            | "LocalActions"
                            | "Params"
                            | "Content"
                            | "Settings"
                    )
                })
            });
    }
    [
        "doc",
        "allow",
        "warn",
        "deny",
        "forbid",
        "expect",
        "deprecated",
        "cfg",
        "repr",
        "non_exhaustive",
        "inline",
        "cold",
        "must_use",
        "test",
        "ignore",
        "should_panic",
        "track_caller",
        "automatically_derived",
        "path",
        "params",
        "content",
        "save",
        "data",
        "context",
    ]
    .iter()
    .any(|name| path.is_ident(name))
}
fn known_macro(path: &syn::Path) -> bool {
    let from = |name: &str| {
        path.segments.len() == 1 || path.segments.len() == 2 && path.segments[0].ident == name
    };
    path.segments
        .last()
        .is_some_and(|last| match last.ident.to_string().as_str() {
            "prefabs" | "ids" | "rules_module" => from("thrum"),
            "thread_local" => from("std"),
            _ => false,
        })
}

fn root_can_expand(item: &Item) -> bool {
    let attrs = match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::ExternCrate(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        Item::Macro(item) if item.ident.is_none() && known_macro(&item.mac.path) => &item.attrs,
        // An invocation, or syntax syn doesn't recognise, needs the compiler.
        _ => return true,
    };
    attrs.iter().any(|attr| !passive(attr))
}

fn read_sources(root: &Path, folder: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
    for path in catalog::files(folder)?
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
    {
        let relative = path
            .strip_prefix(root)?
            .to_str()
            .ok_or("non-UTF-8 rules file")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        out.insert(relative, fs::read_to_string(path)?);
    }
    Ok(())
}

fn check_syntax(path: &Path, source: &str) -> Result<()> {
    let mut syntax = RuleSyntax {
        path,
        failures: Vec::new(),
    };
    syntax.visit_file(&parsed(path, source)?);
    if syntax.failures.is_empty() {
        Ok(())
    } else {
        Err(syntax.failures.join("\n").into())
    }
}

struct RuleSyntax<'a> {
    path: &'a Path,
    failures: Vec<String>,
}

impl RuleSyntax<'_> {
    fn deny(&mut self, location: proc_macro2::Span, name: &str, detail: &str) {
        self.failures.push(format!(
            "{}:{}: {}: {detail}",
            self.path.display(),
            location.start().line,
            name
        ));
    }

    // Syn deliberately treats macro bodies and arguments as opaque tokens.
    // Inspect nested token groups before expansion can erase a build choice.
    fn macro_tokens(&mut self, stream: proc_macro2::TokenStream) {
        use proc_macro2::{Delimiter, TokenTree};
        let mut tokens = stream.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                TokenTree::Ident(name)
                    if matches!(tokens.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '!')
                        && forbidden_macro(&name.to_string()) =>
                {
                    self.deny(
                        name.span(),
                        &format!("{name}!"),
                        macro_advice(&name.to_string()),
                    );
                }
                TokenTree::Punct(hash) if hash.as_char() == '#' => {
                    if matches!(tokens.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '!') {
                        tokens.next();
                    }
                    if let Some(TokenTree::Group(group)) = tokens.peek()
                        && group.delimiter() == Delimiter::Bracket
                        && let Some(TokenTree::Ident(name)) = group.stream().into_iter().next()
                        && forbidden_attribute(&name.to_string())
                    {
                        self.deny(name.span(), &name.to_string(), ATTR);
                    }
                }
                TokenTree::Group(group) => self.macro_tokens(group.stream()),
                _ => {}
            }
        }
    }
}

fn macro_advice(name: &str) -> &'static str {
    if name == "thread_local" {
        "Thread-local storage keeps state between calls. Keep changing state in game components."
    } else {
        "outside source or environment access in rules. Pass the value as rule input."
    }
}

fn forbidden_macro(name: &str) -> bool {
    matches!(
        name,
        "thread_local" | "cfg" | "include" | "include_str" | "include_bytes" | "env" | "option_env"
    )
}

fn forbidden_attribute(name: &str) -> bool {
    matches!(name, "cfg" | "cfg_attr" | "path" | "allow" | "expect")
}

impl<'ast> Visit<'ast> for RuleSyntax<'_> {
    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        if matches!(item.mutability, syn::StaticMutability::Mut(_)) {
            self.deny(item.span(), "static mut", STATE);
        }
        StaticType(self).visit_type(&item.ty);
        syn::visit::visit_item_static(self, item);
    }

    fn visit_expr_unsafe(&mut self, block: &'ast syn::ExprUnsafe) {
        self.deny(block.span(), "unsafe block", SAFE);
        syn::visit::visit_expr_unsafe(self, block);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if call.method == "f32" && call.args.is_empty() {
            self.deny(call.method.span(), ".f32()", FLOAT);
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        let mut names = path.path.segments.iter().rev().map(|part| &part.ident);
        if let (Some(method), Some(kind)) = (names.next(), names.next())
            && method == "f32"
            && ["Num", "Vec2", "Vec3"].iter().any(|number| kind == number)
        {
            self.deny(method.span(), &format!("{kind}::f32"), FLOAT);
        }
        syn::visit::visit_expr_path(self, path);
    }

    fn visit_signature(&mut self, sig: &'ast syn::Signature) {
        if let Some(token) = sig.unsafety {
            self.deny(token.span(), "unsafe fn", SAFE);
        }
        syn::visit::visit_signature(self, sig);
    }

    fn visit_attribute(&mut self, attribute: &'ast Attribute) {
        let path = attribute.path();
        if path.is_ident("expect")
            && matches!(&attribute.meta, syn::Meta::List(list) if list.tokens.to_string().starts_with("clippy :: needless_pass_by_value , reason = "))
        {
            return;
        }
        if let Some(name) = path.get_ident()
            && forbidden_attribute(&name.to_string())
        {
            self.deny(attribute.span(), &name.to_string(), ATTR);
        }
        syn::visit::visit_attribute(self, attribute);
    }

    fn visit_macro(&mut self, invocation: &'ast Macro) {
        if let Some(part) = invocation.path.segments.last()
            && forbidden_macro(&part.ident.to_string())
        {
            self.deny(
                invocation.span(),
                &format!("{}!", part.ident),
                macro_advice(&part.ident.to_string()),
            );
        }
        self.macro_tokens(invocation.tokens.clone());
        syn::visit::visit_macro(self, invocation);
    }
}

const SYNC_TYPES: &[&str] = &["Mutex", "RwLock", "OnceLock", "LazyLock", "Once", "Condvar"];
const ATOMIC_TYPES: &[&str] = &[
    "AtomicBool",
    "AtomicPtr",
    "AtomicU8",
    "AtomicU16",
    "AtomicU32",
    "AtomicU64",
    "AtomicUsize",
    "AtomicI8",
    "AtomicI16",
    "AtomicI32",
    "AtomicI64",
    "AtomicIsize",
];

// In the isolated 2024 crate, even `std` can name a game module. Only
// absolute external paths are unambiguous. Clippy resolves the rest.
struct StaticType<'a, 'b>(&'a mut RuleSyntax<'b>);

impl<'ast> Visit<'ast> for StaticType<'_, '_> {
    fn visit_type_path(&mut self, ty: &'ast syn::TypePath) {
        if ty.qself.is_none() && ty.path.leading_colon.is_some() {
            let mut path = ty.path.segments.iter().map(|part| &part.ident);
            if let Some(name) = path.next_back() {
                let sync =
                    path.clone().eq(["std", "sync"]) && SYNC_TYPES.iter().any(|ty| name == ty);
                let atomic = (path.clone().eq(["std", "sync", "atomic"])
                    || path.eq(["core", "sync", "atomic"]))
                    && ATOMIC_TYPES.iter().any(|ty| name == ty);
                if sync || atomic {
                    self.0.deny(name.span(), &name.to_string(), STATE);
                }
            }
        }
        syn::visit::visit_type_path(self, ty);
    }
}

fn digest(files: &BTreeMap<String, String>) -> String {
    fingerprint(PROFILE, files).tokens
}

fn source_identity(files: &BTreeMap<String, String>) -> String {
    fingerprint(PROFILE, files).source
}

fn advice(code: &str, message: &str) -> Option<&'static str> {
    match code {
        "unsafe_code" => Some(SAFE),
        "clippy::float_arithmetic" => {
            Some("Use thrum::Num for arithmetic in rules: num(speed) * 0.5, not speed * 0.5.")
        }
        "E0119"
            // The trait's path is `std::cmp::PartialEq`, or its name alone.
            if ["Clone`", "Copy`", "PartialEq`", "Debug`"]
                .iter()
                .any(|own| message.contains(own)) =>
        {
            Some(BRINGS)
        }
        "clippy::disallowed_methods" | "clippy::disallowed_types" | "clippy::disallowed_macros" => {
            Some(
                if message.contains("RandomState") || message.contains("hash_one") {
                    "Use a deterministic hash with a fixed seed."
                } else if message.contains("HashMap")
                    || message.contains("HashSet")
                    || message.contains("BinaryHeap")
                {
                    "Use BTreeMap, BTreeSet or a sorted list."
                } else if message.contains("Instant") || message.contains("SystemTime") {
                    "Use the simulation tick for time."
                } else if message.contains("f32") || message.contains("f64") {
                    "Use thrum::Num for portable maths."
                } else if message.contains("sync::")
                    || message.contains("atomic::")
                    || message.contains("thread_local")
                {
                    STATE
                } else {
                    "Read external data outside the rule and pass it as rule input."
                },
            )
        }
        _ => None,
    }
}

fn compiler_errors(messages: &[Value]) -> impl Iterator<Item = &Value> {
    messages.iter().filter_map(|line| {
        (line["reason"] == "compiler-message" && line["message"]["level"] == "error")
            .then_some(&line["message"])
    })
}

fn compiler_report(messages: &[Value], root: &Path) -> String {
    // Preserve rustc's excerpts, labels and notes in the default terminal view.
    let mut report = String::new();
    for message in compiler_errors(messages) {
        let rendered = message["rendered"].as_str().unwrap_or_default();
        let quoted = literals::quoted(rendered, |name| {
            fs::read_to_string(rules_file(root, name)?).ok()
        });
        if report.contains(&quoted) {
            continue;
        }
        report.push_str(&quoted);
        if let Some(help) = advice(
            message["code"]["code"].as_str().unwrap_or_default(),
            message["message"].as_str().unwrap_or_default(),
        ) {
            report.push_str("  help: ");
            report.push_str(help);
            report.push('\n');
        }
    }
    let mut report = report.replace("src/lib.rs", &root.display().to_string());
    if let Some(parent) = root.parent() {
        report = report.replace("--> src/", &format!("--> {}/", parent.display()));
    }
    report
}

/// The span in the game's own source that an error belongs to, and its file. An error inside a macro
/// from another crate points at that crate, and each expansion leads one step back to the call.
/// `own` gives the game's file for a name the compiler uses, or none for anyone else's.
fn own_span<'a>(
    span: &'a Value,
    own: &impl Fn(&str) -> Option<PathBuf>,
) -> Option<(&'a Value, PathBuf)> {
    let mut at = span;
    while let Some(name) = at["file_name"].as_str() {
        if let Some(file) = own(name) {
            return Some((at, file));
        }
        at = &at["expansion"]["span"];
    }
    Some((span, span["file_name"].as_str()?.into()))
}

/// The game's file for a name in the isolated rules crate, whose own files are all in `src`.
fn rules_file(root: &Path, name: &str) -> Option<PathBuf> {
    name.strip_prefix("src/")
        .map(|relative| source_path(root, relative))
}

/// Each compiler error with its code, file and line in the game. See [`own_span`] for `own`.
pub(crate) fn compiler_findings(
    messages: &[Value],
    own: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<Value> {
    let mut findings = Vec::new();
    for message in compiler_errors(messages) {
        let Some((span, file)) = message["spans"]
            .as_array()
            .and_then(|spans| spans.iter().find(|span| span["is_primary"] == true))
            .and_then(|span| own_span(span, &own))
        else {
            continue;
        };
        let code = message["code"]["code"].as_str().unwrap_or("rule-compile");
        let suggestion =
            if let Some(help) = advice(code, message["message"].as_str().unwrap_or_default()) {
                Value::from(help)
            } else {
                message["children"]
                    .as_array()
                    .and_then(|children| children.iter().find(|child| child["level"] == "help"))
                    .map_or(
                        Value::from("Fix the compiler error at the indicated span."),
                        |child| child["message"].clone(),
                    )
            };
        let finding = serde_json::json!({
            "code": code, "message": message["message"], "suggestion": suggestion,
            "span": {"file": file, "line": span["line_start"], "column": span["column_start"],
                     "line_end": span["line_end"], "column_end": span["column_end"]}
        });
        if !findings.contains(&finding) {
            findings.push(finding);
        }
    }
    findings
}

fn check_isolated(
    cargo: &Cargo<'_>,
    output: &Path,
    root: &Path,
    files: BTreeMap<String, String>,
) -> Result<CheckedBy> {
    let project = output.join("rules");
    let source_dir = project.join("src");
    fs::create_dir_all(&source_dir)?;
    let tests = files.values().any(|source| source.contains("test"));
    // Rewrite only what changed, so Cargo finds an unchanged rules crate fresh.
    for stale in catalog::files(&source_dir)? {
        let relative = stale
            .strip_prefix(&source_dir)?
            .to_str()
            .ok_or("non-UTF-8 rules file")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        if !files.contains_key(&relative) {
            fs::remove_file(stale)?;
        }
    }
    for (name, source) in files {
        let path = source_dir.join(name);
        fs::create_dir_all(path.parent().ok_or("no directory for rules source")?)?;
        write_changed(&path, literals::worked_out(&source).as_bytes())?;
    }
    write_changed(
        &project.join("Cargo.toml"),
        rules_manifest(cargo)?.as_bytes(),
    )?;
    write_changed(&project.join("clippy.toml"), PROFILE)?;
    let target = Path::new(text(cargo.metadata, "target_directory")?).join("rules-check");
    let mut command = cargo.command("clippy");
    let set = cargo.use_engine(&mut command, None, Stage::Making)?;
    let inputs = direct::Inputs::read(
        cargo,
        &project,
        set.as_ref(),
        &[rules_manifest(cargo)?.as_bytes(), PROFILE],
    )?;
    if let Some(commands) = direct::recall(&project, &target, &inputs)
        && let Some(answers) = clippy_directly(&project, &commands, tests)?
    {
        let messages: Vec<_> = answers.into_iter().flat_map(|it| it.messages).collect();
        return if compiler_errors(&messages).next().is_none() {
            Ok(CheckedBy::Clippy)
        } else {
            Err(clippy_refusal(cargo, root, &messages, b""))
        };
    }
    command
        .current_dir(&project)
        .env("CLIPPY_CONF_DIR", &project)
        .env("CARGO_TARGET_DIR", &target)
        .args(["--target", "host-tuple", "--all-targets", "--no-deps"])
        // Both of its commands run, and are kept, even when the first refuses the rules.
        .arg("--keep-going");
    command.args(["--message-format=json", "--", "-F", "unsafe_code"]);
    for lint in LINTS {
        command.arg("-F").arg(format!("clippy::{lint}"));
    }
    direct::capture(cargo, &mut command, &target)?;
    let started = SystemTime::now();
    let clippy = without_network(&mut command)?;
    let messages: Vec<Value> = clippy
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect();
    let checked = if clippy.status.success() {
        Ok(messages)
    } else {
        Err(clippy_refusal(cargo, root, &messages, &clippy.stderr))
    };
    // Cargo builds the rules as a library and again with their tests. Its commands are as good for
    // the next save when it refused this one.
    let mut commands: Vec<_> = match &checked {
        Ok(artifacts) => artifacts
            .iter()
            .filter(|message| message["reason"] == "compiler-artifact")
            .filter(|artifact| artifact["target"]["name"] == "checked_game_rules")
            .filter_map(|artifact| direct::Kept::read(&target, artifact))
            .collect(),
        Err(_) => direct::Kept::since(&target, &project, started),
    };
    commands.sort_by_key(direct::Kept::tests);
    if let [library, tests] = &commands[..]
        && !library.tests()
        && tests.tests()
    {
        let _kept = direct::remember(&project, &inputs, &commands);
    }
    checked.map(|_| CheckedBy::Cargo)
}

/// What ran Clippy on the rules.
#[derive(Clone, Copy)]
pub(crate) enum CheckedBy {
    /// The tool itself, with the commands Cargo last gave it.
    Clippy,
    Cargo,
}

impl CheckedBy {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Clippy => "clippy",
            Self::Cargo => "cargo",
        }
    }
}

/// Run a Cargo build with what is already downloaded. Reading the game's metadata downloaded all it
/// needs, but Cargo may still ask the network, holding a lock that every other Cargo waits for.
pub(crate) fn without_network(command: &mut Command) -> std::io::Result<std::process::Output> {
    let output = command.env("CARGO_NET_OFFLINE", "true").run_and_read()?;
    if output.status.success() || !String::from_utf8_lossy(&output.stderr).contains("offline") {
        return Ok(output);
    }
    command.env_remove("CARGO_NET_OFFLINE").run_and_read()
}

/// Check changed rules with the commands of the last Cargo run. None means Cargo should try
/// instead: Clippy failed at something other than the rules.
fn clippy_directly(
    project: &Path,
    commands: &[direct::Kept],
    tests: bool,
) -> Result<Option<Vec<direct::Answer>>> {
    // Rules cannot select code by build, so only a test function makes the second command differ.
    let commands = if tests { commands } else { &commands[..1] };
    let answers = std::thread::scope(|scope| {
        let runs: Vec<_> = commands
            .iter()
            .enumerate()
            .map(|(index, command)| {
                let output = project.join(format!("direct-{index}"));
                scope.spawn(move || {
                    fs::create_dir_all(&output)?;
                    direct::run(&mut command.command(&output, &[]), |_| Ok(()))
                })
            })
            .collect();
        runs.into_iter()
            .map(|run| {
                run.join()
                    .unwrap_or_else(|_| Err(std::io::Error::other("the rules check stopped")))
            })
            .collect::<std::io::Result<Vec<_>>>()
    })?;
    let answered = answers
        .iter()
        .all(|answer| answer.success || answer.refused());
    Ok(answered.then_some(answers))
}

fn clippy_refusal(
    cargo: &Cargo<'_>,
    root: &Path,
    messages: &[Value],
    stderr: &[u8],
) -> Box<dyn std::error::Error> {
    if cargo.structured_findings {
        let findings = compiler_findings(messages, |name| rules_file(root, name));
        if !findings.is_empty() {
            let rendered = compiler_report(messages, root);
            return serde_json::json!({"success": false, "findings": findings, "rendered": rendered})
                .to_string()
                .into();
        }
    }
    let mut report = compiler_report(messages, root);
    if report.is_empty() {
        report = String::from_utf8_lossy(stderr).into_owned();
    }
    report.trim_end().to_owned().into()
}

pub(crate) fn sha256(text: &str) -> String {
    use sha2::{Digest as _, Sha256};
    format!("{:x}", Sha256::digest(text))
}

fn write_changed(path: &Path, contents: &[u8]) -> Result<()> {
    if fs::read(path).ok().as_deref() != Some(contents) {
        fs::write(path, contents)?;
    }
    Ok(())
}

fn source_path(root: &Path, name: &str) -> PathBuf {
    if name == "lib.rs" {
        root.to_owned()
    } else {
        root.with_file_name(name)
    }
}

/// The manifest of the rules on their own, with the engine the game names.
fn rules_manifest(cargo: &Cargo<'_>) -> Result<String> {
    let engine = source::resolved_thrum(cargo.metadata, cargo.game)?;
    let (alias, name) = (source::GAME_CRATE, text(engine, "name")?);
    let place = if let Some(git) = engine["source"]
        .as_str()
        .and_then(|source| source.strip_prefix("git+"))
    {
        let (git, revision) = git.rsplit_once('#').ok_or("unsupported thrum source")?;
        let url = git.split_once('?').map_or(git, |(url, _)| url);
        format!("git = {url:?}, rev = {revision:?}")
    } else {
        let manifest = Path::new(text(engine, "manifest_path")?);
        let folder = manifest.parent().ok_or("thrum has no package folder")?;
        format!("path = {:?}", folder.to_string_lossy())
    };
    // The engine's own crate, in this repository's examples, brings a renderer the rules never see.
    let own = if name == alias {
        ""
    } else {
        ", default-features = false"
    };
    Ok(format!(
        "[workspace]\n[package]\nname = \"checked-game-rules\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\n{alias} = {{ package = {name:?}, {place}{own} }}\n"
    ))
}

pub(crate) fn target(package: &Value) -> Result<&Value> {
    let targets = package["targets"]
        .as_array()
        .ok_or("Cargo omitted package targets")?;
    ["lib", "rlib", "bin"]
        .into_iter()
        .find_map(|kind| targets.iter().find(|target| has_kind(target, kind)))
        .ok_or_else(|| "the game must have a library or executable target".into())
}

pub(crate) fn has_kind(target: &Value, kind: &str) -> bool {
    target["kind"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|value| value == kind)
}

pub(crate) fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("Cargo metadata omitted {key}").into())
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, Path, check_syntax, compiler_findings, read_local, rules_file};
    use serde_json::json;

    #[test]
    fn an_error_inside_anothers_macro_names_the_games_own_line() {
        // As rustc describes `assert_eq!(1, "x")` on line 18.
        let span = |file: &str, line: u32, expansion: &serde_json::Value| {
            json!({"file_name": file, "line_start": line, "line_end": line, "column_start": 5,
                "column_end": 9, "is_primary": true, "expansion": expansion})
        };
        let call = span("src/rules.rs", 18, &serde_json::Value::Null);
        let library = "/rustc/0ef1bc/library/core/src/macros/mod.rs";
        let step = span(library, 40, &json!({"span": call}));
        let inside = span(library, 47, &json!({"span": step}));
        let nowhere = span(library, 47, &serde_json::Value::Null);
        let error = |span| {
            json!({"reason": "compiler-message", "message":
                {"level": "error", "message": "can't compare", "code": null, "spans": [span]}})
        };
        let found = compiler_findings(&[error(inside), error(nowhere)], |name| {
            rules_file(Path::new("/game/src/lib.rs"), name)
        });
        assert_eq!(found[0]["span"]["file"], "/game/src/rules.rs");
        assert_eq!(found[0]["span"]["line"], 18);
        // With no call in the game, the compiler's own answer is all there is.
        assert_eq!(found[1]["span"]["file"], library);
    }

    #[test]
    fn a_game_has_one_rules_module_and_nothing_else_of_that_name() {
        let root = Path::new("/game/src/lib.rs");
        let read = |source: &str| {
            let (mut files, mut digest) = (BTreeMap::new(), BTreeMap::new());
            read_local(root, source, &mut files, &mut digest).map(|expands| (expands, files))
        };
        let (expands, files) = read("mod rules { pub fn score() {} }\nfn draw() {}").unwrap();
        assert!(!expands);
        assert!(files["lib.rs"].contains("pub fn score() {}"));
        // Only the compiler knows what this makes, so the check asks it.
        assert!(read("mod rules {}\nmake_more!();").unwrap().0);
        for (source, said) in [
            ("fn score() {}", "lib.rs: define mod rules in the game"),
            (
                "mod rules {}\nmod rules {}",
                "lib.rs: declare one rules module",
            ),
            (
                "#[cfg(unix)]\nmod rules {}",
                "attributes cannot change the rules declaration",
            ),
            (
                "mod rules {}\nfn rules() {}",
                "lib.rs:2: root item rules conflicts with the rules module",
            ),
            (
                "mod rules {}\nfn draw() { (1 }",
                "lib.rs:2:16: a bracket or a quote here has no partner",
            ),
            ("mod rules {}\nfn draw( {}", "lib.rs:2:"),
            ("mod rules {}\nfn 3() {}", "lib.rs:2:4: expected identifier"),
        ] {
            let error = read(source).unwrap_err().to_string();
            assert!(error.contains(said), "{source}: {error}");
        }
    }

    #[test]
    fn rules_refusal_syntax_before_expansion() {
        let path = Path::new("rules.rs");
        let check =
            |addition: &str| check_syntax(path, &format!("pub fn score() {{}}\n{addition}"));
        check("static DATA: [u8; 2] = [1,2];").unwrap();
        for name in super::SYNC_TYPES.iter().chain(super::ATOMIC_TYPES) {
            check(&format!("struct {name}; static X: {name} = {name};")).unwrap();
        }
        for (source, name, help) in [
            (
                "static X: ::core::sync::atomic::AtomicU32 = ::core::sync::atomic::AtomicU32::new(0);",
                "AtomicU32",
                "Keep changing state",
            ),
            (
                "static X: Option<::std::sync::Mutex<u8>> = None;",
                "Mutex",
                "Keep changing state",
            ),
            (
                "fn f(x: Num) -> f32 { x.f32() }",
                ".f32()",
                "a rule keeps a Num",
            ),
            (
                "fn f(at: &[Vec2]) { at.iter().copied().map(thrum::Vec2::f32); }",
                "Vec2::f32",
                "a rule keeps a Num",
            ),
            ("static mut X: u8 = 0;", "static mut", "Keep changing state"),
            ("pub unsafe fn f() {}", "unsafe fn", "Use safe Rust"),
            ("fn f() { unsafe {} }", "unsafe block", "Use safe Rust"),
            (
                "macro_rules! m { () => { std::thread_local! { static T: u8 = 1; } } }",
                "thread_local!",
                "Keep changing state",
            ),
            (
                r#"fn f() { println!("{}", env!("HOME")); }"#,
                "env!",
                "Pass the value",
            ),
        ] {
            let error = check(source).unwrap_err().to_string();
            assert!(error.contains(name) && error.contains(help), "{error}");
        }
        for attr in [
            "cfg(unix)",
            "cfg_attr(unix, inline)",
            "allow(dead_code)",
            "expect(dead_code)",
            r#"path = "alt.rs""#,
        ] {
            let error = check(&format!(
                "macro_rules! m {{ () => {{ #[{attr}] mod m; }} }}"
            ))
            .unwrap_err()
            .to_string();
            let name = attr.split(['(', ' ']).next().unwrap();
            assert!(
                error.contains(&format!("rules.rs:2: {name}:"))
                    && error.contains("Use the same rule source"),
                "{error}"
            );
        }
        for name in [
            "cfg",
            "include",
            "include_str",
            "include_bytes",
            "env",
            "option_env",
        ] {
            let error = check(&format!("fn f() {{ {name}!(x); }}"))
                .unwrap_err()
                .to_string();
            assert!(
                error.contains(&format!("{name}!")) && error.contains("Pass the value"),
                "{error}"
            );
        }
    }
}
