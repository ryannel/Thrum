//! Guard holding `DECLARED_EDGES` to the workspace's Rust sources (GATE-TIME WP46).
//!
//! Scans every workspace package's Rust files (other than `xtask`, which is a shared input) for
//! path literals that leave the package:
//! 1. `include_str!` / `include_bytes!` whose resolved path leaves the package folder;
//! 2. `.join("...")` / `.push("...")` climbing out of `CARGO_MANIFEST_DIR` with `..`;
//! 3. workspace-root path literals in a file that derived the workspace root.
//!
//! Each external read must be covered by the package's [`super::package_inputs`] (a workspace
//! dependency or a declared edge) or by [`super::SHARED_INPUTS`], or `./dev check` fails naming
//! the file, line and edge to add.

use std::{
    collections::BTreeSet,
    fmt::Write as _,
    path::{Path, PathBuf},
};

use super::{Graph, SHARED_INPUTS, matches, normalise, package_inputs, under};

/// Workspace-root directory prefixes recognised when a file derives the workspace root.
const ROOT_PREFIXES: &[&str] = &[
    "docs/",
    "tests/fixtures/",
    "crates/",
    "examples/",
    "tools/",
    "scripts/",
    ".config/",
];

/// Non-path JSON-RPC method names that happen to start with `tools/`.
const NON_PATH_LITERALS: &[&str] = &["tools/list", "tools/call"];

/// How the source constructed the external path literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ReadKind {
    Include,
    ManifestJoin,
    RootJoin,
}

impl ReadKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Include => "include",
            Self::ManifestJoin => "manifest-join",
            Self::RootJoin => "workspace-root",
        }
    }
}

/// One path literal in a workspace package's Rust source that resolves outside the package.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FoundRead {
    pub(crate) package: String,
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) target: String,
    pub(crate) kind: ReadKind,
}

/// How an external read is covered by the selection rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Coverage {
    SharedInput(&'static str),
    WorkspaceDependency(String),
    DeclaredEdge(String),
    Undeclared,
}

/// One external read paired with its coverage classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuditedRead {
    pub(crate) read: FoundRead,
    pub(crate) coverage: Coverage,
}

/// Checks every workspace package's Rust sources under `root` against `graph` and
/// [`super::DECLARED_EDGES`]. Returns an error naming every undeclared read with its file, line
/// and the edge to add.
pub(crate) fn check_workspace(root: &Path, graph: &Graph) -> Result<Vec<AuditedRead>, String> {
    check_workspace_with_edges(root, graph, None)
}

/// Same as [`check_workspace`], with an optional extra slice of `(path, package)` edges for
/// fixture tests.
pub(crate) fn check_workspace_with_edges(
    root: &Path,
    graph: &Graph,
    extra_edges: Option<&[(&str, &str)]>,
) -> Result<Vec<AuditedRead>, String> {
    let audited = audit_workspace_with_edges(root, graph, extra_edges)?;
    let missing: Vec<&FoundRead> = audited
        .iter()
        .filter(|entry| entry.coverage == Coverage::Undeclared)
        .map(|entry| &entry.read)
        .collect();
    if missing.is_empty() {
        return Ok(audited);
    }
    let mut message = format!(
        "undeclared cross-package or fixture read(s) ({}):\n",
        missing.len()
    );
    for read in missing {
        let suggested = suggested_edge_path(root, &read.target);
        let _ = writeln!(
            message,
            "  {}:{}: package `{}` reads `{}` ({}) — add Edge {{ path: \"{}\", package: \"{}\", reader: \"...\" }} to DECLARED_EDGES in tools/xtask/src/selection.rs",
            read.file,
            read.line,
            read.package,
            read.target,
            read.kind.label(),
            suggested,
            read.package,
        );
    }
    Err(message.trim_end().to_owned())
}

/// Scans every workspace package (other than `xtask`) and classifies each external read.
pub(crate) fn audit_workspace_with_edges(
    root: &Path,
    graph: &Graph,
    extra_edges: Option<&[(&str, &str)]>,
) -> Result<Vec<AuditedRead>, String> {
    let mut found = BTreeSet::new();
    for package in &graph.packages {
        if package.name == "xtask" {
            continue;
        }
        let pkg_dir = root.join(&package.folder);
        if !pkg_dir.is_dir() {
            continue;
        }
        let mut rs_files = Vec::new();
        collect_rust_files(&pkg_dir, &mut rs_files)?;
        rs_files.sort();
        for abs in rs_files {
            let rel = abs
                .strip_prefix(root)
                .map_err(|error| format!("{}: {error}", abs.display()))?;
            let rel_text = slash_path(rel);
            let source = std::fs::read_to_string(&abs)
                .map_err(|error| format!("read {}: {error}", abs.display()))?;
            for read in scan_file(&package.name, &package.folder, &rel_text, &source) {
                found.insert(read);
            }
        }
    }
    let audited = found
        .into_iter()
        .map(|read| {
            let coverage = classify_read(graph, &read, extra_edges);
            AuditedRead { read, coverage }
        })
        .collect();
    Ok(audited)
}

fn classify_read(
    graph: &Graph,
    read: &FoundRead,
    extra_edges: Option<&[(&str, &str)]>,
) -> Coverage {
    if let Some((rule, _)) = SHARED_INPUTS
        .iter()
        .find(|(rule, _)| matches(&read.target, rule))
    {
        return Coverage::SharedInput(rule);
    }
    let inputs = package_inputs(graph, &read.package);
    if let Some(owner) = graph.owner(&read.target)
        && inputs.packages.contains(&owner.name)
    {
        return Coverage::WorkspaceDependency(owner.name.clone());
    }
    if let Some(edge) = inputs
        .edges
        .iter()
        .find(|edge| matches(&read.target, edge.path))
    {
        return Coverage::DeclaredEdge(edge.path.to_owned());
    }
    if let Some(extra) = extra_edges
        && let Some((path, _)) = extra
            .iter()
            .find(|(path, pkg)| *pkg == read.package && matches(&read.target, path))
    {
        return Coverage::DeclaredEdge((*path).to_owned());
    }
    Coverage::Undeclared
}

fn suggested_edge_path(root: &Path, target: &str) -> String {
    if root.join(target).is_dir() && !target.ends_with('/') {
        format!("{target}/")
    } else {
        target.to_owned()
    }
}

fn collect_rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|error| format!("read directory {}: {error}", dir.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("directory entry in {}: {error}", dir.display()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("file type {}: {error}", path.display()))?;
        if file_type.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            collect_rust_files(&path, out)?;
        } else if file_type.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Scans one Rust source file for path literals that leave `package_folder`.
pub(crate) fn scan_file(
    package: &str,
    package_folder: &str,
    file: &str,
    source: &str,
) -> Vec<FoundRead> {
    let clean = strip_comments(source);
    let file_dir = Path::new(file).parent().map(slash_path).unwrap_or_default();
    let mut results = Vec::new();
    let mut derives_root = false;

    // 1. include_str! and include_bytes!
    scan_includes(
        &clean,
        package,
        package_folder,
        file,
        &file_dir,
        &mut results,
    );

    // 2. .join("...") and .push("...") with `..`
    scan_parent_joins(
        &clean,
        package,
        package_folder,
        file,
        &mut derives_root,
        &mut results,
    );

    // Detect other workspace-root derivations: CARGO_MANIFEST_DIR + .parent(, or build.rs with Path::new("..")
    if clean.contains("CARGO_MANIFEST_DIR") && clean.contains(".parent(") {
        derives_root = true;
    }
    if file.ends_with("/build.rs") && (clean.contains("\"../..\"") || clean.contains("\"..\"")) {
        derives_root = true;
    }

    // 3. Derived workspace-root path literals
    if derives_root {
        scan_root_literals(&clean, package, package_folder, file, &mut results);
    }

    results
}

fn scan_includes(
    clean: &str,
    package: &str,
    package_folder: &str,
    file: &str,
    file_dir: &str,
    out: &mut Vec<FoundRead>,
) {
    for macro_name in ["include_str!", "include_bytes!"] {
        let mut cursor = 0;
        while let Some(offset) = clean[cursor..].find(macro_name) {
            let start = cursor + offset;
            cursor = start + macro_name.len();
            // Ensure this is not part of a longer identifier.
            if start > 0 && is_ident_char(clean.as_bytes()[start - 1]) {
                continue;
            }
            let Some(after_open) = skip_ws_and_char(clean, cursor, b'(') else {
                continue;
            };
            let after_ws = skip_ws(clean, after_open);
            let Some((literal, end)) = parse_string_literal(clean, after_ws) else {
                continue;
            };
            cursor = end;
            let resolved = resolve_relative(file_dir, &literal);
            let leaves = match &resolved {
                None => true,
                Some(path) => !under(path, package_folder),
            };
            if leaves {
                let target = resolved.unwrap_or(literal);
                if !is_scratch_or_build(&target) {
                    out.push(FoundRead {
                        package: package.to_owned(),
                        file: file.to_owned(),
                        line: line_number(clean, start),
                        target,
                        kind: ReadKind::Include,
                    });
                }
            }
        }
    }
}

fn scan_parent_joins(
    clean: &str,
    package: &str,
    package_folder: &str,
    file: &str,
    derives_root: &mut bool,
    out: &mut Vec<FoundRead>,
) {
    for method in [".join", ".push"] {
        let mut cursor = 0;
        while let Some(offset) = clean[cursor..].find(method) {
            let start = cursor + offset;
            cursor = start + method.len();
            let Some(after_open) = skip_ws_and_char(clean, cursor, b'(') else {
                continue;
            };
            let after_ws = skip_ws(clean, after_open);
            let Some((literal, end)) = parse_string_literal(clean, after_ws) else {
                continue;
            };
            cursor = end;
            if !literal.starts_with("..") {
                continue;
            }
            if is_pure_parent_climb(&literal) {
                if resolve_relative(package_folder, &literal)
                    .is_none_or(|path| path.is_empty() || !under(&path, package_folder))
                {
                    *derives_root = true;
                }
                continue;
            }
            let Some(resolved) = resolve_relative(package_folder, &literal) else {
                continue;
            };
            if !under(&resolved, package_folder) && !is_scratch_or_build(&resolved) {
                out.push(FoundRead {
                    package: package.to_owned(),
                    file: file.to_owned(),
                    line: line_number(clean, start),
                    target: resolved,
                    kind: ReadKind::ManifestJoin,
                });
            }
        }
    }
}

fn scan_root_literals(
    clean: &str,
    package: &str,
    package_folder: &str,
    file: &str,
    out: &mut Vec<FoundRead>,
) {
    let bytes = clean.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some((literal, end)) = parse_string_literal(clean, i) {
            let start = i;
            i = end;
            if literal.is_empty()
                || literal.chars().any(char::is_whitespace)
                || NON_PATH_LITERALS.contains(&literal.as_str())
            {
                continue;
            }
            if !is_root_path_literal(&literal) {
                continue;
            }
            // Ignore `.join("tests/fixtures/...")` directly chained onto `CARGO_MANIFEST_DIR`
            // without a parent climb: that stays inside the package.
            if is_direct_manifest_join(clean, start) {
                continue;
            }
            let resolved = slash_path(&normalise(Path::new(&literal)));
            if resolved.is_empty()
                || under(&resolved, package_folder)
                || is_scratch_or_build(&resolved)
            {
                continue;
            }
            out.push(FoundRead {
                package: package.to_owned(),
                file: file.to_owned(),
                line: line_number(clean, start),
                target: resolved,
                kind: ReadKind::RootJoin,
            });
        } else {
            i += 1;
        }
    }
}

fn slash_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn is_root_path_literal(literal: &str) -> bool {
    ROOT_PREFIXES
        .iter()
        .any(|prefix| literal.starts_with(prefix))
}

fn is_direct_manifest_join(clean: &str, literal_start: usize) -> bool {
    let prefix = clean[..literal_start].trim_end();
    let Some(before_paren) = prefix.strip_suffix('(') else {
        return false;
    };
    let before_paren = before_paren.trim_end();
    let Some(before_method) = before_paren
        .strip_suffix(".join")
        .or_else(|| before_paren.strip_suffix(".push"))
    else {
        return false;
    };
    let receiver = before_method.trim_end();
    receiver.ends_with("env!(\"CARGO_MANIFEST_DIR\"))")
}

fn is_pure_parent_climb(literal: &str) -> bool {
    let mut saw_parent = false;
    for segment in literal.split('/') {
        match segment {
            "" | "." => {}
            ".." => saw_parent = true,
            _ => return false,
        }
    }
    saw_parent
}

fn is_scratch_or_build(path: &str) -> bool {
    under(path, "tmp") || under(path, "target")
}

/// Resolves `rel` against `base` (both workspace-relative `/` paths). Returns `None` if `rel`
/// climbs above the workspace root.
fn resolve_relative(base: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for segment in rel.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

fn line_number(text: &str, byte_offset: usize) -> usize {
    text[..byte_offset]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn skip_ws(text: &str, mut index: usize) -> usize {
    let bytes = text.as_bytes();
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

fn skip_ws_and_char(text: &str, index: usize, expected: u8) -> Option<usize> {
    let i = skip_ws(text, index);
    (text.as_bytes().get(i) == Some(&expected)).then_some(i + 1)
}

/// Parses a regular (`"..."`) or raw (`r"..."`, `r#"..."#`) Rust string literal starting at
/// `start`, returning its unescaped content and the byte offset after the closing quote.
fn parse_string_literal(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) == Some(&b'"') {
        let mut out = String::new();
        let mut i = start + 1;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\\' {
                if i + 1 < bytes.len() {
                    let next = bytes[i + 1];
                    match next {
                        b'"' | b'\\' => {
                            out.push(char::from(next));
                            i += 2;
                        }
                        b'n' => {
                            out.push('\n');
                            i += 2;
                        }
                        b't' => {
                            out.push('\t');
                            i += 2;
                        }
                        _ => {
                            i += 2;
                        }
                    }
                    continue;
                }
                return None;
            }
            if b == b'"' {
                return Some((out, i + 1));
            }
            let ch = text[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
        return None;
    }
    if bytes.get(start) == Some(&b'r') && (start == 0 || !is_ident_char(bytes[start - 1])) {
        let mut i = start + 1;
        let mut hashes = 0usize;
        while bytes.get(i) == Some(&b'#') {
            hashes += 1;
            i += 1;
        }
        if bytes.get(i) != Some(&b'"') {
            return None;
        }
        let body_start = i + 1;
        let mut closing = String::with_capacity(hashes + 1);
        closing.push('"');
        for _ in 0..hashes {
            closing.push('#');
        }
        let end_rel = text[body_start..].find(&closing)?;
        let content = text[body_start..body_start + end_rel].to_owned();
        return Some((content, body_start + end_rel + closing.len()));
    }
    None
}

/// Replaces Rust line comments (`//...`) and nested block comments (`/* ... */`) with spaces
/// while preserving newlines and string/char literals so line numbers remain exact.
fn strip_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        // Regular string literal
        if b == b'"' {
            out.push('"');
            i += 1;
            while i < bytes.len() {
                let ch = source[i..].chars().next().unwrap_or('\0');
                out.push(ch);
                i += ch.len_utf8();
                if ch == '\\' && i < bytes.len() {
                    let esc = source[i..].chars().next().unwrap_or('\0');
                    out.push(esc);
                    i += esc.len_utf8();
                } else if ch == '"' {
                    break;
                }
            }
            continue;
        }
        // Raw string literal r"..." or r#"..."#
        if b == b'r' && (i == 0 || !is_ident_char(bytes[i - 1])) {
            let mut j = i + 1;
            let mut hashes = 0usize;
            while bytes.get(j) == Some(&b'#') {
                hashes += 1;
                j += 1;
            }
            if bytes.get(j) == Some(&b'"') {
                let mut closing = String::with_capacity(hashes + 1);
                closing.push('"');
                for _ in 0..hashes {
                    closing.push('#');
                }
                if let Some(rel_end) = source[j + 1..].find(&closing) {
                    let end = j + 1 + rel_end + closing.len();
                    out.push_str(&source[i..end]);
                    i = end;
                    continue;
                }
            }
        }
        // Character literal (e.g. '"', '\'', '\\') so '"' does not start a string
        if b == b'\'' && i + 2 < bytes.len() {
            if bytes[i + 1] == b'\\' && i + 3 < bytes.len() && bytes[i + 3] == b'\'' {
                out.push_str(&source[i..i + 4]);
                i += 4;
                continue;
            }
            if bytes[i + 1] != b'\'' && bytes[i + 1] != b'\\' && bytes[i + 2] == b'\'' {
                out.push_str(&source[i..i + 3]);
                i += 3;
                continue;
            }
        }
        // Line comment
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        // Nested block comment
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let mut depth = 1usize;
            out.push_str("  ");
            i += 2;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                } else if bytes[i] == b'\n' {
                    out.push('\n');
                    i += 1;
                } else {
                    let ch = source[i..].chars().next().unwrap_or(' ');
                    out.push(' ');
                    i += ch.len_utf8();
                }
            }
            continue;
        }
        let ch = source[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Coverage, check_workspace, check_workspace_with_edges};
    use crate::selection::{Graph, Package};

    fn describe_coverage(coverage: &Coverage) -> String {
        match coverage {
            Coverage::SharedInput(rule) => format!("shared input `{rule}`"),
            Coverage::WorkspaceDependency(dep) => format!("workspace dependency `{dep}`"),
            Coverage::DeclaredEdge(path) => format!("declared edge `{path}`"),
            Coverage::Undeclared => "undeclared".to_owned(),
        }
    }

    fn fixture_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "xtask-undeclared-read-{label}-{}",
            std::process::id()
        ));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(dir.join("crates/sample/tests")).unwrap();
        std::fs::create_dir_all(dir.join("crates/sample/src")).unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::create_dir_all(dir.join("tests/fixtures/alpha")).unwrap();
        std::fs::write(dir.join("docs/GUIDE.md"), "# Guide\n").unwrap();
        std::fs::write(dir.join("tests/fixtures/alpha/data.bin"), "data").unwrap();
        dir
    }

    fn sample_graph() -> Graph {
        Graph {
            packages: vec![Package {
                name: "sample".into(),
                folder: "crates/sample".into(),
                dependencies: vec![],
            }],
        }
    }

    #[test]
    fn undeclared_read_refuses_manifest_dir_docs_join_and_passes_when_covered() {
        let dir = fixture_dir("manifest-docs");
        let graph = sample_graph();
        std::fs::write(
            dir.join("crates/sample/tests/guide.rs"),
            r#"
use std::path::Path;
#[test]
fn reads_guide() {
    let _p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/GUIDE.md");
}
"#,
        )
        .unwrap();

        let err = check_workspace(&dir, &graph).unwrap_err();
        assert!(
            err.contains("crates/sample/tests/guide.rs:5")
                && err.contains("docs/GUIDE.md")
                && err.contains("DECLARED_EDGES"),
            "{err}"
        );

        check_workspace_with_edges(&dir, &graph, Some(&[("docs/GUIDE.md", "sample")])).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undeclared_read_refuses_derived_workspace_root_fixture_join_and_passes_when_covered() {
        let dir = fixture_dir("root-fixture");
        let graph = sample_graph();
        std::fs::write(
            dir.join("crates/sample/tests/fixture.rs"),
            r#"
use std::path::Path;
fn workspace_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}
#[test]
fn reads_fixture() {
    let _p = workspace_root().join("tests/fixtures/alpha/data.bin");
}
"#,
        )
        .unwrap();

        let err = check_workspace(&dir, &graph).unwrap_err();
        assert!(
            err.contains("crates/sample/tests/fixture.rs:8")
                && err.contains("tests/fixtures/alpha/data.bin")
                && err.contains("DECLARED_EDGES"),
            "{err}"
        );

        check_workspace_with_edges(&dir, &graph, Some(&[("tests/fixtures/alpha/", "sample")]))
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undeclared_read_refuses_include_str_and_include_bytes_leaving_package_and_passes_when_covered()
     {
        let dir = fixture_dir("includes");
        let graph = sample_graph();
        std::fs::write(
            dir.join("crates/sample/src/lib.rs"),
            r#"
const GUIDE: &str = include_str!("../../../docs/GUIDE.md");
const DATA: &[u8] = include_bytes!("../../../tests/fixtures/alpha/data.bin");
"#,
        )
        .unwrap();

        let err = check_workspace(&dir, &graph).unwrap_err();
        assert!(
            err.contains("crates/sample/src/lib.rs:2")
                && err.contains("docs/GUIDE.md")
                && err.contains("crates/sample/src/lib.rs:3")
                && err.contains("tests/fixtures/alpha/data.bin"),
            "{err}"
        );

        check_workspace_with_edges(
            &dir,
            &graph,
            Some(&[
                ("docs/GUIDE.md", "sample"),
                ("tests/fixtures/alpha/data.bin", "sample"),
            ]),
        )
        .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undeclared_read_passes_for_paths_staying_inside_the_package() {
        let dir = fixture_dir("inside-pkg");
        let graph = sample_graph();
        std::fs::write(
            dir.join("crates/sample/src/lib.rs"),
            r#"
const LOCAL_TEXT: &str = include_str!("local.txt");
const LOCAL_BYTES: &[u8] = include_bytes!("../tests/local.bin");
"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/sample/tests/local.rs"),
            r#"
use std::path::Path;
// Comment mentioning "../../docs/GUIDE.md" and include_str!("../../../docs/GUIDE.md")
#[test]
fn reads_local() {
    let _a = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/local.bin");
    let _b = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/src/lib.rs");
}
"#,
        )
        .unwrap();

        let audited = check_workspace(&dir, &graph).unwrap();
        assert!(
            audited.is_empty(),
            "expected no external reads, got {audited:?}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undeclared_read_guard_passes_on_the_merged_workspace() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root");
        let graph = Graph::read().expect("workspace graph");
        let audited = check_workspace(root, &graph).expect("workspace undeclared-read guard");
        assert!(
            !audited.is_empty(),
            "expected workspace audit to find covered external reads"
        );
        if std::env::var_os("THRUM_PRINT_READ_AUDIT").is_some() {
            for entry in &audited {
                println!(
                    "| `{}` | `{}:{}` | {} | `{}` | {} |",
                    entry.read.package,
                    entry.read.file,
                    entry.read.line,
                    entry.read.kind.label(),
                    entry.read.target,
                    describe_coverage(&entry.coverage)
                );
            }
        }
    }
}
