//! The object files that builds leave behind.

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Remove the object files in one of Cargo's profile folders that only earlier builds used.
///
/// On a Mac the debug information stays in a crate's object files, so rustc keeps them beside what it
/// made. An incremental build gives all of them new names, `<crate>-<hash>.<part>.<build>.rcgu.o`, and
/// nothing removes those of the build before. Sixteen builds of one crate left 5 GB.
pub(crate) fn remove_old(profile: &Path) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let packages = entries(&profile.join("build")).into_iter();
    let crates = packages.flat_map(|package| entries(&package));
    let folders = crates.map(|one| one.join("out"));
    for folder in folders.chain([profile.join("deps")]) {
        for file in old(entries(&folder)) {
            // What stays is only in the way of the disk.
            let _removed = fs::remove_file(file);
        }
    }
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

fn old(files: Vec<PathBuf>) -> impl Iterator<Item = PathBuf> {
    let mut crates = BTreeMap::<String, BTreeMap<String, (SystemTime, Vec<PathBuf>)>>::new();
    for file in files {
        let name = file.file_name().and_then(OsStr::to_str);
        let Some((of, part)) = name
            .and_then(|name| name.strip_suffix(".rcgu.o"))
            .and_then(|name| name.split_once('.'))
        else {
            continue;
        };
        // A build that is not incremental always writes the same names.
        let build = match part.rsplit_once('.') {
            Some((_, build)) if !part.contains("-cgu.") => build,
            _ => "",
        };
        let Ok(made) = file.metadata().and_then(|about| about.modified()) else {
            continue;
        };
        let builds = crates.entry(of.to_owned()).or_default();
        let (latest, files) = builds.entry(build.to_owned()).or_insert((made, Vec::new()));
        *latest = made.max(*latest);
        files.push(file);
    }
    crates.into_values().flat_map(|builds| {
        // A part that did not change is one file with a name for each build. Where nothing changed, two
        // builds are of one age and are the same files.
        let newest = builds.values().map(|(made, _)| *made).max();
        let old = builds
            .into_values()
            .filter(move |(made, _)| Some(*made) < newest);
        old.flat_map(|(_, files)| files)
    })
}
