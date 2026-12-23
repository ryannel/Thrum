//! Place real libraries, made by the same compiler and linker options as the tool's.

use std::{
    ffi::CString,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

use super::{super::RTLD_NOW, Library, dlopen};

const ENTRY: &str = "___fixture_entry";
/// Each symbol names the library that has it, as the linker does unless told otherwise.
const NAMED: &str = "-Clink-arg=-Wl,-twolevel_namespace";

/// Constructor runs, a table of functions only a rebase can fix, and a caught panic, in digits.
const PLAIN: &str = r#"
    use std::sync::atomic::{AtomicI32, Ordering};
    static RUNS: AtomicI32 = AtomicI32::new(0);
    extern "C" fn construct() { RUNS.fetch_add(1, Ordering::Relaxed); }
    #[used]
    #[unsafe(link_section = "__DATA,__mod_init_func")]
    static CONSTRUCTOR: extern "C" fn() = construct;
    static TABLE: [fn(i32) -> i32; 2] = [|x| x + 1, |x| x * 3];
    struct Counted<'a>(&'a mut i32);
    impl Drop for Counted<'_> { fn drop(&mut self) { *self.0 += 1; } }
    #[inline(never)]
    fn rule(dropped: &mut i32, name: &str) { let _held = Counted(dropped); panic!("rule {name}"); }
    #[unsafe(no_mangle)]
    pub extern "C" fn __fixture_entry() -> i32 {
        std::panic::set_hook(Box::new(|_| ()));
        let mut dropped = 0;
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rule(&mut dropped, "steer")));
        let said = caught.unwrap_err().downcast::<String>().is_ok_and(|text| *text == "rule steer");
        let index = std::hint::black_box(1);
        RUNS.load(Ordering::Relaxed) * 1000 + dropped * 100 + i32::from(said) * 10 + TABLE[index](1)
    }
"#;

const THREAD_LOCAL: &str = r#"
    thread_local! { static SEEN: std::cell::Cell<i32> = const { std::cell::Cell::new(4) }; }
    #[unsafe(no_mangle)]
    pub extern "C" fn __fixture_entry() -> i32 { SEEN.with(|seen| seen.replace(5)) }
"#;

fn compiler() -> Command {
    Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("thrum-memory-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a fixture folder");
        Self(folder)
    }

    fn library(&self, source: &str, symbols: &str) -> Vec<u8> {
        let (root, output) = (self.0.join("fixture.rs"), self.0.join("fixture.dylib"));
        std::fs::write(&root, source).expect("the fixture's source");
        let built = compiler()
            .args(["--edition=2024", "--crate-type=cdylib", "-Cprefer-dynamic"])
            .args(["-Clink-arg=-Wl,-no_fixup_chains", symbols, "-o"])
            .args([&output, &root])
            .output()
            .expect("the compiler");
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        std::fs::read(output).expect("the fixture library")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.0);
    }
}

/// The game host has the shared standard library open; this test program links its own copy.
#[expect(unsafe_code, reason = "open the toolchain's shared standard library")]
fn shared_std() {
    static OPEN: OnceLock<()> = OnceLock::new();
    OPEN.get_or_init(|| {
        let found = compiler()
            .args(["--print", "target-libdir"])
            .output()
            .expect("the compiler's library folder");
        let folder = String::from_utf8(found.stdout).expect("a UTF-8 folder");
        let library = std::fs::read_dir(Path::new(folder.trim()))
            .expect("the library folder")
            .map(|entry| entry.expect("a library").path())
            .find(|path| {
                path.extension().is_some_and(|ext| ext == "dylib")
                    && path.to_string_lossy().contains("/libstd-")
            })
            .expect("the shared standard library");
        let path = CString::new(library.to_str().expect("a UTF-8 path")).expect("a C path");
        // SAFETY: The path is NUL-terminated and names the toolchain's own library.
        assert!(!unsafe { dlopen(path.as_ptr(), RTLD_NOW) }.is_null());
    });
}

#[test]
fn a_placed_library_constructs_once_binds_and_catches_its_own_panics() {
    shared_std();
    let folder = Folder::new("plain");
    // The tool's own link leaves every symbol to a search of all that is loaded.
    for symbols in [NAMED, "-Clink-arg=-Wl,-flat_namespace"] {
        let bytes = folder.library(PLAIN, symbols);
        // Two generations of one library stay apart, as two saves of a game do.
        for _ in 0..2 {
            let mut library = Library::place(&bytes, ENTRY).expect("a plain library");
            library.construct();
            library.construct();
            assert_eq!(run(&library), 1113);
        }
    }
}

#[expect(unsafe_code, reason = "call the fixture's entry point")]
fn run(library: &Library) -> i32 {
    // SAFETY: The fixture defines its entry as `extern "C" fn() -> i32`.
    let entry: extern "C" fn() -> i32 = unsafe { std::mem::transmute(library.entry()) };
    entry()
}

#[test]
fn what_the_loader_cannot_place_is_refused_with_the_reason() {
    shared_std();
    let folder = Folder::new("refused");
    let refused = |bytes: &[u8]| Library::place(bytes, ENTRY).unwrap_err();
    assert_eq!(
        refused(&folder.library(THREAD_LOCAL, NAMED)),
        "it has thread-local variables"
    );
    let bytes = folder.library(PLAIN, NAMED);
    assert!(
        Library::place(&bytes, "___another")
            .unwrap_err()
            .contains("___another")
    );
    assert!(refused(b"not a library at all, however long it is").contains("not a plain library"));
    // A library cut short anywhere is an answer, never a crash.
    for end in (0..bytes.len()).step_by(bytes.len() / 97) {
        refused(&bytes[..end]);
    }
    let mut other = bytes.clone();
    let name = b"/usr/lib/libSystem.B.dylib";
    let at = other
        .windows(name.len())
        .position(|found| found == name)
        .expect("the system library's name");
    other[at + 9..at + 15].copy_from_slice(b"Absent");
    assert!(refused(&other).contains("not loaded yet"));
}
