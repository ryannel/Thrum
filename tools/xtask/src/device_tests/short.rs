//! Shared render/GPU crate short device-check mapping and setup.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    path::{Path, PathBuf},
    process::Command,
};

use super::{Inventory, TestCase};

/// Tracked mapping from shared render/GPU crates and helpers to short device checks.
pub(crate) const SHORT_CHECKS_PATH: &str = ".config/shared-gpu-checks.tsv";

/// Execution mode for a mapped short device check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ShortMode {
    /// Normal non-ignored workspace device case.
    Workspace,
    /// Ignored SDK sprite appearance diagnostic (`thrum-engine`), which needs the cooked
    /// `sprite_appearance` fixture and `THRUM_SPRITE_PROOF_OUTPUT`.
    IgnoredSdkSprite,
}

impl ShortMode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::IgnoredSdkSprite => "ignored-sdk-sprite",
        }
    }
}

/// One row of `.config/shared-gpu-checks.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShortRule {
    pub(crate) scope: String,
    pub(crate) prefix: String,
    pub(crate) case: TestCase,
    pub(crate) mode: ShortMode,
    pub(crate) exercises: String,
}

/// Parsed `.config/shared-gpu-checks.tsv`.
#[derive(Debug, Clone, Default)]
pub(crate) struct SharedGpuChecks {
    pub(crate) rules: Vec<ShortRule>,
}

/// Deduplicated short device checks selected for a set of changed paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ShortSelection {
    pub(crate) workspace: Vec<TestCase>,
    pub(crate) ignored_sdk_sprite: Vec<TestCase>,
    pub(crate) reasons: BTreeMap<TestCase, Vec<String>>,
    pub(crate) matched_scopes: BTreeSet<String>,
}

impl SharedGpuChecks {
    pub(crate) fn read(root: &Path) -> Result<Self, Box<dyn Error>> {
        let text = std::fs::read_to_string(root.join(SHORT_CHECKS_PATH))?;
        Ok(Self::parse(&text)?)
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut rules = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let [scope, prefix, binary, name, mode, exercises] = fields.as_slice() else {
                return Err(format!(
                    "{SHORT_CHECKS_PATH}:{}: expected 6 tab-separated fields",
                    index + 1
                ));
            };
            if fields
                .iter()
                .any(|field| field.is_empty() || *field != field.trim())
            {
                return Err(format!(
                    "{SHORT_CHECKS_PATH}:{}: empty or padded field",
                    index + 1
                ));
            }
            let mode = match *mode {
                "workspace" => ShortMode::Workspace,
                "ignored-sdk-sprite" => ShortMode::IgnoredSdkSprite,
                other => {
                    return Err(format!(
                        "{SHORT_CHECKS_PATH}:{}: unknown mode {other:?}",
                        index + 1
                    ));
                }
            };
            rules.push(ShortRule {
                scope: (*scope).to_owned(),
                prefix: (*prefix).to_owned(),
                case: TestCase {
                    binary: (*binary).to_owned(),
                    name: (*name).to_owned(),
                },
                mode,
                exercises: (*exercises).to_owned(),
            });
        }
        Ok(Self { rules })
    }

    /// Whether `case` reads the sprite fixture that [`prepare_sdk_sprite_fixture`] cooks.
    pub(crate) fn needs_sprites(&self, case: &TestCase) -> bool {
        self.rules
            .iter()
            .any(|rule| matches!(rule.mode, ShortMode::IgnoredSdkSprite) && rule.case == *case)
    }

    /// Validates that every mapped short check is listed in `.config/device-tests.tsv`.
    pub(crate) fn validate(&self, inventory: &Inventory) -> Result<(), String> {
        let ws_device: BTreeSet<TestCase> = inventory
            .device_cases("workspace", None)
            .into_iter()
            .collect();
        let ignored_device = inventory.ignored_device_cases();
        for rule in &self.rules {
            match rule.mode {
                ShortMode::Workspace => {
                    if !ws_device.contains(&rule.case) {
                        return Err(format!(
                            "{SHORT_CHECKS_PATH}: {} ({}) is not a workspace device case in {}",
                            rule.case.full_name(),
                            rule.scope,
                            super::INVENTORY_PATH
                        ));
                    }
                }
                ShortMode::IgnoredSdkSprite => {
                    if !ignored_device.contains(&rule.case) {
                        return Err(format!(
                            "{SHORT_CHECKS_PATH}: {} ({}) is not an ignored device case in {}",
                            rule.case.full_name(),
                            rule.scope,
                            super::INVENTORY_PATH
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Selects the deduplicated union of short device checks for `paths`, using longest-prefix
    /// matching per changed non-documentation path.
    pub(crate) fn select(&self, paths: &[String]) -> ShortSelection {
        let mut ws = BTreeSet::new();
        let mut sdk_sprite = BTreeSet::new();
        let mut reasons: BTreeMap<TestCase, BTreeSet<String>> = BTreeMap::new();
        let mut scopes = BTreeSet::new();

        for path in paths {
            if is_doc_only_path(path) {
                continue;
            }
            let best_len = self
                .rules
                .iter()
                .filter(|rule| prefix_matches(&rule.prefix, path))
                .map(|rule| rule.prefix.len())
                .max();
            let Some(best_len) = best_len else {
                continue;
            };
            for rule in self
                .rules
                .iter()
                .filter(|rule| rule.prefix.len() == best_len && prefix_matches(&rule.prefix, path))
            {
                match rule.mode {
                    ShortMode::Workspace => {
                        ws.insert(rule.case.clone());
                    }
                    ShortMode::IgnoredSdkSprite => {
                        sdk_sprite.insert(rule.case.clone());
                    }
                }
                scopes.insert(rule.scope.clone());
                reasons
                    .entry(rule.case.clone())
                    .or_default()
                    .insert(format!("{} via {path}", rule.scope));
            }
        }

        ShortSelection {
            workspace: ws.into_iter().collect(),
            ignored_sdk_sprite: sdk_sprite.into_iter().collect(),
            reasons: reasons
                .into_iter()
                .map(|(case, set)| (case, set.into_iter().collect()))
                .collect(),
            matched_scopes: scopes,
        }
    }
}

fn is_doc_only_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        || path.starts_with("docs/")
}

fn prefix_matches(prefix: &str, path: &str) -> bool {
    if prefix.ends_with('/') {
        path.starts_with(prefix)
    } else {
        path == prefix
    }
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from)
}

/// Builds `thrum-cook` during the build phase so fixture cooking is not penalized by compilation.
pub(crate) fn build_sdk_cooker(profile: &str) -> Result<(), Box<dyn Error>> {
    let status = crate::cargo_command()
        .args(["build", "--locked", "--offline", "-p", "thrum-cook"])
        .args(["--profile", profile])
        .args(crate::cpu_tests::Features::OfTheWorkspace.args())
        .status()?;
    if !status.success() {
        return Err(format!("cargo build -p thrum-cook failed with {status}").into());
    }
    Ok(())
}

/// Cooks `crates/thrum/tests/fixtures/sprite_appearance` into `target/sdk/sprite-appearance-proof`
/// and prepares a scratch output directory for `THRUM_SPRITE_PROOF_OUTPUT`.
pub(crate) fn prepare_sdk_sprite_fixture(root: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let target = target_dir(root);
    let cooker = target.join("debug").join("thrum-cook");
    if !cooker.is_file() {
        build_sdk_cooker("dev")?;
    }
    let fixture = root.join("crates/thrum/tests/fixtures/sprite_appearance");
    let package_dir = target.join("sdk/sprite-appearance-proof");
    std::fs::create_dir_all(&package_dir)?;

    let catalog = Command::new(&cooker)
        .args(["sdk-catalog"])
        .arg(&fixture)
        .current_dir(root)
        .output()?;
    if !catalog.status.success() {
        return Err(format!(
            "thrum-cook sdk-catalog failed: {}",
            String::from_utf8_lossy(&catalog.stderr).trim()
        )
        .into());
    }
    // Validate JSON as game_sdk_proof.py does before writing catalog.json.
    let parsed: serde_json::Value = serde_json::from_slice(&catalog.stdout)?;
    std::fs::write(
        package_dir.join("catalog.json"),
        serde_json::to_vec(&parsed)?,
    )?;

    let cook = Command::new(&cooker)
        .arg("cook")
        .arg(&fixture)
        .arg(package_dir.join("store"))
        .current_dir(root)
        .output()?;
    if !cook.status.success() {
        return Err(format!(
            "thrum-cook cook failed: {}",
            String::from_utf8_lossy(&cook.stderr).trim()
        )
        .into());
    }

    let output_dir = root
        .join(crate::NEXTEST_STORE)
        .join("short-sdk-sprite-output");
    std::fs::create_dir_all(&output_dir)?;
    Ok(output_dir)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{SharedGpuChecks, ShortMode};
    use crate::device_tests::Inventory;

    #[test]
    fn shared_gpu_checks_validate_against_inventory_and_cover_all_eight_crates_plus_helper() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let inventory = Inventory::read(&root).expect("read .config/device-tests.tsv");
        let shared = SharedGpuChecks::read(&root).expect("read .config/shared-gpu-checks.tsv");
        shared
            .validate(&inventory)
            .expect("all short checks match device-tests.tsv");

        let single_crate_edits = [
            (
                "thrum-render",
                "crates/thrum-render/src/lib.rs",
                ShortMode::Workspace,
            ),
            (
                "thrum-asset-gpu",
                "crates/thrum-asset-gpu/src/lib.rs",
                ShortMode::Workspace,
            ),
            (
                "thrum-sea-flow",
                "crates/thrum-sea/src/flow.wgsl",
                ShortMode::Workspace,
            ),
            (
                "thrum-sea",
                "crates/thrum-sea/src/lib.rs",
                ShortMode::Workspace,
            ),
            (
                "thrum-water",
                "crates/thrum-water/src/lib.rs",
                ShortMode::Workspace,
            ),
            (
                "thrum-clouds",
                "crates/thrum-clouds/src/lib.rs",
                ShortMode::Workspace,
            ),
            (
                "thrum-app",
                "crates/thrum-app/src/lib.rs",
                ShortMode::Workspace,
            ),
            (
                "thrum-ui",
                "crates/thrum-ui/src/lib.rs",
                ShortMode::Workspace,
            ),
            (
                "thrum-engine",
                "crates/thrum/src/game/play/hosted.rs",
                ShortMode::IgnoredSdkSprite,
            ),
            (
                "thrum-test-support",
                "crates/thrum-test-support/src/target.rs",
                ShortMode::Workspace,
            ),
        ];

        for (scope, path, mode) in single_crate_edits {
            let sel = shared.select(&[path.to_owned()]);
            assert_eq!(
                sel.workspace.len() + sel.ignored_sdk_sprite.len(),
                1,
                "{scope} ({path}) should select 1 case"
            );
            assert!(
                sel.matched_scopes.contains(scope),
                "{scope} missing from matched_scopes"
            );
            match mode {
                ShortMode::Workspace => assert_eq!(sel.workspace.len(), 1),
                ShortMode::IgnoredSdkSprite => assert_eq!(sel.ignored_sdk_sprite.len(), 1),
            }
        }

        // Sea flow shader specifically selects the water-scene flow pipeline check.
        let flow = shared.select(&["crates/thrum-sea/src/flow.wgsl".to_owned()]);
        assert_eq!(flow.workspace.len(), 1);
        assert_eq!(flow.workspace[0].binary, "water-scene::it");
        assert_eq!(
            flow.workspace[0].name,
            "flow_bands_gpu::submitted_depth_tracks_running_water_in_calm"
        );

        // Docs-only and thrum-core-only edits select zero cases.
        let docs = shared.select(&[
            "README.md".to_owned(),
            "docs/plans/ROADMAP.md".to_owned(),
            "crates/thrum-render/README.md".to_owned(),
        ]);
        assert_eq!(docs.workspace.len() + docs.ignored_sdk_sprite.len(), 0);

        let core = shared.select(&["crates/thrum-core/src/lib.rs".to_owned()]);
        assert_eq!(core.workspace.len() + core.ignored_sdk_sprite.len(), 0);

        // Deduplicated union of all 8 crates (using flow.wgsl for sea), even with duplicate paths.
        let union = shared.select(&[
            "crates/thrum-render/src/lib.rs".to_owned(),
            "crates/thrum-render/src/synthetic.rs".to_owned(),
            "crates/thrum-asset-gpu/src/lib.rs".to_owned(),
            "crates/thrum-sea/src/flow.wgsl".to_owned(),
            "crates/thrum-water/src/lib.rs".to_owned(),
            "crates/thrum-clouds/src/lib.rs".to_owned(),
            "crates/thrum-app/src/lib.rs".to_owned(),
            "crates/thrum-ui/src/lib.rs".to_owned(),
            "crates/thrum/src/game/play/hosted.rs".to_owned(),
        ]);
        assert_eq!(union.workspace.len(), 7);
        assert_eq!(union.ignored_sdk_sprite.len(), 1);
        assert_eq!(union.workspace.len() + union.ignored_sdk_sprite.len(), 8);
    }
}
