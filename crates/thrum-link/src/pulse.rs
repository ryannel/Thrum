//! What a running program is at, for whoever has to say it when the program cannot.
//!
//! A rule that never comes back answers no request, and one that fills its stack ends the program. So
//! the program notes what it begins before it begins it, in memory that a file stands for. The tool reads
//! that file, however the program fares.

use std::{
    fmt,
    sync::atomic::{
        AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
    },
    time::Duration,
};

/// The variable that names the file to a check that calls `game` by itself.
pub const VARIABLE: &str = "THRUM_PULSE";
/// The file's name in the folder that the tool gives a program.
pub const FILE: &str = "pulse";

const WORDS: usize = 40;
/// Where the name begins. Its words hold the end of a longer one, which says the most.
const NAME: usize = 3;
const LONGEST: usize = (WORDS - NAME) * 8;

/// Counts what the program began and ended, so that an odd turn is one it is still at.
const TURN: usize = 0;
const TICK: usize = 1;
/// How long the name is, and above that what kind of code it is.
const SHAPE: usize = 2;
const KIND: u64 = 1 << 32;

/// What kind of the game's own code runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// A rule, which makes a tick.
    #[default]
    Rule,
    /// A frame function, which draws a picture and makes no tick.
    Frame,
    /// The function `game`, which makes the game before there is a tick.
    Game,
}

/// The name of the function that makes the game.
pub const GAME: &str = "game()";

impl Kind {
    /// What stands before its name, and between that and its tick.
    const fn words(self) -> [&'static str; 2] {
        match self {
            Self::Rule => ["rule ", " at tick "],
            Self::Frame => ["frame function ", " after tick "],
            Self::Game => ["the game's own `", "`"],
        }
    }

    const fn of(shape: u64) -> Self {
        match shape / KIND {
            0 => Self::Rule,
            1 => Self::Frame,
            _ => Self::Game,
        }
    }
}

/// What one thread of a program is at.
pub struct Pulse([AtomicU64; WORDS]);

/// One thing a program is at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Busy {
    /// Counts the things begun. The same number means that the program is still at the same one.
    pub turn: u64,
    /// The rule or the frame function.
    pub name: String,
    /// The tick a rule makes, or the last one before a picture.
    pub tick: u64,
    /// What it is.
    pub kind: Kind,
}

impl Default for Pulse {
    fn default() -> Self {
        Self([const { AtomicU64::new(0) }; WORDS])
    }
}

impl Pulse {
    /// Keep it in this file, for as long as the program runs.
    ///
    /// # Errors
    /// The file could not be made.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn in_file(file: &std::path::Path) -> std::io::Result<&'static Self> {
        let open = std::fs::File::options()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(file)?;
        open.set_len(size_of::<Self>() as u64)?;
        Self::map(&open)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[expect(
        unsafe_code,
        reason = "only memory that a file stands for outlives a program that dies in a rule"
    )]
    fn map(file: &std::fs::File) -> std::io::Result<&'static Self> {
        // SAFETY: The program changes the file through this mapping alone, and the tool only reads it.
        let map = Box::leak(Box::new(unsafe { memmap2::MmapMut::map_mut(file) }?));
        #[expect(clippy::cast_ptr_alignment, reason = "a mapping starts on a page")]
        let pulse = map.as_ptr().cast::<Self>();
        // SAFETY: It starts on a page and holds the size that was set. Every pattern of bits is a
        // number, and it is leaked, so it stays for as long as the program does.
        Ok(unsafe { &*pulse })
    }

    /// Note what begins now.
    pub fn begin(&self, name: &str, tick: u64, kind: Kind) {
        let words = &self.0;
        let name = &name.as_bytes()[name.len().saturating_sub(LONGEST)..];
        for (word, part) in words[NAME..].iter().zip(name.chunks(8)) {
            let mut bytes = [0; 8];
            bytes[..part.len()].copy_from_slice(part);
            word.store(u64::from_le_bytes(bytes), Relaxed);
        }
        words[TICK].store(tick, Relaxed);
        words[SHAPE].store(name.len() as u64 | (kind as u64 * KIND), Relaxed);
        words[TURN].store(words[TURN].load(Relaxed) | 1, Release);
    }

    /// It came back.
    pub fn end(&self) {
        let turn = self.0[TURN].load(Relaxed);
        self.0[TURN].store((turn | 1) + 1, Release);
    }

    /// Name what the program is at while it ends itself, without a new allocation.
    pub fn last_words(&self, write: &mut dyn FnMut(&[u8])) {
        let word = |at: usize| self.0[at].load(Acquire);
        if word(TURN).is_multiple_of(2) {
            return;
        }
        let kind = Kind::of(word(SHAPE));
        let [before, after] = kind.words();
        write(b"T0307: ");
        write(before.as_bytes());
        let mut left = usize::try_from(word(SHAPE) % KIND).unwrap_or(0);
        for name in &self.0[NAME..] {
            let bytes = name.load(Acquire).to_le_bytes();
            write(&bytes[..left.min(8)]);
            left = left.saturating_sub(8);
        }
        write(after.as_bytes());
        let (mut digits, mut at, mut tick) = ([0; 20], 20, word(TICK));
        loop {
            at -= 1;
            digits[at] = b'0' + (tick % 10) as u8;
            tick /= 10;
            if tick == 0 {
                break;
            }
        }
        if kind != Kind::Game {
            write(&digits[at..]);
        }
        write(b": ended the program. If its stack overflowed: ");
        write(DEEP.as_bytes());
        write(b"\n");
    }

    /// What a file of it holds.
    pub fn bytes(&self) -> Vec<u8> {
        let words = self.0.iter().map(|word| word.load(Acquire));
        words.flat_map(u64::to_ne_bytes).collect()
    }

    /// What it is at, if it is at anything.
    pub fn busy(&self) -> Option<Busy> {
        let words: Vec<u64> = self.0.iter().map(|word| word.load(Acquire)).collect();
        Busy::of(&words)
    }
}

/// The code of a rule that does not come back.
pub const HANGS: &str = "T0318";
/// What to do about it.
pub const LOOP: &str = "Look in it for a loop whose end never comes, or for very much work. A loop with a limit, `for _ in 0..1000`, always ends.";
/// What to do about a stack that is full.
pub const DEEP: &str = "Look in it for a function that calls itself and never stops, or for an array so large that it belongs in a `Vec`.";

impl fmt::Display for Busy {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [before, after] = self.kind.words();
        write!(out, "{before}{}{after}", self.name)?;
        if self.kind == Kind::Game {
            return Ok(());
        }
        self.tick.fmt(out)
    }
}

impl Busy {
    /// What to say when it has not come back for this long.
    #[must_use]
    pub fn hangs(&self, taking: Duration) -> String {
        let taking = taking.as_secs_f64();
        format!("{HANGS}: {self}: has not come back for {taking:.1} s. {LOOP}")
    }

    /// What to say when it filled its stack, which ended the program.
    #[must_use]
    pub fn overflows(&self) -> String {
        format!("T0307: {self}: overflowed its stack. {DEEP}")
    }

    /// The same as the engine writes about an error in a rule, for tools.
    #[must_use]
    pub fn fault(&self) -> serde_json::Value {
        match self.kind {
            Kind::Rule => serde_json::json!({"rule": self.name, "tick": self.tick}),
            Kind::Frame => serde_json::json!({"frame_function": self.name, "tick": self.tick}),
            Kind::Game => serde_json::json!({"function": self.name}),
        }
    }

    /// What [`Busy::fault`] wrote.
    #[must_use]
    pub fn told(fault: &serde_json::Value) -> Option<Self> {
        let kinds = [
            ("rule", Kind::Rule),
            ("frame_function", Kind::Frame),
            ("function", Kind::Game),
        ];
        let (name, kind) = kinds
            .into_iter()
            .find_map(|(field, kind)| Some((fault[field].as_str()?.to_owned(), kind)))?;
        Some(Self {
            turn: 0,
            name,
            tick: fault["tick"].as_u64().unwrap_or(0),
            kind,
        })
    }

    /// What the program that kept this file is at, or was when it ended.
    pub fn read(file: &[u8]) -> Option<Self> {
        let (words, _) = file.as_chunks::<8>();
        let words: Vec<u64> = words.iter().map(|word| u64::from_ne_bytes(*word)).collect();
        Self::of(&words)
    }

    fn of(words: &[u64]) -> Option<Self> {
        let &[turn, tick, shape, ref name @ ..] = words else {
            return None;
        };
        if turn % 2 == 0 {
            return None;
        }
        let name: Vec<u8> = name.iter().flat_map(|word| word.to_le_bytes()).collect();
        let length = usize::try_from(shape % KIND).ok()?;
        Some(Self {
            turn,
            name: String::from_utf8_lossy(name.get(..length)?).into_owned(),
            tick,
            kind: Kind::of(shape),
        })
    }
}
