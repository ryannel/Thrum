use super::*;

const WIDTH: usize = 320;
const HEIGHT: usize = 180;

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
    let missing = changed(&old, |x, y, level| {
        if (20..24).contains(&x) && (30..34).contains(&y) {
            level + 30
        } else {
            level
        }
    });
    assert!(!passes(&old, &missing, By::Mac), "something small and far");
    assert!(!passes(&old, &missing, By::Chrome), "and in Chrome");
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
    accept(&root, &["yard".to_owned()]).expect("accept one");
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
    assert!(
        accept(&root, &["yard".to_owned()]).is_err(),
        "nothing to accept"
    );
}

#[test]
fn only_known_pictures_can_be_named() {
    let words = |words: &[&str]| -> Vec<String> { words.iter().map(|&w| w.to_owned()).collect() };
    let asked = parse(&words(&["yard", "--accept"])).expect("a picture's name");
    assert!(asked.accept && asked.names == ["yard"]);
    assert!(parse(&words(&["garden"])).is_err());
}
