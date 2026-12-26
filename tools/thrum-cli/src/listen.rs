//! `thrum listen`: what a player would hear, as a file, in words and in a picture.

use std::{
    fs::File,
    path::{Path, PathBuf},
    process::ExitCode,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{RgbImage, codecs::png::PngEncoder};
use serde_json::{Value, json};
use thrum_hearing::{RATE, Report, recording, wav};

use crate::{
    Result,
    args::{self, GameCommand},
    command_table::{CliContext, CliEntry, FORMAT, Flag},
    fs,
    refusal::Refusal,
    review,
};

mod picture;

/// The end of a picture's name, so that it never takes the place of a file somebody made.
const PICTURE: &str = "listen.png";

/// The seconds that are played when nobody says how many.
const PLAYED: u32 = 10;

pub(crate) fn command() -> (&'static str, CliEntry) {
    let entry = CliEntry::new(
        "Hear the game without a loudspeaker, faster than it lasts: how loud it is, what clips, what was heard, what hid it and what was not, with the sound as a file and as a picture. Given a recording, it tells of that.",
        const {
            &[
                Flag::taking("--for", "<seconds>", "Play so long, up to 60 (default 10)"),
                Flag::taking(
                    "--plan",
                    "<file.json>",
                    "What a player presses meanwhile, as `thrum shot --plan` takes it",
                ),
                Flag::taking("--replay", "<file>", "Play all of a recording"),
                Flag::taking("--take", "<take>", "Play all of a take, by its ID or label"),
                Flag::taking(
                    "--scene",
                    "<name>",
                    "Start in this scene, such as Room or 'Room(number: 3)'",
                ),
                Flag::taking(
                    "--out",
                    "<file.wav>",
                    "Where the sound goes, with the picture beside it as <file>.listen.png (default target/listen/heard.wav)",
                ),
                Flag::taking(
                    "--only",
                    "<sound>",
                    "Hear this sound by itself, as loud as it is in the game, such as sounds/step",
                ),
                Flag::new("--all", "Tell of every play and every sound"),
                FORMAT,
            ]
        },
        &[
            "thrum listen [--for <seconds>|--plan <file.json>|--replay <file>|--take <take>] [--scene <name>] [--only <sound>] [--out <file.wav>] [--all]",
            "thrum listen <file.wav|file.ogg> [--all]",
        ],
        run,
    );
    (
        "listen",
        entry.with_validator(|words| asked(words).map(drop)),
    )
}

/// What the command line asks for.
#[derive(Default)]
struct Asked {
    /// A recording to tell of, in place of the game.
    file: Option<String>,
    length: Option<u32>,
    plan: Option<String>,
    replay: Option<String>,
    take: Option<String>,
    scene: Option<String>,
    out: Option<String>,
    only: Option<String>,
    all: bool,
}

fn asked(words: &[String]) -> std::result::Result<Asked, String> {
    let mut asked = Asked::default();
    let mut words = args::take_format(words.to_vec())?.into_iter();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or_else(|| format!("{word} needs a value"));
        match &*word {
            "--all" => asked.all = true,
            "--for" => {
                let value = value()?;
                let seconds = value.parse().ok().filter(|own| (1..=60).contains(own));
                let why = || format!("--for takes 1 to 60 seconds, not {value}");
                asked.length = Some(seconds.ok_or_else(why)?);
            }
            "--plan" => asked.plan = Some(value()?),
            "--replay" => asked.replay = Some(value()?),
            "--take" => asked.take = Some(value()?),
            "--scene" => asked.scene = Some(value()?),
            "--out" => asked.out = Some(value()?),
            "--only" => asked.only = Some(value()?),
            flag if flag.starts_with('-') => return Err(format!("unexpected argument {flag}")),
            _ if asked.file.is_some() => return Err(format!("unexpected argument {word}")),
            _ => asked.file = Some(word),
        }
    }
    let ways = [
        asked.length.is_some(),
        asked.plan.is_some(),
        asked.replay.is_some(),
        asked.take.is_some(),
    ];
    if ways.into_iter().filter(|given| *given).count() > 1 {
        return Err("choose one of --for, --plan, --replay and --take".into());
    }
    let plays = ways.contains(&true)
        || [&asked.scene, &asked.out, &asked.only]
            .iter()
            .any(|own| own.is_some());
    if asked.file.is_some() && plays {
        return Err("a recording is told of as it is. Leave out its name to play the game, whose sound --out names".into());
    }
    Ok(asked)
}

fn run(context: &mut CliContext<'_>, words: &[String]) -> ExitCode {
    let asked = match asked(words) {
        Ok(asked) => asked,
        Err(why) => return context.misread(&why),
    };
    let told = match &asked.file {
        Some(file) => {
            let file = context.directory.join(file);
            let picture = of_its_own(context.directory, &file);
            fs::read(&file)
                .map_err(|why| Refusal::new("io-error", why.to_string()).into())
                .and_then(|bytes| tell(&file, &bytes, asked.all, Some(&picture)))
        }
        None => play(context, &asked),
    };
    match told {
        Ok(told) => {
            let mut document = told.document;
            document["success"] = true.into();
            context.answer(&document, &told.text)
        }
        Err(error) => context.refuse(error.as_ref()),
    }
}

/// Play the game without drawing it, and tell what was heard.
fn play(context: &CliContext<'_>, asked: &Asked) -> Result<Told> {
    let own = Own::take(context.directory, "heard")?;
    let out = asked
        .out
        .as_ref()
        .map_or_else(|| own.file("wav"), |out| context.directory.join(out));
    if out
        .extension()
        .is_none_or(|ends| !ends.eq_ignore_ascii_case("wav"))
    {
        return Err(Refusal::new(
            "invalid-command",
            format!(
                "the sound goes in a .wav file, and {} is none",
                out.display()
            ),
        )
        .into());
    }
    // What was there stays until this run has something to put in its place.
    let heard = own.file("part.wav");
    let mut command = GameCommand {
        game_args: vec!["--thrum-listen".to_owned(), heard.display().to_string()],
        ..GameCommand::default()
    };
    let mut give = |flag: &str, value: String| {
        command.game_args.extend([flag.to_owned(), value]);
    };
    if let Some(scene) = &asked.scene {
        give("--thrum-scene", scene.clone());
    }
    if let Some(sound) = &asked.only {
        give("--thrum-listen-only", sound.clone());
    }
    let mut replay = asked
        .replay
        .as_ref()
        .map(|file| context.directory.join(file));
    if let Some(name) = &asked.take {
        let (store, take) = review::named_take(context.directory, name)?;
        let recording = own.file("thrum-rec");
        store.write_replay(&take, &recording)?;
        replay = Some(recording);
    }
    if let Some(replay) = &replay {
        give("--thrum-replay", replay.display().to_string());
    } else if let Some(plan) = &asked.plan {
        let plan = context.directory.join(plan);
        give("--thrum-capture-plan", plan.display().to_string());
    } else {
        let plan = own.file("plan.json");
        let length = asked.length.unwrap_or(PLAYED);
        fs::write(&plan, json!({ "seconds": length }).to_string())?;
        give("--thrum-capture-plan", plan.display().to_string());
    }
    command.replay = replay;
    let played = crate::dispatch(
        context.directory,
        &command,
        None,
        context.environment,
        &mut std::io::sink(),
    )
    .and_then(|()| Ok(fs::read(&heard)?));
    for own in [heard, own.file("thrum-rec"), own.file("plan.json")] {
        let _gone = fs::remove_file(own);
    }
    let bytes = played?;
    if let Some(folder) = out.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&out, &bytes)?;
    let mut told = tell(&out, &bytes, asked.all, Some(&out.with_extension(PICTURE)))?;
    told.text = format!("{}\n{}", out.display(), told.text);
    told.document["file"] = json!(out);
    Ok(told)
}

/// A name in the game's `target/listen` that nobody else has while this lives: `heard`, or `heard-2`
/// while another run is at work, so that no run reads what another one heard.
pub(crate) struct Own {
    path: PathBuf,
    /// Its lock goes with the file.
    _held: File,
}

impl Own {
    pub(crate) fn take(game: &Path, name: &str) -> Result<Self> {
        let folder = game.join("target/listen");
        fs::create_dir_all(&folder)?;
        let mut number = 1;
        loop {
            let name = match number {
                1 => name.to_owned(),
                _ => format!("{name}-{number}"),
            };
            let held = fs::create(folder.join(format!(".{name}.lock")))?;
            match held.try_lock() {
                Ok(()) => {
                    return Ok(Self {
                        path: folder.join(name),
                        _held: held,
                    });
                }
                Err(std::fs::TryLockError::WouldBlock) => number += 1,
                Err(std::fs::TryLockError::Error(why)) => return Err(why.into()),
            }
        }
    }

    pub(crate) fn file(&self, ends: &str) -> PathBuf {
        self.path.with_extension(ends)
    }
}

/// What there is to say of a recording.
pub(crate) struct Told {
    pub(crate) document: Value,
    pub(crate) text: String,
    paper: RgbImage,
}

impl Told {
    /// The answer of `thrum mcp`: the words, and the picture beside them.
    pub(crate) fn answer(&self) -> Result<Value> {
        let mut png = Vec::new();
        self.paper.write_with_encoder(PngEncoder::new(&mut png))?;
        let mut answer = json!({"heard": self.text, "images": [STANDARD.encode(png)]});
        if let Some(file) = self.document.get("file") {
            answer["file"] = file.clone();
        }
        Ok(answer)
    }
}

/// Tell of a sound file: with the names of what was heard when a game wrote it, and as a recording
/// for a game when none did.
pub(crate) fn tell(file: &Path, bytes: &[u8], all: bool, to: Option<&Path>) -> Result<Told> {
    let product = thrum_cook::cook_audio(file, bytes, thrum_cook::AudioKind::Sound)
        .map_err(|error| Refusal::new("invalid-source", error.to_string()))?;
    let frames = frames(&product);
    let told = wav::report(bytes);
    let recorded = told.is_none();
    let report = told.unwrap_or_else(|| Report::plain(frames.clone()));
    let mut text = report.words(all)?;
    if recorded {
        let faults = recording::look(&frames).faults();
        if faults.is_empty() {
            text.push_str("Nothing is wrong with the recording by itself: it is loud enough, does not clip, begins at once and has both sides.\n");
        }
        for fault in faults {
            text.push_str(&fault);
            text.push('\n');
        }
        let faults = recording::join(&frames, &frames).faults();
        if faults.is_empty() {
            text.push_str("As a loop or as music, its end leads to its beginning.\n");
        }
        for fault in faults {
            text.push_str("As a loop or as music, it ");
            text.push_str(&fault);
            text.push('\n');
        }
    }
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let paper = picture::draw(&name, &frames, &report);
    let mut document = json!({"heard": text, "report": report});
    if let Some(to) = to {
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder)?;
        }
        paper
            .save_with_format(to, image::ImageFormat::Png)
            .map_err(|error| format!("cannot write {}: {error}", to.display()))?;
        document["picture"] = json!(to);
        text = format!("{}\n\n{text}", to.display());
    }
    Ok(Told {
        document,
        text: text.trim_end().to_owned(),
        paper,
    })
}

/// The left and right of a cooked sound.
fn frames(product: &[u8]) -> Vec<[f32; 2]> {
    let Ok(sound) = thrum_asset::audio::SoundProduct::open(product) else {
        return Vec::new();
    };
    let sides = usize::from(sound.channels());
    let samples: Vec<f32> = sound
        .samples()
        .map(|sample| f32::from(sample) / 32_768.0)
        .collect();
    let frames = samples.chunks_exact(sides);
    frames.map(|frame| [frame[0], frame[sides - 1]]).collect()
}

/// Where the picture of a recording goes: with a game's other output, or else beside it.
fn of_its_own(directory: &Path, file: &Path) -> PathBuf {
    let picture = file.with_extension(PICTURE);
    let name = picture.file_name().unwrap_or_default();
    if directory.join("Cargo.toml").is_file() {
        directory.join("target/listen").join(name)
    } else {
        picture
    }
}

/// How long a sound is, in words of the page's axis.
fn seconds(frames: &[[f32; 2]]) -> f32 {
    frames.len() as f32 / RATE as f32
}

#[cfg(test)]
mod tests;
