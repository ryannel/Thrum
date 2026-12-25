//! Commands and MCP tools owned by `PLAY-REVIEW`.

pub(crate) mod capture;
pub(crate) mod chrome;
mod commands;
pub(crate) mod page;
pub(crate) mod replay;
pub(crate) mod watch;

pub(crate) use commands::{entries, named_take, summary};
