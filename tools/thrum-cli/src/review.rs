//! Commands and MCP tools owned by `PLAY-REVIEW`.

pub(crate) mod capture;
mod chrome;
mod commands;
pub(crate) mod page;
pub(crate) mod replay;
pub(crate) mod tick_rate;

pub(crate) use commands::{entries, summary};
