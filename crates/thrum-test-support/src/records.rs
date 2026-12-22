//! Hold a crate's WGSL records to its Rust structs: member names, offsets, sizes and scalar kinds.
//!
//! [`bound`] checks every struct a shader binds as a uniform or storage buffer, and every struct those hold, so
//! a new bound struct without a Rust record fails. [`named`] checks named structs whether or not anything binds
//! them, for a record declared in a shader that does not parse alone. [`declarations`] keeps only a source's
//! structs and bindings, for a shader whose functions need another crate's library. A Rust record is a
//! [`RecordLayout`], from the renderer, or from [`record!`](crate::record) in a test that can see the type.

use std::collections::BTreeSet;

pub use thrum_render::{RecordLayout, RecordMember, RecordScalar};
use wgpu::naga::{self, Handle, Module, ScalarKind, Type, TypeInner, proc::Layouter};

/// The scalar kind a Rust member type stores, for [`record!`](crate::record). A nested record has none.
pub trait Kind {
    /// The scalar kind, or `None` for a nested record.
    const KIND: Option<RecordScalar>;
}

impl Kind for u32 {
    const KIND: Option<RecordScalar> = Some(RecordScalar::Uint);
}
impl Kind for i32 {
    const KIND: Option<RecordScalar> = Some(RecordScalar::Sint);
}
impl Kind for f32 {
    const KIND: Option<RecordScalar> = Some(RecordScalar::Float);
}
impl<T: Kind, const N: usize> Kind for [T; N] {
    const KIND: Option<RecordScalar> = T::KIND;
}

/// One member of a record, for [`record!`](crate::record): its size and kind come from the member's type.
#[doc(hidden)]
#[must_use]
pub fn member<T, F: Kind>(name: &'static str, offset: usize, _: fn(&T) -> &F) -> RecordMember {
    RecordMember {
        name,
        offset,
        size: size_of::<F>(),
        kind: F::KIND,
    }
}

/// The [`RecordLayout`] of a `#[repr(C)]` Rust struct, named as its WGSL struct, listing every member in WGSL
/// order. A member the WGSL names otherwise takes `as "name"`.
///
/// ```
/// #[repr(C)]
/// struct Material {
///     base_rgba: [f32; 4],
///     flags: u32,
/// }
/// let layout = thrum_test_support::record!(Material as "MaterialRecord", base_rgba as "base", flags);
/// assert_eq!((layout.name, layout.size), ("MaterialRecord", 20));
/// assert_eq!((layout.members[1].name, layout.members[1].offset), ("flags", 16));
/// ```
#[macro_export]
macro_rules! record {
    ($ty:ty $(as $name:literal)?, $($field:ident $(as $alias:literal)?),+ $(,)?) => {
        $crate::records::RecordLayout {
            name: $crate::record!(@name $ty $(, $name)?),
            size: ::std::mem::size_of::<$ty>(),
            members: vec![$(
                $crate::records::member(
                    $crate::record!(@field $field $(, $alias)?),
                    ::std::mem::offset_of!($ty, $field),
                    |record: &$ty| &record.$field,
                )
            ),+],
        }
    };
    (@name $ty:ty, $name:literal) => { $name };
    (@name $ty:ty) => { stringify!($ty) };
    (@field $field:ident, $alias:literal) => { $alias };
    (@field $field:ident) => { stringify!($field) };
}

/// Keep only `source`'s struct declarations and its `@group` bindings, for a shader whose functions need
/// declarations another crate supplies.
///
/// # Panics
/// Fails if a struct or a binding does not close.
#[must_use]
pub fn declarations(source: &str) -> String {
    let mut result = String::new();
    for marker in ["struct ", "@group("] {
        let mut rest = source;
        while let Some(at) = rest.find(marker) {
            rest = &rest[at..];
            let end = if marker == "struct " {
                rest.find('}').expect("struct closes") + 1
            } else {
                rest.find(';').expect("binding ends") + 1
            };
            result.push_str(&rest[..end]);
            result.push('\n');
            rest = &rest[end..];
        }
    }
    result
}

const SOURCE_MARKER: &str = "// thrum-wgsl-source: ";
const END_MARKER: &str = "// thrum-wgsl-end";

/// Project `source` to its top-level declarations (`enable`, `requires`, `diagnostic`, `alias`, `const`,
/// `override`, `struct`, and `@group` bindings) while preserving `// thrum-wgsl-source: ` and
/// `// thrum-wgsl-end` markers in source order and skipping comments and function bodies.
#[must_use]
pub fn top_level_declarations(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut result = String::with_capacity(source.len() / 4);
    let mut cursor = 0;

    while cursor < bytes.len() {
        cursor = skip_ws_and_comments(source, cursor, &mut result);
        if cursor >= bytes.len() {
            break;
        }
        if bytes[cursor] == b';' {
            cursor += 1;
            continue;
        }

        let item_start = cursor;
        let (after_attrs, has_group) = skip_leading_attributes(source, cursor);
        let (keyword, after_keyword) = read_ident(source, after_attrs);

        match keyword {
            "struct" => {
                cursor = scan_block_item(source, after_keyword, None);
                if bytes.get(cursor) == Some(&b';') {
                    cursor += 1;
                }
                result.push_str(&source[item_start..cursor]);
                result.push('\n');
            }
            "fn" => {
                cursor = scan_block_item(source, after_keyword, Some(&mut result));
            }
            "enable" | "requires" | "diagnostic" | "alias" | "const" | "override" => {
                cursor = scan_semicolon_item(source, after_keyword, None);
                result.push_str(&source[item_start..cursor]);
                result.push('\n');
            }
            "var" => {
                if has_group {
                    cursor = scan_semicolon_item(source, after_keyword, None);
                    result.push_str(&source[item_start..cursor]);
                    result.push('\n');
                } else {
                    cursor = scan_semicolon_item(source, after_keyword, Some(&mut result));
                }
            }
            _ => {
                cursor = scan_unknown_item(source, after_keyword.max(cursor + 1), &mut result);
            }
        }
    }

    result
}

fn emit_marker_if_present(line: &str, out: &mut String) {
    let line = line.strip_suffix('\r').unwrap_or(line);
    if line.starts_with(SOURCE_MARKER) || line == END_MARKER {
        out.push_str(line);
        out.push('\n');
    }
}

fn skip_line_comment(source: &str, start: usize, markers: Option<&mut String>) -> usize {
    let bytes = source.as_bytes();
    let mut i = start + 2;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    if let Some(out) = markers {
        emit_marker_if_present(&source[start..i], out);
    }
    if i < bytes.len() { i + 1 } else { i }
}

fn skip_block_comment(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 2;
    let mut depth = 1usize;
    while i + 1 < bytes.len() && depth > 0 {
        if bytes[i] == b'/' && bytes[i + 1] == b'*' {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    if depth > 0 { bytes.len() } else { i }
}

fn skip_ws_and_comments(source: &str, mut cursor: usize, markers: &mut String) -> usize {
    let bytes = source.as_bytes();
    loop {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'/' {
            cursor = skip_line_comment(source, cursor, Some(markers));
        } else if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'*' {
            cursor = skip_block_comment(bytes, cursor);
        } else {
            return cursor;
        }
    }
}

fn skip_ws_and_comments_silent(source: &str, mut cursor: usize) -> usize {
    let bytes = source.as_bytes();
    loop {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'/' {
            cursor = skip_line_comment(source, cursor, None);
        } else if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'*' {
            cursor = skip_block_comment(bytes, cursor);
        } else {
            return cursor;
        }
    }
}

fn read_ident(source: &str, start: usize) -> (&str, usize) {
    let bytes = source.as_bytes();
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    (&source[start..end], end)
}

fn skip_leading_attributes(source: &str, mut cursor: usize) -> (usize, bool) {
    let bytes = source.as_bytes();
    let mut has_group = false;
    loop {
        cursor = skip_ws_and_comments_silent(source, cursor);
        if bytes.get(cursor) != Some(&b'@') {
            return (cursor, has_group);
        }
        cursor = skip_ws_and_comments_silent(source, cursor + 1);
        let (attr, next) = read_ident(source, cursor);
        if attr == "group" {
            has_group = true;
        }
        cursor = skip_ws_and_comments_silent(source, next);
        if bytes.get(cursor) == Some(&b'(') {
            cursor = skip_balanced_parens(source, cursor);
        }
    }
}

fn skip_balanced_parens(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut i = start + 1;
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i = skip_line_comment(source, i, None);
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i = skip_block_comment(bytes, i);
        } else {
            match bytes[i] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            i += 1;
        }
    }
    i
}

fn scan_block_item(source: &str, mut cursor: usize, mut markers: Option<&mut String>) -> usize {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut entered = false;
    while cursor < bytes.len() {
        if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'/' {
            cursor = skip_line_comment(source, cursor, markers.as_deref_mut());
        } else if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'*' {
            cursor = skip_block_comment(bytes, cursor);
        } else {
            match bytes[cursor] {
                b'{' => {
                    depth += 1;
                    entered = true;
                }
                b'}' if depth > 0 => {
                    depth -= 1;
                    if entered && depth == 0 {
                        return cursor + 1;
                    }
                }
                _ => {}
            }
            cursor += 1;
        }
    }
    cursor
}

fn scan_semicolon_item(source: &str, mut cursor: usize, mut markers: Option<&mut String>) -> usize {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    while cursor < bytes.len() {
        if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'/' {
            cursor = skip_line_comment(source, cursor, markers.as_deref_mut());
        } else if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'*' {
            cursor = skip_block_comment(bytes, cursor);
        } else {
            match bytes[cursor] {
                b'(' | b'{' | b'[' => depth += 1,
                b')' | b'}' | b']' => depth = depth.saturating_sub(1),
                b';' if depth == 0 => return cursor + 1,
                _ => {}
            }
            cursor += 1;
        }
    }
    cursor
}

fn scan_unknown_item(source: &str, mut cursor: usize, markers: &mut String) -> usize {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    while cursor < bytes.len() {
        if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'/' {
            cursor = skip_line_comment(source, cursor, Some(markers));
        } else if cursor + 1 < bytes.len() && bytes[cursor] == b'/' && bytes[cursor + 1] == b'*' {
            cursor = skip_block_comment(bytes, cursor);
        } else {
            match bytes[cursor] {
                b'{' => depth += 1,
                b'}' if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        return cursor + 1;
                    }
                }
                b';' if depth == 0 => return cursor + 1,
                _ => {}
            }
            cursor += 1;
        }
    }
    cursor
}

/// Parse WGSL, failing the test with the parser's report under `name`.
///
/// # Panics
/// Fails if `source` does not parse.
#[must_use]
pub fn parse(name: &str, source: &str) -> Module {
    naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(source)))
}

/// Every struct `module` binds as a uniform or storage buffer, and every struct those hold.
#[must_use]
pub fn bound_structs(module: &Module) -> BTreeSet<Handle<Type>> {
    fn visit(module: &Module, ty: Handle<Type>, found: &mut BTreeSet<Handle<Type>>) {
        match &module.types[ty].inner {
            TypeInner::Struct { members, .. } => {
                if found.insert(ty) {
                    for member in members {
                        visit(module, member.ty, found);
                    }
                }
            }
            TypeInner::Array { base, .. } | TypeInner::BindingArray { base, .. } => {
                visit(module, *base, found);
            }
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    for (_, global) in module.global_variables.iter() {
        if global.binding.is_some()
            && matches!(
                global.space,
                naga::AddressSpace::Uniform | naga::AddressSpace::Storage { .. }
            )
        {
            visit(module, global.ty, &mut found);
        }
    }
    found
}

/// Check every struct `source` binds, and every struct those hold, against the record of the same name in
/// `layouts`, and return the names checked. `name` labels the shader in a failure.
///
/// # Panics
/// Fails if `source` does not parse, a bound struct has no record, or any member's name, offset, size or scalar
/// kind, the member count or the struct's size differs.
#[must_use]
pub fn bound<'a>(name: &str, source: &str, layouts: &'a [RecordLayout]) -> BTreeSet<&'a str> {
    bound_module(&parse(name, source), layouts)
}

/// Check bound records as in [`bound`] when the caller also validates the parsed module.
///
/// # Panics
/// Fails if a bound record is missing or differs from its Rust layout.
#[must_use]
pub fn bound_module<'a>(module: &Module, layouts: &'a [RecordLayout]) -> BTreeSet<&'a str> {
    let layouter = layouter(module);
    let mut checked = BTreeSet::new();
    for ty in bound_structs(module) {
        let record = module.types[ty].name.as_deref().expect("bound struct name");
        let rust = layouts
            .iter()
            .find(|layout| layout.name == record)
            .unwrap_or_else(|| panic!("bound WGSL struct {record} has no Rust Pod record"));
        compare(module, &layouter, ty, rust);
        checked.insert(rust.name);
    }
    checked
}

/// Check the struct named by each of `layouts` in `source`, bound or not. `name` labels the shader in a failure.
///
/// # Panics
/// Fails if `source` does not parse, a record's struct is missing, or any member's name, offset, size or scalar
/// kind, the member count or the struct's size differs.
pub fn named(name: &str, source: &str, layouts: &[RecordLayout]) {
    let module = parse(name, source);
    let layouter = layouter(&module);
    for rust in layouts {
        let (ty, _) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(rust.name))
            .unwrap_or_else(|| panic!("{name} declares no WGSL struct {}", rust.name));
        compare(&module, &layouter, ty, rust);
    }
}

fn layouter(module: &Module) -> Layouter {
    let mut layouter = Layouter::default();
    layouter.update(module.to_ctx()).expect("WGSL type layout");
    layouter
}

fn compare(module: &Module, layouter: &Layouter, ty: Handle<Type>, rust: &RecordLayout) {
    let name = rust.name;
    let TypeInner::Struct { members, span } = &module.types[ty].inner else {
        panic!("{name} is not a WGSL struct")
    };
    assert_eq!(*span as usize, rust.size, "{name} size");
    assert_eq!(members.len(), rust.members.len(), "{name} member count");
    for (wgsl, rust) in members.iter().zip(&rust.members) {
        let member = rust.name;
        assert_eq!(wgsl.name.as_deref(), Some(member), "{name} member name");
        assert_eq!(wgsl.offset as usize, rust.offset, "{name}.{member} offset");
        assert_eq!(
            layouter[wgsl.ty].size as usize, rust.size,
            "{name}.{member} size"
        );
        assert_eq!(
            scalar_kind(module, wgsl.ty),
            rust.kind,
            "{name}.{member} scalar kind"
        );
    }
}

fn scalar_kind(module: &Module, ty: Handle<Type>) -> Option<RecordScalar> {
    match module.types[ty].inner {
        TypeInner::Scalar(scalar)
        | TypeInner::Atomic(scalar)
        | TypeInner::Vector { scalar, .. }
        | TypeInner::Matrix { scalar, .. } => Some(match scalar.kind {
            ScalarKind::Float => RecordScalar::Float,
            ScalarKind::Sint => RecordScalar::Sint,
            ScalarKind::Uint => RecordScalar::Uint,
            other => panic!("unexpected scalar kind {other:?}"),
        }),
        TypeInner::Array { base, .. } => scalar_kind(module, base),
        TypeInner::Struct { .. } => None,
        ref unexpected => panic!("unexpected member type {unexpected:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_level_declarations_keeps_declarations_and_markers_while_skipping_comments_and_functions()
    {
        let source = "\
// Reconstruct struct Fake { x: u32 } and @group(9) @binding(9) var<uniform> bogus: Fake;
/* outer /* nested struct AlsoFake { } */ @group(8) */
// thrum-wgsl-source: a.wgsl
enable f16;
const COUNT: u32 = 4u;
alias Elem = vec4<f32>;
override SCALE: f32 = 1.0;
struct Record {
    items: array<Elem, COUNT>,
}
@group(0) @binding(0) var<uniform> record_buf: Record;
var<private> scratch: u32 = 0u;
@compute @workgroup_size(8, 8, 1)
fn main() {
    let x = record_buf.items[0];
    if (x.x > 0.0) { return; }
}
// thrum-wgsl-end
";
        let projected = top_level_declarations(source);
        assert!(projected.contains("// thrum-wgsl-source: a.wgsl"));
        assert!(projected.contains("// thrum-wgsl-end"));
        assert!(projected.contains("enable f16;"));
        assert!(projected.contains("const COUNT: u32 = 4u;"));
        assert!(projected.contains("alias Elem = vec4<f32>;"));
        assert!(projected.contains("override SCALE: f32 = 1.0;"));
        assert!(projected.contains("struct Record"));
        assert!(projected.contains("@group(0) @binding(0) var<uniform> record_buf: Record;"));
        assert!(!projected.contains("Fake"));
        assert!(!projected.contains("bogus"));
        assert!(!projected.contains("fn main"));
        assert!(!projected.contains("scratch"));

        let module = parse("projected", &projected);
        let bound = bound_structs(&module);
        assert_eq!(bound.len(), 1);
        let ty = bound.into_iter().next().expect("one bound struct");
        assert_eq!(module.types[ty].name.as_deref(), Some("Record"));
    }
}
