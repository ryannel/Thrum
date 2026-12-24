//! Developer bundles repeatedly compress and transport submitted frames, and a debug `objc2`
//! compares the type signature of every Metal call, which is most of a 3D frame's time. The ground
//! of a 3D game asks its function for a height at every metre.
//! Set options only on the resolved SDK dependencies, never the game or a
//! workspace package with a matching name.

use crate::{Result, rules::Cargo, source};
use serde_json::Value;
use std::process::Command;

pub(super) fn configure(cargo: &Cargo<'_>, build: &mut Command, web: bool) {
    let Ok(sdk) = source::resolved_thrum(cargo.metadata, cargo.game) else {
        return;
    };
    for (id, option) in settings(cargo.metadata, sdk, web) {
        build
            .arg("--config")
            .arg(format!("profile.dev.package.{id:?}.{option}"));
    }
}

/// Cargo options that optimise what a trial runs, which is the game's rules and the engine's world,
/// and nothing that draws. They make a play about eight times faster (M3 Max, 24 December 2026).
/// Debug assertions and overflow checks stay, so a play breaks where the running game would.
pub(crate) fn for_trials(cargo: &Cargo<'_>) -> Result<Vec<String>> {
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game)?;
    let world = [
        "thrum-core",
        "thrum-sim2d",
        "thrum-sim3d",
        "thrum-dynamics3d",
        "glam",
    ];
    let world = world
        .into_iter()
        .filter_map(|name| source::resolved_dependency(cargo.metadata, sdk, |p| p["name"] == name));
    let rules = cargo.rules_package()?.map(|(_, package)| package);
    let tuned = world.chain([sdk, cargo.game]).chain(rules);
    let ids = tuned.filter_map(|package| package["id"].as_str());
    Ok(ids
        .flat_map(|id| {
            [
                "--config".to_owned(),
                format!("profile.dev.package.{id:?}.opt-level=2"),
            ]
        })
        .collect())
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
            settings.push((id, "opt-level=1"));
        }
    }
    // They make a million heights for a new valley and choose its squares for ten Sun maps. A game in
    // the engine's own workspace has this from its manifest, and Cargo takes it from one place only.
    let member = |id: &str| {
        let members = info["workspace_members"].as_array();
        members.is_some_and(|members| members.iter().any(|member| member == id))
    };
    for name in ["thrum-land", "thrum-land-gpu"] {
        if let Some(land) = dependency(sdk, name)
            && let Some(id) = land["id"].as_str()
            && !member(id)
        {
            settings.push((id, "opt-level=3"));
        }
    }
    let metal = ["wgpu", "wgpu-hal", "objc2"]
        .into_iter()
        .try_fold(sdk, dependency);
    if !web
        && let Some(id) = metal.and_then(|package| package["id"].as_str())
        && id.starts_with("registry+")
    {
        settings.push((id, "debug-assertions=false"));
    }
    if web {
        // The generated launcher links and binds this code on every save.
        for name in ["thrum-app", "thrum-asset-gpu", "thrum-render"] {
            if let Some(package) = dependency(sdk, name)
                && let Some(id) = package["id"].as_str()
                && (id.starts_with("git+") || id.starts_with("registry+"))
            {
                settings.push((id, r#"opt-level="s""#));
            }
        }
    }
    settings
}

// Cargo rejects two differently qualified profile overrides for one
// package before invoking rustc. An existing builder profile takes priority.
// Never retry a game diagnostic or the handoff to an active game.
pub(crate) fn build<T>(mut compile: impl FnMut(bool) -> Result<T>) -> Result<T> {
    match compile(true) {
        Err(why) if profile_conflict(&why.to_string()) => compile(false),
        result => result,
    }
}

fn profile_conflict(message: &str) -> bool {
    // Cargo may print manifest warnings or cache waits first. Require its
    // list of conflicting specs too. A compile_error! can have the same title.
    let mut lines = message
        .lines()
        .skip_while(|line| !line.starts_with("error"));
    lines.next().is_some_and(|line| {
        line.starts_with("error: multiple package overrides in profile `dev` match package ")
    }) && lines
        .next()
        .is_some_and(|line| line.starts_with("found package specs: "))
}

#[cfg(test)]
mod tests {
    use super::{build, settings};
    use serde_json::json;

    #[test]
    fn only_the_encoder_the_ground_the_metal_calls_and_web_sdk_edges_are_tuned() {
        let mut packages = Vec::new();
        let mut nodes = Vec::new();
        let sdk = json!({"id":"game-sdk"});
        for (name, id, children) in [
            (
                "thrum-engine",
                "game-sdk",
                vec!["i", "git+renderer", "path+app", "w", "land", "ground"],
            ),
            ("image", "i", vec!["p"]),
            ("png", "p", vec!["registry+miniz-old", "f"]),
            ("flate2", "f", vec!["registry+miniz"]),
            ("miniz_oxide", "registry+miniz", vec!["registry+adler"]),
            ("miniz_oxide", "registry+miniz-old", vec![]),
            ("simd-adler32", "registry+adler", vec![]),
            ("wgpu", "w", vec!["h"]),
            ("wgpu-hal", "h", vec!["registry+objc2"]),
            ("objc2", "registry+objc2", vec![]),
            ("objc2", "registry+objc2-old", vec![]),
            ("thrum-app", "path+app", vec![]),
            ("thrum-render", "git+renderer", vec![]),
            ("thrum-land", "land", vec![]),
            ("thrum-land-gpu", "ground", vec![]),
            ("thrum-asset-gpu", "git+unrelated", vec![]),
        ] {
            packages.push(json!({"name":name, "id":id}));
            let deps: Vec<_> = children.iter().map(|pkg| json!({"pkg":pkg})).collect();
            nodes.push(json!({"id":id,"deps":deps}));
        }
        let mut info = json!({"packages":packages,"resolve":{"nodes":nodes}});
        let encoder = [
            ("registry+miniz", "opt-level=1"),
            ("registry+adler", "opt-level=1"),
            ("land", "opt-level=3"),
            ("ground", "opt-level=3"),
        ];
        let metal = [("registry+objc2", "debug-assertions=false")];
        assert_eq!(
            settings(&info, &sdk, false),
            [&encoder[..], &metal].concat()
        );
        let renderer = [("git+renderer", r#"opt-level="s""#)];
        assert_eq!(
            settings(&info, &sdk, true),
            [&encoder[..], &renderer].concat()
        );
        info["workspace_members"] = json!(["land", "ground"]);
        assert_eq!(
            settings(&info, &sdk, false),
            [&encoder[..2], &metal].concat()
        );
    }

    #[test]
    fn respect_custom_package_profiles_without_retrying_a_rust_error() {
        let mut attempts = Vec::new();
        let result = build(|tuned| {
            attempts.push(tuned);
            if tuned {
                return Err(concat!(
                    "warning: Cargo.toml: unused manifest key: package.other\n",
                    "    Blocking waiting for file lock on package cache\n",
                    "error: multiple package overrides in profile `dev` match package `miniz_oxide v0.9.1`\n",
                    "found package specs: miniz_oxide, registry+example#miniz_oxide@0.9.1\n",
                ).into());
            }
            Ok(7)
        });
        assert_eq!(result.unwrap(), 7);
        assert_eq!(attempts, [true, false]);
        for error in [
            "error[E0425]: cannot find value",
            "error: multiple package overrides in profile `dev` match package `foo`\n --> src/lib.rs:5:1",
        ] {
            attempts.clear();
            let result = build(|tuned| {
                attempts.push(tuned);
                Err::<(), _>(error.into())
            });
            assert!(result.is_err());
            assert_eq!(attempts, [true]);
        }
    }
}
