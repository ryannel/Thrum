use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use thrum_matches::Config;

fn guide() -> String {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(package.join("../../docs/MATCH-HOSTING.md")).expect("operator's guide")
}

fn table<'a>(guide: &'a str, section: &str) -> BTreeMap<&'a str, &'a str> {
    let sections = guide.split_once(section).expect("guide section");
    sections
        .1
        .split("\n## ")
        .next()
        .expect("section body")
        .lines()
        .filter_map(|line| {
            let (key, rest) = line.strip_prefix("| `")?.split_once("` | ")?;
            let (value, _) = rest.split_once(" |")?;
            Some((key, value.trim_matches('`')))
        })
        .collect()
}

#[test]
fn settings_table_matches_service_defaults() {
    let default = Config::default();
    let expected = [
        ("LISTEN", default.listen.to_string()),
        ("BIND_IP", default.bind_ip.to_string()),
        ("PUBLIC_IP", default.public_ip.to_string()),
        (
            "PORTS",
            format!("{}-{}", default.ports.start(), default.ports.end()),
        ),
        ("HOST", default.host.display().to_string()),
        ("MAX_MATCHES", default.matches.to_string()),
        ("CREATES_PER_MINUTE", default.creates_per_minute.to_string()),
        ("MISSES_PER_MINUTE", default.misses_per_minute.to_string()),
        ("REQUEST_BYTES", default.request_bytes.to_string()),
        ("REQUEST_MS", default.request_wait.as_millis().to_string()),
        ("UNFINISHED", default.unfinished.to_string()),
        ("UNFINISHED_PER_IP", default.unfinished_per_ip.to_string()),
        ("EMPTY_SECONDS", default.empty.as_secs().to_string()),
        ("LONGEST_SECONDS", default.longest.as_secs().to_string()),
        ("REPORT_MS", default.report_wait.as_millis().to_string()),
        ("STOP_MS", default.stop_wait.as_millis().to_string()),
        ("HOST_LOGS", default.host_logs.to_string()),
        ("REQUEST_LOGS", default.request_logs.to_string()),
        ("ORIGINS", "Unset".into()),
        ("PROXIES", "Unset".into()),
        ("PROXY_HEADER", "Unset".into()),
        ("GOOGLE_CLOUD", "Unset".into()),
    ];
    assert!(
        default.origins.is_empty()
            && default.proxies.is_empty()
            && default.proxy_header.is_none()
            && default.google_cloud.is_none()
    );
    let guide = guide();
    let documented = table(&guide, "## Service settings\n");
    let actual = expected
        .iter()
        .map(|(key, value)| (format!("THRUM_MATCH_{key}"), value.as_str()))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(
        documented,
        actual
            .iter()
            .map(|(key, value)| (key.as_str(), *value))
            .collect()
    );
    // Also account for the CLI's actual names, including ones whose values
    // are parsed separately from the settings macro.
    let settings = include_str!("../src/main.rs")
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with("read!(") {
                let name = line.split('"').nth(1)?;
                Some(format!("THRUM_MATCH_{name}"))
            } else {
                let name = line.split_once("env(\"THRUM_MATCH_")?.1.split('"').next()?;
                Some(format!("THRUM_MATCH_{name}"))
            }
        })
        .collect::<BTreeSet<_>>();
    assert!(settings.iter().eq(actual.keys()));
}

#[test]
fn refusal_table_lists_every_wire_word() {
    let words = include_str!("../src/http.rs")
        .lines()
        .filter_map(|line| {
            let (_, response) = line.trim().strip_prefix("Self::")?.split_once(" => (\"")?;
            let (_, word) = response.split_once("\", \"")?;
            word.strip_suffix("\"),")
        })
        .collect::<BTreeSet<_>>();
    assert!(!words.is_empty());
    let guide = guide();
    let documented = table(&guide, "A refusal is JSON of the form");
    assert_eq!(documented.keys().copied().collect::<BTreeSet<_>>(), words);
}

#[test]
fn operator_links_do_not_require_the_design_library() {
    let guide = guide();
    let targets = guide
        .split("](")
        .skip(1)
        .map(|rest| rest.split_once(')').expect("link target").0)
        .collect::<Vec<_>>();
    assert_ne!(targets, Vec::<&str>::new());
    for target in targets {
        assert!(
            !target.contains("plans/") && !target.contains("design/"),
            "{target}"
        );
    }
}
