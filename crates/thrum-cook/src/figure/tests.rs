//! What is found in a model by its clips' names and its skeleton's shape.

use std::path::Path;

use glam::{Quat, Vec3};
use thrum_asset::animation::LoopRole;
use thrum_test_support::Scratch;

use super::{Use, chosen, names::used_for, stances};
use crate::demo::{Keys, ModelWriter, Node, Part};
use crate::material::Model;
use crate::rig::Gaits;

#[test]
fn a_clip_is_known_by_its_name_however_a_tool_writes_it() {
    let known = [
        ("Idle", Use::Idle),
        ("idle_loop", Use::Idle),
        ("Armature|Walk", Use::Gait(0)),
        ("Walking_A", Use::Gait(0)),
        ("WalkFwd_Loop", Use::Gait(0)),
        ("Jog Fwd Loop", Use::Gait(1)),
        ("Running_A", Use::Gait(2)),
        ("SPRINT", Use::Gait(3)),
        ("Gallop", Use::Gait(6)),
        ("Walk_Back", Use::Back(0)),
        ("Walking_Backwards", Use::Back(0)),
        ("Turn_Left", Use::TurnLeft),
        ("Turn_R", Use::TurnRight),
        ("Jump_Start", Use::Jump),
        ("Jump_Loop", Use::Fall),
        ("Jump_Idle", Use::Fall),
        ("Fall", Use::Fall),
        ("Falling", Use::Fall),
        ("Jump_Land", Use::Land),
        ("Climb_Loop", Use::Climb),
    ];
    for (name, kind) in known {
        assert_eq!(used_for(name).map(|(kind, _)| kind), Some(kind), "{name}");
    }
    for name in [
        "Walk_Formal",
        "Running_Strafe_Left",
        "Jump_Full_Long",
        "Crouch_Idle",
        "Idle_Sad",
        "Land_Hard",
        "",
    ] {
        assert_eq!(used_for(name), None, "{name}");
    }
    let names = ["Walk_B", "Wave", "Idle", "Walk_A", "Run"];
    let chosen = |names: &[&str]| chosen(names, None).ok().flatten();
    assert_eq!(
        chosen(&names).expect("an idle and gaits"),
        [(2, Use::Idle), (3, Use::Gait(0)), (4, Use::Gait(2))]
    );
    // A clip that is called for falling comes before one of a jump.
    let air = ["Idle", "Walk", "Jump_Idle", "Fall", "Jump_Start"];
    let air = chosen(&air).expect("an idle and a gait");
    assert_eq!(air[2..], [(4, Use::Jump), (3, Use::Fall)]);
    assert_eq!(chosen(&["Idle", "Wave"]), None);
    assert_eq!(chosen(&["Walk", "Run"]), None);
}

/// Two legs of straight bones under hips. The walk swings them from the hip, and bends the knee
/// of the one in the air. The model's front
/// is `front`, its feet are called `foot`, and `travel` of its walk's stride is in the hips. The rig
/// has `unit` of its own lengths to a metre, under an armature that brings them back.
fn walker(front: Vec3, foot: &str, travel: f32, unit: f32) -> ModelWriter {
    const TOP: f32 = 0.9;
    let mut model = ModelWriter::default();
    let armature = model.node(Node {
        scale: [1.0 / unit; 3],
        ..Node::new("armature", None, [0.0; 3])
    });
    let hips = model.node(Node::new("hips", Some(armature), [0.0, TOP * unit, 0.0]));
    let trunk = Vec3::new(0.2, 0.3, 0.1) * unit;
    model.part(Part::cuboid([0.0, 0.3 * unit, 0.0], trunk.to_array()), None);
    let side = Vec3::Y.cross(front);
    let mut thighs = Vec::new();
    for (end, sign) in [("l", 1.0), ("r", -1.0)] {
        let at = side * 0.1 * sign * unit;
        let thigh = model.node(Node::new(&format!("a_{end}"), Some(hips), at.to_array()));
        let shin = model.node(Node::new(
            &format!("b_{end}"),
            Some(thigh),
            [0.0, -0.45 * unit, 0.0],
        ));
        let foot = Node::new(
            &format!("{foot}_{end}"),
            Some(shin),
            [0.0, -0.45 * unit, 0.0],
        );
        let foot = model.node(foot);
        let sole = Vec3::new(0.05, 0.02, 0.05) * unit;
        model.part(Part::cuboid([0.0; 3], sole.to_array()), None);
        // A part is a bone once a clip moves it.
        let still = || Keys::Turn(vec![Quat::IDENTITY.to_array(); 2]);
        model.animate("Walk", foot, &[0.0, 1.0], still());
        thighs.push((thigh, shin, sign));
    }
    // On the ground a straight leg goes back evenly, and through the air it comes forward.
    let across = front.cross(Vec3::Y);
    let steps = 24_u8;
    let times: Vec<f32> = (0..=steps).map(|step| f32::from(step) / 24.0).collect();
    let reach = 0.3_f32;
    let angle = |at: f32| {
        let at = at.rem_euclid(1.0);
        let along = if at < 0.5 {
            1.0 - 4.0 * at
        } else {
            4.0 * at - 3.0
        };
        (along * reach / TOP).asin()
    };
    for (thigh, shin, sign) in &thighs {
        let phase = if *sign > 0.0 { 0.0 } else { 0.5 };
        let turns = |scale: f32| {
            let turn = |time: &f32| {
                let turn = Quat::from_axis_angle(across, scale * angle(time + phase));
                turn.to_array()
            };
            Keys::Turn(times.iter().map(turn).collect())
        };
        let bend = |time: &f32| {
            let air = (time + phase).rem_euclid(1.0) * 2.0 - 1.0;
            let bent = (air.max(0.0) * std::f32::consts::PI).sin().max(0.0);
            Quat::from_axis_angle(across, -bent).to_array()
        };
        model.animate(
            "Walk",
            *shin,
            &times,
            Keys::Turn(times.iter().map(bend).collect()),
        );
        model.animate("Walk", *thigh, &times, turns(1.0));
        model.animate("Idle", *thigh, &times, turns(0.0));
    }
    let stride = 4.0 * reach;
    let carried = times.iter().map(|time| {
        let along = front * stride * travel * *time;
        ((Vec3::Y * TOP + along) * unit).to_array()
    });
    model.animate("Walk", hips, &times, Keys::Move(carried.collect()));
    model
}

fn gaits(model: &ModelWriter) -> Option<Gaits> {
    gaits_named(model, "")
}

/// The gaits of `model` from a tool that writes `prefix` before every clip's name.
fn gaits_named(model: &ModelWriter, prefix: &str) -> Option<Gaits> {
    let root = Scratch::new("figure");
    let path = root.join("person.glb");
    model.write_glb(&path).expect("write");
    let bytes = std::fs::read(&path).expect("read");
    let mut model = Model::read(Path::new(""), &path, &bytes).expect("glTF");
    for clip in &mut model.clips {
        clip.name.insert_str(0, prefix);
    }
    crate::rig::gaits(&path, &model).expect("cooks")
}

#[test]
fn legs_stride_and_front_are_found_whatever_the_model_calls_them_and_faces() {
    for (front, foot, travel) in [
        (Vec3::Z, "foot", 0.0),
        (Vec3::NEG_Z, "foot", 0.0),
        (Vec3::X, "c", 0.0),
        // A walk that goes somewhere is played on the spot.
        (Vec3::Z, "c", 1.0),
    ] {
        let found = gaits(&walker(front, foot, travel, 1.0)).expect("an idle and a walk");
        assert_eq!(found.missing, None, "{front} {foot} {travel}");
        let set = &found.set;
        assert_eq!(set.forward, Some(front.to_array()), "{foot} {travel}");
        let legs: Vec<_> = set.legs.iter().map(|leg| leg.name().to_owned()).collect();
        assert_eq!(legs, [format!("{foot}_l"), format!("{foot}_r")]);
        let walk = set.loops.iter().find(|l| l.role() == LoopRole::Travel);
        let walk = walk.expect("a gait");
        assert!((walk.cover - 1.2).abs() < 0.05, "{front}: {}", walk.cover);
        let pace = found.pace("Walk").expect("the gait's pace");
        assert!((pace - 1.2).abs() < 0.05, "{pace}");
        assert_eq!(found.pace("Idle"), None);
    }
}

#[test]
fn a_rig_in_another_unit_has_the_gaits_it_has_in_metres() {
    for travel in [0.0, 1.0] {
        let found = |unit| gaits(&walker(Vec3::Z, "foot", travel, unit)).expect("a figure");
        let metres = found(1.0);
        // In centimetres under an armature of 0.01, as tools export it, and the other way about.
        for unit in [100.0, 0.01] {
            let other = found(unit);
            assert_eq!(other.missing, None, "{travel} {unit}");
            assert_eq!(other.set.contacts, metres.set.contacts, "{travel} {unit}");
            let [here, there] = [&other, &metres].map(|gaits| gaits.pace("Walk").expect("a gait"));
            assert!((here - there).abs() < 1e-3, "{travel} {unit}: {here}");
        }
    }
}

#[test]
fn only_a_chosen_clip_has_a_gait_s_pace() {
    let others = ["Walk_Formal", "Walk_Backflip", "Walkway", "Run_Stop"];
    let mut model = walker(Vec3::Z, "foot", 0.0, 1.0);
    for clip in others {
        let still = Keys::Turn(vec![Quat::IDENTITY.to_array(); 2]);
        model.animate(clip, 1, &[0.0, 1.0], still);
    }
    // The last prefix alone is longer than the name that a set holds.
    for prefix in ["", "Armature|", "CharacterArmature|CharacterArmature|"] {
        let found = gaits_named(&model, prefix).expect("an idle and a walk");
        assert_eq!(found.missing, None, "{prefix}");
        let pace = |clip: &str| found.pace(&format!("{prefix}{clip}"));
        assert!(pace("Walk").is_some_and(|pace| pace > 1.0), "{prefix}");
        for clip in others.into_iter().chain(["Idle"]) {
            assert_eq!(pace(clip), None, "{prefix}{clip}");
        }
    }
}

#[test]
fn a_model_without_legs_says_so_and_still_stands() {
    let mut snake = ModelWriter::default();
    let body = snake.node(Node::new("body", None, [0.0, 0.1, 0.0]));
    snake.part(Part::cuboid([0.0; 3], [0.1, 0.1, 0.5]), None);
    let still = || Keys::Move(vec![[0.0, 0.1, 0.0], [0.0, 0.2, 0.0]]);
    snake.animate("Idle", body, &[0.0, 1.0], still());
    snake.animate("Walk", body, &[0.0, 1.0], still());
    let found = gaits(&snake).expect("named like a figure");
    assert!(
        found
            .missing
            .expect("a reason")
            .starts_with("no legs were found")
    );
    assert!(found.set.legs.is_empty());
}

/// The third-person template's hero, which `person.py` writes.
#[test]
fn the_template_s_person_walks_and_runs_with_her_feet_still_on_the_ground() {
    let assets = "../../tools/thrum-cli/templates/3d/assets/person.glb";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(assets);
    let bytes = std::fs::read(&path).expect("person.glb");
    let model = Model::read(Path::new(""), &path, &bytes).expect("glTF");
    let found = crate::rig::gaits(&path, &model)
        .expect("cooks")
        .expect("gaits");
    assert_eq!(found.missing, None);
    assert_eq!(found.set.forward, Some([0.0, 0.0, 1.0]));
    let near = |name, pace: f32| {
        let found = found.pace(name).expect(name);
        assert!(
            (found - pace).abs() < 0.03 * pace,
            "{name}: {found}, not {pace}"
        );
    };
    near("Walk", 1.45 / 1.02);
    near("Run", 5.0);
    for (index, record) in found.set.loops.iter().enumerate() {
        for contact in &found.set.contacts[2 * index..][..2] {
            let least = match record.name() {
                "Idle" => 1.0,
                "Walk" => 0.24,
                _ => 0.1,
            };
            assert!(contact.duty() >= least, "{}: {contact:?}", record.name());
        }
    }
}

/// A person that keeps its motion in other files, with those files beside it, from
/// `tests/fixtures/people`.
fn borrower(figure: &str) -> (Scratch, std::path::PathBuf) {
    let root = Scratch::new("borrower");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/people/brawler");
    for name in [
        "Brawler.glb",
        "Rig_Medium_General.glb",
        "Rig_Medium_MovementBasic.glb",
    ] {
        std::fs::copy(from.join(name), root.join(name)).expect(name);
    }
    std::fs::write(root.join("Brawler.figure.ron"), figure).expect("write");
    let model = root.join("Brawler.glb");
    (root, model)
}

const MOTION: &str = r#"motion: ["Rig_Medium_General.glb", "Rig_Medium_MovementBasic.glb"]"#;

#[test]
fn a_model_without_a_clip_walks_by_those_of_other_files() {
    let report = |figure: &str| {
        let (root, model) = borrower(figure);
        crate::sdk_figure(root.as_ref(), &model)
    };
    let uses = |figure: &str| -> Vec<(String, String)> {
        let clips = report(figure).expect("cooks").clips;
        clips
            .into_iter()
            .map(|clip| (clip.used_as, clip.name))
            .collect()
    };
    let used = |uses: &[(String, String)], kind: &str| -> Vec<String> {
        let same = uses.iter().filter(|(used, _)| used == kind);
        same.map(|(_, name)| name.clone()).collect()
    };
    let found = uses(&format!("Figure({MOTION})"));
    assert_eq!(used(&found, "idle"), ["Idle_A"]);
    assert_eq!(used(&found, "gait"), ["Walking_A", "Running_A"]);
    assert_eq!(used(&found, "back"), ["Walking_Backwards"]);
    assert_eq!(
        used(&found, "own clip"),
        [""; 0],
        "it ships only what it walks by"
    );
    // What the file says comes before what the names say.
    let found = uses(&format!(
        r#"Figure({MOTION}, gaits: ["Running_A"], clips: ["Interact"])"#
    ));
    assert_eq!(used(&found, "gait"), ["Running_A"]);
    assert_eq!(used(&found, "own clip"), ["Interact"]);
}

#[test]
fn a_figure_s_file_that_cannot_be_followed_is_refused_where_it_says_it() {
    let refused = |figure: &str| {
        let (root, model) = borrower(figure);
        match crate::sdk_figure(root.as_ref(), &model) {
            Err(error) => error.to_string(),
            Ok(_) => panic!("{figure} is taken"),
        }
    };
    for (figure, told) in [
        (
            "Figure(\n  walks: \"Stroll\")",
            ["Brawler.figure.ron:2:", "walks"],
        ),
        (
            &format!("Figure({MOTION},\n  idle: \"Breathing\")"),
            ["Brawler.figure.ron:2:9:", "Breathing"],
        ),
        (
            "Figure(motion: [\"nowhere.glb\"])",
            ["Brawler.figure.ron:1:17:", "nowhere.glb"],
        ),
        (
            "Figure(motion: [\"Brawler.glb\"])",
            ["Brawler.figure.ron:1:17:", "this model itself"],
        ),
    ] {
        let error = refused(figure);
        assert!(error.contains("T0625"), "{error}");
        assert!(told.iter().all(|told| error.contains(told)), "{error}");
    }
}

/// A pack's file of motion, before any character is told to move by it.
#[test]
fn a_file_with_motion_alone_says_where_to_name_it() {
    let (root, _) = borrower("Figure()");
    let (told, whole) = crate::sdk_catalog(root.as_ref()).expect("a catalog");
    assert!(!whole && told.contains("Rig_Medium_General.glb"), "{told}");
    assert!(told.contains("under `motion`"), "{told}");
    // One that names itself stays a model, to be told so.
    let (root, _) = borrower("Figure(motion: [\"Brawler.glb\"])");
    for name in ["Rig_Medium_General.glb", "Rig_Medium_MovementBasic.glb"] {
        std::fs::remove_file(root.join(name)).expect(name);
    }
    let (told, whole) = crate::sdk_catalog(root.as_ref()).expect("a catalog");
    assert!(!whole && told.contains("T0625"), "{told}");
}

/// The two skeletons share some bones' names, and rest in poses that a turn does not carry over.
#[test]
fn motion_for_another_skeleton_is_refused_with_the_bones_that_differ() {
    let (root, model) = borrower(r#"Figure(motion: ["other.glb"])"#);
    let person = "../../tools/thrum-cli/templates/3d/assets/person.glb";
    let person = Path::new(env!("CARGO_MANIFEST_DIR")).join(person);
    std::fs::copy(person, root.join("other.glb")).expect("a person");
    let Err(error) = crate::sdk_figure(root.as_ref(), &model) else {
        panic!("motion for another skeleton is taken");
    };
    let error = error.to_string();
    assert!(
        error.contains("T0625") && error.contains("other.glb"),
        "{error}"
    );
    assert!(
        error.contains("its bone") || error.contains("it has no bone"),
        "{error}"
    );
}

/// The people that are cooked as they are written: the template's, whose bones all rest unturned, and
/// two with the bones, the names and the poses at rest of common packs.
fn people() -> Vec<(&'static str, Gaits)> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    [
        "tools/thrum-cli/templates/3d/assets/person.glb",
        "tests/fixtures/people/mannequin.glb",
        "tests/fixtures/people/brawler/Brawler.glb",
    ]
    .into_iter()
    .map(|file| {
        let path = repository.join(file);
        let bytes = std::fs::read(&path).expect(file);
        let root = path.parent().expect("a folder");
        let own = path.file_name().expect("a name");
        let model = Model::read(root, Path::new(own), &bytes).expect(file);
        let gaits = crate::rig::gaits(&path, &model).expect(file).expect(file);
        (file, gaits)
    })
    .collect()
}

/// Up, ahead and to the right of whoever faces `-z`.
#[test]
fn a_body_has_its_hands_its_head_and_its_limbs_whatever_its_bones_are_called() {
    for (who, found) in people() {
        let set = &found.set;
        let socket = |name: &str| {
            let found = set.sockets.iter().find(|socket| socket.name() == name);
            found.unwrap_or_else(|| panic!("{who} has no {name}"))
        };
        let [left, right, head] = ["LEFT_HAND", "RIGHT_HAND", "HEAD"].map(socket);
        assert!(left.stands[0] < -0.1 && right.stands[0] > 0.1, "{who}");
        assert!((left.stands[1] - right.stands[1]).abs() < 0.08, "{who}");
        assert!(head.stands[1] > right.stands[1] + 0.3, "{who}: {head:?}");
        for hand in [left, right] {
            let turn = Quat::from_array(hand.stands_turn);
            let (fingers, thumb) = (turn * Vec3::NEG_Z, turn * Vec3::Y);
            // Both hang down with their thumbs ahead.
            assert!(fingers.y < -0.6, "{who}: {fingers}");
            assert!(thumb.z < -0.5, "{who}: {thumb}");
        }
        // The face looks the way the body does.
        let turn = Quat::from_array(head.stands_turn);
        assert!((turn * Vec3::NEG_Z).z < -0.99, "{who}");
        assert_eq!(
            set.arms.iter().map(|arm| arm.side).collect::<Vec<_>>(),
            [0, 1]
        );
        assert_eq!(set.limbs.len(), 12, "{who}");
        for (index, limb) in set.limbs.iter().enumerate() {
            let above = &set.limbs[limb.above as usize];
            let from = Vec3::from(limb.from);
            let (a, b) = (Vec3::from(above.from), Vec3::from(above.to));
            let share = ((from - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            let gap = from.distance(a + (b - a) * share);
            // Each starts in or beside the one it hangs from.
            assert!(
                index == 0 || gap < 0.3,
                "{who}: limb {index} is {gap} m off"
            );
            assert!((0.02..0.3).contains(&limb.radius), "{who}: {limb:?}");
        }
        let looks: f32 = set.look.iter().map(|joint| joint.limit).sum();
        assert!((1.1..1.3).contains(&looks), "{who}: {looks}");
    }
}

#[test]
fn a_way_to_stand_and_one_to_go_make_a_stance_by_their_names() {
    let made = |names: &[&str]| stances(names, None);
    let plain = ["Idle", "Walk", "Run"];
    let with = |more: &[&str]| made(&[&plain[..], more].concat());
    assert_eq!(with(&["Crouch_Idle_Loop", "Crouch_Fwd_Loop"]), ["CROUCHED"]);
    assert_eq!(with(&["CrouchingIdle", "Crouched_Walking"]), ["CROUCHED"]);
    assert_eq!(with(&["Idle_Torch", "Walk_Torch"]), ["TORCH"]);
    assert_eq!(
        with(&["Swim_Idle", "Swim_Fwd", "Wounded_Idle", "Wounded_Walk"]),
        ["SWIM", "WOUNDED"]
    );
    // One half of a stance is a clip of its own.
    assert_eq!(
        with(&["Pistol_Idle_Loop", "Walk_Formal", "Turn_Left"]),
        [""; 0]
    );
    let names = [
        "Idle",
        "Walk",
        "Crouch_Idle",
        "Crouch_Walk",
        "Crouch_Back",
        "Wave",
    ];
    let chosen = chosen(&names, None).ok().flatten().expect("a figure");
    let own: Vec<_> = chosen
        .iter()
        .map(|(clip, kind)| (*clip, kind.word()))
        .collect();
    assert_eq!(
        own,
        [
            (0, "idle"),
            (1, "gait"),
            (2, "stance idle"),
            (3, "stance gait"),
            (4, "stance back"),
        ]
    );
}
