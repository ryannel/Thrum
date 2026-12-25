//! Which control of an open menu the keys and a pad work, while what is on it comes, goes, fades and
//! slides.

use super::{Control, Element, Group, Interface, Works};

/// The focus of a menu whose own first control is not to be seen yet, because it fades or slides in.
#[derive(Default)]
pub(super) struct Waiting {
    /// What has it as soon as it is seen, the first of them before the others.
    order: Vec<u64>,
    /// What had it after the last picture. Where another has it now, the player chose that one.
    meanwhile: Option<u64>,
    /// Whether a picture was shown since it began to wait. Most of what comes in is there in the
    /// second one, so the focus does not touch on another control before.
    pub(super) shown: bool,
}

impl Group {
    /// The controls in boxes that have faded away.
    fn faded(&self) -> impl Iterator<Item = u64> {
        // How many boxes deep it is inside one that is gone.
        let mut deep = 0_usize;
        self.elements.iter().filter_map(move |element| {
            match element {
                Element::Open(nest) if deep > 0 || nest.motion.alpha <= 0.0 => deep += 1,
                Element::Close => deep = deep.saturating_sub(1),
                Element::Control(control) if deep > 0 => return Some(control.id),
                _ => {}
            }
            None
        })
    }
}

impl Interface {
    /// The enabled controls that a player sees, or can scroll to, in the order they were described.
    pub(super) fn in_sight(&self) -> Vec<&Control> {
        let modal = self.modal();
        let groups = self.submitted.iter();
        let groups = groups.filter(|group| !modal || group.exclusive());
        let faded: Vec<u64> = groups.flat_map(Group::faded).collect();
        self.controls()
            .filter(|control| control.enabled)
            .filter(|control| !faded.contains(&control.id) && !self.beyond.contains(&control.id))
            .collect()
    }

    /// Take over which controls a layout of the picture has inside it.
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn laid_out(&mut self, inside: impl Fn(u64) -> bool) {
        let all = self.controls().filter(|control| control.enabled);
        let ids = all.map(|control| control.id);
        self.beyond = ids.filter(|id| !inside(*id)).collect();
        self.settle_focus();
    }

    /// Have the focus of an open menu on a control that its player sees. It begins on the first one,
    /// stays where the player takes it, and goes on to the next when its control is gone.
    pub(super) fn settle_focus(&mut self) {
        if self.modal() {
            self.choose_focus();
        } else {
            self.focus = None;
            self.waiting = Waiting::default();
            self.beyond.clear();
        }
        self.waiting.meanwhile = self.focus;
        self.settle_typing();
    }

    fn choose_focus(&mut self) {
        if self.focus != self.waiting.meanwhile {
            self.waiting.order.clear();
        }
        // A menu's pages come before what is on them, and the focus begins on the page.
        let (pages, others): (Vec<_>, Vec<_>) = self
            .controls()
            .filter(|control| control.enabled)
            .partition(|control| matches!(control.works, Works::Tabs(..)));
        let all: Vec<u64> = others.iter().chain(&pages).map(|one| one.id).collect();
        let seen: Vec<u64> = self.in_sight().iter().map(|one| one.id).collect();
        let sees = |id: &u64| seen.contains(id);
        let here = self.focus.is_some_and(|id| sees(&id));
        let order = &mut self.waiting.order;
        if here || self.focus.is_none() && order.iter().any(|id| all.contains(id)) {
            let next = order.iter().position(sees);
            if let Some(at) = next.filter(|_| here || self.waiting.shown) {
                self.focus = Some(order[at]);
                order.truncate(at);
            }
            return;
        }
        // The one after a control that is gone has its focus, as when a player buys the last of a
        // thing.
        let before = self.draft.iter().flat_map(|group| &group.elements);
        let mut after = before
            .filter_map(|element| match element {
                Element::Control(control) => Some(control.id),
                _ => None,
            })
            .skip_while(|id| Some(*id) != self.focus)
            .skip(1);
        let place = |id: u64| all.iter().position(|one| *one == id);
        let own = self.focus.and_then(place);
        let start = own.or_else(|| after.find_map(place)).unwrap_or(0);
        order.clear();
        self.focus = all.get(start).copied().filter(|id| sees(id));
        if self.focus.is_none() {
            order.extend(all[start..].iter().chain(&all[..start]));
            self.waiting.shown = false;
        }
    }
}
