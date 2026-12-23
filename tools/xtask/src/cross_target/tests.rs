use std::time::SystemTime;

use super::*;

const SDK_CONFIG_SITE: &str = "#define _LIBCPP_ABI_VERSION 1\n#define _LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS 1\n#define _LIBCPP_HAS_THREADS 1\n";

/// Every entry in `dir` with its kind, contents or link target, mode and modification time.
fn snapshot(dir: &Path) -> Vec<(String, String, u32, SystemTime)> {
    let mut entries = Vec::new();
    for name in [
        "fakecc",
        "fakear",
        "x86_64-linux-gnu-gcc",
        "x86_64-linux-gnu-g++",
        "ml64.exe",
        "libcxx/__config_site",
        "rustc-cache",
    ] {
        let path = dir.join(name);
        let metadata = fs::symlink_metadata(&path).unwrap();
        let body = if metadata.is_symlink() {
            format!("-> {}", fs::read_link(&path).unwrap().display())
        } else {
            fs::read_to_string(&path).unwrap()
        };
        entries.push((
            name.to_owned(),
            body,
            metadata.permissions().mode() & 0o777,
            metadata.modified().unwrap(),
        ));
    }
    entries
}

fn leftovers(dir: &Path) -> Vec<String> {
    [dir.to_owned(), dir.join("libcxx")]
        .iter()
        .flat_map(|dir| fs::read_dir(dir).unwrap())
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| Path::new(name).extension().is_some_and(|ext| ext == "tmp"))
        .collect()
}

/// A scratch folder removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&dir));
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

#[test]
fn windows_type_check_shims_are_identical_across_preparations() {
    let scratch = Scratch::new("shims-identical");
    let dir = scratch.0.clone();
    assert_eq!(prepare(&dir, SDK_CONFIG_SITE).unwrap(), 7);
    let first = snapshot(&dir);
    // A coarse file-system clock would hide a rewrite; wait past it.
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(prepare(&dir, SDK_CONFIG_SITE).unwrap(), 0);
    assert_eq!(snapshot(&dir), first);
    assert_eq!(leftovers(&dir), Vec::<String>::new());

    let (_, cc, mode, _) = &first[0];
    assert_eq!((cc.as_str(), *mode), (FAKE_CC, 0o755));
    assert_eq!(first[4].1, format!("-> {}", dir.join("fakecc").display()));
    assert_eq!(
        first[5].1,
        "#define _LIBCPP_ABI_VERSION 1\n#define _LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS 0\n#define _LIBCPP_HAS_THREADS 1\n"
    );
}

#[test]
fn windows_type_check_shims_replace_only_a_missing_or_changed_entry() {
    let scratch = Scratch::new("shims-changed");
    let dir = scratch.0.clone();
    prepare(&dir, SDK_CONFIG_SITE).unwrap();
    let before = snapshot(&dir);
    std::thread::sleep(std::time::Duration::from_millis(20));

    fs::write(dir.join("fakear"), "stale").unwrap();
    fs::set_permissions(dir.join("fakecc"), fs::Permissions::from_mode(0o644)).unwrap();
    fs::remove_file(dir.join("ml64.exe")).unwrap();
    fs::remove_file(dir.join("x86_64-linux-gnu-gcc")).unwrap();
    symlink(dir.join("fakear"), dir.join("x86_64-linux-gnu-gcc")).unwrap();
    let unchanged = snapshot_of(&dir, "x86_64-linux-gnu-g++");
    // An Xcode update changes the SDK's header, so the stand-in follows.
    let updated_sdk = SDK_CONFIG_SITE.replace("THREADS 1", "THREADS 0");
    assert_eq!(prepare(&dir, &updated_sdk).unwrap(), 5);

    let after = snapshot(&dir);
    for (old, new) in before.iter().zip(&after) {
        if old.0 == "libcxx/__config_site" {
            assert!(new.1.ends_with("THREADS 0\n"), "{new:?}");
        } else {
            assert_eq!((&old.0, &old.1, old.2), (&new.0, &new.1, new.2));
        }
    }
    assert_eq!(snapshot_of(&dir, "x86_64-linux-gnu-g++"), unchanged);
    assert_eq!(leftovers(&dir), Vec::<String>::new());
}

fn snapshot_of(dir: &Path, name: &str) -> (String, SystemTime) {
    let metadata = fs::symlink_metadata(dir.join(name)).unwrap();
    (
        fs::read_link(dir.join(name)).unwrap().display().to_string(),
        metadata.modified().unwrap(),
    )
}

#[test]
fn windows_type_check_environment_names_only_the_stable_folder_and_sdk() {
    let dir = Path::new("/stable/thrum-cross-target-shims");
    let vars = environment(dir, Path::new("/sdk"));
    let get = |name: &str| {
        vars.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .unwrap()
    };
    assert_eq!(
        get("CC_x86_64_pc_windows_msvc"),
        "/stable/thrum-cross-target-shims/fakecc"
    );
    assert_eq!(
        get("AR_x86_64_unknown_linux_gnu"),
        "/stable/thrum-cross-target-shims/fakear"
    );
    assert_eq!(
        get("BINDGEN_EXTRA_CLANG_ARGS"),
        "-isystem /stable/thrum-cross-target-shims/libcxx -isystem /sdk/usr/include/c++/v1 -isystem /sdk/usr/include -Wno-everything"
    );
    assert_eq!(vars.len(), 7);
    assert!(shim_dir().ends_with("thrum-cross-target-shims"));
    assert!(!shim_dir().starts_with(env::current_dir().unwrap()));
}

#[test]
fn a_compiler_cache_runs_rustc_and_never_the_stand_in_c_compiler() {
    let scratch = Scratch::new("shims-cache");
    let dir = scratch.0.clone();
    prepare(&dir, SDK_CONFIG_SITE).unwrap();
    let vars = wrapper_environment(&dir, Some("/bin/echo".into()));
    // `cc` wraps the C compiler when the Rust wrapper's name is a cache it knows.
    let (_, wrapper) = vars
        .iter()
        .find(|(name, _)| *name == "RUSTC_WRAPPER")
        .unwrap();
    assert_eq!(Path::new(wrapper), dir.join("rustc-cache"));
    let output = Command::new(wrapper)
        .args(["rustc", "--crate-name", "two words"])
        .envs(vars.iter().map(|(name, value)| (*name, value)))
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"rustc --crate-name two words\n");
    assert!(wrapper_environment(&dir, None).is_empty());
    assert!(wrapper_environment(&dir, Some(OsString::new())).is_empty());
}
