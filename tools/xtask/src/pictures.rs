//! `./dev pictures`: draws a small set of pictures on Metal and in Chrome and compares each with its
//! reference in `tests/fixtures/pictures`, as closely as a person could.

use std::{
    collections::BTreeMap,
    error::Error,
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use compare::{Difference, Image, Limits, STEP, side_by_side};
use serde_json::{Value, json};

use crate::{gpu_slot, load, slow_tests::Judged};

mod compare;
#[cfg(test)]
mod tests;

const REFERENCES: &str = "tests/fixtures/pictures";
/// What the last run drew, under `drawn/`, and what of it changed, under `changes/`.
const RUN: &str = "target/pictures";
/// Where a run draws. It becomes [`RUN`] once everything is drawn, so a run that does not get to
/// draw, or is stopped, leaves the last one's pictures to be looked at and accepted.
const DRAWING: &str = "target/pictures-drawing";
const EXTENT: [usize; 2] = [960, 540];

/// What drew a picture. Every picture has a reference from the Mac's own recipe, and the others are
/// held to it, unless one is meant to look different and has a reference of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum By {
    Mac,
    Portable,
    Chrome,
}

impl By {
    fn name(self) -> &'static str {
        match self {
            Self::Mac => "mac",
            Self::Portable => "portable",
            Self::Chrome => "chrome",
        }
    }

    /// How far this one's drawing may be from `reference`'s. Chrome's shaders and texture filter
    /// round in other places than the Mac's own, so its picture is never the same to the step.
    fn limits(self, reference: Self) -> Limits {
        if self == Self::Chrome && reference != Self::Chrome {
            Limits {
                moved: 200.0,
                patch: 3.0,
                average: 0.5,
            }
        } else {
            Limits {
                moved: 100.0,
                patch: 0.75,
                average: 0.25,
            }
        }
    }
}

/// How a program leaves a picture.
enum Left {
    Png,
    /// Raw pixels of this width with red, green and blue at these bytes, and this many bytes from
    /// the end of the file.
    Raw([usize; 2], [usize; 3]),
}

struct Drawing {
    name: String,
    file: PathBuf,
    left: Left,
}

/// One run of a program, and the pictures it leaves.
struct Take {
    name: String,
    by: By,
    command: Command,
    drawings: Vec<Drawing>,
}

/// The proving ground's hours: one, its Sun in hours, and the moments kept of the moving route. The
/// camera walks in, cuts to the other side six ticks before `post-cut` and stops inside an object.
const HOURS: [(&str, f64, &[&str]); 3] = [
    ("day", 12.0, &["approach", "post-cut"]),
    ("low-sun", 17.3, &["mirror-light", "post-cut", "near-plane"]),
    ("night", 0.0, &["approach", "mirror-light"]),
];
const LETTERBOX: &str = "valley-letterbox";

/// The SDK's standard look: the program, its scene and the picture.
const GAMES: [(&str, Option<&str>, &str); 7] = [
    ("picture-lamplight", Some("Yard(still: false)"), "yard"),
    ("picture-lamplight", Some("Street(still: false)"), "street"),
    ("picture-lamplight", Some("Room(still: false)"), "room"),
    (
        "picture-lamplight",
        Some("Doorway(still: false)"),
        "doorway",
    ),
    ("picture-gunsmoke", Some("Room(still: false)"), "gunsmoke"),
    ("picture-template-3d", None, "template-3d"),
    (
        "picture-template-first-person",
        None,
        "template-first-person",
    ),
];
/// The gun fires in the tick that begins at three quarters of a second, and the shot is seen as that tick
/// ends, one picture later than the other shots are taken. Its flash is gone after three.
const FLASH: (&str, u32) = ("gunsmoke", 46);
/// The games of these that have assets, the package whose rules they run, and the folder that holds
/// them.
const ASSETS: [(&str, &str, &str); 2] = [
    ("picture-gunsmoke", "gunsmoke", "examples/gunsmoke/assets"),
    (
        "picture-template-3d",
        "thrum-templates",
        "tools/thrum-cli/templates/3d/assets",
    ),
];
const ANIMALS: &str = "clearing";

/// Every picture's name, in the order of the table.
fn names() -> Vec<String> {
    let valley = HOURS
        .iter()
        .flat_map(|(hour, _, moments)| moments.iter().map(move |moment| valley_name(hour, moment)));
    valley
        .chain([LETTERBOX.to_owned()])
        .chain(GAMES.iter().map(|(_, _, name)| (*name).to_owned()))
        .chain([ANIMALS.to_owned()])
        .collect()
}

fn valley_name(hour: &str, moment: &str) -> String {
    format!("valley-{hour}-{moment}")
}

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    names: Vec<String>,
    accept: bool,
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked::default();
    let known = names();
    for arg in args {
        if arg == "--accept" {
            asked.accept = true;
        } else if known.contains(arg) {
            asked.names.push(arg.clone());
        } else {
            return Err(format!(
                "no picture is named {arg:?}; there are {}",
                known.join(", ")
            ));
        }
    }
    Ok(asked)
}

/// `./dev pictures [--accept] [<name>...]`.
pub(crate) fn command(root: &Path, args: &[String]) -> Result<u8, Box<dyn Error>> {
    let asked = parse(args)?;
    if asked.accept {
        write!(std::io::stdout().lock(), "{}", accept(root, &asked.names)?)?;
        return Ok(0);
    }
    Ok(run(root, &asked.names)?.code)
}

/// Draws the pictures of these names, or all of them, and compares every one.
pub(crate) fn run(root: &Path, only: &[String]) -> Result<Judged, Box<dyn Error>> {
    if !cfg!(target_os = "macos") {
        return Err("the pictures are drawn on a Mac".into());
    }
    let started = Instant::now();
    let in_chrome = wanted(only).any(|(_, by)| by == By::Chrome);
    // Before the build, which would swap the programs that another run here is drawing with.
    let turn = root.join("target/pictures.lock");
    let _turn = match gpu_slot::take_file(&turn, "pictures' folder", "pictures")? {
        Ok(slot) => slot,
        Err(code) => return Ok(Judged::unjudged(code)),
    };
    let building = Instant::now();
    build(root, in_chrome)?;
    let built = building.elapsed();
    let folder = root.join(DRAWING);
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(folder.join("drawn"))?;
    let stores = cook(root, &folder)?;
    let takes = takes(root, &folder, &stores, only)?;
    let _gpu = match gpu_slot::take_to_draw("gpu", "pictures")? {
        Ok(slot) => slot,
        Err(code) => return Ok(Judged::unjudged(code)),
    };
    let chrome = in_chrome.then(|| gpu_slot::take_to_draw("chrome", "pictures"));
    let _chrome = match chrome.transpose()?.transpose() {
        Ok(slot) => slot,
        Err(code) => return Ok(Judged::unjudged(code)),
    };
    let drawing = Instant::now();
    let failures = draw(&folder, takes);
    let drawn = drawing.elapsed();
    let last = root.join(RUN);
    if last.exists() {
        fs::remove_dir_all(&last)?;
    }
    fs::rename(&folder, &last)?;
    let rows = judge(root, only, &failures)?;
    fs::write(last.join("table.txt"), table(&rows, true))?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "\n{}", table(&rows, false))?;
    writeln!(
        out,
        "built in {:.0} s, drew in {:.0} s, {:.0} s in all, load {:.0}",
        built.as_secs_f64(),
        drawn.as_secs_f64(),
        started.elapsed().as_secs_f64(),
        load::average().unwrap_or_default(),
    )?;
    let mut not_passed: Vec<String> = rows
        .iter()
        .filter(|row| !row.passed())
        .map(|row| row.name.clone())
        .collect();
    not_passed.dedup();
    Ok(Judged {
        code: u8::from(!not_passed.is_empty()),
        not_passed,
    })
}

fn build(root: &Path, for_chrome: bool) -> Result<(), Box<dyn Error>> {
    let mut native = crate::cargo_command();
    native
        .current_dir(root)
        .args(["build", "--quiet", "--release", "--locked", "--offline"]);
    for program in ["v1-game", "thrum-cook", "fauna-clearing"] {
        native.args(["--package", program, "--bin", program]);
    }
    native.args(["--package", "thrum-templates"]);
    for (game, _, _) in GAMES {
        native.args(["--example", game]);
    }
    let mut web = crate::command("sh");
    web.current_dir(root)
        .args(["examples/v1-game/web/build.sh", "--proving"]);
    for mut step in [Some(native), for_chrome.then_some(web)]
        .into_iter()
        .flatten()
    {
        if !step.status()?.success() {
            return Err("the programs that draw did not build".into());
        }
    }
    Ok(())
}

/// The two cooked stores: the proving ground's valley and the animals' clearing.
fn cook(root: &Path, folder: &Path) -> Result<[PathBuf; 2], Box<dyn Error>> {
    let sources = [
        ("valley", "examples/v1-game/assets/showcase"),
        ("clearing", "examples/clearing/assets"),
    ];
    let mut stores = Vec::new();
    for (name, source) in sources {
        let store = folder.join("stores").join(name);
        let cooked = crate::command(root.join("target/release/thrum-cook"))
            .current_dir(root)
            .arg("cook")
            .arg(source)
            .arg(&store)
            .stdout(Stdio::null())
            .status()?;
        if !cooked.success() {
            return Err(format!("{source} did not cook").into());
        }
        stores.push(store);
    }
    Ok(stores.try_into().expect("two stores"))
}

/// A program of the engine on `by`'s recipe, with none of the caller's own settings.
fn program(root: &Path, path: impl AsRef<Path>, by: By) -> Command {
    let mut command = crate::command(root.join(path));
    command.current_dir(root);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("THRUM_") {
            command.env_remove(name);
        }
    }
    command.env(
        "THRUM_RECIPE",
        if by == By::Mac {
            "apple-tile"
        } else {
            "portable"
        },
    );
    command
}

/// Every run that the pictures of these names need, or all of them.
fn takes(
    root: &Path,
    folder: &Path,
    [valley, clearing]: &[PathBuf; 2],
    only: &[String],
) -> Result<Vec<Take>, Box<dyn Error>> {
    let drawn = folder.join("drawn");
    let wanted = |name: &str| only.is_empty() || only.iter().any(|one| one == name);
    let mut takes = Vec::new();
    let mut chrome = crate::command("node");
    chrome
        .current_dir(root)
        .args(["scripts/pictures_chrome.mjs", "target/v1-game-web-proving"])
        .arg(valley);
    let mut in_chrome = Vec::new();
    let moving = fs::read(root.join("examples/v1-game/routes/moving-v1.json"))?;
    let moving: Value = serde_json::from_slice(&moving)?;
    for (hour, sun, moments) in HOURS {
        let kept: Vec<&str> = moments
            .iter()
            .copied()
            .filter(|moment| wanted(&valley_name(hour, moment)))
            .collect();
        let letterbox = hour == "low-sun" && wanted(LETTERBOX);
        if kept.is_empty() && !letterbox {
            continue;
        }
        let mut route = moving.clone();
        route["start"]["solar_hours"] = json!(sun);
        route["render_extent"] = json!(EXTENT);
        if let Some(stops) = route["checkpoints"].as_array_mut() {
            stops.retain(|stop| moments.iter().any(|moment| stop["name"] == *moment));
        }
        let route_file = folder.join(format!("{hour}.json"));
        fs::write(&route_file, serde_json::to_vec_pretty(&route)?)?;
        let drawing = |moment: &str, file: PathBuf, left: Left| Drawing {
            name: valley_name(hour, moment),
            file,
            left,
        };
        for by in [By::Mac, By::Portable] {
            let output = drawn.join(format!("{hour}-{}", by.name()));
            let stops = output.join("checkpoints");
            if !kept.is_empty() {
                takes.push(Take {
                    name: format!("{hour}-{}", by.name()),
                    by,
                    command: proving_ground(root, valley, by, &output, &route_file),
                    drawings: kept
                        .iter()
                        .map(|moment| {
                            let file = stops.join(format!("{moment}.rgba8"));
                            drawing(moment, file, Left::Raw(EXTENT, [0, 1, 2]))
                        })
                        .collect(),
                });
            }
            if letterbox {
                takes.push(letterboxed(root, valley, by, &drawn, &route_file));
            }
        }
        if !kept.is_empty() {
            let output = drawn.join(format!("{hour}-chrome"));
            chrome.arg(format!("{}={}", route_file.display(), output.display()));
            in_chrome
                .extend(kept.iter().map(|moment| {
                    drawing(moment, output.join(format!("{moment}.png")), Left::Png)
                }));
        }
    }
    if !in_chrome.is_empty() {
        takes.push(Take {
            name: "chrome".to_owned(),
            by: By::Chrome,
            command: chrome,
            drawings: in_chrome,
        });
    }
    for (game, scene, name) in GAMES.iter().filter(|(_, _, name)| wanted(name)) {
        let mut path = root.join("target/release/examples").join(game);
        if let Some((_, package, assets)) = ASSETS.iter().find(|(with, _, _)| with == game) {
            path = beside_its_assets(root, folder, &path, package, assets)?;
        }
        for by in [By::Mac, By::Portable] {
            takes.push(game_shot(root, &drawn, &path, *scene, name, by)?);
        }
    }
    if wanted(ANIMALS) {
        takes.push(animals(root, &drawn, clearing)?);
    }
    Ok(takes)
}

/// The proving ground on the moving route, one step of the clock a picture.
fn proving_ground(root: &Path, valley: &Path, by: By, output: &Path, route: &Path) -> Command {
    let mut command = program(root, "target/release/v1-game", by);
    command
        .env("THRUM_CAPTURE_SCENE", output)
        .env("THRUM_CAPTURE_ROUTE", route)
        .env("THRUM_ASSET_STORE", valley)
        .env("THRUM_SCENE", "valley")
        .env("THRUM_ROUTE_OVERLAY", "proof")
        .env("THRUM_STARS", "on");
    command
}

/// The proving ground on a surface of another shape than its picture. A window's surface has one of
/// two formats, and the picture may not tell them apart.
fn letterboxed(root: &Path, valley: &Path, by: By, drawn: &Path, route: &Path) -> Take {
    let name = format!("letterbox-{}", by.name());
    let output = drawn.join(&name);
    let extent = [800, 640];
    let mut command = proving_ground(root, valley, by, &output, route);
    command
        .env("THRUM_CAPTURE_PRESENT_CONTROL", "on")
        .env(
            "THRUM_CAPTURE_SURFACE_FORMAT",
            if by == By::Mac { "bgra8-srgb" } else { "bgra8" },
        )
        .env(
            "THRUM_CAPTURE_SURFACE_EXTENT",
            format!("{}x{}", extent[0], extent[1]),
        );
    Take {
        name,
        by,
        command,
        drawings: vec![Drawing {
            name: LETTERBOX.to_owned(),
            file: output.join("checkpoints/mirror-light.surface-bgra8"),
            left: Left::Raw(extent, [2, 1, 0]),
        }],
    }
}

/// The game at `path` in a folder of its own, with the assets it is drawn with cooked beside it: a game
/// looks for them in `sdk/<its package>` there, where `thrum run` leaves them.
fn beside_its_assets(
    root: &Path,
    folder: &Path,
    path: &Path,
    package: &str,
    assets: &str,
) -> Result<PathBuf, Box<dyn Error>> {
    let name = path.file_name().expect("a program's name");
    let home = folder.join("games").join(name);
    let kept = home.join("sdk").join(package);
    fs::create_dir_all(&kept)?;
    let cooker = root.join("target/release/thrum-cook");
    let listed = crate::command(&cooker)
        .current_dir(root)
        .args(["sdk-catalog", assets])
        .output()?;
    let cooked = crate::command(&cooker)
        .current_dir(root)
        .args(["cook", assets])
        .arg(kept.join("store"))
        .stdout(Stdio::null())
        .status()?;
    if !listed.status.success() || !cooked.success() {
        return Err(format!("{assets} did not cook").into());
    }
    fs::write(kept.join("catalog.json"), listed.stdout)?;
    let program = home.join(name);
    fs::hard_link(path, &program)?;
    Ok(program)
}

/// What `thrum shot` gives for a game: three quarters of a second in, with the camera and people moving.
fn game_shot(
    root: &Path,
    drawn: &Path,
    game: &Path,
    scene: Option<&str>,
    name: &str,
    by: By,
) -> Result<Take, Box<dyn Error>> {
    let take = format!("{name}-{}", by.name());
    let file = drawn.join(format!("{take}.shot.png"));
    let mut command = program(root, game, by);
    command.arg("--thrum-shot").arg(&file).args([
        "--thrum-shot-size".to_owned(),
        format!("{}x{}", EXTENT[0], EXTENT[1]),
    ]);
    if let Some(scene) = scene {
        command.args(["--thrum-scene", scene]);
    }
    if name == FLASH.0 {
        let plan = drawn.join(format!("{take}.plan.json"));
        fs::write(&plan, format!(r#"{{"frames": {}}}"#, FLASH.1))?;
        command.arg("--thrum-capture-plan").arg(plan);
    }
    Ok(Take {
        name: take,
        by,
        command,
        drawings: vec![Drawing {
            name: name.to_owned(),
            file,
            left: Left::Png,
        }],
    })
}

/// Two animals mid-stride: skinned, posed by the ground under them and lit from behind.
fn animals(root: &Path, drawn: &Path, store: &Path) -> Result<Take, Box<dyn Error>> {
    let output = drawn.join(ANIMALS);
    fs::create_dir_all(&output)?;
    let edits: Vec<Value> = (0..24)
        .map(|frame| json!({"clearing.shot": 1, "clearing.sample": 3.0 + f64::from(frame) / 60.0}))
        .collect();
    let plan = json!({"game": "fauna-clearing", "extent": EXTENT, "step": 1, "edits": edits});
    fs::write(output.join("replay.json"), serde_json::to_vec(&plan)?)?;
    let mut command = program(root, "target/release/fauna-clearing", By::Mac);
    command
        .env("THRUM_SCENE_REPLAY", &output)
        .env("THRUM_ASSET_STORE", store);
    Ok(Take {
        name: ANIMALS.to_owned(),
        by: By::Mac,
        command,
        drawings: vec![Drawing {
            name: ANIMALS.to_owned(),
            file: output.join("passage.rgba"),
            left: Left::Raw(EXTENT, [0, 1, 2]),
        }],
    })
}

/// The longest one program may take: many times what it needs beside other work.
const LONGEST: Duration = Duration::from_secs(240);
/// Programs that draw on the Mac at once, beside Chrome.
const AT_ONCE: usize = 3;

/// Why a picture was not drawn, by its name and what should have drawn it.
type Failures = BTreeMap<(String, By), String>;

/// Runs every take and keeps its pictures as `drawn/<picture>.<by>.png`. Gives the pictures that
/// were not drawn.
fn draw(folder: &Path, takes: Vec<Take>) -> Failures {
    let (chrome, mac): (Vec<_>, Vec<_>) = takes.into_iter().partition(|take| take.by == By::Chrome);
    let queue = Mutex::new(mac.into_iter());
    let failures = Mutex::new(BTreeMap::new());
    let run = |take: Take| {
        let by = take.by;
        let undrawn = draw_one(folder, take);
        let mut failures = failures.lock().expect("the failures");
        failures.extend(undrawn.into_iter().map(|(name, why)| ((name, by), why)));
    };
    thread::scope(|scope| {
        for take in chrome {
            scope.spawn(|| run(take));
        }
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().expect("the takes").next();
                    let Some(take) = next else { break };
                    run(take);
                }
            });
        }
    });
    failures.into_inner().expect("the failures")
}

/// Runs one program and keeps what it drew. Gives each picture that it did not leave, and why.
fn draw_one(folder: &Path, mut take: Take) -> Vec<(String, String)> {
    let log = folder.join("drawn").join(format!("{}.log", take.name));
    let ran = wait_for(&mut take.command, &log, LONGEST);
    let mut undrawn = Vec::new();
    for drawing in take.drawings {
        let kept = kept(folder, &drawing.name, take.by);
        let read = drawing.read().and_then(|image| image.write(&kept, false));
        if let Err(error) = read {
            let why = ran.as_ref().err().unwrap_or(&error);
            let why = format!("{why} (see {RUN}/drawn/{}.log)", take.name);
            undrawn.push((drawing.name, why));
        }
    }
    undrawn
}

fn wait_for(command: &mut Command, log: &Path, longest: Duration) -> Result<(), Box<dyn Error>> {
    let file = fs::File::create(log)?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .spawn()?;
    let started = Instant::now();
    let ended = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > longest {
            // Asked first, because the script that drives Chrome has Chromes of its own to stop.
            crate::command("kill")
                .arg(child.id().to_string())
                .status()?;
            let asked = Instant::now();
            while child.try_wait()?.is_none() && asked.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(50));
            }
            child.kill()?;
            child.wait()?;
            return Err(format!("not done after {} s", longest.as_secs()).into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    if ended.success() {
        return Ok(());
    }
    let said = fs::read_to_string(log)?;
    let mut lines = said.lines().filter(|line| !line.trim().is_empty());
    let last = lines.rfind(|line| !line.starts_with("note:"));
    Err(last.unwrap_or("it failed and said nothing").into())
}

impl Drawing {
    fn read(&self) -> Result<Image, Box<dyn Error>> {
        match self.left {
            Left::Png => Image::read(&self.file),
            Left::Raw([width, height], order) => {
                let bytes = fs::read(&self.file)?;
                let start = bytes
                    .len()
                    .checked_sub(width * height * 4)
                    .ok_or("a picture cut short")?;
                Ok(Image::raw(&bytes[start..], width, order))
            }
        }
    }
}

fn kept(folder: &Path, name: &str, by: By) -> PathBuf {
    folder
        .join("drawn")
        .join(format!("{name}.{}.png", by.name()))
}

/// The reference that `by`'s drawing of `name` is held to, and whose picture that is.
fn reference(references: &Path, name: &str, by: By) -> (PathBuf, By) {
    let own = references.join(format!("{name}.{}.png", by.name()));
    if own.exists() {
        (own, by)
    } else {
        (references.join(format!("{name}.png")), By::Mac)
    }
}

#[derive(Debug)]
enum Found {
    Compared(Difference, bool),
    NoReference,
    OtherSize,
    NotDrawn(String),
}

#[derive(Debug)]
struct Row {
    name: String,
    by: By,
    found: Found,
}

impl Row {
    fn passed(&self) -> bool {
        matches!(self.found, Found::Compared(_, true))
    }
}

/// Which programs draw a picture.
fn drawn_by(name: &str) -> &'static [By] {
    if name == ANIMALS {
        &[By::Mac]
    } else if name.starts_with("valley-") && name != LETTERBOX {
        &[By::Mac, By::Portable, By::Chrome]
    } else {
        &[By::Mac, By::Portable]
    }
}

/// Every drawing of the pictures of these names, or of all of them.
fn wanted(only: &[String]) -> impl Iterator<Item = (String, By)> {
    names()
        .into_iter()
        .filter(|name| only.is_empty() || only.contains(name))
        .flat_map(|name| drawn_by(&name).iter().map(move |by| (name.clone(), *by)))
}

/// Compares everything that was drawn, and writes a picture of each change.
fn judge(root: &Path, only: &[String], failures: &Failures) -> Result<Vec<Row>, Box<dyn Error>> {
    let folder = root.join(RUN);
    let references = root.join(REFERENCES);
    let judged: Vec<Result<Row, String>> = thread::scope(|scope| {
        let (folder, references) = (&folder, &references);
        let each: Vec<_> = wanted(only)
            .map(|(name, by)| {
                scope.spawn(move || {
                    let found = judge_one(folder, references, failures, &name, by)
                        .map_err(|error| error.to_string())?;
                    Ok(Row { name, by, found })
                })
            })
            .collect();
        each.into_iter()
            .map(|one| one.join().expect("a comparison"))
            .collect()
    });
    Ok(judged.into_iter().collect::<Result<_, _>>()?)
}

fn judge_one(
    folder: &Path,
    references: &Path,
    failures: &Failures,
    name: &str,
    by: By,
) -> Result<Found, Box<dyn Error>> {
    let drawn = kept(folder, name, by);
    if !drawn.exists() {
        let why = failures.get(&(name.to_owned(), by));
        return Ok(Found::NotDrawn(why.cloned().unwrap_or_default()));
    }
    let new = Image::read(&drawn)?;
    let (path, whose) = reference(references, name, by);
    if !path.exists() {
        return Ok(Found::NoReference);
    }
    let old = Image::read(&path)?;
    let difference = Difference::between(&old, &new);
    let same = difference.is_some_and(|found| found.within(&by.limits(whose)));
    if !same {
        let change = folder
            .join("changes")
            .join(format!("{name}.{}.png", by.name()));
        side_by_side(&old, &new).write(&change, false)?;
    }
    Ok(difference.map_or(Found::OtherSize, |found| Found::Compared(found, same)))
}

/// What changed and by how much and what was not drawn, or every drawing with `all`.
fn table(rows: &[Row], all: bool) -> String {
    let count = |of: fn(&Row) -> bool| rows.iter().filter(|row| of(row)).count();
    let undrawn = count(|row| matches!(row.found, Found::NotDrawn(_)));
    let changed = count(|row| !row.passed()) - undrawn;
    let mut end = Vec::new();
    if undrawn > 0 {
        end.push(format!(
            "{undrawn} of {} drawings were not drawn",
            rows.len()
        ));
    }
    if changed > 0 {
        end.push(format!(
            "{changed} of {} drawings changed\n\
             pixels: any difference. moved: over {STEP} steps of 255, of a million. most: the pixel \
             that moved most.\npatch: the 16 by 16 patch whose colour moved most, and its corner. \
             average: the whole picture.\n\
             the old picture, the new one and the difference, 16 times as strong: {RUN}/changes\n\
             to make them the references, if the change was meant: ./dev pictures --accept [<picture>...]",
            rows.len()
        ));
    }
    let passed = end.is_empty();
    if passed {
        end.push(format!(
            "all {} drawings look like their references; {RUN}/table.txt has the numbers",
            rows.len()
        ));
    }
    let end = end.join("\n");
    if passed && !all {
        return end;
    }
    let mut text = format!(
        "{:<28} {:<9} {:<15} {:>7} {:>7} {:>5} {:>7} {:>8}\n",
        "picture", "drawn by", "result", "pixels", "moved", "most", "patch", "average"
    );
    for row in rows.iter().filter(|row| all || !row.passed()) {
        let _ = write!(text, "{:<28} {:<9} ", row.name, row.by.name());
        let _ = match &row.found {
            Found::Compared(found, _) if found.changed == 0 => writeln!(text, "the same"),
            Found::Compared(found, same) => writeln!(
                text,
                "{:<15} {:>7} {:>7.0} {:>5} {:>7.2} {:>8.3}  {},{}",
                if *same { "looks the same" } else { "CHANGED" },
                found.changed,
                found.moved,
                found.most,
                found.patch,
                found.average,
                found.at[0],
                found.at[1]
            ),
            Found::NoReference => writeln!(text, "NEW"),
            Found::OtherSize => writeln!(text, "CHANGED SIZE"),
            Found::NotDrawn(why) => writeln!(text, "NOT DRAWN  {why}"),
        };
    }
    text + "\n" + &end
}

/// Makes what the last run drew the reference of the named pictures, or of every one that changed,
/// and says what it did. Another program's drawing gets a reference of its own only where it does not
/// look like the Mac's, so without the Mac's it is left alone.
fn accept(root: &Path, only: &[String]) -> Result<String, Box<dyn Error>> {
    let folder = root.join(RUN);
    let references = root.join(REFERENCES);
    let (mut drawn, undrawn): (Vec<_>, Vec<_>) =
        wanted(only).partition(|(name, by)| kept(&folder, name, *by).exists());
    drawn.retain(|(name, _)| !undrawn.contains(&(name.clone(), By::Mac)));
    let mut missing = Vec::new();
    for (name, by) in undrawn {
        if by == By::Mac {
            missing.push(name);
        } else if !missing.contains(&name) {
            missing.push(format!("{name} with {}", by.name()));
        }
    }
    let missing = missing.join(", ");
    if !only.is_empty() && !missing.is_empty() {
        return Err(format!("no last run drew {missing}; run ./dev pictures first").into());
    }
    if drawn.is_empty() {
        return Err("no last run drew anything to accept; run ./dev pictures first".into());
    }
    let mut written = Vec::new();
    for (name, by) in &drawn {
        let new = Image::read(&kept(&folder, name, *by))?;
        let common = references.join(format!("{name}.png"));
        let own = references.join(format!("{name}.{}.png", by.name()));
        let like = |path: &Path, whose: By| -> Result<bool, Box<dyn Error>> {
            Ok(path.exists()
                && Difference::between(&Image::read(path)?, &new)
                    .is_some_and(|found| found.within(&by.limits(whose))))
        };
        if like(&common, By::Mac)? {
            if own.exists() {
                fs::remove_file(&own)?;
                written.push(own);
            }
        } else {
            let path = if *by == By::Mac { common } else { own };
            if !(path.exists() && like(&path, *by)?) {
                new.write(&path, true)?;
                written.push(path);
            }
        }
    }
    let mut said = String::new();
    if written.is_empty() {
        let drawn = drawn.len();
        writeln!(
            said,
            "nothing to accept: the {drawn} drawings of the last run look like their references"
        )?;
    }
    for path in written {
        let what = if path.exists() { "wrote" } else { "removed" };
        writeln!(said, "{what} {}", path.strip_prefix(root)?.display())?;
    }
    if !missing.is_empty() {
        writeln!(
            said,
            "not drawn by the last run, so not accepted: {missing}"
        )?;
    }
    Ok(said)
}
