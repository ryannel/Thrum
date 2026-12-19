//! The installed tool prints the book of the commit it was built from, offline and outside any
//! checkout, byte-equal to the tracked `docs/sdk` files.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn book() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/sdk")
}

/// Run the built tool in an empty folder outside the checkout, with no network proxy and no
/// Cargo home, so nothing but the binary can supply the text.
fn docs(args: &[&str]) -> Output {
    let folder = std::env::temp_dir().join(format!(
        "thrum-book-{}-{}",
        std::process::id(),
        args.join("-")
    ));
    fs::create_dir_all(&folder).expect("scratch folder");
    let output = Command::new(env!("CARGO_BIN_EXE_thrum"))
        .arg("docs")
        .args(args)
        .current_dir(&folder)
        .env_clear()
        .env("HOME", &folder)
        .env("http_proxy", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .output()
        .expect("run the installed tool");
    fs::remove_dir_all(&folder).expect("remove scratch folder");
    output
}

/// The chapters llms.txt lists, by name, in order.
fn chapters() -> Vec<String> {
    fs::read_to_string(book().join("llms.txt"))
        .expect("tracked llms.txt")
        .lines()
        .filter_map(|line| {
            line.strip_prefix("- [")?
                .split_once("](")?
                .1
                .split_once(".md)")
        })
        .map(|(name, _)| name.to_owned())
        .collect()
}

#[test]
fn prints_the_index_every_chapter_and_the_full_book_byte_equal() {
    for (args, file) in [(&[][..], "llms.txt"), (&["--full"][..], "llms-full.txt")] {
        let output = docs(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.stdout == fs::read(book().join(file)).expect("tracked file"),
            "thrum docs prints a {file} that differs from the tracked file"
        );
    }
    let chapters = chapters();
    assert!(chapters.len() >= 20, "{chapters:?}");
    for chapter in &chapters {
        let output = docs(&[chapter]);
        assert!(output.status.success(), "{chapter}");
        assert!(
            output.stdout == fs::read(book().join(format!("{chapter}.md"))).expect("chapter"),
            "thrum docs {chapter} differs from the tracked chapter"
        );
    }
}

#[test]
fn refuses_an_unknown_chapter_with_the_list_of_chapters() {
    let output = docs(&["no-such-chapter"]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("no chapter no-such-chapter"), "{error}");
    assert!(
        error.contains(&format!("Chapters: {}", chapters().join(", "))),
        "{error}"
    );
    for engine_page in ["water", "rain"] {
        assert!(
            !docs(&[engine_page]).status.success(),
            "{engine_page} is no chapter"
        );
    }
    assert!(!docs(&["rules", "extra"]).status.success());
    assert!(!docs(&["--planted"]).status.success());
}
