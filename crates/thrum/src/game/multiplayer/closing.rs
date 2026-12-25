//! What a player is told when a match ends for them or does not take them. Each line says what happened and what
//! they can do about it.

use thrum_network::session::{Close, EndReason, Refusal};
use thrum_transport::{CloseReason, RULE_BROKEN, WENT_AWAY};

use super::service::{BUILD_MISMATCH, PROTOCOL_MISMATCH};

const FULL: &str = "The match is full. Try again when a seat is free.";
pub(super) const OVER: &str = "This match has ended. Host a new one, or join another.";
pub(super) const HOST_ENDED: &str = "The host ended the match.";
pub(super) const REPLACED: &str =
    "You joined this match again from somewhere else, so it closed here.";
pub(super) const NOT_A_TICKET: &str =
    "That is not a whole join ticket. Copy it again from the host's lobby.";
pub(super) const NO_NETWORK: &str =
    "This machine could not open a network connection. Check its network, then try again.";
#[cfg(any(target_os = "macos", test))]
pub(super) const NO_SOCKET: &str =
    "This machine could not open the match to the network. Check its network, then host again.";
/// A lost player's screen while it asks for its seat again.
pub(super) const RETURNING: &str = "The connection was lost. Returning to the match";
/// What it says instead once more than one of those questions went unanswered.
pub(super) const UNANSWERED: &str =
    "The host does not answer. It may have ended the match. Still trying to return to it";

pub(super) const fn refused(reason: Refusal) -> &'static str {
    match reason {
        Refusal::Full => FULL,
        Refusal::Ended => OVER,
        Refusal::RuleSet => BUILD_MISMATCH,
        Refusal::Protocol => PROTOCOL_MISMATCH,
    }
}

pub(super) const fn ended(reason: EndReason) -> &'static str {
    match reason {
        EndReason::Stopped => HOST_ENDED,
        EndReason::AuthorityStep => {
            "The host's game stopped with an error, which ended the match. Ask the host to start it again."
        }
    }
}

/// `seated` is whether the player had been given a seat.
pub(super) const fn closed(reason: &CloseReason, seated: bool) -> &'static str {
    const LOST: &str =
        "The connection to the match was lost. Check your network, then join it again.";
    const UNCLEAR: &str = "The host and this machine could not understand each other. Update both games, then join again.";
    match reason {
        CloseReason::Local(_) => "You left the match.",
        CloseReason::Full => FULL,
        CloseReason::Refused => {
            "The host did not let this machine in. The match may be full, or it may be over. Ask the host, then try again."
        }
        CloseReason::TimedOut if !seated => {
            "The host did not answer. Check that the match is still open and that you are on its network, then try again."
        }
        CloseReason::TimedOut | CloseReason::Transport => LOST,
        CloseReason::Protocol | CloseReason::Peer(RULE_BROKEN) => UNCLEAR,
        // A host that goes without a word closes with no reason at all.
        CloseReason::Peer(WENT_AWAY) => HOST_ENDED,
        CloseReason::Peer(code) => match Close::from_code(*code) {
            Some(Close::Protocol) => UNCLEAR,
            Some(Close::Silent) => LOST,
            Some(Close::Synchronization) => {
                "The match did not reach this machine in time. Check your network, then join again."
            }
            Some(Close::UnableToKeepUp) => {
                "This machine fell too far behind the match. Close other programs, then join again."
            }
            Some(Close::Absent) => {
                "The host stopped hearing from this machine. Check your network, then join again."
            }
            Some(Close::RepairLimit) => {
                "This machine's copy of the match kept differing from the host's. Join again, and tell the game's makers if it goes on."
            }
            Some(Close::Full) => FULL,
            Some(Close::Replaced) => REPLACED,
            Some(Close::Ended | Close::Complete | Close::Left) => HOST_ENDED,
            // A newer game may have reasons that this one does not know.
            None => {
                "The host closed the connection for a reason this game does not know. Update both games, then join again."
            }
        },
    }
}

/// Whether trying the same match again can end differently.
pub(super) fn retry_helps(reason: &str) -> bool {
    ![OVER, HOST_ENDED, REPLACED, NOT_A_TICKET].contains(&reason)
        && super::service::retry_helps(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_a_sentence_without_a_value_from_the_code() {
        let mut lines = vec![
            HOST_ENDED,
            NOT_A_TICKET,
            NO_NETWORK,
            NO_SOCKET,
            ended(EndReason::AuthorityStep),
        ];
        lines.extend(
            [
                Refusal::Full,
                Refusal::Ended,
                Refusal::RuleSet,
                Refusal::Protocol,
            ]
            .map(refused),
        );
        for seated in [false, true] {
            lines.extend(
                [
                    CloseReason::Local(0),
                    CloseReason::TimedOut,
                    CloseReason::Full,
                    CloseReason::Refused,
                    CloseReason::Protocol,
                    CloseReason::Transport,
                ]
                .map(|reason| closed(&reason, seated)),
            );
            lines.extend((0..=12).map(|code| closed(&CloseReason::Peer(code), seated)));
            // Only a host that ended the match, or went, is said to have ended it.
            for (code, says) in [
                (WENT_AWAY, HOST_ENDED),
                (Close::Ended as u32, HOST_ENDED),
                (RULE_BROKEN, closed(&CloseReason::Protocol, seated)),
            ] {
                assert_eq!(closed(&CloseReason::Peer(code), seated), says);
            }
            for code in [12, 0x1234, u32::MAX] {
                let unknown = closed(&CloseReason::Peer(code), seated);
                assert!(unknown.contains("does not know") && retry_helps(unknown));
                lines.push(unknown);
            }
        }
        lines.extend(super::super::service::Word::ALL.map(super::super::service::Word::line));
        for line in lines {
            assert!(
                line.ends_with('.') && !line.contains(['(', '_', '`', '{', ':']),
                "{line}"
            );
            assert!(
                line.starts_with(char::is_uppercase) && !line.contains(char::is_numeric),
                "{line}"
            );
        }
    }
}
