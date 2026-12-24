//! What the engine's own parts log, for a maker who asks with `thrum run --log warn`.
//!
//! The engine is compiled apart from a game, with its own copy of the `log` crate. A logger that a
//! game installs hears the game's crates and never the engine, so the engine listens to itself. It
//! stays silent unless it was asked.

use log::{LevelFilter, Log, Metadata, Record};

use crate::{Error, Result};

/// Levels by the start of a module's path, the longest first.
struct Listener(Vec<(String, LevelFilter)>);

/// Print what the engine logs from here on. `asked` is a list such as `wgpu=warn,info`: a part of
/// the engine and a level, or a level for everything else.
pub(crate) fn listen(asked: &str) -> Result {
    let listener = Listener::read(asked)?;
    let levels = listener.0.iter().map(|(_, level)| *level);
    let most = levels.max().unwrap_or(LevelFilter::Off);
    log::set_logger(Box::leak(Box::new(listener)))
        .map_err(|_| Error::invalid("log", "the engine already logs"))?;
    log::set_max_level(most);
    Ok(())
}

impl Listener {
    fn read(asked: &str) -> Result<Self> {
        let mut levels = Vec::new();
        for part in asked.split(',').map(str::trim).filter(|it| !it.is_empty()) {
            let (module, level) = part.split_once('=').unwrap_or(("", part));
            let level = level.parse().map_err(|_| {
                Error::invalid(
                    "log",
                    format!(
                        "{part}: say error, warn, info, debug or trace, or give a part of the engine a level, as in wgpu=warn"
                    ),
                )
            })?;
            levels.push((module.to_owned(), level));
        }
        levels.sort_by_key(|(module, _)| std::cmp::Reverse(module.len()));
        Ok(Self(levels))
    }
}

impl Log for Listener {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        let mut levels = self.0.iter();
        levels
            .find(|(module, _)| metadata.target().starts_with(module.as_str()))
            .is_some_and(|(_, level)| metadata.level() <= *level)
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            let level = record.level().as_str().to_lowercase();
            crate::notice::say(&format!("{level} {}: {}", record.target(), record.args()));
        }
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use log::{Level, Log as _, Metadata};

    use super::Listener;

    #[test]
    fn a_part_of_the_engine_is_heard_at_its_own_level() {
        let listener = Listener::read("warn, wgpu=info,wgpu_hal::metal=off").unwrap();
        let heard = |target, level| {
            let about = Metadata::builder().target(target).level(level).build();
            listener.enabled(&about)
        };
        assert!(heard("wgpu_core::device", Level::Info));
        assert!(!heard("wgpu_core::device", Level::Debug));
        assert!(!heard("wgpu_hal::metal::adapter", Level::Error));
        assert!(heard("naga", Level::Warn) && !heard("naga", Level::Info));
        let refused = Listener::read("wgpu=loud").err().unwrap().to_string();
        assert!(refused.contains("wgpu=loud: say error"), "{refused}");
    }
}
