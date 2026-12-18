//! A game can move its logic to a marked path dependency. An editor can
//! copy a different implementation over that package with the same mtime.
#[cfg(target_os = "macos")]
#[test]
fn copied_dependency_rebuilds_only_its_private_rules_output() {
    use super::{Agent, cpu_peer, use_test_host};
    use serde_json::{Value, json};
    use std::fs;

    let mut agent = Agent::new();
    let root = agent.game.0.clone();
    use_test_host(&root);
    let manifest = root.join("logic/Cargo.toml");
    let rules = root.join("logic/src/lib.rs");
    let cached = root.join("compiled-rules");
    fs::create_dir_all(rules.parent().unwrap()).unwrap();
    fs::write(&manifest, "[package.metadata.thrum]\nrules = true\n").unwrap();
    let save = |value| fs::write(&rules, format!("pub const POWER: i32 = {value};")).unwrap();
    save(6);
    let before = fs::metadata(&rules).unwrap().modified().unwrap();
    let graph = root.join("metadata.json");
    let mut meta: Value = serde_json::from_slice(&fs::read(&graph).unwrap()).unwrap();
    meta["packages"].as_array_mut().unwrap().push(json!({
        "id":"logic","name":"narrows-logic","metadata":{"thrum":{"rules":true}},
        "manifest_path":manifest,"source":null,"dependencies":[],"features":{},
        "targets":[{"name":"narrows_logic","kind":["lib"],"src_path":rules}]
    }));
    meta["resolve"]["nodes"][0]["deps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"pkg":"logic","name":"pilot_rules"}));
    fs::write(&graph, format!("{meta}\n")).unwrap();
    let peer = cpu_peer(&root);
    agent.call("start", &json!({"target":"offscreen"}));
    assert_eq!(fs::read(&cached).unwrap(), fs::read(&rules).unwrap());
    save(7);
    fs::File::options()
        .write(true)
        .open(&rules)
        .unwrap()
        .set_modified(before)
        .unwrap();
    let reply = agent.call("reload", &json!({}));
    assert_eq!(reply["world"], "kept", "{reply}");
    assert_eq!(fs::read(&cached).unwrap(), fs::read(&rules).unwrap());
    assert_eq!(fs::metadata(&rules).unwrap().modified().unwrap(), before);
    let purges = agent.count("clean");
    fs::write(root.join("src/lib.rs"), "fn instrument() {}").unwrap();
    let ui = agent.call("reload", &json!({}));
    assert_eq!(ui["world"], "kept", "{ui}");
    assert_eq!(agent.count("clean"), purges);

    // If Cargo refuses to discard the stale artifact, no edit may
    // reach the host. A retry of the same bytes must try again.
    let refusal = root.join("refuse-clean");
    fs::write(&refusal, "").unwrap();
    save(8);
    let builds = agent.count("build");
    let error = agent.call("reload", &json!({}));
    assert!(
        error["error"].as_str().unwrap().contains("rules cache"),
        "{error}"
    );
    assert_eq!(agent.count("build"), builds);
    assert_eq!(agent.call("status", &json!({}))["tick"], 19);
    fs::remove_file(refusal).unwrap();
    let fixed = agent.call("reload", &json!({}));
    assert_eq!(fixed["world"], "kept", "{fixed}");
    assert_eq!(fs::read(&cached).unwrap(), fs::read(&rules).unwrap());

    // The dependency can also change while a candidate is compiling.
    let second = root.join("second-logic");
    fs::write(&second, "pub const POWER: i32 = 4;").unwrap();
    save(5);
    let interrupted = agent.call("reload", &json!({}));
    assert!(interrupted["error"].is_string(), "{interrupted}");
    fs::remove_file(second).unwrap();
    save(5);
    fs::File::options()
        .write(true)
        .open(&rules)
        .unwrap()
        .set_modified(before)
        .unwrap();
    let recovered = agent.call("reload", &json!({}));
    assert_eq!(recovered["world"], "kept", "{recovered}");
    assert_eq!(fs::read(&cached).unwrap(), fs::read(&rules).unwrap());
    agent.call("stop", &json!({}));
    peer.join().unwrap();
}
