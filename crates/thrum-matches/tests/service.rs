use std::{collections::HashSet, time::Duration};

use serde_json::json;

use crate::fixture::{self, Folder, InProcess, OTHER, RULE, port, wait};

#[path = "../src/invite.rs"]
mod invite;

#[test]
fn thousand_live_codes_and_a_forced_collision() {
    let mut live = HashSet::new();
    for _ in 0..1_000 {
        let code = invite::unique(|code| live.contains(code)).expect("OS entropy");
        assert!(code.iter().all(|byte| invite::ALPHABET.contains(byte)));
        assert_eq!(
            invite::normalize(std::str::from_utf8(&code).expect("ASCII")),
            Some(code)
        );
        assert!(live.insert(code));
    }
    let mut attempts = [*b"ABCDEFGH", *b"J2345678"].into_iter();
    assert_eq!(
        invite::unique_with(|| attempts.next().ok_or(()), |code| code == b"ABCDEFGH"),
        Ok(*b"J2345678"),
    );
}

#[test]
fn requests_reveal_only_a_live_code_for_the_same_build() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(3));
    cfg.matches = 3;
    let service = InProcess::start(cfg);
    let api = service.api;
    assert_eq!(api.health().body, json!({"in_use": 0, "allowed": 3}));
    api.post(false, "/create", &json!({"rule_set": RULE, "seats": 2}), "")
        .refusal("not_understood");

    let response = api.create();
    assert_eq!(response.status, 200);
    let code = response.body["code"].as_str().expect("invite code");
    assert_eq!(code.len(), 8);
    assert!(code.bytes().all(|byte| invite::ALPHABET.contains(&byte)));
    assert_eq!(api.resolve(code).body["ticket"], response.body["ticket"]);
    let lower = format!(
        "{}-{}",
        code[..4].to_ascii_lowercase(),
        code[4..].to_ascii_lowercase()
    );
    assert_eq!(api.resolve(&lower).body["ticket"], response.body["ticket"]);
    let never = if code == "22222222" {
        "33333333"
    } else {
        "22222222"
    };
    let no_match = api.resolve(never);
    no_match.refusal("no_such_match");
    for substitute in ['0', 'O', '1', 'I'] {
        let mistyped = format!("{substitute}{}", &code[1..]);
        assert_eq!(api.resolve(&mistyped).body, no_match.body);
    }
    api.post(
        false,
        "/resolve",
        &json!({"rule_set": OTHER, "code": code}),
        "",
    )
    .refusal("other_build");
    assert_eq!(api.health().body, json!({"in_use": 1, "allowed": 3}));

    folder.end(port(&response.body));
    wait(Duration::from_secs(1), || {
        (api.health().body["in_use"] == 0).then_some(())
    });
    assert_eq!(api.resolve(code).body, no_match.body);
    folder.mode("wrong");
    api.create().refusal("other_build");
    assert_eq!(api.health().body, json!({"in_use": 0, "allowed": 3}));
    assert!(folder.mark(port(&response.body), "stop").exists());
    assert!(fixture::unused(port(&response.body)));
}
