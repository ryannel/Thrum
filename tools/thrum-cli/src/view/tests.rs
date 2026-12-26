use thrum_cook::{Appraisal, BodyPart, Facing, Finding, Plays};

use super::{
    asked, kept,
    panels::{self, Panel, projected},
    sheet,
};

/// Somebody who faces the front of their file, with a hole in the left side of the head.
fn somebody(clips: usize) -> Appraisal {
    let clip = |index: usize| Plays {
        name: format!("Clip {index}"),
        seconds: 1.0,
        used_as: "own clip".into(),
        speed: None,
        loops: true,
        lowest: 0.0,
        low: [-0.5, 0.0, -0.4],
        high: [0.5, 1.9, 0.4],
    };
    Appraisal {
        low: [-0.4, 0.0, -0.2],
        high: [0.4, 1.8, 0.2],
        faces: Facing {
            way: "+z",
            from: "feet",
        },
        triangles: 1000,
        draws: 1,
        materials: Vec::new(),
        bones: 20,
        body: ["leg", "head"]
            .map(|part| BodyPart {
                part,
                bones: Vec::new(),
                from: "name",
            })
            .into(),
        clips: (0..clips).map(clip).collect(),
        cannot_walk: None,
        findings: vec![Finding {
            about: "hole",
            fault: false,
            what: "1 place is open.".into(),
            mend: "Close it.".into(),
            at: Some([0.1, 1.7, 0.0]),
        }],
        solid: None,
        level: None,
        shapes: [None, None],
        root: "/models".into(),
        path: "/models/people/one.glb".into(),
        files: Vec::new(),
    }
}

/// Whether all of a box is in what is shown of a picture.
fn holds(panel: &Panel, low: [f32; 3], high: [f32; 3]) -> bool {
    (0..8).all(|corner| {
        let end = |axis: usize| {
            if corner >> axis & 1 == 0 {
                low[axis]
            } else {
                high[axis]
            }
        };
        let at = projected(panel, [end(0), end(1), end(2)]);
        (0..2).all(|axis| at[axis].abs() <= panel.cut[axis] as f32 / 2.0)
    })
}

#[test]
fn a_sheet_has_the_model_whole_and_its_pictures_side_by_side() {
    let own = somebody(3);
    let sheet = panels::sheet("people/one", &own, sheet::TOP).expect("a sheet");
    assert_eq!(sheet.panels.len(), 4 + 2 + 4 + 3);
    for (index, panel) in sheet.panels.iter().enumerate() {
        let [left, top, wide, high] = panel.place;
        assert!(left + wide <= panels::WIDE && top + high <= sheet.high);
        for other in &sheet.panels[..index] {
            let [x, y, w, h] = other.place;
            assert!(left >= x + w || x >= left + wide || top >= y + h || y >= top + high);
        }
        // What is shown has the shape of its place.
        let [across, upright] = panel.cut;
        assert!((across * high).abs_diff(upright * wide) <= across.max(upright));
        for (share, words) in &panel.under {
            assert!((0.0..=1.0).contains(share), "{words} at {share}");
        }
    }
    for panel in &sheet.panels[..4] {
        assert!(
            holds(panel, [-0.4, 0.0, -0.2], [0.4, 1.8, 0.2]),
            "{panel:?}"
        );
    }
    // Its four sides lie to the left of the origin as the model faces.
    assert!(holds(&sheet.panels[4], [-3.0, 0.0, -0.4], [0.0, 1.8, 0.4]));
    let beside = &sheet.panels[5];
    assert!(holds(beside, [-1.3, 0.0, -0.2], [0.0, 1.8, 0.2]) && beside.under.len() == 2);
    let lines = |word: &str| {
        let starts = |line: &&str| line.split(' ').next() == Some(word);
        sheet.subject.lines().filter(starts).count()
    };
    assert_eq!((lines("model"), lines("clip"), lines("panel")), (1, 3, 13));
    assert_eq!((lines("copy"), lines("person")), (4 + 5 + 4 + 3 * 8, 1));
}

#[test]
fn what_is_solid_has_pictures_of_its_own() {
    let mut own = somebody(0);
    own.shapes = [Some(Vec::new()), Some(Vec::new())];
    let sheet = panels::sheet("one", &own, sheet::TOP).expect("a sheet");
    let solid = |line: &&str| line.starts_with("solid ");
    let solid: Vec<_> = sheet.subject.lines().filter(solid).collect();
    let ways: Vec<_> = solid.iter().map(|line| &line[line.len() - 1..]).collect();
    assert_eq!(
        (sheet.panels.len(), &ways[..]),
        (4 + 2 + 4 + 2, &["0", "1"][..])
    );
    let shown = holds(&sheet.panels[10], [-0.4, 0.0, -0.2], [0.4, 1.8, 0.2]);
    assert!(shown, "{:?}", sheet.panels[10]);
}

#[test]
fn a_level_says_what_it_brings_in_and_what_it_leaves_out() {
    use thrum_cook::demo::{Part, level_glb};
    let folder = thrum_test_support::Scratch::new("view-level");
    let nodes = serde_json::json!([
        {"name": "House", "mesh": 0, "extras": {"rooms": 3}},
        {"name": "House.001", "mesh": 0, "translation": [9, 0, 0], "extras": {"solid": "box"}},
        {"name": "Post"}, {"name": "Post.001"},
        {"name": "Lantern", "extensions": {"KHR_lights_punctual": {"light": 0}}},
        {"name": "Moon", "extensions": {"KHR_lights_punctual": {"light": 1}}},
        {"name": "Square", "camera": 0},
    ]);
    let rest = serde_json::json!({
        "cameras": [{"type": "perspective", "perspective": {"yfov": 1, "znear": 0.1}}],
        "extensionsUsed": ["KHR_lights_punctual"],
        "extensions": {"KHR_lights_punctual": {"lights": [
            {"type": "point", "intensity": 40, "range": 12}, {"type": "directional"},
        ]}},
    });
    let house = [("House", vec![Part::cuboid([0.0, 1.0, 0.0], [1.0; 3])])];
    let path = folder.join("yard.level.glb");
    crate::fs::write(&path, level_glb(&house, &nodes, &rest)).expect("a file");
    let own = super::appraise(&path).expect("a level");
    let said = super::words::report("yard.level.glb", &own).expect("words");
    for line in [
        "scene.level(art::YARD, WALLS)",
        "stands 2 times",
        "1 as a box",
        r#"lamp "Lantern": 40 cd, reaches 12"#,
        r#"camera "Square""#,
        r#"marks "Post" (2)"#,
        r#"properties of "House": rooms = 3"#,
        "Moon",
    ] {
        assert!(said.contains(line), "{line} in\n{said}");
    }
    assert_eq!(kept::Model::new(&own).name(), "yard");
    let assets = folder.join("viewer");
    kept::Model::new(&own)
        .copy_to(&assets, &own)
        .expect("a copy");
    assert!(assets.join("yard.glb").is_file());
    let [stands, moves] = &own.shapes;
    assert!(stands.is_some() && moves.is_none());
}

/// A level is shown whole, closely and as it is solid, and through its cameras if it has some.
#[test]
fn a_level_without_a_camera_leaves_no_room_for_one() {
    let mut own = somebody(0);
    own.shapes = [Some(Vec::new()), None];
    let mut level = thrum_cook::Brought::default();
    own.level = Some(level.clone());
    let without = panels::sheet("one", &own, sheet::TOP).expect("a sheet");
    level.cameras = vec![thrum_cook::BroughtCamera {
        name: "Overview".into(),
        fov: 50.0,
        target: [0.0, 0.0, -1.0],
        ..thrum_cook::BroughtCamera::default()
    }];
    own.level = Some(level);
    let with = panels::sheet("one", &own, sheet::TOP).expect("a sheet");
    assert_eq!((without.panels.len(), with.panels.len()), (7, 8));
    assert_eq!(
        with.high - without.high,
        panels::WIDE * 9 / 16 + panels::GAP
    );
    let bottom = |panel: &Panel| panel.place[1] + panel.place[3] + panels::UNDER;
    let rows = without.panels.windows(2);
    for pair in rows
        .into_iter()
        .filter(|pair| pair[0].place[1] < pair[1].place[1])
    {
        assert!(
            pair[1].place[1] <= bottom(&pair[0]) + panels::GAP,
            "{pair:?}"
        );
    }
}

#[test]
fn a_level_says_which_object_is_too_far_and_what_it_holds_without_a_mesh() {
    use thrum_cook::demo::{Part, level_glb};
    let folder = thrum_test_support::Scratch::new("view-far");
    let path = folder.join("yard.level.glb");
    let house = [("House", vec![Part::cuboid([0.0, 1.0, 0.0], [1.0; 3])])];
    let nodes = serde_json::json!([
        {"name": "House", "mesh": 0},
        {"name": "House.007", "mesh": 0, "translation": [1e5, 0, 0]},
        {"name": "Sky", "mesh": 0, "scale": [1e5, 1e5, 1e5], "extras": {"solid": false}},
    ]);
    crate::fs::write(&path, level_glb(&house, &nodes, &serde_json::json!({}))).expect("a file");
    let own = super::appraise(&path).expect("a level");
    let far = own.findings.iter().find(|finding| finding.about == "far");
    let far = far.expect("it is told");
    assert!(
        far.fault && far.what.starts_with("'House.007' reaches 100001 m"),
        "{far:?}"
    );
    let nodes = serde_json::json!([{"name": "Start"}, {"name": "Post"}]);
    crate::fs::write(&path, level_glb(&[], &nodes, &serde_json::json!({}))).expect("a file");
    let none = super::appraise(&path)
        .expect_err("nothing to show")
        .to_string();
    assert!(
        none.contains("no mesh in it to show, only 'Start', 'Post'"),
        "{none}"
    );
}

#[test]
fn what_was_found_is_marked_where_it_is() {
    let own = somebody(0);
    let sheet = panels::sheet("one", &own, sheet::TOP).expect("a sheet");
    let [(1, at)] = sheet.marks[..] else {
        panic!("one mark: {:?}", sheet.marks);
    };
    let clay = &sheet.panels[sheet.marked];
    assert!(clay.title.contains("found"));
    // The front of the file is turned to -z, and the hole with it.
    let hole = projected(clay, [-0.1, 1.7, 0.0]);
    assert!((at[0] - hole[0]).abs() < 0.1 && (at[1] - hole[1]).abs() < 0.1);
    // It is high on the model, so it is over the middle.
    assert!(at[1] < -100.0 && at[1] > -540.0, "{at:?}");
}

#[test]
fn many_clips_make_a_sheet_that_can_still_be_read() {
    let sheet = panels::sheet("one", &somebody(40), sheet::TOP).expect("a sheet");
    assert!(sheet.high < 4000, "{}", sheet.high);
    assert_eq!(sheet.panels.len(), 10 + 12);
    // An agent gets it in parts, cut between two rows, that are the whole of it.
    let parts = sheet::parts(&sheet);
    assert_eq!(parts.iter().map(|[_, high]| high).sum::<u32>(), sheet.high);
    assert!(
        parts.len() > 2 && parts.iter().all(|[_, high]| *high <= 1300),
        "{parts:?}"
    );
    for [top, _] in &parts[1..] {
        assert!(sheet.panels.iter().any(|panel| panel.place[1] == *top));
    }
}

#[test]
fn a_command_line_names_a_model_and_a_picture_or_a_window() {
    let asked = |line: &str| {
        let words: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
        asked(&words)
    };
    assert!(asked("fox.glb").is_ok_and(|asked| asked.model == "fox.glb"));
    assert!(
        asked("fox.glb fox.png --message-format json").is_ok_and(|asked| asked.picture.is_some())
    );
    assert!(asked("fox.glb FOX.PNG").is_ok());
    assert!(asked("fox.glb --web").is_ok_and(|asked| asked.window.is_some()));
    for wrong in [
        "",
        "--window",
        "a b c",
        "fox.glb --windows",
        "fox.glb a.png --window",
        "a --web --window",
        // A shell gives two models for `*.glb`, and the second is no place for a picture.
        "a.glb b.glb",
        "a.glb a",
        "a.glb a.jpg",
    ] {
        assert!(asked(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn words_are_written_on_a_picture() {
    let own = somebody(0);
    let mut sheet = panels::sheet("one", &own, sheet::TOP).expect("a sheet");
    let clay = sheet.panels.swap_remove(sheet.marked);
    sheet.panels.truncate(1);
    sheet.panels.push(clay);
    sheet.marked = 1;
    let film = thrum_test_support::Scratch::new("view-sheet");
    let grey = image::RgbImage::from_pixel(1920, 1080, image::Rgb([90; 3]));
    for index in 0..sheet.panels.len() {
        grey.save(film.join(format!("{index:04}.png")))
            .expect("write");
    }
    let paper = sheet::put_together(&sheet, "one.glb", film.path()).expect("a picture");
    assert_eq!(paper.dimensions(), (panels::WIDE, sheet.high));
    let bright = |from: [u32; 2], to: [u32; 2]| {
        let inside =
            |x: u32, y: u32| (from[0]..to[0]).contains(&x) && (from[1]..to[1]).contains(&y);
        let pixels = paper.enumerate_pixels();
        pixels
            .filter(|(x, y, pixel)| inside(*x, *y) && pixel.0[1] > 200)
            .count()
    };
    assert!(bright([0, 0], [120, 30]) > 40, "the title");
    let [left, top, wide, high] = sheet.panels[0].place;
    assert!(
        bright([left, top], [left + wide, top + 26]) > 20,
        "the name of a picture"
    );
    assert_eq!(bright([left, top + 60], [left + wide, top + high]), 0);
    let red = paper
        .pixels()
        .filter(|pixel| pixel.0 == [232, 52, 40])
        .count();
    assert!(red > 60, "a ring and its number: {red}");
}

#[test]
fn a_model_brings_its_own_files_and_the_last_ones_go() {
    let game = thrum_test_support::Scratch::new("view-files");
    let assets = game.join("assets/people");
    crate::fs::create_dir_all(assets.join("maps")).expect("a folder");
    for name in ["fox.gltf", "fox.bin", "maps/coat.png", "wolf.glb"] {
        crate::fs::write(assets.join(name), name).expect("write");
    }
    let mut own = somebody(0);
    own.root = game.join("assets");
    own.path = assets.join("fox.gltf");
    let model = kept::Model::new(&own);
    assert_eq!(model.name(), "people/fox");
    own.files = ["fox.bin", "maps/coat.png"]
        .map(|file| assets.join(file))
        .into();
    let to = game.join("copy");
    let there = || {
        let files = crate::catalog::files(&to).expect("the files");
        let mut names: Vec<_> = files
            .iter()
            .map(|file| {
                file.strip_prefix(&to)
                    .expect("inside")
                    .display()
                    .to_string()
            })
            .collect();
        names.sort();
        names
    };
    model.copy_to(&to, &own).expect("copied");
    assert_eq!(
        there(),
        ["people/fox.bin", "people/fox.gltf", "people/maps/coat.png"]
    );
    // The next save has no picture, and other bytes.
    own.files.pop();
    crate::fs::write(assets.join("fox.bin"), "longer than before").expect("write");
    model.copy_to(&to, &own).expect("copied");
    assert_eq!(there(), ["people/fox.bin", "people/fox.gltf"]);
    let bytes = crate::fs::read_to_string(to.join("people/fox.bin")).expect("read");
    assert_eq!(bytes, "longer than before");
}

#[test]
fn a_window_has_the_model_over_the_middle_and_one_line_for_a_name() {
    let mut own = somebody(1);
    (own.low, own.high) = ([2.6, 0.0, -2.2], [3.4, 1.8, -1.8]);
    own.clips[0].name = "Idle\npanel 0 0 0".into();
    let told = panels::stage("one", &own).expect("words");
    // Its middle is at (3, -2), and at (-3, 2) once it is turned to its front.
    let stand = told
        .lines()
        .find_map(|line| line.strip_prefix("stand 180 "));
    let at = stand.expect("where it stands").split(' ');
    let at: Vec<f32> = at.map(|axis| axis.parse().expect("a number")).collect();
    assert!((at[0] - 3.0).abs() < 1e-3 && at[1] == 0.0 && (at[2] + 2.0).abs() < 1e-3);
    assert!(told.contains("\nclip 1 Idle\\npanel 0 0 0\n"), "{told}");
}

#[test]
fn a_page_is_told_with_any_words() {
    let folder = thrum_test_support::Scratch::new("view-told");
    kept::tell(folder.path(), "note \"#quoted\"# \"###", true).expect("told");
    let code = crate::fs::read_to_string(folder.join("src/told.rs")).expect("read");
    assert!(
        code.contains("r####\"note \"#quoted\"# \"###\"####;"),
        "{code}"
    );
}
