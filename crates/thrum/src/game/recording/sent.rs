//! A play that one person sends another: a recording that says which game it is of and which moment
//! it was sent for, packed into one small file. Everything that reads a recording reads it.
use serde::{Deserialize, Serialize};

use super::{Error, FILE_LIMIT, Recording, Result, TestGame};
use crate::game::reload::ReloadHandoff;

/// How a packed file begins, as `gzip` writes one that holds nothing but its bytes.
const PACKED: [u8; 4] = [0x1f, 0x8b, 8, 0];
const HEADER: usize = 10;
/// A checksum and the length of what is packed.
const TRAILER: usize = 8;

/// Who a recorded play is shown to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum Audience {
    /// Whoever works on the game. It stands where the play ends.
    Maker,
    /// Whoever it was sent to. They go on from where it ends.
    Receiver,
}

/// What a sent recording says beside its input.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Sent {
    /// The package of the game it is a play of.
    game: String,
    /// The moment it was sent for, as the tools that sent it tell it to those that open it.
    moment: serde_json::Value,
}

/// The bytes of a recording, out of a packed file or as they are.
pub(super) fn unpacked(bytes: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>> {
    if !bytes.starts_with(&PACKED) {
        return Ok(bytes.into());
    }
    let damaged = || {
        let why = "the file is damaged or only a part of it arrived";
        Error::refused("T0401", "sent play", why, "Have it sent again.")
    };
    let number = |bytes: &[u8]| bytes.last_chunk().copied().map(u32::from_le_bytes);
    let length = number(bytes).ok_or_else(damaged)? as usize;
    let body = bytes.len().checked_sub(TRAILER);
    let body = body.and_then(|end| bytes.get(HEADER..end));
    let body = body.ok_or_else(damaged)?;
    // Nothing longer is ever sent, so the end of this file is not its own.
    if length as u64 > FILE_LIMIT {
        return Err(damaged());
    }
    #[cfg(feature = "packed")]
    {
        let whole = miniz_oxide::inflate::decompress_to_vec_with_limit(body, length);
        let sum = number(&bytes[..bytes.len() - 4]);
        let whole = whole
            .ok()
            .filter(|whole| whole.len() == length && Some(checksum(whole)) == sum);
        whole.map(Into::into).ok_or_else(damaged)
    }
    #[cfg(not(feature = "packed"))]
    {
        let _ = body;
        let why = "it is packed, and this build of the engine can't unpack it";
        Err(Error::invalid("recording", why))
    }
}

/// The checksum that `gzip` writes of what it packed.
#[cfg(feature = "packed")]
fn checksum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

impl Recording {
    /// This recording up to `tick`, as the bytes of a play to send. `moment` is JSON for whoever
    /// opens it.
    ///
    /// ```
    /// fn send(run: thrum::Recording) -> thrum::Result<Vec<u8>> { run.__send(60, "bricks", "{}") }
    /// ```
    ///
    /// # Errors
    /// The recording does not hold the tick, or `moment` is no JSON.
    #[doc(hidden)]
    pub fn __send(mut self, tick: u64, game: &str, moment: &str) -> Result<Vec<u8>> {
        let said = |why: serde_json::Error| Error::invalid("sent play", why.to_string());
        self.truncate(tick);
        if self.digests().last().is_none_or(|(last, _)| last != tick) {
            let why = format!("the recording does not hold tick {tick}");
            return Err(Error::invalid("sent play", why));
        }
        self.0.sent = Some(Sent {
            game: game.to_owned(),
            moment: serde_json::from_str(moment).map_err(said)?,
        });
        serde_json::to_vec(&self.0).map_err(said)
    }

    /// What a play that was sent says of itself: its game's package and, as JSON, its moment.
    ///
    /// ```
    /// fn sent(run: &thrum::Recording) -> bool { run.__sent().is_some() }
    /// ```
    #[doc(hidden)]
    pub fn __sent(&self) -> Option<(&str, String)> {
        let sent = self.0.sent.as_ref()?;
        Some((&sent.game, sent.moment.to_string()))
    }

    /// A sent play as an ordinary recording's bytes, and the world it starts from as
    /// `__take_reload_handoff` writes one, whose screen had been up for `seconds`.
    ///
    /// ```
    /// type Received = (Vec<u8>, String);
    /// fn receive(run: thrum::Recording) -> thrum::Result<Received> { run.__receive(0.0) }
    /// ```
    ///
    /// # Errors
    /// It starts with a scene and holds no world.
    #[doc(hidden)]
    pub fn __receive(mut self, seconds: f64) -> Result<(Vec<u8>, String)> {
        let said = |why: serde_json::Error| Error::invalid("sent play", why.to_string());
        self.0.sent = None;
        let image = self.0.image.clone().ok_or_else(|| {
            Error::invalid("sent play", "it starts with a scene, and holds no world")
        })?;
        let start = ReloadHandoff::at(image, self.0.restart.clone(), seconds);
        let start = serde_json::to_string(&start).map_err(said)?;
        Ok((serde_json::to_vec(&self.0).map_err(said)?, start))
    }

    /// The first tick whose input was made with the tools, which an exported game does not take.
    ///
    /// ```
    /// fn anywhere(run: &thrum::Recording) -> bool { run.__made_with_tools().is_none() }
    /// ```
    #[doc(hidden)]
    pub fn __made_with_tools(&self) -> Option<u64> {
        let mut ticks = self.0.ticks.iter();
        let first = ticks.find(|entry| entry.input.time_step || entry.input.edit.is_some());
        first.map(|entry| entry.tick)
    }
}

#[cfg_attr(
    not(all(feature = "play", any(target_os = "macos", target_arch = "wasm32"))),
    expect(dead_code, reason = "only a game on a screen is watched")
)]
impl TestGame {
    /// Whether it plays what somebody sent.
    pub(in crate::game) fn watches(&self) -> bool {
        self.audience == Audience::Receiver
    }

    /// Whether a play that was sent has come to its end, and waits for whoever watches it.
    pub(in crate::game) fn watched_to_the_end(&self) -> bool {
        self.watches() && self.replay_finished
    }

    /// Hand the game to whoever watched, from where the play ended.
    #[cfg_attr(
        not(feature = "dev"),
        expect(
            clippy::unnecessary_wraps,
            reason = "only a tool's game remembers what it plays"
        )
    )]
    pub(in crate::game) fn play_on(&mut self) -> Result {
        self.audience = Audience::Maker;
        self.replay_finished = false;
        self.screen.tool_hold = None;
        if self.authority.state.paused() {
            self.unpause();
        }
        #[cfg(feature = "dev")]
        if self.dev_link.is_some() {
            self.retain_inputs()?;
        }
        Ok(())
    }
}

#[cfg_attr(
    not(all(feature = "play", any(target_os = "macos", target_arch = "wasm32"))),
    expect(dead_code, reason = "only a game on a screen opens one")
)]
impl crate::Game {
    /// What whoever opens a play that was sent should know before it is shown, or nothing when it
    /// will go here as it went there.
    ///
    /// # Errors
    /// It is a play of another game.
    pub(in crate::game) fn doubt(&self, run: &Recording) -> Result<Option<String>> {
        let Some(sent) = &run.0.sent else {
            return Ok(None);
        };
        let package = self
            .description
            .rules_module
            .map(crate::RulesModule::package);
        if let Some(package) = package.filter(|package| *package != sent.game) {
            let why = format!(
                "this is a play of `{}`, and this game is `{package}`",
                sent.game
            );
            return Err(Error::invalid("sent play", why));
        }
        let same = self.__rules_digest() == Some(&run.0.rules);
        Ok((!same).then(|| {
            "This play was made with other rules than this copy of the game has. The same input can go another way here.".to_owned()
        }))
    }
}

#[cfg(test)]
mod tests;
