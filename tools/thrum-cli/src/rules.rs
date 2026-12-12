pub(crate) mod probe;

use std::{collections::BTreeMap, fs, path::Path, process::Command};

use serde_json::Value;
use sha2::{Digest, Sha256};
use syn::{Attribute, Item, Macro, spanned::Spanned, visit::Visit};

use crate::{
    Result,
    catalog::{self, Assets},
    source,
};

const PROFILE: &[u8] = include_bytes!("../support/portable-profile.toml");
const LINTS: [&str; 3] = ["float_arithmetic", "disallowed_methods", "disallowed_types"];

#[derive(Clone)]
pub(crate) struct Cargo<'a> {
    pub(crate) directory: &'a Path,
    pub(crate) game: &'a Value,
    pub(crate) metadata: &'a Value,
    pub(crate) assets: &'a Assets,
    pub(crate) legacy: Option<&'a Path>,
    pub(crate) structured_findings: bool,
    pub(crate) web: bool,
    pub(crate) compiler: std::ffi::OsString,
    pub(crate) path: Option<std::ffi::OsString>,
}

impl Cargo<'_> {
    pub(crate) fn command(&self, subcommand: &str) -> Command {
        let mut command = Command::new("cargo");
        command
            .current_dir(self.directory)
            .arg(subcommand)
            .env("RUSTC", &self.compiler);
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        if self.legacy.is_some() {
            command.arg("--offline");
        }
        command
    }
}

pub(crate) fn compiler(explicit: Option<std::ffi::OsString>) -> std::ffi::OsString {
    if let Some(compiler) = explicit {
        return compiler;
    }
    Command::new("rustup")
        .args(["which", "--toolchain", "stable", "rustc"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or_else(|| "rustc".into(), |path| path.trim().into())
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

pub(crate) fn check(cargo: &Cargo<'_>, output: &Path) -> Result<String> {
    fs::create_dir_all(output)?;
    let target = target(cargo.game)?;
    let root = Path::new(text(target, "src_path")?);
    let source = fs::read_to_string(root)?;
    let external = cargo.rules_package()?;
    let expected = external.map_or(Ok("crate::rules"), |(edge, _)| text(edge, "name"))?;
    let mut files = BTreeMap::new();
    let mut digest_files = BTreeMap::new();
    let mut expanded_root = false;
    let rules_root = if let Some((_, package)) = external {
        let target = self::target(package)?;
        let root = Path::new(text(target, "src_path")?);
        validate_package(package)?;
        read_sources(
            root.parent().ok_or("rules target has no folder")?,
            root.parent().ok_or("rules target has no folder")?,
            &mut files,
        )?;
        if let Some(name) = root.file_name().and_then(std::ffi::OsStr::to_str)
            && name != "lib.rs"
            && let Some(value) = files.remove(name)
        {
            files.insert("lib.rs".to_owned(), value);
        }
        digest_files.clone_from(&files);
        root
    } else {
        expanded_root = read_local(root, &source, &mut files, &mut digest_files)?;
        root
    };
    let digest = digest(&digest_files);
    check_isolated(cargo, output, rules_root, files, external.is_none())?;
    let probe_dir = output.join("probe");
    fs::create_dir_all(&probe_dir)?;
    if expanded_root {
        probe::check_root_name(cargo, target, root, &probe_dir)?;
    }
    let probe = probe::build(cargo, target, &probe_dir)?;
    let result = probe::run(cargo, &probe, false)?;
    let (declared, compiled) = result.trim_end().split_once('\n').unwrap_or((&result, ""));
    if declared != expected {
        return Err(format!("{}: checked rules need a matching rules module declaration. Add .add(rules_module!({expected})).", root.display()).into());
    }
    if digest != compiled {
        return Err(
            "checked rules do not match the compiled digest. Run thrum check again.".into(),
        );
    }
    probe::run(cargo, &probe, true)?;
    let receipt_dir = Path::new(text(cargo.metadata, "target_directory")?).join("checked-rules");
    fs::create_dir_all(&receipt_dir)?;
    let temporary = receipt_dir.join(format!(".{}-{}", digest, std::process::id()));
    fs::write(&temporary, format!("{digest}\n"))?;
    fs::rename(temporary, receipt_dir.join(&digest))?;
    Ok(digest)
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
            !source::is_sdk(&dep["name"])
                || !dep["kind"].is_null()
                || dep["uses_default_features"] == true
                || dep["features"]
                    .as_array()
                    .is_some_and(|features| !features.is_empty())
        })
    {
        return Err("the rules package depends on thrum alone, with default features off".into());
    }
    Ok(())
}

fn read_local(
    root: &Path,
    source: &str,
    files: &mut BTreeMap<String, String>,
    digest_files: &mut BTreeMap<String, String>,
) -> Result<bool> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let parsed = syn::parse_file(source)?;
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
        // An invocation, or syntax syn doesn't recognise, needs the compiler.
        _ => return true,
    };
    attrs.iter().any(|attr| !attr.path().is_ident("doc"))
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

struct RuleSyntax<'a> {
    path: &'a Path,
    failures: Vec<String>,
}

impl RuleSyntax<'_> {
    fn deny(&mut self, location: proc_macro2::Span, name: &syn::Path, detail: &str) {
        let name = name.segments.last().expect("a path has a segment");
        self.failures.push(format!(
            "{}:{}: {}: {detail}",
            self.path.display(),
            location.start().line,
            name.ident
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
                        &syn::Path::from(name),
                        "outside source or environment access in rules",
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
                        self.deny(
                            name.span(),
                            &syn::Path::from(name),
                            "build choices and lint suppressions do not belong in rules",
                        );
                    }
                }
                TokenTree::Group(group) => self.macro_tokens(group.stream()),
                _ => {}
            }
        }
    }
}

fn forbidden_macro(name: &str) -> bool {
    matches!(
        name,
        "cfg" | "include" | "include_str" | "include_bytes" | "env" | "option_env"
    )
}

fn forbidden_attribute(name: &str) -> bool {
    matches!(name, "cfg" | "cfg_attr" | "path" | "allow" | "expect")
}

impl<'ast> Visit<'ast> for RuleSyntax<'_> {
    fn visit_attribute(&mut self, attribute: &'ast Attribute) {
        let path = attribute.path();
        if path.is_ident("expect")
            && matches!(&attribute.meta, syn::Meta::List(list) if list.tokens.to_string().starts_with("clippy :: needless_pass_by_value , reason = "))
        {
            return;
        }
        if path
            .get_ident()
            .is_some_and(|name| forbidden_attribute(&name.to_string()))
        {
            self.deny(
                attribute.span(),
                path,
                "build choices and lint suppressions do not belong in rules",
            );
        }
        syn::visit::visit_attribute(self, attribute);
    }

    fn visit_macro(&mut self, invocation: &'ast Macro) {
        if invocation
            .path
            .segments
            .last()
            .is_some_and(|part| forbidden_macro(&part.ident.to_string()))
        {
            self.deny(
                invocation.span(),
                &invocation.path,
                "outside source or environment access in rules",
            );
        }
        self.macro_tokens(invocation.tokens.clone());
        syn::visit::visit_macro(self, invocation);
    }
}

fn digest(files: &BTreeMap<String, String>) -> String {
    fn field(hash: &mut Sha256, bytes: &[u8]) {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let mut hash = Sha256::new();
    hash.update(b"thrum-rule-sources-v1\0float_arithmetic,disallowed_methods,disallowed_types\0");
    field(&mut hash, PROFILE);
    for (name, source) in files {
        field(&mut hash, name.as_bytes());
        field(&mut hash, source.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

fn compiler_findings(output: &[u8], root: &Path) -> Vec<Value> {
    let mut findings = Vec::new();
    for line in output.split(|byte| *byte == b'\n') {
        let Ok(line) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let message = &line["message"];
        if line["reason"] != "compiler-message" || message["level"] != "error" {
            continue;
        }
        let Some(span) = message["spans"]
            .as_array()
            .and_then(|spans| spans.iter().find(|span| span["is_primary"] == true))
        else {
            continue;
        };
        let Some(file) = span["file_name"].as_str() else {
            continue;
        };
        let file = if file == "src/lib.rs" {
            root.to_owned()
        } else if let Some(relative) = file.strip_prefix("src/") {
            root.with_file_name(relative)
        } else {
            file.into()
        };
        let code = message["code"]["code"].as_str().unwrap_or("rule-compile");
        let suggestion = if code == "clippy::float_arithmetic" {
            Value::from("Use thrum::Num (or a typed unit built on it) for arithmetic in rules.")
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
    mut files: BTreeMap<String, String>,
    local: bool,
) -> Result<()> {
    for (name, source) in &files {
        let path = source_path(root, name);
        let mut syntax = RuleSyntax {
            path: &path,
            failures: Vec::new(),
        };
        syntax.visit_file(&syn::parse_file(source)?);
        if !syntax.failures.is_empty() {
            return Err(syntax.failures.join("\n").into());
        }
    }
    let project = output.join("rules");
    let source_dir = project.join("src");
    fs::create_dir_all(&source_dir)?;
    if local && let Ok(art) = fs::read_to_string(cargo.directory.join("src/art.rs")) {
        files.insert("art.rs".to_owned(), art);
        files
            .get_mut("lib.rs")
            .ok_or("missing lifted rules root")?
            .push_str("\n#[doc(hidden)] pub mod art;\n");
    }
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
        write_changed(&path, source.as_bytes())?;
    }
    write_changed(
        &project.join("Cargo.toml"),
        rules_manifest(cargo)?.as_bytes(),
    )?;
    write_changed(&project.join("clippy.toml"), PROFILE)?;
    let mut command = cargo.command("clippy");
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game)?;
    if let Some(registry) = sdk["source"].as_str().and_then(source::registry_index) {
        command.env("CARGO_REGISTRIES_THRUM_RESOLVED_INDEX", registry);
    }
    command
        .current_dir(&project)
        .env("CLIPPY_CONF_DIR", &project)
        .env(
            "CARGO_TARGET_DIR",
            Path::new(text(cargo.metadata, "target_directory")?).join("rules-check"),
        )
        .args(["--target", "host-tuple", "--all-targets", "--no-deps"]);
    if cargo.structured_findings {
        command.arg("--message-format=json");
    }
    command.arg("--");
    for lint in LINTS {
        command.arg("-F").arg(format!("clippy::{lint}"));
    }
    let clippy = command.output()?;
    if !clippy.status.success() {
        if cargo.structured_findings {
            let findings = compiler_findings(&clippy.stdout, root);
            if !findings.is_empty() {
                return Err(serde_json::json!({"success": false, "findings": findings})
                    .to_string()
                    .into());
            }
        }
        let mut report = String::from_utf8_lossy(&clippy.stderr)
            .replace("src/lib.rs", &root.display().to_string());
        if let Some(parent) = root.parent() {
            report = report.replace("--> src/", &format!("--> {}/", parent.display()));
        }
        return Err(report.trim_end().to_owned().into());
    }
    Ok(())
}

fn write_changed(path: &Path, contents: &[u8]) -> Result<()> {
    if fs::read(path).ok().as_deref() != Some(contents) {
        fs::write(path, contents)?;
    }
    Ok(())
}

fn source_path(root: &Path, name: &str) -> std::path::PathBuf {
    if name == "lib.rs" {
        root.to_owned()
    } else {
        root.with_file_name(name)
    }
}

fn rules_manifest(cargo: &Cargo<'_>) -> Result<String> {
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game)?;
    let package = text(sdk, "name")?;
    let (dependency, patches) = if let Some(registry) =
        sdk["source"].as_str().and_then(source::registry_index)
    {
        let version = format!("={}", text(sdk, "version")?);
        let default = "https://github.com/rust-lang/crates.io-index";
        let registry = if registry == default {
            ""
        } else {
            ", registry = \"thrum-resolved\""
        };
        (format!("version = {version:?}{registry}"), String::new())
    } else if let Some(source) = sdk["source"].as_str() {
        let (git, rev) = source
            .strip_prefix("git+")
            .and_then(|source| source.rsplit_once('#'))
            .ok_or("unsupported thrum source")?;
        let url = git.split_once('?').map_or(git, |(url, _)| url);
        let git = format!("git = {url:?}, rev = {rev:?}");
        (
            git.clone(),
            format!("[patch.crates-io]\nwgpu-core = {{ {git} }}\nwgpu-hal = {{ {git} }}\n"),
        )
    } else {
        let folder = Path::new(text(sdk, "manifest_path")?)
            .parent()
            .ok_or("thrum has no package folder")?;
        let repo = folder
            .ancestors()
            .nth(2)
            .ok_or("thrum has no repository folder")?;
        let core = repo.join("vendor/wgpu-core-30.0.1");
        let hal = repo.join("vendor/wgpu-hal-30.0.1");
        (
            format!("path = {:?}", folder.to_string_lossy()),
            format!(
                "[patch.crates-io]\nwgpu-core = {{ path = {:?} }}\nwgpu-hal = {{ path = {:?} }}\n",
                core.to_string_lossy(),
                hal.to_string_lossy()
            ),
        )
    };
    Ok(format!(
        "[workspace]\n[package]\nname = \"checked-game-rules\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\nthrum = {{ package = {package:?}, {dependency}, default-features = false }}\n{patches}"
    ))
}

pub(super) fn target(package: &Value) -> Result<&Value> {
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
