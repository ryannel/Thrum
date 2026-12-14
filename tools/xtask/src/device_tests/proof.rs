//! Pre-review GPU proof recording and effective-input reuse verification (GATE-TIME WP30).

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io::Write,
    path::Path,
    process::Command,
};

use serde_json::{Value, json};

use super::{CaseVerdict, DispatchManifest, TestCase};
use crate::selection::{Graph, SHARED_INPUTS, package_inputs};

/// Additional GPU-proof configuration input beyond [`SHARED_INPUTS`] (which already includes
/// `tools/xtask/`, Cargo manifests, toolchain and Nextest config).
const GPU_INVENTORY_INPUT: &str = ".config/device-tests.tsv";

/// Timing breakdown (in seconds) recorded alongside a GPU proof.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ProofTiming {
    pub(crate) admission: f64,
    pub(crate) build: f64,
    pub(crate) setup: f64,
    pub(crate) execution: f64,
    pub(crate) wall: f64,
}

/// Deterministic fingerprint of all effective GPU inputs for a set of selected cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InputFingerprint {
    pub(crate) packages: Vec<String>,
    pub(crate) file_hashes: BTreeMap<String, String>,
    pub(crate) digest: String,
}

/// Lists every tracked or untracked (non-ignored) file at or under `rel_path`, Markdown included.
fn list_path_files(root: &Path, rel_path: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let run_git = |args: &[&str]| -> Result<Vec<String>, Box<dyn Error>> {
        let output = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            )
            .into());
        }
        Ok(output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
            .map(|entry| String::from_utf8_lossy(entry).into_owned())
            .collect())
    };
    let mut paths = BTreeSet::new();
    paths.extend(run_git(&["ls-files", "-z", "--", rel_path])?);
    paths.extend(run_git(&[
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
        "--",
        rel_path,
    ])?);
    Ok(paths.into_iter().collect())
}

/// Computes the effective GPU input fingerprint for `cases` in `root`, asking
/// [`package_inputs`] for each case's package (its own files including Markdown, its dependency
/// closure, and its declared edges) and adding shared inputs (`tools/xtask/` included) and the
/// device-test inventory.
pub(crate) fn compute_input_fingerprint(
    root: &Path,
    graph: &Graph,
    cases: &[(String, TestCase)],
) -> Result<InputFingerprint, Box<dyn Error>> {
    let seed_packages: BTreeSet<String> = cases
        .iter()
        .map(|(_, case)| case.package().to_owned())
        .collect();

    let mut closure = BTreeSet::new();
    let mut folders = BTreeSet::new();
    let mut edge_paths = BTreeSet::new();
    for pkg in &seed_packages {
        let inputs = package_inputs(graph, pkg);
        closure.extend(inputs.packages);
        folders.extend(inputs.folders.into_values());
        for edge in inputs.edges {
            edge_paths.insert(edge.path.trim_end_matches('/').to_owned());
        }
    }

    let mut input_paths = BTreeSet::new();
    for folder in &folders {
        input_paths.extend(list_path_files(root, folder)?);
    }
    for edge_path in &edge_paths {
        input_paths.extend(list_path_files(root, edge_path)?);
    }
    for (shared, _) in SHARED_INPUTS {
        let trimmed = shared.trim_end_matches('/');
        input_paths.extend(list_path_files(root, trimmed)?);
    }
    input_paths.extend(list_path_files(root, GPU_INVENTORY_INPUT)?);

    let mut file_hashes = BTreeMap::new();
    for rel in input_paths {
        let full = root.join(&rel);
        if full.is_file() {
            let bytes = std::fs::read(&full)?;
            file_hashes.insert(rel, sha256_hex(&bytes));
        }
    }

    let mut combined = Vec::new();
    let mut sorted_cases: Vec<(String, String, String)> = cases
        .iter()
        .map(|(variant, case)| (variant.clone(), case.binary.clone(), case.name.clone()))
        .collect();
    sorted_cases.sort();
    for (variant, binary, name) in &sorted_cases {
        combined.extend_from_slice(b"case\t");
        combined.extend_from_slice(variant.as_bytes());
        combined.push(b'\t');
        combined.extend_from_slice(binary.as_bytes());
        combined.push(b'\t');
        combined.extend_from_slice(name.as_bytes());
        combined.push(b'\n');
    }
    for (path, hash) in &file_hashes {
        combined.extend_from_slice(b"file\t");
        combined.extend_from_slice(path.as_bytes());
        combined.push(b'\t');
        combined.extend_from_slice(hash.as_bytes());
        combined.push(b'\n');
    }

    Ok(InputFingerprint {
        packages: closure.into_iter().collect(),
        file_hashes,
        digest: sha256_hex(&combined),
    })
}

fn head_revision(root: &Path) -> Result<String, Box<dyn Error>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git rev-parse HEAD failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Writes a structured pre-review GPU proof record JSON file.
#[expect(
    clippy::too_many_arguments,
    reason = "proof record bundles manifest, verdicts, timing and metadata in one write"
)]
pub(crate) fn write_proof_record(
    root: &Path,
    graph: &Graph,
    record_path: &Path,
    module: Option<&str>,
    item_proofs: &[String],
    manifest: &DispatchManifest,
    verdicts: &[CaseVerdict],
    timing: ProofTiming,
    all_ok: bool,
) -> Result<(), Box<dyn Error>> {
    let case_keys: Vec<(String, TestCase)> = manifest
        .workspace
        .iter()
        .map(|case| ("workspace".to_owned(), case.clone()))
        .chain(
            manifest
                .draw_probe
                .iter()
                .map(|case| ("draw-probe".to_owned(), case.clone())),
        )
        .chain(
            manifest
                .ignored_sdk_sprite
                .iter()
                .map(|case| ("ignored-sdk-sprite".to_owned(), case.clone())),
        )
        .collect();
    let fingerprint = compute_input_fingerprint(root, graph, &case_keys)?;
    let revision = head_revision(root)?;
    let touched_packages: Vec<String> = manifest
        .packages
        .as_ref()
        .map_or_default(|pkgs| pkgs.keys().cloned().collect());
    let verdict_rows: Vec<Value> = verdicts
        .iter()
        .map(|verdict| {
            json!({
                "variant": verdict.variant,
                "binary": verdict.case.binary,
                "name": verdict.case.name,
                "outcome": verdict.outcome.label(),
                "seconds": verdict.seconds,
            })
        })
        .collect();
    let record = json!({
        "revision": revision,
        "module": module,
        "scope": manifest.scope,
        "short_mode": manifest.short_mode,
        "touched_packages": touched_packages,
        "required_item_proofs": item_proofs,
        "input_packages": fingerprint.packages,
        "input_file_count": fingerprint.file_hashes.len(),
        "input_fingerprint": fingerprint.digest,
        "input_hashes": fingerprint.file_hashes,
        "cases": verdict_rows,
        "timing": {
            "admission_seconds": timing.admission,
            "build_seconds": timing.build,
            "setup_seconds": timing.setup,
            "execution_seconds": timing.execution,
            "wall_seconds": timing.wall,
        },
        "verdict": if all_ok { "pass" } else { "fail" },
    });
    if let Some(parent) = record_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(record_path, serde_json::to_string_pretty(&record)? + "\n")?;
    writeln!(
        std::io::stdout().lock(),
        "gpu-tests proof record written: {} (fingerprint {}, {} effective input files)",
        record_path.display(),
        &fingerprint.digest[..16],
        fingerprint.file_hashes.len()
    )?;
    Ok(())
}

/// Checks whether a previously recorded GPU proof is still reusable on the current checkout.
/// Returns `Ok(0)` if reusable, `Ok(1)` if invalidated or not passing.
pub(crate) fn check_proof_record(
    root: &Path,
    graph: &Graph,
    record_path: &Path,
) -> Result<u8, Box<dyn Error>> {
    let raw = std::fs::read_to_string(record_path)?;
    let record: Value = serde_json::from_str(&raw)?;
    let saved_verdict = record
        .get("verdict")
        .and_then(Value::as_str)
        .ok_or("proof record missing verdict")?;
    let saved_rev = record
        .get("revision")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let saved_digest = record
        .get("input_fingerprint")
        .and_then(Value::as_str)
        .ok_or("proof record missing input_fingerprint")?;
    let saved_cases = record
        .get("cases")
        .and_then(Value::as_array)
        .ok_or("proof record missing cases")?;

    let mut case_keys = Vec::with_capacity(saved_cases.len());
    for entry in saved_cases {
        let variant = entry
            .get("variant")
            .and_then(Value::as_str)
            .ok_or("case missing variant")?;
        let binary = entry
            .get("binary")
            .and_then(Value::as_str)
            .ok_or("case missing binary")?;
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .ok_or("case missing name")?;
        case_keys.push((
            variant.to_owned(),
            TestCase {
                binary: binary.to_owned(),
                name: name.to_owned(),
            },
        ));
    }

    let current_rev = head_revision(root)?;
    if saved_verdict != "pass" {
        writeln!(
            std::io::stdout().lock(),
            "gpu-tests proof reuse: INVALIDATED (recorded verdict is {saved_verdict:?}, not \"pass\")"
        )?;
        return Ok(1);
    }

    let current = compute_input_fingerprint(root, graph, &case_keys)?;
    if current.digest == saved_digest {
        writeln!(
            std::io::stdout().lock(),
            "gpu-tests proof reuse: REUSABLE (revision {current_rev}, recorded at {saved_rev}, \
             fingerprint {}, {} effective GPU input files unchanged)",
            &current.digest[..16],
            current.file_hashes.len()
        )?;
        return Ok(0);
    }

    let saved_hashes: BTreeMap<String, String> = record
        .get("input_hashes")
        .and_then(Value::as_object)
        .map_or_default(|obj| {
            obj.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        });

    let mut changed = Vec::new();
    for (path, hash) in &current.file_hashes {
        match saved_hashes.get(path) {
            None => changed.push(format!("added {path}")),
            Some(old) if old != hash => changed.push(format!("modified {path}")),
            Some(_) => {}
        }
    }
    for path in saved_hashes.keys() {
        if !current.file_hashes.contains_key(path) {
            changed.push(format!("removed {path}"));
        }
    }

    writeln!(
        std::io::stdout().lock(),
        "gpu-tests proof reuse: INVALIDATED (revision {current_rev}, recorded at {saved_rev}, \
         saved fingerprint {}, current {}, {} changed GPU input(s): {})",
        &saved_digest[..16.min(saved_digest.len())],
        &current.digest[..16],
        changed.len(),
        changed.join(", ")
    )?;
    Ok(1)
}

/// Pure-Rust SHA-256 (FIPS 180-4) so proof fingerprinting adds no external dependency to `xtask`.
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (index, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[index] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        process::Command,
    };

    use super::{ProofTiming, check_proof_record, sha256_hex, write_proof_record};
    use crate::{
        device_tests::{CaseOutcome, CaseVerdict, DispatchManifest, TestCase},
        selection::{Graph, Package, package_inputs},
    };

    fn dependency_closure(graph: &Graph, seed_packages: &BTreeSet<String>) -> BTreeSet<String> {
        let mut visited = BTreeSet::new();
        for name in seed_packages {
            visited.extend(package_inputs(graph, name).packages);
        }
        visited
    }

    #[test]
    fn sha256_matches_fips_180_4_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn dependency_closure_follows_forward_workspace_edges_only() {
        let pkg = |name: &str, folder: &str, deps: &[&str]| Package {
            name: name.into(),
            folder: folder.into(),
            dependencies: deps.iter().map(|d| (*d).into()).collect(),
        };
        let graph = Graph {
            packages: vec![
                pkg("thrum-core", "crates/thrum-core", &[]),
                pkg("thrum-render", "crates/thrum-render", &["thrum-core"]),
                pkg("thrum-sea", "crates/thrum-sea", &["thrum-render"]),
                pkg("thrum-rain-model", "crates/thrum-rain-model", &[]),
                pkg("water-scene", "examples/water", &["thrum-sea"]),
            ],
        };
        let seed: BTreeSet<String> = ["thrum-sea".to_owned()].into_iter().collect();
        let closure: Vec<String> = dependency_closure(&graph, &seed).into_iter().collect();
        assert_eq!(closure, ["thrum-core", "thrum-render", "thrum-sea"]);
    }

    #[test]
    fn proof_record_reuse_preserves_unrelated_edit_and_invalidates_gpu_input_edit() {
        let temp =
            std::env::temp_dir().join(format!("thrum-gpu-proof-reuse-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&temp));
        std::fs::create_dir_all(temp.join("crates/pkg-gpu/src")).unwrap();
        std::fs::create_dir_all(temp.join("crates/pkg-other/src")).unwrap();
        std::fs::write(temp.join("crates/pkg-gpu/src/lib.rs"), "pub fn a() {}\n").unwrap();
        std::fs::write(temp.join("crates/pkg-other/src/lib.rs"), "pub fn b() {}\n").unwrap();
        std::fs::write(temp.join("README.md"), "hello\n").unwrap();

        let git = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(&temp)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "initial"]);

        let graph = Graph {
            packages: vec![
                Package {
                    name: "pkg-gpu".into(),
                    folder: "crates/pkg-gpu".into(),
                    dependencies: vec![],
                },
                Package {
                    name: "pkg-other".into(),
                    folder: "crates/pkg-other".into(),
                    dependencies: vec![],
                },
            ],
        };
        let case = TestCase {
            binary: "pkg-gpu::it".into(),
            name: "draws_ok".into(),
        };
        let manifest = DispatchManifest {
            scope: "changed".into(),
            short_mode: false,
            packages: Some(BTreeMap::from([("pkg-gpu".into(), "touched".into())])),
            short_reasons: BTreeMap::new(),
            workspace: vec![case.clone()],
            draw_probe: vec![],
            ignored_sdk_sprite: vec![],
        };
        let verdicts = vec![CaseVerdict {
            variant: "workspace",
            case,
            outcome: CaseOutcome::Pass,
            seconds: Some(0.25),
        }];
        let timing = ProofTiming {
            admission: 0.0,
            build: 1.0,
            setup: 0.0,
            execution: 0.25,
            wall: 1.25,
        };
        let record_path = temp.join("proof.json");
        write_proof_record(
            &temp,
            &graph,
            &record_path,
            Some("SEA"),
            &["SEA WP1.1: submitted flow".into()],
            &manifest,
            &verdicts,
            timing,
            true,
        )
        .unwrap();

        // Unrelated docs and unrelated-crate edits keep the proof reusable.
        std::fs::write(temp.join("README.md"), "updated docs\n").unwrap();
        std::fs::write(
            temp.join("crates/pkg-other/src/lib.rs"),
            "pub fn b() -> u32 { 2 }\n",
        )
        .unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 0);

        // Changing a GPU input invalidates the proof.
        std::fs::write(
            temp.join("crates/pkg-gpu/src/lib.rs"),
            "pub fn a() -> u32 { 1 }\n",
        )
        .unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 1);

        drop(std::fs::remove_dir_all(&temp));
    }

    #[test]
    fn proof_inputs_invalidate_on_declared_edge_package_markdown_xtask_and_closure_source() {
        let temp =
            std::env::temp_dir().join(format!("thrum-gpu-proof-inputs-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&temp));
        std::fs::create_dir_all(temp.join("crates/thrum-render/src")).unwrap();
        std::fs::create_dir_all(temp.join("crates/thrum-asset-gpu/src")).unwrap();
        std::fs::create_dir_all(temp.join("crates/pkg-other/src")).unwrap();
        std::fs::create_dir_all(temp.join("tests/fixtures/fauna")).unwrap();
        std::fs::create_dir_all(temp.join("tools/xtask/src")).unwrap();
        std::fs::create_dir_all(temp.join("docs/plans/GATE-TIME")).unwrap();

        let files = [
            ("crates/thrum-render/src/lib.rs", "pub fn r() {}\n"),
            ("crates/thrum-render/README.md", "# Render\n"),
            ("crates/thrum-asset-gpu/src/lib.rs", "pub fn a() {}\n"),
            ("crates/pkg-other/src/lib.rs", "pub fn o() {}\n"),
            ("tests/fixtures/fauna/strip.thanim", "v1\n"),
            ("tools/xtask/src/main.rs", "fn main() {}\n"),
            ("docs/plans/GATE-TIME/PLAN.md", "# Plan\n"),
        ];
        for (rel, body) in files {
            std::fs::write(temp.join(rel), body).unwrap();
        }

        let git = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(&temp)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "initial"]);

        let graph = Graph {
            packages: vec![
                Package {
                    name: "thrum-render".into(),
                    folder: "crates/thrum-render".into(),
                    dependencies: vec![],
                },
                Package {
                    name: "thrum-asset-gpu".into(),
                    folder: "crates/thrum-asset-gpu".into(),
                    dependencies: vec!["thrum-render".into()],
                },
                Package {
                    name: "pkg-other".into(),
                    folder: "crates/pkg-other".into(),
                    dependencies: vec![],
                },
                Package {
                    name: "xtask".into(),
                    folder: "tools/xtask".into(),
                    dependencies: vec![],
                },
            ],
        };
        let case = TestCase {
            binary: "thrum-asset-gpu::it".into(),
            name: "draws_skin".into(),
        };
        let manifest = DispatchManifest {
            scope: "changed".into(),
            short_mode: false,
            packages: Some(BTreeMap::from([(
                "thrum-asset-gpu".into(),
                "touched".into(),
            )])),
            short_reasons: BTreeMap::new(),
            workspace: vec![case.clone()],
            draw_probe: vec![],
            ignored_sdk_sprite: vec![],
        };
        let verdicts = vec![CaseVerdict {
            variant: "workspace",
            case,
            outcome: CaseOutcome::Pass,
            seconds: Some(0.2),
        }];
        let timing = ProofTiming {
            admission: 0.0,
            build: 0.5,
            setup: 0.0,
            execution: 0.2,
            wall: 0.7,
        };
        let record_path = temp.join("proof.json");
        write_proof_record(
            &temp,
            &graph,
            &record_path,
            Some("FAUNA"),
            &["FAUNA WP1: skin proof".into()],
            &manifest,
            &verdicts,
            timing,
            true,
        )
        .unwrap();

        let reset = |rel: &str, original: &str| {
            std::fs::write(temp.join(rel), original).unwrap();
            assert_eq!(
                check_proof_record(&temp, &graph, &record_path).unwrap(),
                0,
                "expected reusable after restoring {rel}"
            );
        };

        // (1) Root fixture read through a declared edge invalidates the proof.
        std::fs::write(temp.join("tests/fixtures/fauna/strip.thanim"), "v2\n").unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 1);
        reset("tests/fixtures/fauna/strip.thanim", "v1\n");

        // (2) Markdown file inside a package of the dependency closure invalidates the proof.
        std::fs::write(temp.join("crates/thrum-render/README.md"), "# Updated\n").unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 1);
        reset("crates/thrum-render/README.md", "# Render\n");

        // (3) File under tools/xtask invalidates the proof.
        std::fs::write(
            temp.join("tools/xtask/src/main.rs"),
            "fn main() { let _ = 1; }\n",
        )
        .unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 1);
        reset("tools/xtask/src/main.rs", "fn main() {}\n");

        // (4) Source file of a package in the closure invalidates the proof.
        std::fs::write(
            temp.join("crates/thrum-render/src/lib.rs"),
            "pub fn r() -> u8 { 1 }\n",
        )
        .unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 1);
        reset("crates/thrum-render/src/lib.rs", "pub fn r() {}\n");

        // (5) Change under docs/plans/ keeps the proof reusable.
        std::fs::write(temp.join("docs/plans/GATE-TIME/PLAN.md"), "# Plan v2\n").unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 0);

        // (6) Change to a package outside the closure with no edge to it keeps the proof reusable.
        std::fs::write(
            temp.join("crates/pkg-other/src/lib.rs"),
            "pub fn o() -> u8 { 2 }\n",
        )
        .unwrap();
        assert_eq!(check_proof_record(&temp, &graph, &record_path).unwrap(), 0);

        drop(std::fs::remove_dir_all(&temp));
    }
}
