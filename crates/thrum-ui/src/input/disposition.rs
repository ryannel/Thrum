//! On-demand observation of the last submitted layout. No log on the input path.

use super::{ButtonState, Event, Owner, Routed, Router, focus};
use crate::{Box2, NodeId};
use std::time::Duration;

/// Outcome of one event, before the game samples its actions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Routing {
    /// A game contact or event.
    PassedToGame,
    /// The button fired.
    Activated,
    /// A cancel intent reached the scope.
    Cancelled,
    /// A disabled control owns this hit.
    DisabledControl,
    /// The arming deadline has not passed.
    DisarmedScope,
    /// The open scope blocks other input.
    ExclusiveScope,
    /// A held contact left its control's hit box.
    SlidOffControl,
    /// The game held the contact before the scope opened.
    SuspendedContact,
    /// The interface handled the event without firing, e.g. focus or press.
    Handled,
    /// A duplicate press, orphan contact, or otherwise ignored event.
    Ignored,
}

/// What one event would do on the submitted layout. Boxes are in layout points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disposition {
    /// Routing outcome.
    pub routing: Routing,
    /// Target control, or the blocking scope.
    pub node: Option<NodeId>,
    /// Visible control bounds, when a control is involved.
    pub drawn: Option<Box2>,
    /// Control bounds including the minimum contact target.
    pub hit: Option<Box2>,
}

impl<K: Copy + Ord> Router<K> {
    /// Inspect an event without consuming it or changing focus, contacts or time.
    /// Uses the same route as the shell, on a private copy only when requested.
    pub fn disposition(&self, event: &Event<K>, now: Duration) -> Disposition {
        let mut next = self.clone();
        let (routing, node) = match next.route(event.clone(), now) {
            Some(Routed::Game(_)) => (Routing::PassedToGame, None),
            Some(Routed::Activated(id)) => (Routing::Activated, Some(id)),
            Some(Routed::Cancelled(id)) => (Routing::Cancelled, Some(id)),
            Some(Routed::Text(id, ..)) => (Routing::Handled, Some(id)),
            Some(Routed::Interrupted | Routed::Resumed(_)) => (Routing::Handled, self.top_id()),
            None => self.suppression(event, now, next.focus()),
        };
        let control = self.shown.controls.iter().find(|c| Some(c.id) == node);
        let hit = control.map(|c| {
            let edges = [0, 1].map(|i| focus::hit_edges(c, i));
            Box2 {
                origin: edges.map(|e| e[0]),
                size: edges.map(|e| e[1] - e[0]),
            }
        });
        Disposition {
            routing,
            node,
            drawn: control.map(|c| c.bounds),
            hit,
        }
    }

    fn suppression(
        &self,
        event: &Event<K>,
        now: Duration,
        focus: Option<NodeId>,
    ) -> (Routing, Option<NodeId>) {
        let scope = self.top_id();
        let point = match event {
            Event::Press { contact, .. } if self.presses.contains_key(contact) => {
                return (Routing::Ignored, None);
            }
            Event::Move(contact, _)
            | Event::Release(contact, _)
            | Event::Repeat(contact)
            | Event::Cancel(contact) => {
                let Some(press) = self.presses.get(contact) else {
                    return (Routing::Ignored, None);
                };
                match press.owner {
                    Owner::Suspended => return (Routing::SuspendedContact, scope),
                    Owner::Interface {
                        button: Some(id), ..
                    } => {
                        let outside = match event {
                            Event::Move(_, p) | Event::Release(_, Some(p)) => {
                                !focus::contains(&self.shown, id, *p)
                            }
                            _ => false,
                        };
                        return (
                            if outside {
                                Routing::SlidOffControl
                            } else {
                                Routing::Handled
                            },
                            Some(id),
                        );
                    }
                    Owner::Interface {
                        worked: true,
                        button: None,
                        intent: None,
                        ..
                    } => {
                        let id = press.position.and_then(|p| self.hit(p));
                        if id.is_some_and(|id| self.button_state(id) == ButtonState::Disabled) {
                            return (Routing::DisabledControl, id);
                        }
                        return (Routing::SlidOffControl, id);
                    }
                    _ => None,
                }
            }
            Event::Hover(p) => Some(*p),
            Event::Press { position, .. } => *position,
            _ => None,
        };
        let hit = point.and_then(|p| self.hit(p));
        if !self.armed(now) {
            return (Routing::DisarmedScope, hit.or(scope));
        }
        if let Some(id) = hit {
            return (
                if self.button_state(id) == ButtonState::Disabled {
                    Routing::DisabledControl
                } else {
                    Routing::Handled
                },
                hit,
            );
        }
        if matches!(
            event,
            Event::Press {
                intent: Some(_),
                ..
            } | Event::Repeat(_)
        ) && focus.is_some()
        {
            return (Routing::Handled, focus);
        }
        if self.exclusive() {
            return (Routing::ExclusiveScope, scope);
        }
        (Routing::Ignored, None)
    }
}
