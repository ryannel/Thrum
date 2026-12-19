//! `--ios`: an Xcode project around GAME-UI's one iPhone shell, with the game and its cooked store.
//! It builds and runs on the simulator from `xcodebuild` with no edit; a device and the App Store
//! need the maker's own signing team, chosen in Xcode.

use std::{fmt::Write as _, fs, path::Path, process::Command};

use serde_json::{Value, json};

use super::{Plan, bundle_identifier};
use crate::{
    Result,
    launch::ios::{IosBuild, MAIN_SWIFT, MINIMUM_IOS, export_staticlib},
    rules::text,
};

/// The two slices of the game's library: a device's and the simulator's.
const SLICES: [&str; 2] = ["aarch64-apple-ios", "aarch64-apple-ios-sim"];

pub(super) fn export(plan: &Plan<'_>, folder: &Path) -> Result<Value> {
    let cargo = plan.cargo;
    let package = text(cargo.game, "name")?;
    let name = product_name(package);
    let work = Path::new(text(cargo.metadata, "target_directory")?)
        .join("sdk")
        .join(package)
        .join("export");
    let mut libraries = Vec::new();
    for slice in SLICES {
        let mut remaps = plan.remaps.clone();
        remaps.retain(|flag| flag.starts_with("--remap-path-prefix="));
        let library = export_staticlib(
            cargo,
            plan.digest,
            &work.join(format!("ios-{slice}")),
            &IosBuild {
                target: slice,
                export: Some(&remaps),
            },
        )?;
        // A static library is never linked here, so its C objects (ring's, in the transport)
        // still carry their debugging records, which name this Mac's folders. Xcode's own link
        // would keep none of them, so they go now.
        let stripped = Command::new("xcrun")
            .arg("strip")
            .arg("-S")
            .arg(&library)
            .output()?;
        if !stripped.status.success() {
            return Err(format!(
                "strip could not remove the game library's debugging records: {}",
                String::from_utf8_lossy(&stripped.stderr)
            )
            .into());
        }
        libraries.push(library);
    }
    let framework = folder.join("Game.xcframework");
    let mut create = Command::new("xcodebuild");
    create.arg("-create-xcframework");
    for library in &libraries {
        create.arg("-library").arg(library);
    }
    let created = create.arg("-output").arg(&framework).output()?;
    if !created.status.success() {
        return Err(format!(
            "xcodebuild could not make the game's framework: {}",
            String::from_utf8_lossy(&created.stderr)
        )
        .into());
    }
    let sources = folder.join(&name);
    fs::create_dir_all(&sources)?;
    fs::write(sources.join("main.swift"), MAIN_SWIFT)?;
    fs::write(sources.join("Info.plist"), INFO_PLIST)?;
    // The engine finds its store in the app's own folder, as `sdk/<package>`.
    let store_bytes = plan.native_store(&sources)?;
    if store_bytes == 0 {
        fs::create_dir_all(sources.join("sdk"))?;
    }
    let project = folder.join(format!("{name}.xcodeproj"));
    fs::create_dir_all(&project)?;
    fs::write(
        project.join("project.pbxproj"),
        project_file(
            &name,
            &bundle_identifier(package),
            text(cargo.game, "version")?,
        ),
    )?;
    let slice_bytes: Vec<u64> = libraries
        .iter()
        .map(|library| fs::metadata(library).map_or(0, |file| file.len()))
        .collect();
    Ok(json!({
        "project": format!("{name}.xcodeproj"),
        "scheme": name,
        "bundle_identifier": bundle_identifier(package),
        "artifacts": {
            "Game.xcframework/ios-arm64": slice_bytes[0],
            "Game.xcframework/ios-arm64-simulator": slice_bytes[1],
            format!("{name}/sdk"): store_bytes,
        },
    }))
}

/// A target name Xcode and the bundle both accept.
fn product_name(package: &str) -> String {
    let name: String = package
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name
    } else {
        format!("Game{name}")
    }
}

const INFO_PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleDisplayName</key><string>$(PRODUCT_NAME)</string>
    <key>CFBundleExecutable</key><string>$(EXECUTABLE_NAME)</string>
    <key>CFBundleIdentifier</key><string>$(PRODUCT_BUNDLE_IDENTIFIER)</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>$(PRODUCT_NAME)</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$(MARKETING_VERSION)</string>
    <key>CFBundleVersion</key><string>$(CURRENT_PROJECT_VERSION)</string>
    <key>LSRequiresIPhoneOS</key><true/>
    <key>CADisableMinimumFrameDurationOnPhone</key><true/>
    <key>UIApplicationSceneManifest</key>
    <dict>
        <key>UIApplicationSupportsMultipleScenes</key><false/>
        <key>UISceneConfigurations</key>
        <dict>
            <key>UIWindowSceneSessionRoleApplication</key>
            <array>
                <dict>
                    <key>UISceneConfigurationName</key><string>Thrum Game</string>
                    <key>UISceneDelegateClassName</key><string>ThrumSceneDelegate</string>
                </dict>
            </array>
        </dict>
    </dict>
    <key>UILaunchScreen</key><dict/>
    <key>UISupportedInterfaceOrientations</key>
    <array>
        <string>UIInterfaceOrientationPortrait</string>
        <string>UIInterfaceOrientationLandscapeLeft</string>
        <string>UIInterfaceOrientationLandscapeRight</string>
    </array>
</dict>
</plist>
"#;

#[expect(
    clippy::too_many_lines,
    reason = "the project file is one template, read top to bottom as Xcode writes it"
)]
/// The project file: one application target that compiles the shell, links the game's framework
/// and the system frameworks the engine draws and sounds with, and copies the cooked store.
fn project_file(name: &str, bundle: &str, version: &str) -> String {
    let id = |n: u32| format!("7A1E{n:020X}");
    let frameworks = [
        "UIKit",
        "Foundation",
        "CoreFoundation",
        "CoreGraphics",
        "QuartzCore",
        "Metal",
        "AudioToolbox",
        "AVFAudio",
    ];
    let mut flags = String::new();
    for framework in frameworks {
        let _written = write!(flags, "\t\t\t\t\t\"-framework\",\n\t\t\t\t\t{framework},\n");
    }
    flags.push_str("\t\t\t\t\t\"-lobjc\",\n");
    let target_settings = |debug: bool| {
        format!(
            "\t\t\t\tCODE_SIGN_STYLE = Automatic;\n\
             \t\t\t\tCURRENT_PROJECT_VERSION = 1;\n\
             \t\t\t\tINFOPLIST_FILE = \"{name}/Info.plist\";\n\
             \t\t\t\tIPHONEOS_DEPLOYMENT_TARGET = {MINIMUM_IOS};\n\
             \t\t\t\tLD_RUNPATH_SEARCH_PATHS = (\n\t\t\t\t\t\"$(inherited)\",\n\t\t\t\t\t\"@executable_path/Frameworks\",\n\t\t\t\t);\n\
             \t\t\t\tMARKETING_VERSION = \"{version}\";\n\
             \t\t\t\tOTHER_LDFLAGS = (\n{flags}\t\t\t\t);\n\
             \t\t\t\tPRODUCT_BUNDLE_IDENTIFIER = \"{bundle}\";\n\
             \t\t\t\tPRODUCT_NAME = \"$(TARGET_NAME)\";\n\
             \t\t\t\tSWIFT_OPTIMIZATION_LEVEL = \"{}\";\n\
             \t\t\t\tSWIFT_VERSION = 5.0;\n\
             \t\t\t\tTARGETED_DEVICE_FAMILY = \"1,2\";\n",
            if debug { "-Onone" } else { "-O" }
        )
    };
    let project_settings = |debug: bool| {
        format!(
            "\t\t\t\tALWAYS_SEARCH_USER_PATHS = NO;\n\
             \t\t\t\tDEBUG_INFORMATION_FORMAT = {};\n\
             \t\t\t\t\"EXCLUDED_ARCHS[sdk=iphonesimulator*]\" = x86_64;\n\
             \t\t\t\tIPHONEOS_DEPLOYMENT_TARGET = {MINIMUM_IOS};\n\
             \t\t\t\tONLY_ACTIVE_ARCH = {};\n\
             \t\t\t\tSDKROOT = iphoneos;\n\
             \t\t\t\tVALIDATE_PRODUCT = {};\n",
            if debug {
                "dwarf"
            } else {
                "\"dwarf-with-dsym\""
            },
            if debug { "YES" } else { "NO" },
            if debug { "NO" } else { "YES" },
        )
    };
    let configuration = |n: u32, label: &str, settings: String| {
        format!(
            "\t\t{} /* {label} */ = {{\n\t\t\tisa = XCBuildConfiguration;\n\t\t\tbuildSettings = {{\n{settings}\t\t\t}};\n\t\t\tname = {label};\n\t\t}};\n",
            id(n)
        )
    };
    let mut configurations = String::new();
    configurations.push_str(&configuration(81, "Debug", project_settings(true)));
    configurations.push_str(&configuration(82, "Release", project_settings(false)));
    configurations.push_str(&configuration(83, "Debug", target_settings(true)));
    configurations.push_str(&configuration(84, "Release", target_settings(false)));
    format!(
        r#"// !$*UTF8*$!
{{
	archiveVersion = 1;
	classes = {{
	}};
	objectVersion = 56;
	objects = {{

/* Begin PBXBuildFile section */
		{b1} /* main.swift in Sources */ = {{isa = PBXBuildFile; fileRef = {f1} /* main.swift */; }};
		{b2} /* Game.xcframework in Frameworks */ = {{isa = PBXBuildFile; fileRef = {f2} /* Game.xcframework */; }};
		{b3} /* sdk in Resources */ = {{isa = PBXBuildFile; fileRef = {f3} /* sdk */; }};
/* End PBXBuildFile section */

/* Begin PBXFileReference section */
		{f1} /* main.swift */ = {{isa = PBXFileReference; lastKnownFileType = sourcecode.swift; path = main.swift; sourceTree = "<group>"; }};
		{f2} /* Game.xcframework */ = {{isa = PBXFileReference; lastKnownFileType = wrapper.xcframework; path = Game.xcframework; sourceTree = "<group>"; }};
		{f3} /* sdk */ = {{isa = PBXFileReference; lastKnownFileType = folder; path = sdk; sourceTree = "<group>"; }};
		{f4} /* Info.plist */ = {{isa = PBXFileReference; lastKnownFileType = text.plist.xml; path = Info.plist; sourceTree = "<group>"; }};
		{f5} /* {name}.app */ = {{isa = PBXFileReference; explicitFileType = wrapper.application; includeInIndex = 0; path = "{name}.app"; sourceTree = BUILT_PRODUCTS_DIR; }};
/* End PBXFileReference section */

/* Begin PBXFrameworksBuildPhase section */
		{frameworks_phase} /* Frameworks */ = {{
			isa = PBXFrameworksBuildPhase;
			buildActionMask = 2147483647;
			files = (
				{b2} /* Game.xcframework in Frameworks */,
			);
			runOnlyForDeploymentPostprocessing = 0;
		}};
/* End PBXFrameworksBuildPhase section */

/* Begin PBXGroup section */
		{main_group} = {{
			isa = PBXGroup;
			children = (
				{source_group} /* {name} */,
				{f2} /* Game.xcframework */,
				{products} /* Products */,
			);
			sourceTree = "<group>";
		}};
		{source_group} /* {name} */ = {{
			isa = PBXGroup;
			children = (
				{f1} /* main.swift */,
				{f4} /* Info.plist */,
				{f3} /* sdk */,
			);
			path = "{name}";
			sourceTree = "<group>";
		}};
		{products} /* Products */ = {{
			isa = PBXGroup;
			children = (
				{f5} /* {name}.app */,
			);
			name = Products;
			sourceTree = "<group>";
		}};
/* End PBXGroup section */

/* Begin PBXNativeTarget section */
		{target} /* {name} */ = {{
			isa = PBXNativeTarget;
			buildConfigurationList = {target_configurations} /* Build configuration list for PBXNativeTarget "{name}" */;
			buildPhases = (
				{sources_phase} /* Sources */,
				{frameworks_phase} /* Frameworks */,
				{resources_phase} /* Resources */,
			);
			buildRules = (
			);
			dependencies = (
			);
			name = "{name}";
			productName = "{name}";
			productReference = {f5} /* {name}.app */;
			productType = "com.apple.product-type.application";
		}};
/* End PBXNativeTarget section */

/* Begin PBXProject section */
		{project} /* Project object */ = {{
			isa = PBXProject;
			attributes = {{
				BuildIndependentTargetsInParallel = 1;
				LastUpgradeCheck = 1600;
			}};
			buildConfigurationList = {project_configurations} /* Build configuration list for PBXProject "{name}" */;
			compatibilityVersion = "Xcode 14.0";
			developmentRegion = en;
			hasScannedForEncodings = 0;
			knownRegions = (
				en,
				Base,
			);
			mainGroup = {main_group};
			productRefGroup = {products} /* Products */;
			projectDirPath = "";
			projectRoot = "";
			targets = (
				{target} /* {name} */,
			);
		}};
/* End PBXProject section */

/* Begin PBXResourcesBuildPhase section */
		{resources_phase} /* Resources */ = {{
			isa = PBXResourcesBuildPhase;
			buildActionMask = 2147483647;
			files = (
				{b3} /* sdk in Resources */,
			);
			runOnlyForDeploymentPostprocessing = 0;
		}};
/* End PBXResourcesBuildPhase section */

/* Begin PBXSourcesBuildPhase section */
		{sources_phase} /* Sources */ = {{
			isa = PBXSourcesBuildPhase;
			buildActionMask = 2147483647;
			files = (
				{b1} /* main.swift in Sources */,
			);
			runOnlyForDeploymentPostprocessing = 0;
		}};
/* End PBXSourcesBuildPhase section */

/* Begin XCBuildConfiguration section */
{configurations}/* End XCBuildConfiguration section */

/* Begin XCConfigurationList section */
		{project_configurations} /* Build configuration list for PBXProject "{name}" */ = {{
			isa = XCConfigurationList;
			buildConfigurations = (
				{c81} /* Debug */,
				{c82} /* Release */,
			);
			defaultConfigurationIsVisible = 0;
			defaultConfigurationName = Release;
		}};
		{target_configurations} /* Build configuration list for PBXNativeTarget "{name}" */ = {{
			isa = XCConfigurationList;
			buildConfigurations = (
				{c83} /* Debug */,
				{c84} /* Release */,
			);
			defaultConfigurationIsVisible = 0;
			defaultConfigurationName = Release;
		}};
/* End XCConfigurationList section */
	}};
	rootObject = {project} /* Project object */;
}}
"#,
        b1 = id(1),
        b2 = id(2),
        b3 = id(3),
        f1 = id(11),
        f2 = id(12),
        f3 = id(13),
        f4 = id(14),
        f5 = id(15),
        frameworks_phase = id(21),
        main_group = id(31),
        source_group = id(32),
        products = id(33),
        target = id(41),
        sources_phase = id(51),
        resources_phase = id(52),
        target_configurations = id(61),
        project_configurations = id(62),
        project = id(71),
        c81 = id(81),
        c82 = id(82),
        c83 = id(83),
        c84 = id(84),
    )
}
