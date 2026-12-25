//! CPU guards for `thrum inspect` and `thrum mcp`'s `inspect` tool: cooker capability reporting,
//! local static model, rig-with-clip and instance list inspection, unsupported-format and
//! missing-input reporting, read-only immutability and empty-PATH isolation.

use std::{
    collections::BTreeMap,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use serde_json::{Value, json};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, cooker_capabilities};
use thrum_test_support::Scratch;

/// Build a dedicated directory containing only the `thrum` binary so `PATH` holds nothing else.
fn isolated_tool_bin(scratch: &Scratch) -> (PathBuf, PathBuf) {
    let bin_dir = scratch.join("only-thrum-bin");
    fs::create_dir_all(&bin_dir).expect("create isolated bin dir");
    let source = Path::new(env!("CARGO_BIN_EXE_thrum"));
    let target = bin_dir.join(source.file_name().expect("thrum binary name"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(source, &target).expect("symlink thrum binary");
    #[cfg(windows)]
    fs::copy(source, &target).expect("copy thrum binary");
    (bin_dir, target)
}

fn run_cli(bin_dir: &Path, tool: &Path, cwd: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(tool)
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", bin_dir)
        .env("HOME", home)
        .env("http_proxy", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .output()
        .expect("run thrum CLI")
}

fn run_mcp(bin_dir: &Path, tool: &Path, cwd: &Path, home: &Path, requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(tool)
        .arg("mcp")
        .current_dir(cwd)
        .env_clear()
        .env("PATH", bin_dir)
        .env("HOME", home)
        .env("http_proxy", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn thrum mcp");
    {
        let stdin = child.stdin.as_mut().expect("mcp stdin");
        for request in requests {
            writeln!(stdin, "{request}").expect("write mcp request");
        }
    }
    let output = child.wait_with_output().expect("wait thrum mcp");
    assert!(
        output.status.success(),
        "thrum mcp exited with {:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 mcp stdout");
    stdout
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("valid mcp json line"))
        .collect()
}

/// Write a tiny 2x2 PNG file using `image`.
fn write_tiny_png(path: &Path) {
    let mut img = image::RgbaImage::new(2, 2);
    for pixel in img.pixels_mut() {
        *pixel = image::Rgba([120, 180, 90, 255]);
    }
    img.save(path).expect("write tiny png");
}

/// Write a small local static glTF model (2 triangles, 4 vertices, bounds `[0,0,0]..[2,3,1]`)
/// with one named material referencing `texture_uri`.
fn write_static_gltf(dir: &Path, gltf_name: &str, bin_name: &str, texture_uri: &str) {
    let positions: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 3.0, 1.0],
        [0.0, 3.0, 1.0],
    ];
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let mut bin = Vec::new();
    for pos in positions {
        for axis in pos {
            bin.extend_from_slice(&axis.to_le_bytes());
        }
    }
    let pos_len = bin.len();
    for index in indices {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    let idx_len = bin.len() - pos_len;
    fs::write(dir.join(bin_name), &bin).expect("write gltf bin");

    let gltf = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "panel", "mesh": 0 }],
        "meshes": [{
            "name": "panel_mesh",
            "primitives": [{
                "attributes": { "POSITION": 0 },
                "indices": 1,
                "material": 0
            }]
        }],
        "materials": [{
            "name": "pine_bark",
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": 0 }
            }
        }],
        "textures": [{ "source": 0 }],
        "images": [{ "uri": texture_uri }],
        "buffers": [{ "uri": bin_name, "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": pos_len, "target": 34962 },
            { "buffer": 0, "byteOffset": pos_len, "byteLength": idx_len, "target": 34963 }
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": 4,
                "type": "VEC3",
                "min": [0.0, 0.0, 0.0],
                "max": [2.0, 3.0, 1.0]
            },
            {
                "bufferView": 1,
                "componentType": 5123,
                "count": 6,
                "type": "SCALAR"
            }
        ]
    });
    fs::write(
        dir.join(gltf_name),
        serde_json::to_vec_pretty(&gltf).expect("serialize gltf"),
    )
    .expect("write gltf");
}

/// Snapshot every relative file path and its exact bytes beneath `root`.
fn snapshot_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .expect("read dir")
            .map(|entry| entry.expect("dir entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .expect("relative path")
                    .to_path_buf();
                let bytes = fs::read(&path).expect("read file bytes");
                out.insert(rel, bytes);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn clearing_rig_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/clearing/assets/walker.thanim")
}

/// What the command printed, less the `success` that only a command says.
fn report(stdout: &[u8]) -> Value {
    let mut report: Value = serde_json::from_slice(stdout).expect("one JSON document");
    let success = report
        .as_object_mut()
        .and_then(|report| report.remove("success"));
    assert_eq!(success, Some(json!(true)), "{report}");
    report
}

#[test]
fn capability_report_matches_cooker_list_via_cli_and_mcp_with_empty_path() {
    let scratch = Scratch::new("content-report-caps");
    let (bin_dir, tool) = isolated_tool_bin(&scratch);
    let work = scratch.join("work");
    let home = scratch.join("home");
    fs::create_dir_all(&work).expect("work dir");
    fs::create_dir_all(&home).expect("home dir");

    let expected_cooker =
        serde_json::to_value(cooker_capabilities()).expect("serialize cooker capabilities");

    // 1. CLI JSON report with empty PATH except for `thrum`.
    let cli_json_out = run_cli(
        &bin_dir,
        &tool,
        &work,
        &home,
        &["inspect", "--message-format", "json"],
    );
    assert!(
        cli_json_out.status.success(),
        "thrum inspect --message-format json failed: {}",
        String::from_utf8_lossy(&cli_json_out.stderr)
    );
    let cli_caps = report(&cli_json_out.stdout);
    assert_eq!(
        cli_caps["cooker"], expected_cooker,
        "CLI capability report must agree with thrum-cook's own source list and versions"
    );
    assert!(
        cli_caps["inspectable"]
            .as_array()
            .expect("inspectable array")
            .iter()
            .any(|item| item["kind"] == "instance_list"),
        "capability report must advertise local instance lists"
    );

    // 2. CLI text report names every cooker source kind and its product version.
    let cli_text_out = run_cli(&bin_dir, &tool, &work, &home, &["inspect"]);
    assert!(
        cli_text_out.status.success(),
        "thrum inspect failed: {}",
        String::from_utf8_lossy(&cli_text_out.stderr)
    );
    let text = String::from_utf8(cli_text_out.stdout).expect("utf-8 text report");
    for source in cooker_capabilities().sources {
        assert!(
            text.contains(source.kind),
            "text report missing source kind `{}`:\n{text}",
            source.kind
        );
        for product in source.produces {
            assert!(
                text.contains(product.kind) && text.contains(product.version),
                "text report missing product `{}` / version `{}`:\n{text}",
                product.kind,
                product.version
            );
        }
    }

    // 3. MCP `inspect` tool with `{}` matches the CLI capability report exactly.
    let responses = run_mcp(
        &bin_dir,
        &tool,
        &work,
        &home,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "inspect", "arguments": {} }
        })],
    );
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["result"]["isError"], false);
    assert_eq!(responses[0]["result"]["structuredContent"], cli_caps);
}

#[test]
fn local_model_rig_and_instances_inspect_via_cli_and_mcp_with_empty_path() {
    let scratch = Scratch::new("content-report-inspect");
    let (bin_dir, tool) = isolated_tool_bin(&scratch);
    let assets = scratch.join("assets");
    let home = scratch.join("home");
    fs::create_dir_all(&assets).expect("assets dir");
    fs::create_dir_all(&home).expect("home dir");

    // Static model + local texture.
    write_tiny_png(&assets.join("albedo.png"));
    write_static_gltf(&assets, "panel.gltf", "panel.bin", "albedo.png");

    // Clearing's rig copied into the isolated local project.
    fs::copy(clearing_rig_path(), assets.join("walker.thanim")).expect("copy clearing rig");

    // Local patch of instances referencing the local static model.
    let instances = json!({
        "version": 1,
        "instances": [
            { "id": "p0", "asset": "panel.gltf", "position": [-4.0, 0.0, 2.0] },
            { "id": "p1", "asset": "panel.gltf", "position": [1.5, 2.5, -1.0] },
            { "id": "p2", "asset": "panel.gltf", "position": [6.0, 1.0, 5.0] }
        ]
    });
    fs::write(
        assets.join("grove.instances.json"),
        serde_json::to_vec_pretty(&instances).expect("serialize instances"),
    )
    .expect("write instances");

    // CLI JSON inspections.
    let model_cli = run_cli(
        &bin_dir,
        &tool,
        &assets,
        &home,
        &["inspect", "panel.gltf", "--message-format", "json"],
    );
    assert!(
        model_cli.status.success(),
        "model inspect failed: {}",
        String::from_utf8_lossy(&model_cli.stderr)
    );
    let model_json = report(&model_cli.stdout);
    assert_eq!(model_json["kind"], "mesh");
    assert_eq!(model_json["cookable"], true);
    assert_eq!(model_json["details"]["type"], "mesh");
    assert_eq!(model_json["details"]["node_count"], 1);
    assert_eq!(model_json["details"]["mesh_count"], 1);
    assert_eq!(model_json["details"]["primitive_count"], 1);
    assert_eq!(model_json["details"]["vertex_count"], 4);
    assert_eq!(model_json["details"]["triangle_count"], 2);
    assert_eq!(
        model_json["details"]["bounds"]["min"],
        json!([0.0, 0.0, 0.0])
    );
    assert_eq!(
        model_json["details"]["bounds"]["max"],
        json!([2.0, 3.0, 1.0])
    );
    assert_eq!(model_json["details"]["material_count"], 1);
    assert_eq!(model_json["details"]["materials"][0]["name"], "pine_bark");
    assert_eq!(
        model_json["details"]["materials"][0]["textures"],
        json!(["albedo.png"])
    );

    let rig_cli = run_cli(
        &bin_dir,
        &tool,
        &assets,
        &home,
        &["inspect", "walker.thanim", "--message-format", "json"],
    );
    assert!(
        rig_cli.status.success(),
        "rig inspect failed: {}",
        String::from_utf8_lossy(&rig_cli.stderr)
    );
    let rig_json = report(&rig_cli.stdout);
    assert_eq!(rig_json["kind"], "animation_rig");
    assert_eq!(rig_json["cookable"], true);
    assert_eq!(rig_json["details"]["type"], "animation_rig");
    assert_eq!(rig_json["details"]["convention"], "in_place");
    assert!(
        rig_json["details"]["joint_count"].as_u64().unwrap_or(0) >= 10,
        "expected clearing rig joints: {rig_json}"
    );
    let joints = rig_json["details"]["joints"]
        .as_array()
        .expect("joints array");
    assert!(joints.iter().any(|j| j == "root"));
    assert!(joints.iter().any(|j| j == "pelvis"));
    assert!(rig_json["details"]["vertex_count"].as_u64().unwrap_or(0) > 0);
    assert!(rig_json["details"]["triangle_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(rig_json["details"]["clip_count"], 1);
    assert_eq!(rig_json["details"]["clips"][0]["name"], "walker");
    assert!(
        rig_json["details"]["clips"][0]["duration_seconds"]
            .as_f64()
            .unwrap_or(0.0)
            > 0.0
    );
    assert!(
        rig_json["details"]["clips"][0]["frame_count"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );

    let inst_cli = run_cli(
        &bin_dir,
        &tool,
        &assets,
        &home,
        &[
            "inspect",
            "grove.instances.json",
            "--message-format",
            "json",
        ],
    );
    assert!(
        inst_cli.status.success(),
        "instances inspect failed: {}",
        String::from_utf8_lossy(&inst_cli.stderr)
    );
    let inst_json = report(&inst_cli.stdout);
    assert_eq!(inst_json["kind"], "instance_list");
    assert_eq!(inst_json["details"]["type"], "instance_list");
    assert_eq!(inst_json["details"]["instance_count"], 3);
    assert_eq!(
        inst_json["details"]["extent"]["min"],
        json!([-4.0, 0.0, -1.0])
    );
    assert_eq!(
        inst_json["details"]["extent"]["max"],
        json!([6.0, 2.5, 5.0])
    );
    assert_eq!(
        inst_json["details"]["extent"]["size"],
        json!([10.0, 2.5, 6.0])
    );
    assert_eq!(
        inst_json["details"]["assets"],
        json!([{ "asset": "panel.gltf", "count": 3 }])
    );

    // MCP inspections return the exact same structured reports.
    let mcp_responses = run_mcp(
        &bin_dir,
        &tool,
        &assets,
        &home,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": "inspect", "arguments": { "path": "panel.gltf" } }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "inspect", "arguments": { "path": "walker.thanim" } }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "inspect", "arguments": { "path": "grove.instances.json" } }
            }),
        ],
    );
    assert_eq!(mcp_responses.len(), 3);
    assert_eq!(mcp_responses[0]["result"]["isError"], false);
    assert_eq!(mcp_responses[0]["result"]["structuredContent"], model_json);
    assert_eq!(mcp_responses[1]["result"]["isError"], false);
    assert_eq!(mcp_responses[1]["result"]["structuredContent"], rig_json);
    assert_eq!(mcp_responses[2]["result"]["isError"], false);
    assert_eq!(mcp_responses[2]["result"]["structuredContent"], inst_json);
}

#[test]
fn unsupported_format_and_missing_texture_fail_cleanly_leaving_project_and_store_unchanged() {
    let scratch = Scratch::new("content-report-failures");
    let (bin_dir, tool) = isolated_tool_bin(&scratch);
    let project = scratch.join("project");
    let sources = project.join("sources");
    let staging = project.join("staging");
    let store = project.join("store");
    let home = scratch.join("home");
    fs::create_dir_all(&sources).expect("sources dir");
    fs::create_dir_all(&staging).expect("staging dir");
    fs::create_dir_all(&home).expect("home dir");

    // Populate valid sources and cook them into the store once before any failing inspection.
    write_tiny_png(&sources.join("albedo.png"));
    write_static_gltf(&sources, "panel.gltf", "panel.bin", "albedo.png");
    fs::copy(clearing_rig_path(), sources.join("walker.thanim")).expect("copy clearing rig");

    let mut cooker = Cooker::open(CookConfig {
        source: sources.clone(),
        store: store.clone(),
        profiles: vec![thrum_asset::Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open cooker");
    let initial_cook = cooker.cook_all().expect("initial cook");
    assert!(
        initial_cook.failed.is_empty(),
        "initial cook failed: {:?}",
        initial_cook.failed
    );
    drop(cooker);

    // Populate invalid/unsupported files in staging.
    fs::write(staging.join("prop.fbx"), b"Kaydara FBX Binary").expect("write unsupported fbx");
    write_static_gltf(
        &staging,
        "broken.gltf",
        "broken.bin",
        "missing_bark_albedo.png",
    );

    let sources_before = snapshot_tree(&sources);
    let store_before = snapshot_tree(&store);
    let staging_before = snapshot_tree(&staging);

    // 1. Unsupported format through CLI (JSON + text) and MCP.
    let fbx_cli_json = run_cli(
        &bin_dir,
        &tool,
        &staging,
        &home,
        &["inspect", "prop.fbx", "--message-format", "json"],
    );
    assert!(!fbx_cli_json.status.success());
    let fbx_err: Value = serde_json::from_slice(&fbx_cli_json.stdout).expect("fbx error json");
    assert_eq!(fbx_err["error_code"], "unsupported-format");
    assert_eq!(fbx_err["format"], ".fbx");
    let supported = fbx_err["supported_cooker_formats"]
        .as_array()
        .expect("supported_cooker_formats array");
    for source in cooker_capabilities().sources {
        for &pattern in source.patterns {
            assert!(
                supported.iter().any(|entry| entry == pattern),
                "unsupported-format error missing cooker pattern `{pattern}`: {fbx_err}"
            );
        }
    }

    let fbx_cli_text = run_cli(&bin_dir, &tool, &staging, &home, &["inspect", "prop.fbx"]);
    assert!(!fbx_cli_text.status.success());
    let fbx_stderr = String::from_utf8(fbx_cli_text.stderr).expect("utf-8 stderr");
    assert!(
        fbx_stderr.contains(".fbx")
            && fbx_stderr.contains("*.gltf")
            && fbx_stderr.contains("*.thanim"),
        "text error must name unsupported format and supported formats: {fbx_stderr}"
    );

    // 2. Missing texture through CLI (JSON + text) and MCP.
    let tex_cli_json = run_cli(
        &bin_dir,
        &tool,
        &staging,
        &home,
        &["inspect", "broken.gltf", "--message-format", "json"],
    );
    assert!(!tex_cli_json.status.success());
    let tex_err: Value = serde_json::from_slice(&tex_cli_json.stdout).expect("missing tex json");
    assert_eq!(tex_err["error_code"], "missing-inputs");
    assert_eq!(
        tex_err["missing_inputs"],
        json!([{ "kind": "texture", "path": "missing_bark_albedo.png" }])
    );

    let tex_cli_text = run_cli(
        &bin_dir,
        &tool,
        &staging,
        &home,
        &["inspect", "broken.gltf"],
    );
    assert!(!tex_cli_text.status.success());
    let tex_stderr = String::from_utf8(tex_cli_text.stderr).expect("utf-8 stderr");
    assert!(
        tex_stderr.contains("missing_bark_albedo.png"),
        "text error must name missing texture: {tex_stderr}"
    );

    let mcp_failures = run_mcp(
        &bin_dir,
        &tool,
        &staging,
        &home,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": "inspect", "arguments": { "path": "prop.fbx" } }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "inspect", "arguments": { "path": "broken.gltf" } }
            }),
        ],
    );
    assert_eq!(mcp_failures.len(), 2);
    assert_eq!(mcp_failures[0]["result"]["isError"], true);
    assert_eq!(mcp_failures[0]["result"]["structuredContent"], fbx_err);
    assert_eq!(mcp_failures[1]["result"]["isError"], true);
    assert_eq!(mcp_failures[1]["result"]["structuredContent"], tex_err);

    // 3. After failed inspections, sources, staging and cooked store are byte-for-byte identical.
    assert_eq!(
        snapshot_tree(&sources),
        sources_before,
        "failed inspection modified project sources"
    );
    assert_eq!(
        snapshot_tree(&store),
        store_before,
        "failed inspection modified cooked store"
    );
    assert_eq!(
        snapshot_tree(&staging),
        staging_before,
        "failed inspection modified staging files"
    );

    // 4. Valid files still inspect cleanly and still cook cleanly.
    let valid_model = run_cli(
        &bin_dir,
        &tool,
        &sources,
        &home,
        &["inspect", "panel.gltf", "--message-format", "json"],
    );
    assert!(valid_model.status.success());
    let valid_rig = run_cli(
        &bin_dir,
        &tool,
        &sources,
        &home,
        &["inspect", "walker.thanim", "--message-format", "json"],
    );
    assert!(valid_rig.status.success());

    let mut cooker = Cooker::open(CookConfig {
        source: sources,
        store,
        profiles: vec![thrum_asset::Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("reopen cooker");
    let recook = cooker.cook_all().expect("recook valid sources");
    assert!(
        recook.failed.is_empty(),
        "valid sources failed to cook after failed inspections: {:?}",
        recook.failed
    );
}

/// The template's person, whose clips the tool poses.
fn person(to: &Path) {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/3d/assets/person.glb");
    fs::copy(own, to).expect("copy the person");
}

#[test]
fn a_pose_is_written_as_numbers_that_its_header_explains() {
    let scratch = Scratch::new("inspect-pose");
    let (bin, tool) = isolated_tool_bin(&scratch);
    let home = scratch.join("home");
    fs::create_dir_all(&home).expect("home");
    person(&scratch.join("person.glb"));
    let run = |args: &[&str]| run_cli(&bin, &tool, scratch.path(), &home, args);

    let posed = run(&[
        "inspect",
        "person.glb",
        "--clip",
        "Walk",
        "--time",
        "0.4",
        "--out",
        "pose",
    ]);
    let text = String::from_utf8(posed.stdout).expect("text");
    assert!(posed.status.success(), "{text}");
    assert!(text.lines().count() < 14, "the answer is short: {text}");
    for told in [
        "pose/pose.json",
        "at 0.400 s of 'Walk'",
        "between the samples 12 and 13",
    ] {
        assert!(text.contains(told), "{told}: {text}");
    }
    let read = |file: &str| fs::read(scratch.join("pose").join(file)).expect("written");
    let header: Value = serde_json::from_slice(&read("pose.json")).expect("pose.json");
    let count = header["vertex_count"].as_u64().expect("count");
    for file in ["vertices.f32", "normals.f32"] {
        assert_eq!(read(file).len() as u64, count * 12, "{file}");
    }
    let meshes = header["meshes"].as_array().expect("meshes");
    let last = meshes.last().expect("a mesh");
    let end = last["first_vertex"].as_u64().unwrap() + last["vertex_count"].as_u64().unwrap();
    assert_eq!(end, count);
    assert_eq!(header["joints"][0]["name"], "hips");
    assert_eq!(header["moment"]["between"], json!([12, 13]));
    assert_eq!(
        header["cook"],
        json!({"failed": [], "refused": [], "notes": []})
    );

    // An agent asks the same of the tool that is there, and without a clip the model rests.
    let ask = |arguments: Value| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "inspect", "arguments": arguments}})
    };
    let answers = run_mcp(
        &bin,
        &tool,
        scratch.path(),
        &home,
        &[
            ask(json!({"path": "person.glb", "clip": "Walk", "time": 0.4})),
            ask(json!({"path": "person.glb", "out": "rest"})),
            ask(json!({"path": "person.glb", "clip": "Wlak"})),
            ask(json!({"path": "person.glb", "clip": "Walk", "time": 9})),
            ask(json!({"path": "person.glb", "time": 1})),
            ask(json!({"clip": "Walk"})),
            ask(json!({"path": "person.glb", "out": "both", "picture": true})),
            ask(json!({"path": "person.glb", "out": ""})),
        ],
    );
    let told = |index: usize| &answers[index]["result"]["structuredContent"];
    assert_eq!(told(0)["moment"], header["moment"], "{}", told(0));
    let own = fs::read(scratch.join("person.pose/vertices.f32")).expect("a folder of its own");
    assert_eq!(own, read("vertices.f32"));
    assert_eq!(
        (&told(1)["moment"], &told(1)["joint_count"]),
        (&Value::Null, &json!(19))
    );
    assert!(scratch.join("rest/pose.json").is_file());
    assert_eq!(told(2)["error_code"], "unknown-name");
    assert_eq!(told(2)["nearest"][0], "Walk");
    for wrong in [3, 4] {
        let told = told(wrong);
        assert_eq!(
            (&told["error_code"], &told["field"]),
            (&json!("invalid-arguments"), &json!("time"))
        );
    }
    // A picture has no moment to show, so asking for both is no request for either.
    for (index, field) in [(5, "path"), (6, "picture"), (7, "out")] {
        let told = told(index);
        assert_eq!(
            (&told["error_code"], &told["field"]),
            (&json!("invalid-arguments"), &json!(field))
        );
    }
    assert!(!scratch.join("both").exists() && !scratch.join("pose.json").exists());

    // The same refusals on the command line, and a file that is no model.
    fs::write(scratch.join("bad.glb"), b"no model").expect("a bad file");
    for (args, exit, code) in [
        (&["person.glb", "--clip", "Wlak"][..], 2, "unknown-name"),
        (
            &["person.glb", "--clip", "Walk", "--time", "9"],
            2,
            "invalid-command",
        ),
        (&["bad.glb", "--clip", "Walk"], 1, "invalid-source"),
        (&["pose/pose.json", "--out", "x"], 1, "unsupported-format"),
        (&["person.glb", "--out", ""], 2, "invalid-command"),
    ] {
        let args = [&["inspect"], args, &["--message-format", "json"]].concat();
        let refused = run(&args);
        let told: Value = serde_json::from_slice(&refused.stdout).expect("one document");
        assert_eq!(refused.status.code(), Some(exit), "{told}");
        assert_eq!(
            (&told["error_code"], &told["success"]),
            (&json!(code), &json!(false))
        );
        if code == "unsupported-format" {
            assert_eq!(told["supported_formats"], json!(["*.gltf", "*.glb"]));
        }
        if code == "invalid-source" {
            assert_eq!(
                told["cook"]["failed"].as_array().map(Vec::len),
                Some(1),
                "{told}"
            );
        }
    }
    assert!(!scratch.join("x").exists() && !scratch.join("bad.pose").exists());
}
