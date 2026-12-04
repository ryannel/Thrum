//! Keep the documented request names and fields equal to the decoder's request set.

use std::{collections::BTreeMap, fs, path::Path};

type Requests = BTreeMap<String, Vec<String>>;

#[test]
fn book_requests_match_the_dev_link_in_both_directions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = fs::read_to_string(root.join("crates/thrum/src/dev/wire.rs")).unwrap();
    let seat = fs::read_to_string(root.join("crates/thrum/src/dev.rs")).unwrap();
    let chapter = fs::read_to_string(root.join("docs/sdk/agent.md")).unwrap();
    let expected = decoder(&source, &seat);
    let documented = book(&chapter);
    assert_eq!(documented, expected);
    let version = source
        .lines()
        .find_map(|line| line.strip_prefix("pub(crate) const VERSION: u32 = "))
        .unwrap()
        .trim_end_matches(';');
    assert!(chapter.contains(&format!("| Request (v{version}) |")));

    let extra_code = source.replacen("    Status,", "    Status,\n    Planted,", 1);
    assert_ne!(documented, decoder(&extra_code, &seat));
    let extra_row = chapter.replacen(
        "| `status` |",
        "| `planted` | — | Not accepted |\n| `status` |",
        1,
    );
    assert_ne!(expected, book(&extra_row));
}

fn book(chapter: &str) -> Requests {
    let requests = chapter
        .split_once("| Request (v")
        .unwrap()
        .1
        .split_once("\n\n")
        .unwrap()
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
    let syntax = syn::parse_file(source).unwrap();
    let request = syntax
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Enum(item) if item.ident == "Request" => Some(item),
            _ => None,
        })
        .unwrap();
    let syntax = syn::parse_file(seat).unwrap();
    let action = syntax
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Struct(item) if item.ident == "SeatAction" => Some(item),
            _ => None,
        })
        .unwrap();
    request.variants.iter().map(|variant| {
        let mut name = String::new();
        for ch in variant.ident.to_string().chars() {
            if ch.is_ascii_uppercase() && !name.is_empty() {
                name.push('_');
            }
            name.push(ch.to_ascii_lowercase());
        }
        let fields = variant.fields.iter().flat_map(|field| {
            let name = field.ident.as_ref().unwrap().to_string();
            let option = |keyword| {
                field.attrs.iter().any(|attr| attr.path().is_ident("serde")
                    && matches!(&attr.meta, syn::Meta::List(list) if list.tokens.to_string() == keyword))
            };
            if option("flatten") {
                assert_eq!(name, "action");
                action.fields.iter().map(|field| field.ident.as_ref().unwrap().to_string()).collect()
            } else {
                vec![if option("default") { format!("{name}?") } else { name }]
            }
        }).collect();
        (name, fields)
    }).collect()
}
