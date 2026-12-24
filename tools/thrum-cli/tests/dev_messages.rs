//! Keep the documented request names and fields equal to the decoder's request set.

use std::{collections::BTreeMap, fs, path::Path};

type Requests = BTreeMap<String, Vec<String>>;

#[test]
fn book_requests_match_the_dev_link_in_both_directions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source =
        fs::read_to_string(root.join("crates/thrum/src/dev/wire.rs")).expect("read dev wire");
    let seat =
        fs::read_to_string(root.join("crates/thrum/src/dev.rs")).expect("read action declaration");
    let chapter = fs::read_to_string(root.join("docs/sdk/agent.md")).expect("read agent chapter");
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

fn decoder(source: &str, seat: &str) -> Requests {
    let syntax = syn::parse_file(source).expect("parse dev wire or a planted change");
    let request = syntax
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Enum(item) if item.ident == "Request" => Some(item),
            _ => None,
        })
        .expect("request enum");
    let syntax = syn::parse_file(seat).expect("parse action declaration");
    let action = syntax
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Struct(item) if item.ident == "SeatAction" => Some(item),
            _ => None,
        })
        .expect("seat action struct");
    request.variants.iter().map(|variant| {
        let mut name = String::new();
        for ch in variant.ident.to_string().chars() {
            if ch.is_ascii_uppercase() && !name.is_empty() {
                name.push('_');
            }
            name.push(ch.to_ascii_lowercase());
        }
        let fields = variant.fields.iter().flat_map(|field| {
            let name = field.ident.as_ref().expect("named request fields").to_string();
            let option = |keyword| {
                field.attrs.iter().any(|attr| attr.path().is_ident("serde")
                    && matches!(&attr.meta, syn::Meta::List(list) if list.tokens.to_string() == keyword))
            };
            if option("flatten") {
                assert_eq!(name, "action");
                action.fields.iter().map(field_name).collect()
            } else {
                vec![field_name(field)]
            }
        }).collect();
        (name, fields)
    }).collect()
}

fn field_name(field: &syn::Field) -> String {
    let name = field.ident.as_ref().expect("named message field");
    if field.attrs.iter().any(|attr| {
        attr.path().is_ident("serde")
            && matches!(&attr.meta, syn::Meta::List(list) if list.tokens.to_string() == "default")
    }) {
        format!("{name}?")
    } else {
        name.to_string()
    }
}
