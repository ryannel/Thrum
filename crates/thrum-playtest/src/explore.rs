//! A player that needs nothing but the game: it keeps every place it gets to and goes back to it.
//!
//! The search is that of Go-Explore (Ecoffet and others, 2021): an [`Archive`] of places, each with
//! the world as it was there, from which every attempt starts. Where Go-Explore learns to return,
//! a Thrum world is simply put back. What the search saw is a graph of places, and
//! [`regions`] reads from it what no single play shows: where a player can get in and not
//! out. This crate knows no game type. The SDK plays the attempts, and `thrum playtest --explore`
//! asks for them and tells what came of it.

mod archive;
pub mod dice;
mod kept;
pub mod regions;
mod search;
mod told;

pub use archive::{Archive, Attempt, Cell, Guide, Learned, Node, Seen, Spot, Temper};
pub use dice::Dice;
pub use kept::{
    Gone, Kept, KeptFault, KeptLevel, KeptNode, KeptPlace, KeptWord, Lost, Since, Stood, clusters,
    missing, same_levels, shifted,
};
pub use told::{
    Ask, Back, Explored, Fault, Finding, Goal, Hands, Level, Milestone, Moment, Never, Said, Set,
    Shown, Skip, Stretch, Thing,
};
