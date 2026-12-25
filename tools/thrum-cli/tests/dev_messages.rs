//! Keep the documented request names and fields equal to the decoder's request set.

use std::{collections::BTreeMap, fs, path::Path};

type Requests = BTreeMap<String, Vec<String>>;

#[test]
fn page_requests_match_the_dev_link_in_both_directions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source =
        fs::read_to_string(root.join("crates/thrum/src/dev/wire.rs")).expect("read dev wire");
    // Where the structs that a request flattens into itself are declared.
    let seat = ["dev.rs", "dev/wire.rs", "game/dev/hands.rs"].map(|file| {
        fs::read_to_string(root.join("crates/thrum/src").join(file)).expect("read a declaration")
    });
    let chapter = fs::read_to_string(root.join("docs/DEV-LINK.md")).expect("read the link's page");
    let expected = decoder(&source, &seat);
    let documented = book(&chapter);
    assert_eq!(documented, expected);
    let version = fs::read_to_string(root.join("crates/thrum-link/src/lib.rs"))
        .expect("read the link's framing")
        .lines()
        .find_map(|line| line.strip_prefix("pub const VERSION: u32 = "))
        .expect("dev link version declaration")
        .trim_end_matches(';')
        .to_owned();
    assert!(chapter.contains(&format!("| Request (v{version}) |")));

    let extra_code = source.replacen("    Status,", "    Status,\n    Planted,", 1);
    assert_ne!(documented, decoder(&extra_code, &seat));
    let extra_row = chapter.replacen(
        "| `status` | —",
        "| `planted` | — | Not accepted |\n| `status` | —",
        1,
    );
    assert_ne!(expected, book(&extra_row));
}

fn book(chapter: &str) -> Requests {
    let requests = chapter
        .split_once("| Request (v")
        .expect("request table start")
        .1
        .split_once("\n\n")
        .expect("request table end")
        .0;
    let mut result = BTreeMap::new();
    for row in requests.lines().skip(2) {
        let cells: Vec<_> = row.split('|').map(str::trim).collect();
        let name = cells[1].trim_matches('`');
        let fields = if cells[2] == "—" {
            Vec::new()
        } else {
            cells[2]
                .split(", ")
                .map(|field| field.trim_matches('`').to_owned())
                .collect()
        };
        assert!(result.insert(name.to_owned(), fields).is_none());
    }
    result
}

fn decoder(source: &str, declarations: &[String]) -> Requests {
    let syntax = syn::parse_file(source).expect("parse dev wire or a planted change");
    let request = syntax
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Enum(item) if item.ident == "Request" => Some(item),
            _ => None,
        })
        .expect("request enum");
    let structs: Vec<syn::ItemStruct> = declarations
        .iter()
        .flat_map(|file| syn::parse_file(file).expect("parse declarations").items)
        .filter_map(|item| match item {
            syn::Item::Struct(item) => Some(item),
            _ => None,
        })
        .collect();
    let flattened = |field: &syn::Field| -> Vec<String> {
        let syn::Type::Path(path) = &field.ty else {
            panic!("a flattened field is a struct")
        };
        let name = path.path.get_ident().expect("a struct in reach");
        let item = structs.iter().find(|item| item.ident == *name);
        let item = item.unwrap_or_else(|| panic!("{name} is declared"));
        let optional = says(&item.attrs, "default");
        item.fields
            .iter()
            .map(field_name)
            .map(|name| if optional { format!("{name}?") } else { name })
            .collect()
    };
    request
        .variants
        .iter()
        .map(|variant| {
            let mut name = String::new();
            for ch in variant.ident.to_string().chars() {
                if ch.is_ascii_uppercase() && !name.is_empty() {
                    name.push('_');
                }
                name.push(ch.to_ascii_lowercase());
            }
            let fields = variant
                .fields
                .iter()
                .flat_map(|field| {
                    // A request whose fields are all in one struct reads as those fields.
                    if field.ident.is_none() || says(&field.attrs, "flatten") {
                        flattened(field)
                    } else {
                        vec![field_name(field)]
                    }
                })
                .collect();
            (name, fields)
        })
        .collect()
}

/// Whether serde is told this one word about an item.
fn says(attrs: &[syn::Attribute], word: &str) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("serde")
            && matches!(&attr.meta, syn::Meta::List(list) if list.tokens.to_string() == word)
    })
}

fn field_name(field: &syn::Field) -> String {
    let name = field.ident.as_ref().expect("named message field");
    if says(&field.attrs, "default") {
        format!("{name}?")
    } else {
        name.to_string()
    }
}
