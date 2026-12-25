//! What each row of the painted interface is, for whoever points at it.

use super::{Display, Identity};
use crate::{
    frame::ui::{Element, Group, Rank},
    made::Made,
};

/// One thing of the interface, as the game's code knows it.
pub(in crate::game::play::hosted) struct Painted {
    pub(in crate::game::play::hosted) what: &'static str,
    pub(in crate::game::play::hosted) text: Option<String>,
    pub(in crate::game::play::hosted) place: Option<String>,
    pub(in crate::game::play::hosted) made: Made,
}

impl Display {
    /// How many rows each thing of the last paint list has, in its order, and what it is. `draft`
    /// is the description that the list was laid out from.
    pub(in crate::game::play::hosted) fn painted(&self, draft: &[Group]) -> Vec<(usize, Painted)> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let items = self.placed.items.iter().chain(&self.placed.over);
        let named: std::collections::HashMap<_, _> = items
            .filter_map(|item| Some((*self.identities.get(&item.key)?, item.key)))
            .collect();
        let runs = tree.painted().map(|(node, rows)| {
            let painted = named.get(&node).map_or_else(
                || Painted::plain("interface"),
                |identity| Painted::of(*identity, draft),
            );
            (rows, painted)
        });
        runs.collect()
    }
}

impl Painted {
    fn plain(what: &'static str) -> Self {
        Self {
            what,
            text: None,
            place: None,
            made: Made::default(),
        }
    }

    fn of(identity: Identity, draft: &[Group]) -> Self {
        let element = |group: usize, index: usize| {
            let group = draft.get(group)?;
            let element = group.elements.get(index)?;
            let (what, text) = match element {
                Element::Text(text, rank, _) => (
                    match rank {
                        Rank::Text => "text",
                        Rank::Title => "title",
                        Rank::Banner | Rank::Poster => "banner",
                    },
                    Some(text.clone()),
                ),
                Element::Bar(_) => ("bar", None),
                Element::Prompt(prompt) => ("prompt", prompt.caption.clone()),
                Element::Control(control) => ("control", Some(control.label.clone())),
            };
            Some(Self {
                what,
                text,
                place: Some(format!("{:?}", group.place)),
                made: group.made.get(index).copied().unwrap_or_default(),
            })
        };
        let found = match identity {
            Identity::Element(group, index, _) => element(group, index),
            Identity::Control(id, _) => draft.iter().enumerate().find_map(|(at, group)| {
                let is = |element: &Element| matches!(element, Element::Control(of) if of.id == id);
                element(at, group.elements.iter().position(is)?)
            }),
            // A panel is known by the first thing on it.
            Identity::Panel(group, _) => element(group, 0).map(|first| Self {
                what: "panel",
                ..first
            }),
            Identity::TouchStick(_) => Some(Self::plain("touch stick")),
            Identity::TouchButton(..) => Some(Self::plain("touch button")),
            Identity::Thumb(..) => Some(Self::plain("scroll thumb")),
            Identity::Scrim => Some(Self::plain("scrim")),
        };
        found.unwrap_or_else(|| Self::plain("interface"))
    }
}
