//! One cache of compiled Metal shaders for every GPU test on this Mac.
//!
//! macOS keeps the shaders of programs that are not apps in numbered files, and a program holds the first
//! one that is free for as long as it runs. Tests that run side by side so find the shaders of whichever
//! test had that number last, and compile most of their own again: a changed shader was compiled in each
//! of a dozen files before every test found it.
//!
//! Here each test starts with a copy of all that any test has compiled, in a folder of its own, and what
//! it adds goes back when the next test starts. The copies share their blocks on disk, so one costs
//! nothing. [`run`] becomes the test, so it ends, prints and is stopped as if nothing stood before it.
//!
//! The files' form is Apple's and not documented. A list has a header, which names the compiler, then the
//! shaders that were there when it was last rewritten, then a journal of what was added and removed since. Each
//! record holds a shader's size, its place in the data file and a key, and each shader in the data repeats its
//! key under a checksum. Only one that agrees with both is copied: Metal gives up adding to a file in which it
//! meets a broken one.
//!
//! A test that is killed can leave a file half written, so files that cannot be read go with their folder and the
//! rest are shared as before. When macOS changes the form no test leaves files that can be read. So after
//! [`CHANGED`] such tests, each package's tests go back to a folder that they share, until the next run tries again.
//!
//! One thing is not explained. Twice, in the middle of a run, macOS began to look compiled libraries up under other
//! keys for the same source, and compiled them all once more. Pipelines kept theirs. Later runs were quick, with both
//! sets stored. If a run that should be warm waits for the compiler, look first at whether `libraries.list` grew.

use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    env,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

/// What every folder of these caches is called, before the process that uses it or [`SHARED`].
const PREFIX: &str = "thrum-gpu-tests.";
const SHARED: &str = "thrum-gpu-tests.shared";
/// Held while the shared cache is read or added to. Not named with [`PREFIX`]: the tool of an older checkout
/// takes everything so named for a folder, and stops at a file.
const LOCK: &str = "thrum-shared-shaders.lock";
/// In the shared cache, with a byte for each test since the last run began that left files nobody could read.
const UNREADABLE: &str = "unreadable";
/// This many such tests mean that the files have a new form. A killed test leaves one now and then.
const CHANGED: u64 = 3;
/// Metal's folder in a program's cache folder. It holds a folder for each compiler, with the files.
const METAL: &str = "com.apple.metal";
/// The system library's name for a program's private cache folder.
const FOLDER_VARIABLE: &str = "DIRHELPER_USER_DIR_SUFFIX";
/// The largest cache kept. Shaders that have since changed stay in it until then.
pub(crate) const LIMIT: u64 = 1 << 30;

/// This user's cache folder, which macOS keeps beside their temporary one.
fn caches() -> Option<PathBuf> {
    Some(env::temp_dir().parent()?.join("C"))
}

fn lock(caches: &Path) -> io::Result<File> {
    let file = File::options()
        .append(true)
        .create(true)
        .open(caches.join(LOCK))?;
    file.lock()?;
    Ok(file)
}

/// Become the test program and arguments in `command`, with a cache of its own that holds what every
/// earlier test compiled. Returns only when the program cannot be started.
#[cfg(unix)]
pub(crate) fn run(command: &[String]) -> io::Error {
    use std::os::unix::process::CommandExt;

    let [program, arguments @ ..] = command else {
        return io::Error::other("usage: xtask shader-cache <test program> <arguments>");
    };
    let own = format!("{PREFIX}{}", std::process::id());
    // A test without the cache compiles its shaders and is judged the same.
    let shared = caches().is_some_and(|caches| prepare(&caches, &own, &alive).unwrap_or(false));
    let folder = if shared {
        own
    } else {
        let package = env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "unnamed".to_owned());
        format!("{PREFIX}{package}")
    };
    std::process::Command::new(program)
        .args(arguments)
        .env(FOLDER_VARIABLE, folder)
        .exec()
}

/// Whether a process still runs, or cannot be asked.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "the C library asks whether a process exists")]
fn alive(process: u32) -> bool {
    let Ok(process) = libc::pid_t::try_from(process) else {
        return false;
    };
    // SAFETY: signal 0 is never delivered; the call only looks the process up.
    let found = unsafe { libc::kill(process, 0) } == 0;
    found || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn alive(_process: u32) -> bool {
    true
}

/// Whether the files have a form this cannot read, so the cache cannot be shared.
fn form_changed(shared: &Path) -> bool {
    fs::metadata(shared.join(UNREADABLE)).is_ok_and(|told| told.len() >= CHANGED)
}

/// Take in what ended tests compiled and give `own` a copy of the whole. False when the cache cannot be shared.
fn prepare(caches: &Path, own: &str, alive: &dyn Fn(u32) -> bool) -> io::Result<bool> {
    let _held = lock(caches)?;
    let shared = caches.join(SHARED);
    collect(caches, alive)?;
    if form_changed(&shared) {
        return Ok(false);
    }
    let own = caches.join(own);
    // Left by an earlier process with the same number.
    if own.exists() {
        fs::remove_dir_all(&own)?;
    }
    for compiler in folders(&shared)? {
        let to = own
            .join(METAL)
            .join(compiler.file_name().unwrap_or_default());
        fs::create_dir_all(&to)?;
        for entry in fs::read_dir(&compiler)? {
            let entry = entry?;
            // Clones the file where the disk can.
            fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(true)
}

/// Add the caches of tests that have ended to the shared one, and remove them.
fn collect(caches: &Path, alive: &dyn Fn(u32) -> bool) -> io::Result<()> {
    let shared = caches.join(SHARED);
    fs::create_dir_all(&shared)?;
    for folder in folders(caches)? {
        let ended = folder
            .file_name()
            .and_then(|name| name.to_str()?.strip_prefix(PREFIX)?.parse().ok())
            .is_some_and(|process| !alive(process));
        if !ended {
            continue;
        }
        if !add_folder(&folder, &shared).unwrap_or(false) {
            File::options()
                .append(true)
                .create(true)
                .open(shared.join(UNREADABLE))?
                .write_all(b".")?;
        }
        fs::remove_dir_all(&folder)?;
    }
    Ok(())
}

/// Add every list in a test's cache folder to the shared cache. False when one cannot be read.
fn add_folder(folder: &Path, shared: &Path) -> io::Result<bool> {
    let mut read = true;
    for compiler in folders(&folder.join(METAL)).unwrap_or_default() {
        let to = shared.join(compiler.file_name().unwrap_or_default());
        for entry in fs::read_dir(&compiler)? {
            let list = entry?.path();
            if list
                .extension()
                .is_some_and(|extension| extension == "list")
            {
                read &= add(&list, &to).unwrap_or(false);
            }
        }
    }
    Ok(read)
}

fn folders(of: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(of)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.push(entry.path());
        }
    }
    Ok(found)
}

const MAGIC: [u8; 4] = [0x45, 0x36, 0x27, 0x18];
/// The magic, then what the compiler and its settings hash to, then how many records come before the journal.
const HEADER: usize = 44;
const COUNT_AT: usize = 36;
const RECORD: usize = 56;
/// In the data file: a checksum of all from [`CODE_AT`], the shader's key, and the rest.
const KEY_AT: usize = 32;
const CODE_AT: usize = 64;
const ALIGNMENT: u64 = 128;
/// Metal grows a data file by whole pages.
const PAGE: u64 = 16384;

/// A shader's size, place and key, then 0. With 1 at the end it removes the shader that its second number
/// counts from the start of the list, among those added.
type Record = [u8; RECORD];

fn size(record: &Record) -> u64 {
    number(record)
}

fn place(record: &Record) -> u64 {
    number(&record[8..])
}

fn key(record: &Record) -> &[u8] {
    &record[16..48]
}

fn removes(record: &Record) -> bool {
    number(&record[48..]) != 0
}

fn number(bytes: &[u8]) -> u64 {
    let mut number = [0; 8];
    number.copy_from_slice(&bytes[..8]);
    u64::from_le_bytes(number)
}

/// The shaders of a list this can read, less those its journal removed.
fn records(list: &[u8]) -> Option<Vec<Record>> {
    let (records, rest) = list.get(HEADER..)?.as_chunks();
    if !list.starts_with(&MAGIC) || !rest.is_empty() {
        return None;
    }
    let mut added = Vec::with_capacity(records.len());
    for record in records {
        if removes(record) {
            *added.get_mut(usize::try_from(place(record)).ok()?)? = None;
        } else {
            added.push(Some(*record));
        }
    }
    Some(added.into_iter().flatten().collect())
}

/// Read a shader, or nothing when it is cut short, under another key or damaged.
fn shader(data: &mut File, bytes: u64, record: &Record) -> io::Result<Option<Vec<u8>>> {
    let within = place(record)
        .checked_add(size(record))
        .is_some_and(|end| end <= bytes);
    if !within || size(record) < CODE_AT as u64 {
        return Ok(None);
    }
    let mut shader = vec![0; usize::try_from(size(record)).map_err(io::Error::other)?];
    data.seek(SeekFrom::Start(place(record)))?;
    data.read_exact(&mut shader)?;
    let sound = shader[KEY_AT..CODE_AT] == *key(record) && shader[..KEY_AT] == checksum(&shader);
    Ok(sound.then_some(shader))
}

fn checksum(shader: &[u8]) -> [u8; KEY_AT] {
    Sha256::digest(&shader[CODE_AT..]).into()
}

/// Add the shaders of `list` and its data file that `to` lacks. False when they cannot be read.
fn add(list: &Path, to: &Path) -> io::Result<bool> {
    let theirs = fs::read(list)?;
    if theirs.is_empty() {
        return Ok(true);
    }
    let (Some(found), Some(stem)) = (records(&theirs), list.file_stem()) else {
        return Ok(false);
    };
    // A test that starts others leaves numbered files of the same kind.
    let kind = stem.to_string_lossy();
    let kind = kind.trim_end_matches(|c: char| c.is_ascii_digit());
    fs::create_dir_all(to)?;
    let shared_list = to.join(format!("{kind}.list"));
    let ours = fs::read(&shared_list).unwrap_or_default();
    // Another version of the compiler has no use for the old one's shaders.
    let same = ours.get(..COUNT_AT) == Some(&theirs[..COUNT_AT]);
    let mut ours = records(&ours).filter(|_| same).unwrap_or_default();
    let had: HashSet<Record> = ours.iter().copied().collect();
    let new: Vec<_> = found
        .iter()
        .filter(|record| !had.contains(*record))
        .collect();
    if same && new.is_empty() {
        return Ok(true);
    }
    let mut places: HashMap<Vec<u8>, usize> = ours
        .iter()
        .enumerate()
        .map(|(at, record)| (key(record).to_vec(), at))
        .collect();
    let mut end = ours
        .iter()
        .map(|record| size(record).saturating_add(place(record)))
        .max()
        .unwrap_or(0);
    let mut shared_data = File::options()
        .write(true)
        .create(true)
        .truncate(!same)
        .open(to.join(format!("{kind}.data")))?;
    let mut data = File::open(list.with_extension("data"))?;
    let bytes = data.metadata()?.len();
    for record in new {
        let known = places.get(key(record)).copied();
        // One shader's entry grows with each pipeline that uses it in another way.
        if known.is_some_and(|at| size(&ours[at]) >= size(record)) {
            continue;
        }
        let Some(shader) = shader(&mut data, bytes, record)? else {
            continue;
        };
        let at = end.next_multiple_of(ALIGNMENT);
        shared_data.seek(SeekFrom::Start(at))?;
        shared_data.write_all(&shader)?;
        end = at + size(record);
        let mut moved = *record;
        moved[8..16].copy_from_slice(&at.to_le_bytes());
        if let Some(known) = known {
            ours[known] = moved;
        } else {
            places.insert(key(record).to_vec(), ours.len());
            ours.push(moved);
        }
    }
    shared_data.set_len(end.next_multiple_of(PAGE))?;
    let count = (ours.len() as u64).to_le_bytes();
    let list = [&theirs[..COUNT_AT], &count, ours.as_flattened()].concat();
    // The data is there before a list names it.
    let written = shared_list.with_extension("new");
    fs::write(&written, list)?;
    fs::rename(&written, &shared_list)?;
    Ok(true)
}

fn bytes_in(folder: &Path) -> io::Result<u64> {
    let mut bytes = 0;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        bytes += if entry.file_type()?.is_dir() {
            bytes_in(&entry.path())?
        } else {
            entry.metadata()?.len()
        };
    }
    Ok(bytes)
}

/// Before a run: take in what the last one's tests left, and remove each cache over `limit` bytes. Says
/// what kept the tests from sharing one. That never stops the run, which is only slower.
pub(crate) fn tidy(limit: u64) -> Option<String> {
    let caches = caches().filter(|caches| caches.is_dir())?;
    tidy_in(&caches, limit, &alive_here).unwrap_or_else(|error| {
        Some(format!(
            "the GPU tests' compiled shaders in {} were not tidied: {error}",
            caches.display()
        ))
    })
}

#[cfg(unix)]
fn alive_here(process: u32) -> bool {
    alive(process)
}

#[cfg(not(unix))]
fn alive_here(_process: u32) -> bool {
    true
}

fn tidy_in(caches: &Path, limit: u64, alive: &dyn Fn(u32) -> bool) -> io::Result<Option<String>> {
    let _held = lock(caches)?;
    collect(caches, alive)?;
    for folder in folders(caches)? {
        let ours = folder
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(PREFIX));
        if ours && bytes_in(&folder)? > limit {
            fs::remove_dir_all(&folder)?;
        }
    }
    let shared = caches.join(SHARED);
    let changed = form_changed(&shared);
    // This run judges the form anew.
    if let Err(error) = fs::remove_file(shared.join(UNREADABLE))
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    Ok(changed.then(|| {
        "the last GPU tests left compiled shaders in a form tools/xtask/src/shader_cache.rs cannot read, so they \
         compiled more than they need to; this run tries again"
            .to_owned()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPILER: [u8; 32] = [7; 32];

    /// What the compiler makes of a shader, as the data file holds it.
    fn compiled(key: u8, code: &[u8]) -> Vec<u8> {
        let mut shader = [&[0; KEY_AT][..], &[key; 32], code].concat();
        let sum = checksum(&shader);
        shader[..KEY_AT].copy_from_slice(&sum);
        shader
    }

    fn record(size: usize, place: usize, key: u8, removes: u8) -> Vec<u8> {
        let [size, place] = [size, place].map(|number| (number as u64).to_le_bytes());
        [&size[..], &place, &[key; 32], &[removes], &[0; 7]].concat()
    }

    /// A cache folder's files of one kind.
    struct Files {
        folder: PathBuf,
        kind: &'static str,
    }

    impl Files {
        fn new(caches: &Path, process: u32, kind: &'static str) -> Self {
            let folder = caches.join(format!("{PREFIX}{process}/{METAL}/32024"));
            fs::create_dir_all(&folder).unwrap();
            Self { folder, kind }
        }

        fn write(&self, compiler: [u8; 32], shaders: &[(u8, &[u8])]) {
            fs::write(self.path("list"), [&MAGIC[..], &compiler, &[0; 8]].concat()).unwrap();
            fs::write(self.path("data"), []).unwrap();
            for &(key, code) in shaders {
                self.append(key, code);
            }
        }

        fn path(&self, extension: &str) -> PathBuf {
            self.folder.join(format!("{}.{extension}", self.kind))
        }

        /// Add a shader as Metal does while a test runs.
        fn append(&self, key: u8, code: &[u8]) {
            let shader = compiled(key, code);
            let mut data = fs::read(self.path("data")).unwrap();
            self.journal(&record(shader.len(), data.len(), key, 0));
            data.extend_from_slice(&shader);
            fs::write(self.path("data"), data).unwrap();
        }

        fn journal(&self, record: &[u8]) {
            let mut list = fs::read(self.path("list")).unwrap();
            list.extend_from_slice(record);
            fs::write(self.path("list"), list).unwrap();
        }

        /// The keys and code, in the order of the list.
        fn read(&self) -> Vec<(u8, Vec<u8>)> {
            let list = fs::read(self.path("list")).unwrap();
            let mut data = File::open(self.path("data")).unwrap();
            let bytes = data.metadata().unwrap().len();
            records(&list)
                .unwrap()
                .iter()
                .map(|record| {
                    let shader = shader(&mut data, bytes, record).unwrap().unwrap();
                    (record[16], shader[CODE_AT..].to_vec())
                })
                .collect()
        }
    }

    /// What a test that starts now, as process `process`, finds compiled.
    fn started(caches: &Path, process: u32, running: &[u32]) -> Files {
        let alive = |process| running.contains(&process);
        assert!(prepare(caches, &format!("{PREFIX}{process}"), &alive).unwrap());
        Files::new(caches, process, "libraries")
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("thrum-{name}-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_test_starts_with_what_every_ended_test_compiled() {
        let caches = scratch("shader-cache-share");
        Files::new(&caches, 1, "libraries").write(COMPILER, &[(1, b"one"), (2, b"two")]);
        // A second program of the same test, beside it.
        Files::new(&caches, 1, "libraries1").write(COMPILER, &[(2, b"two"), (3, b"three")]);
        Files::new(&caches, 9, "libraries").write(COMPILER, &[(9, b"still running")]);
        let first = started(&caches, 20, &[9]);
        let mut found = first.read();
        found.sort();
        let known = [(1, "one"), (2, "two"), (3, "three")].map(|(key, code)| (key, code.into()));
        assert_eq!(found, known);
        assert!(!caches.join(format!("{PREFIX}1")).exists());
        // What it adds reaches the next, and what it began with is not added twice.
        first.append(4, b"four");
        let second = started(&caches, 21, &[9]).read();
        assert_eq!(second.len(), 4);
        assert_eq!(second[3], (4, b"four".to_vec()));
        fs::remove_dir_all(caches).unwrap();
    }

    #[test]
    fn a_shader_that_grew_replaces_what_it_was() {
        let caches = scratch("shader-cache-grown");
        Files::new(&caches, 1, "libraries").write(COMPILER, &[(1, b"one use"), (2, b"two")]);
        let [first, second] = [20, 21].map(|process| started(&caches, process, &[20, 21]));
        // Metal removes the entry, by its number among those added, and adds the larger one.
        first.journal(&record(0, 0, 1, 1));
        first.append(1, b"one use, and another");
        second.append(3, b"three");
        let found = started(&caches, 22, &[]).read();
        assert_eq!(found.len(), 3);
        assert!(found.contains(&(1, b"one use, and another".to_vec())));
        fs::remove_dir_all(caches).unwrap();
    }

    #[test]
    fn a_removed_or_damaged_shader_is_left_out() {
        let caches = scratch("shader-cache-damaged");
        let files = Files::new(&caches, 1, "libraries");
        files.write(
            COMPILER,
            &[
                (1, b"removed"),
                (2, b"wrong key"),
                (3, b"wrong code"),
                (4, b"sound"),
                (5, b"cut short"),
            ],
        );
        files.journal(&record(0, 0, 1, 1));
        let mut data = fs::read(files.path("data")).unwrap();
        let left = records(&fs::read(files.path("list")).unwrap()).unwrap();
        for (index, at) in [(0, KEY_AT), (1, CODE_AT)] {
            data[usize::try_from(place(&left[index])).unwrap() + at] ^= 1;
        }
        data.pop();
        fs::write(files.path("data"), data).unwrap();
        let found = started(&caches, 2, &[]).read();
        assert_eq!(found, [(4, b"sound".to_vec())]);
        fs::remove_dir_all(caches).unwrap();
    }

    #[test]
    fn a_new_compiler_starts_the_cache_again() {
        let caches = scratch("shader-cache-compiler");
        Files::new(&caches, 1, "libraries").write(COMPILER, &[(1, b"old"), (2, b"old")]);
        started(&caches, 2, &[]);
        Files::new(&caches, 3, "libraries").write([8; 32], &[(1, b"new")]);
        let found = started(&caches, 4, &[2]).read();
        assert_eq!(found, [(1, b"new".to_vec())]);
        fs::remove_dir_all(caches).unwrap();
    }

    /// Leave `list` as the libraries of a test that ended, with an empty data file.
    fn leave(caches: &Path, process: u32, list: &[u8]) {
        let files = Files::new(caches, process, "libraries");
        fs::write(files.path("list"), list).unwrap();
        fs::write(files.path("data"), []).unwrap();
    }

    /// What Metal left of a new list when a test was killed while it made one.
    const UNFINISHED: [u8; HEADER] = [
        0x54, 0x63, 0x72, 0x81, 0x8a, 0x6c, 0x15, 0x77, 0x95, 0x14, 0x9b, 0x75, 0xab, 0x21, 0xd0,
        0x0f, 0xc3, 0x91, 0xec, 0xd9, 0x17, 0xc4, 0x0e, 0x73, 0x00, 0x99, 0x0c, 0xb3, 0xdb, 0x39,
        0x30, 0x36, 0x33, 0xee, 0xfd, 0x66, 0, 0, 0, 0, 0, 0, 0, 0,
    ];

    #[test]
    fn what_a_killed_test_left_unfinished_goes_and_the_rest_is_shared() {
        let caches = scratch("shader-cache-killed");
        Files::new(&caches, 1, "libraries").write(COMPILER, &[(1, b"one")]);
        leave(&caches, 2, &UNFINISHED);
        // Cut short in the middle of a record, and without its data file.
        for (process, short, data) in [(3, 1, true), (4, 0, false)] {
            // One a run, as `tidy` then forgets the ones before.
            assert_eq!(tidy_in(&caches, LIMIT, &|_| false).unwrap(), None);
            let files = Files::new(&caches, process, "libraries");
            files.write(COMPILER, &[(2, b"two")]);
            let list = fs::read(files.path("list")).unwrap();
            fs::write(files.path("list"), &list[..list.len() - short]).unwrap();
            if !data {
                fs::remove_file(files.path("data")).unwrap();
            }
        }
        let found = started(&caches, 5, &[]).read();
        assert_eq!(found, [(1, b"one".to_vec())]);
        for process in 1..5 {
            assert!(!caches.join(format!("{PREFIX}{process}")).exists());
        }
        fs::remove_dir_all(caches).unwrap();
    }

    #[test]
    fn files_of_another_form_are_not_shared_until_the_next_run_and_it_says_so() {
        let caches = scratch("shader-cache-form");
        Files::new(&caches, 1, "libraries").write(COMPILER, &[(1, b"one")]);
        started(&caches, 2, &[]);
        for process in 3..6 {
            leave(&caches, process, &[5; 100]);
        }
        assert!(!prepare(&caches, &format!("{PREFIX}6"), &|_| false).unwrap());
        assert!(!caches.join(format!("{PREFIX}6")).exists());
        let told = tidy_in(&caches, LIMIT, &|_| false).unwrap();
        assert!(told.is_some_and(|told| told.contains("cannot read")));
        // What was shared before is still there.
        assert_eq!(started(&caches, 7, &[]).read(), [(1, b"one".to_vec())]);
        assert_eq!(tidy_in(&caches, LIMIT, &|_| false).unwrap(), None);
        fs::remove_dir_all(caches).unwrap();
    }

    #[test]
    fn only_an_overgrown_cache_is_removed() {
        let caches = scratch("shader-cache-limit");
        for (name, bytes) in [
            ("thrum-gpu-tests.shared", 10),
            ("thrum-gpu-tests.a-package", 11),
            ("another-program", 99),
        ] {
            let folder = caches.join(name).join("32024");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("functions.data"), vec![0; bytes]).unwrap();
        }
        assert_eq!(tidy_in(&caches, 10, &|_| false).unwrap(), None);
        assert!(caches.join("thrum-gpu-tests.shared").exists());
        assert!(!caches.join("thrum-gpu-tests.a-package").exists());
        assert!(caches.join("another-program").exists());
        fs::remove_dir_all(caches).unwrap();
    }
}
