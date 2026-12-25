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

/// The file's name in the folder that the tool gives a program.
pub const FILE: &str = "pulse";

const WORDS: usize = 40;
/// Where the name begins. Its words hold the end of a longer one, which says the most.
const NAME: usize = 3;
const LONGEST: usize = (WORDS - NAME) * 8;

/// Counts what the program began and ended, so that an odd turn is one it is still at.
const TURN: usize = 0;
const TICK: usize = 1;
/// How long the name is, and above that whether a picture was being drawn.
const SHAPE: usize = 2;
const DRAWS: u64 = 1 << 32;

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
    /// Whether it draws a picture, and makes no tick.
    pub draws: bool,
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
        // SAFETY: A mapping starts on a page and holds the size that was set. Every pattern of bits is
        // a number, and it is leaked, so it stays for as long as the program does.
        Ok(unsafe { &*map.as_ptr().cast::<Self>() })
    }

    /// Note what begins now.
    pub fn begin(&self, name: &str, tick: u64, draws: bool) {
        let words = &self.0;
        let name = &name.as_bytes()[name.len().saturating_sub(LONGEST)..];
        for (word, part) in words[NAME..].iter().zip(name.chunks(8)) {
            let mut bytes = [0; 8];
            bytes[..part.len()].copy_from_slice(part);
            word.store(u64::from_le_bytes(bytes), Relaxed);
        }
        words[TICK].store(tick, Relaxed);
        words[SHAPE].store(name.len() as u64 | if draws { DRAWS } else { 0 }, Relaxed);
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
        let draws = word(SHAPE) & DRAWS != 0;
        write(if draws {
            b"T0307: frame function "
        } else {
            b"T0307: rule "
        });
        let mut left = usize::try_from(word(SHAPE) % DRAWS).unwrap_or(0);
        for name in &self.0[NAME..] {
            let bytes = name.load(Acquire).to_le_bytes();
            write(&bytes[..left.min(8)]);
            left = left.saturating_sub(8);
        }
        write(if draws { b" after tick " } else { b" at tick " });
        let (mut digits, mut at, mut tick) = ([0; 20], 20, word(TICK));
        loop {
            at -= 1;
            digits[at] = b'0' + (tick % 10) as u8;
            tick /= 10;
            if tick == 0 {
                break;
            }
        }
        write(&digits[at..]);
        write(b": ended the program. If its stack overflowed: ");
        write(DEEP.as_bytes());
        write(b"\n");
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
pub const LOOP: &str = "Look in it for a loop whose end never comes. A loop with a limit, `for _ in 0..1000`, always ends.";
/// What to do about a stack that is full.
pub const DEEP: &str = "Look in it for a function that calls itself and never stops, or for an array so large that it belongs in a `Vec`.";

impl fmt::Display for Busy {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { name, tick, .. } = self;
        if self.draws {
            write!(out, "frame function {name} after tick {tick}")
        } else {
            write!(out, "rule {name} at tick {tick}")
        }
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
        let kind = if self.draws { "frame_function" } else { "rule" };
        serde_json::json!({kind: self.name, "tick": self.tick})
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
        let length = usize::try_from(shape % DRAWS).ok()?;
        Some(Self {
            turn,
            name: String::from_utf8_lossy(name.get(..length)?).into_owned(),
            tick,
            draws: shape & DRAWS != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_program_reads_what_one_is_at() {
        let file = std::env::temp_dir().join(format!("thrum-pulse-{}", std::process::id()));
        let pulse = Pulse::in_file(&file).unwrap();
        let read = || Busy::read(&std::fs::read(&file).unwrap());
        assert_eq!(read(), None);
        pulse.begin("marsh::rules::fall_in", 30, false);
        let first = read().unwrap();
        assert_eq!(
            (&*first.name, first.tick, first.draws),
            ("marsh::rules::fall_in", 30, false)
        );
        assert_eq!(
            read().unwrap().turn,
            first.turn,
            "it is still at the same call"
        );
        let mut last = Vec::new();
        pulse.last_words(&mut |words| last.extend(words));
        let last = String::from_utf8(last).unwrap();
        assert!(
            last.starts_with("T0307: rule marsh::rules::fall_in at tick 30: ended"),
            "{last}"
        );
        pulse.end();
        assert_eq!(read(), None);
        let long = format!("{}::draw", "a".repeat(400));
        pulse.begin(&long, 31, true);
        let second = read().unwrap();
        assert!(second.turn > first.turn && second.draws && second.name.ends_with("a::draw"));
        std::fs::remove_file(file).unwrap();
    }
}
