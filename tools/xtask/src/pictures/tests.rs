use super::*;

const WIDTH: usize = EXTENT[0];
const HEIGHT: usize = EXTENT[1];

/// A dim floor with a bright post on it, and noise so that no two neighbours are the same.
fn scene() -> Image {
    paint(|x, y| {
        let post = (150..160).contains(&x) && (60..120).contains(&y);
        let noise = u8::try_from((x * 7 + y * 13) % 11).unwrap_or_default();
        if post { 200 + noise } else { 60 + noise }
    })
}

fn paint(level: impl Fn(usize, usize) -> u8) -> Image {
    let pixels = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y)));
    Image {
        width: WIDTH,
        rgb: pixels.flat_map(|(x, y)| [level(x, y); 3]).collect(),
    }
}

fn changed(scene: &Image, change: impl Fn(usize, usize, u8) -> u8) -> Image {
    paint(|x, y| change(x, y, scene.rgb[(y * WIDTH + x) * 3]))
}

fn passes(old: &Image, new: &Image, by: By) -> bool {
    Difference::between(old, new).is_some_and(|found| found.within(&by.limits(By::Mac)))
}

#[test]
fn rounding_passes_and_what_a_person_sees_does_not() {
    let old = scene();
    let rounded = changed(&old, |x, y, level| match (x + 3 * y) % 17 {
        0 => level + 1,
        8 => level - 1,
        _ => level,
    });
    assert!(passes(&old, &rounded, By::Mac));

    let dimmer = changed(&old, |x, _, level| if x < 64 { level - 2 } else { level });
    assert!(!passes(&old, &dimmer, By::Mac), "two steps over a patch");
    let shifted = changed(&old, |x, y, level| {
        if x == 150 && (60..120).contains(&y) {
            60
        } else {
            level
        }
    });
    assert!(!passes(&old, &shifted, By::Mac), "an edge one pixel over");
    let spot = |size: usize| {
        move |x: usize, y: usize, level: u8| {
            if (20..20 + size).contains(&x) && (30..30 + size).contains(&y) {
                level + 30
            } else {
                level
            }
        }
    };
    let small = changed(&old, spot(4));
    assert!(!passes(&old, &small, By::Mac), "something small and far");
    // Chrome's limits leave room for how far it always is from the Mac's picture.
    assert!(passes(&old, &small, By::Chrome), "too small for Chrome");
    let larger = changed(&old, spot(12));
    assert!(!passes(&old, &larger, By::Chrome), "and in Chrome");
}

#[test]
fn the_worst_patch_is_found_where_it_is() {
    let old = scene();
    let spot = changed(&old, |x, y, level| {
        if (32..48).contains(&x) && (16..32).contains(&y) {
            level + 6
        } else {
            level
        }
    });
    let found = Difference::between(&old, &spot).expect("the same size");
    assert_eq!((found.at, found.most, found.changed), ([32, 16], 6, 256));
    assert!((found.patch - 6.0).abs() < 1e-9);
    let smaller = Image {
        width: WIDTH,
        rgb: old.rgb[..old.rgb.len() - WIDTH * 3].to_vec(),
    };
    assert_eq!(Difference::between(&old, &smaller), None);
}

/// A repository with these drawings from its last run.
fn after_a_run(name: &str, drawn: &[(&str, By, &Image)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("thrum-pictures-{name}-{}", std::process::id()));
    for (name, by, image) in drawn {
        image
            .write(&kept(&root.join(RUN), name, *by), false)
            .expect("write a drawing");
    }
    root
}

fn references(root: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(root.join(REFERENCES))
        .into_iter()
        .flatten()
        .map(|entry| entry.expect("a reference").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn accepting_writes_what_changed_and_one_picture_for_drawings_that_look_alike() {
    let (day, night) = (scene(), paint(|_, _| 9));
    let root = after_a_run(
        "accept",
        &[
            ("yard", By::Mac, &day),
            ("yard", By::Portable, &day),
            ("street", By::Mac, &day),
            ("street", By::Portable, &night),
        ],
    );
    let nothing = Failures::new();
    let judged = |only: &[&str]| -> Vec<bool> {
        let only: Vec<String> = only.iter().map(|&name| name.to_owned()).collect();
        let rows = judge(&root, &only, &nothing).expect("compare");
        rows.iter().map(Row::passed).collect()
    };
    assert_eq!(judged(&["yard"]), [false, false], "no reference yet");
    let said = accept(&root, &["yard".to_owned()]).expect("accept one");
    assert_eq!(said, "wrote tests/fixtures/pictures/yard.png\n");
    assert_eq!(references(&root), ["yard.png"]);
    accept(&root, &[]).expect("accept the rest");
    assert_eq!(
        references(&root),
        ["street.png", "street.portable.png", "yard.png"]
    );
    assert_eq!(judged(&["yard", "street"]), [true; 4]);
    assert!(!root.join(RUN).join("changes").exists());

    // The portable recipe now draws the street as the Mac does, and the yard went dark.
    for (name, by, image) in [
        ("street", By::Portable, &day),
        ("yard", By::Mac, &night),
        ("yard", By::Portable, &night),
    ] {
        image
            .write(&kept(&root.join(RUN), name, by), false)
            .expect("draw again");
    }
    assert_eq!(judged(&["yard", "street"]), [false, false, true, false]);
    assert!(root.join(RUN).join("changes/yard.mac.png").exists());
    accept(&root, &[]).expect("accept");
    assert_eq!(references(&root), ["street.png", "yard.png"]);
    assert_eq!(judged(&["yard", "street"]), [true; 4]);
    fs::remove_dir_all(root).expect("tidy up");
}

#[test]
fn a_picture_that_was_not_drawn_fails_with_the_reason() {
    let root = after_a_run("undrawn", &[]);
    let failures = Failures::from([(
        ("yard".to_owned(), By::Mac),
        "the device was lost".to_owned(),
    )]);
    let rows = judge(&root, &["yard".to_owned()], &failures).expect("compare");
    assert!(rows.iter().all(|row| !row.passed()));
    assert!(table(&rows, false).contains("the device was lost"));
    let said = table(&rows, false);
    assert!(said.contains("2 of 2 drawings were not drawn"), "{said}");
    assert!(!said.contains("--accept"), "{said}");
}

#[test]
fn accepting_says_what_was_not_drawn() {
    let (day, night) = (scene(), paint(|_, _| 9));
    let nothing = after_a_run("accept-nothing", &[]);
    for only in [vec![], vec!["yard".to_owned()]] {
        let why = accept(&nothing, &only).expect_err("no run").to_string();
        assert!(why.contains("run ./dev pictures first"), "{why}");
    }

    let root = after_a_run(
        "accept-part",
        &[
            ("yard", By::Mac, &day),
            ("yard", By::Portable, &day),
            ("street", By::Mac, &day),
            ("room", By::Portable, &night),
        ],
    );
    let named = ["yard", "street"].map(str::to_owned);
    let why = accept(&root, &named).expect_err("half a street");
    assert!(why.to_string().contains("street with portable"), "{why}");
    assert_eq!(references(&root), [""; 0], "all of them or none");
    let said = accept(&root, &[]).expect("accept what was drawn");
    assert_eq!(references(&root), ["street.png", "yard.png"]);
    let left =
        |said: &str| said.contains("not accepted: ") && said.contains("street with portable, room");
    assert!(left(&said), "{said}");
    let said = accept(&root, &[]).expect("nothing changed");
    assert!(
        said.contains("the 3 drawings of the last run look"),
        "{said}"
    );
    assert!(left(&said), "{said}");
    fs::remove_dir_all(root).expect("tidy up");
}

#[test]
fn a_program_that_takes_too_long_is_told_before_it_is_stopped() {
    let log = std::env::temp_dir().join(format!("thrum-pictures-late-{}", std::process::id()));
    let mut late = Command::new("/bin/sh");
    late.args([
        "-c",
        "trap 'echo told; exit' TERM; echo up; while :; do sleep 0.02; done",
    ]);
    let error = wait_for(&mut late, &log, Duration::from_secs(1)).expect_err("too long");
    assert!(error.to_string().contains("not done"), "{error}");
    let said = fs::read_to_string(&log).expect("its log");
    assert!(said.ends_with("told\n"), "{said:?}");
    fs::remove_file(log).expect("tidy up");
}

#[test]
fn only_known_pictures_can_be_named() {
    let words = |words: &[&str]| -> Vec<String> { words.iter().map(|&w| w.to_owned()).collect() };
    let asked = parse(&words(&["yard", "--accept"])).expect("a picture's name");
    assert!(asked.accept && asked.names == ["yard"]);
    assert!(parse(&words(&["garden"])).is_err());
}
