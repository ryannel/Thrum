//! What a tool and the person at the screen ask about ticks that were played already.
use serde_json::{Value, json};

use super::Reply;
use crate::{Error, Result, TestGame};

impl TestGame {
    /// Stand at another tick once the window is between two pictures.
    pub(super) fn dev_go(&mut self, id: u64, tick: u64) -> Result<Reply> {
        #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
        if self.hosted
            && let Some(link) = &mut self.dev_link
            && link.pending_go.is_none()
        {
            link.pending_go = Some((id, tick));
            return Ok(Reply::Defer);
        }
        let _ = (id, tick);
        Err(Error::invalid(
            "go",
            "it takes a solo game that a tool started, with no other tick on its way",
        ))
    }

    /// Tell the person at the screen something.
    pub(super) fn tell_person(&mut self, text: String) -> Value {
        #[cfg(feature = "play")]
        if let Some(link) = &mut self.dev_link {
            link.pointing.say(text);
        }
        #[cfg(not(feature = "play"))]
        let _ = text;
        json!({"said": self.hosted})
    }

    /// Have the tool keep what was just played, up to this tick. The person pressed the key for it.
    #[cfg(feature = "play")]
    pub(in crate::game) fn dev_keep_moment(&mut self) {
        let tick = self.runtime.tick();
        if let Some(link) = &mut self.dev_link {
            link.send(&json!({"event": "keep_moment", "tick": tick}));
        }
    }
}
