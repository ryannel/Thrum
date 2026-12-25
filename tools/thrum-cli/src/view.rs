//! `thrum view`: one model as a game will show it, in a picture and in words, or in a window that
//! follows its file.

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, SystemTime},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{RgbImage, codecs::png::PngEncoder};
use serde_json::{Value, json};
use thrum_cook::{
    Appraisal,
    inspect::{InspectDetails, inspect_path},
};

use crate::{
    ProcessEnvironment, Result,
    args::{self, Action},
    command_table::{CliContext, CliEntry, CommandTable, FORMAT, Flag},
    fs,
    refusal::Refusal,
    stages,
};

mod kept;
mod panels;
pub(crate) mod sheet;
pub(crate) mod words;

pub(crate) fn command() -> (&'static str, CliEntry) {
    let entry = CliEntry::new(
        "Show one model as a game will show it, in a picture and in words: its size beside somebody, its sides, by day, at dusk and by a lamp, each clip as a row of poses, and what is wrong with it and how to mend it.",
        const {
            &[
                Flag::new(
                    "--window",
                    "Turn it in a window that follows the file, with the time of day and the clip to choose",
                ),
                Flag::new("--web", "The same on a page in Chrome"),
                Flag::new(
                    "--offscreen",
                    "The same without a window, for an agent or the tools page",
                ),
                FORMAT,
            ]
        },
        &[
            "thrum view <model.glb|model.gltf> [<picture.png>] [--message-format text|json]",
            "thrum view <model.glb|model.gltf> --window|--web|--offscreen",
        ],
        run,
    );
    // Texts name the command alone. Run so, it says what it lacks.
    let reads = |words: &[String]| {
        if words.is_empty() {
            Ok(())
        } else {
            asked(words).map(drop)
        }
    };
    ("view", entry.with_validator(reads))
}

/// What the command line asks for.
struct Asked {
    model: String,
    picture: Option<String>,
    /// The target of `thrum run` that shows it.
    window: Option<&'static str>,
}

fn asked(words: &[String]) -> std::result::Result<Asked, String> {
    let (mut files, mut window) = (Vec::new(), None);
    for word in args::take_format(words.to_vec())? {
        let target = match &*word {
            "--window" => "--mac",
            "--web" => "--web",
            "--offscreen" => "--offscreen",
            flag if flag.starts_with('-') => return Err(format!("unexpected argument {flag}")),
            _ => {
                files.push(word);
                continue;
            }
        };
        if window.replace(target).is_some() {
            return Err("choose one of --window, --web and --offscreen".into());
        }
    }
    let mut files = files.into_iter();
    let model = files
        .next()
        .ok_or("name the model, such as thrum view assets/crate.glb")?;
    let picture = files.next();
    if let Some(more) = files.next() {
        return Err(format!("unexpected argument {more}"));
    }
    if window.is_some() && picture.is_some() {
        return Err("a window writes no picture; leave one of them out".into());
    }
    let is_png = |name: &str| {
        let ends = Path::new(name).extension();
        ends.is_some_and(|ends| ends.eq_ignore_ascii_case("png"))
    };
    if let Some(other) = picture.as_deref().filter(|name| !is_png(name)) {
        return Err(format!(
            "the second name is where the picture goes, which ends in .png, and {other} does not; \
             view one model at a time"
        ));
    }
    Ok(Asked {
        model,
        picture,
        window,
    })
}

fn run(context: &mut CliContext<'_>, words: &[String]) -> ExitCode {
    let asked = match asked(words) {
        Ok(asked) => asked,
        Err(why) => return context.misread(&why),
    };
    if context.environment.only_compile && asked.window.is_none() {
        return match kept::program(&here(context)) {
            Ok(_) => ExitCode::SUCCESS,
            Err(error) => context.refuse(error.as_ref()),
        };
    }
    let shown = match &asked.window {
        Some(target) => stage(context, &asked.model, target).map(|()| None),
        None => picture(here(context), &asked.model, asked.picture.as_deref()).map(Some),
    };
    match shown {
        Ok(Some(drawn)) => context.answer(&drawn.document, &drawn.text),
        Ok(None) => ExitCode::SUCCESS,
        Err(error) => context.refuse(error.as_ref()),
    }
}

/// What the cooker says of the model at `path`.
fn appraise(path: &Path) -> Result<Appraisal> {
    let report = inspect_path(path).map_err(|error| crate::inspect::refusal(&error))?;
    match report.details {
        InspectDetails::Mesh(mesh) => Ok(mesh.model),
        _ => Err(Refusal::new(
            "unsupported-format",
            format!(
                "{} is no model. View a .glb or a .gltf; thrum inspect reports on the other kinds",
                path.display()
            ),
        )
        .into()),
    }
}

/// How far a model reaches at most, in metres. Farther off the numbers of a picture run out.
const FARTHEST: f32 = 1e8;

/// Refuse a model that no picture can hold, which its words tell about all the same.
fn can_be_drawn(own: &Appraisal) -> Result<()> {
    let ends = own.low.iter().chain(&own.high);
    let far = ends.map(|end| end.abs()).fold(0.0, f32::max);
    if far <= FARTHEST {
        return Ok(());
    }
    Err(Refusal::new(
        "invalid-source",
        format!(
            "{} reaches {far:.0e} metres from its origin, too far to draw. Export it in metres, near \
             the world's origin; `thrum inspect` says what else it holds",
            own.path.display()
        ),
    )
    .into())
}

fn here<'a>(context: &CliContext<'a>) -> Here<'a> {
    Here {
        directory: context.directory,
        environment: context.environment,
        json: context.json,
    }
}

/// Where a command runs, and with what.
#[derive(Clone, Copy)]
pub(crate) struct Here<'a> {
    pub(crate) directory: &'a Path,
    pub(crate) environment: &'a ProcessEnvironment,
    pub(crate) json: bool,
}

/// A sheet that was drawn, with what was found.
struct Drawn {
    document: Value,
    text: String,
    paper: RgbImage,
    parts: Vec<[u32; 2]>,
}

/// Draw the sheet of a model, and say what was found.
fn picture(here: Here<'_>, file: &str, to: Option<&str>) -> Result<Drawn> {
    let path = here.directory.join(file);
    let own = stages::time("appraise_ms", || appraise(&path))?;
    can_be_drawn(&own)?;
    let model = kept::Model::new(&own);
    let name = model.name();
    let to = to.map_or_else(
        || of_its_own(here.directory, &name),
        |to| here.directory.join(to),
    );
    let own_files = model.files(&own);
    if let Some(read) = own_files.iter().find(|file| kept::is_same_file(&to, file)) {
        return Err(Refusal::new(
            "invalid-command",
            format!(
                "{} is a file that {file} is read from. Name another for the picture",
                read.display()
            ),
        )
        .into());
    }
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let sheet = panels::sheet(&name, &own, sheet::TOP)?;
    let title = words::title(&file_name, &own);
    let paper = model.film(&here, &own, &sheet.subject, sheet.panels.len(), |film| {
        stages::time("compose_ms", || sheet::put_together(&sheet, &title, film))
    })?;
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    paper
        .save_with_format(&to, image::ImageFormat::Png)
        .map_err(|error| format!("cannot write {}: {error}", to.display()))?;
    let text = words::report(&file_name, &own)?;
    let mut document: Value = serde_json::from_str(&serde_json::to_string(&own)?)?;
    document["success"] = true.into();
    document["model"] = name.into();
    document["picture"] = json!(to);
    document["width"] = paper.width().into();
    document["height"] = paper.height().into();
    document["stages"] = stages::taken();
    Ok(Drawn {
        document,
        text: format!("{}\n\n{text}", to.display()),
        parts: sheet::parts(&sheet),
        paper,
    })
}

/// The same for `thrum mcp`: what was found, with the picture in parts that an agent sees whole.
pub(crate) fn document(here: Here<'_>, file: &str) -> Result<Value> {
    let mut drawn = picture(here, file, None)?;
    let paper = &drawn.paper;
    let mut images = Vec::new();
    for [top, high] in drawn.parts {
        let part = image::imageops::crop_imm(paper, 0, top, paper.width(), high).to_image();
        let mut png = Vec::new();
        part.write_with_encoder(PngEncoder::new(&mut png))?;
        images.push(Value::from(STANDARD.encode(png)));
    }
    drawn.document["images"] = images.into();
    Ok(drawn.document)
}

/// Where a picture goes that nobody named: with a game's other output, or else here.
fn of_its_own(directory: &Path, name: &str) -> PathBuf {
    let name = name.replace('/', "-") + ".view.png";
    if directory.join("Cargo.toml").is_file() {
        directory.join("target/view").join(name)
    } else {
        directory.join(name)
    }
}

/// How often the model's files are looked at while a window shows it.
const LOOKS: Duration = Duration::from_millis(150);

/// Show the model in a window until that is closed, and follow its file.
fn stage(context: &mut CliContext<'_>, file: &str, target: &str) -> Result<()> {
    let path = context.directory.join(file);
    let own = appraise(&path)?;
    can_be_drawn(&own)?;
    let model = kept::Model::new(&own);
    let name = model.name();
    let (folder, _held) = model.stage(&here(context), &own, &panels::stage(&name, &own)?)?;
    let run = ["run", target].map(str::to_owned);
    let Action::Game(command) = args::parse(&CommandTable::default_table()?, run, false)? else {
        return Err("thrum run cannot show it".into());
    };
    let closed = AtomicBool::new(false);
    thread::scope(|scope| {
        let (folder, closed) = (&folder, &closed);
        scope.spawn(move || follow(model, own, (folder, target == "--web"), closed));
        let played = crate::dispatch(folder, &command, None, context.environment, context.stdout);
        closed.store(true, Ordering::Relaxed);
        played
    })
}

/// When each file was written last.
fn stamps(files: &[PathBuf]) -> Vec<Option<(SystemTime, u64)>> {
    let stamp = |file: &PathBuf| {
        let meta = fs::metadata(file).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    };
    files.iter().map(stamp).collect()
}

/// Bring every save of the model's files into the viewer's folder, whose window takes it from there.
fn follow(
    mut model: kept::Model,
    mut own: Appraisal,
    (folder, page): (&Path, bool),
    closed: &AtomicBool,
) {
    let mut shown = stamps(&model.files(&own));
    let mut seen = shown.clone();
    let mut told = String::new();
    while !closed.load(Ordering::Relaxed) {
        thread::sleep(LOOKS);
        let now = stamps(&model.files(&own));
        // A file that is still being written changes from one look to the next.
        let settled = now == seen;
        seen = now;
        if !settled || seen == shown {
            continue;
        }
        shown.clone_from(&seen);
        let brought = appraise(&model.path).and_then(|new| {
            can_be_drawn(&new)?;
            let model = kept::Model::new(&new);
            model.copy_to(&folder.join("assets"), &new)?;
            kept::tell(folder, &panels::stage(&model.name(), &new)?, page)?;
            Ok((model, new))
        });
        match brought {
            Ok(new) => {
                (model, own) = new;
                shown = stamps(&model.files(&own));
                seen.clone_from(&shown);
                told.clear();
            }
            Err(error) => {
                let why = error.to_string();
                if why != told {
                    let mut out = std::io::stderr().lock();
                    let _told = std::io::Write::write_fmt(&mut out, format_args!("{why}\n"));
                    told = why;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
