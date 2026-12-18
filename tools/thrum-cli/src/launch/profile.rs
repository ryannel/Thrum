//! Developer bundles repeatedly compress and transport submitted frames.
//! Set options only on the resolved SDK dependencies, never the game or a
//! workspace package with a matching name.

use crate::{Result, rules::Cargo, source};
use serde_json::Value;
use std::process::Command;

pub(super) fn configure(cargo: &Cargo<'_>, build: &mut Command, web: bool) {
    let Ok(sdk) = source::resolved_thrum(cargo.metadata, cargo.game) else {
        return;
    };
    for (id, level) in settings(cargo.metadata, sdk, web) {
        build
            .arg("--config")
            .arg(format!("profile.dev.package.{id:?}.opt-level={level}"));
    }
}

fn settings<'a>(info: &'a Value, sdk: &'a Value, web: bool) -> Vec<(&'a str, &'static str)> {
    let mut settings = Vec::new();
    let dependency =
        |parent, name: &str| source::resolved_dependency(info, parent, |p| p["name"] == name);
    let mut package = sdk;
    for name in ["image", "png", "flate2", "miniz_oxide", "simd-adler32"] {
        let Some(next) = dependency(package, name) else {
            break;
        };
        package = next;
        if matches!(name, "miniz_oxide" | "simd-adler32")
            && let Some(id) = package["id"].as_str()
            && id.starts_with("registry+")
        {
            settings.push((id, "1"));
        }
    }
    if web {
        // The generated launcher links and binds this code on every save.
        for name in ["thrum-app", "thrum-asset-gpu", "thrum-render"] {
            if let Some(package) = dependency(sdk, name)
                && let Some(id) = package["id"].as_str()
                && (id.starts_with("git+") || id.starts_with("registry+"))
            {
                settings.push((id, r#""s""#));
            }
        }
    }
    settings
}

// Cargo rejects two differently qualified profile overrides for one
// package before invoking rustc. An existing builder profile takes priority.
// Never retry a game diagnostic or the handoff to an active game.
pub(super) fn build<T>(mut compile: impl FnMut(bool) -> Result<T>) -> Result<T> {
    match compile(true) {
        Err(why)
            if why
                .to_string()
                .starts_with("error: multiple package overrides in profile ") =>
        {
            compile(false)
        }
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::{build, settings};
    use serde_json::json;

    #[test]
    fn only_the_encoder_and_web_sdk_edges_are_tuned() {
        let mut packages = Vec::new();
        let mut nodes = Vec::new();
        let sdk = json!({"id":"game-sdk"});
        for (name, id, children) in [
            (
                "thrum-engine",
                "game-sdk",
                vec!["i", "git+renderer", "path+app"],
            ),
            ("image", "i", vec!["p"]),
            ("png", "p", vec!["registry+miniz-old", "f"]),
            ("flate2", "f", vec!["registry+miniz"]),
            ("miniz_oxide", "registry+miniz", vec!["registry+adler"]),
            ("miniz_oxide", "registry+miniz-old", vec![]),
            ("simd-adler32", "registry+adler", vec![]),
            ("thrum-app", "path+app", vec![]),
            ("thrum-render", "git+renderer", vec![]),
            ("thrum-asset-gpu", "git+unrelated", vec![]),
        ] {
            packages.push(json!({"name":name, "id":id}));
            let deps: Vec<_> = children.iter().map(|pkg| json!({"pkg":pkg})).collect();
            nodes.push(json!({"id":id,"deps":deps}));
        }
        let info = json!({"packages":packages,"resolve":{"nodes":nodes}});
        let mut expected = vec![("registry+miniz", "1"), ("registry+adler", "1")];
        assert_eq!(settings(&info, &sdk, false), expected);
        expected.push(("git+renderer", r#""s""#));
        assert_eq!(settings(&info, &sdk, true), expected);
    }

    #[test]
    fn respect_custom_package_profiles_without_retrying_a_rust_error() {
        let mut attempts = Vec::new();
        let result = build(|tuned| {
            attempts.push(tuned);
            if tuned {
                return Err("error: multiple package overrides in profile `dev` match package `miniz_oxide`".into());
            }
            Ok(7)
        });
        assert_eq!(result.unwrap(), 7);
        assert_eq!(attempts, [true, false]);
        attempts.clear();
        let result = build(|tuned| {
            attempts.push(tuned);
            Err::<(), _>("error[E0425]: cannot find value".into())
        });
        assert!(result.is_err());
        assert_eq!(attempts, [true]);
    }
}
