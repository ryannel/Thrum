use thrum_core::profile::{StateDecode, StateDecodeError, StateReader};

use super::{
    Active, Audience, Book, Duration, Hand, OfferId, Player, Reply, TickNumber, ValueRef, Waiting,
};
use crate::{
    runtime::image::{ValueKind, read_count, read_data, registered, text},
    scene::Program,
};

impl Book {
    pub(crate) fn read_image(
        reader: &mut StateReader<'_>,
        program: &Program,
        scene: usize,
        entry: u64,
    ) -> Result<Self, StateDecodeError> {
        let next = u64::decode(reader)?;
        let waiting_count = read_count::<Waiting>(reader, usize::MAX)?;
        let mut waiting = Vec::with_capacity(waiting_count);
        for _ in 0..waiting_count {
            waiting.push(Waiting {
                reply: reply(reader, program)?,
                holds_hand: bool::decode(reader)?,
                fresh: false,
            });
        }
        let count = read_count::<Active>(reader, usize::MAX)?;
        let mut entries = Vec::with_capacity(count);
        let mut previous = None;
        for _ in 0..count {
            let item = offer(reader, program, scene)?;
            if item.id.entry != entry
                || item.id.ordinal >= next
                || previous.is_some_and(|last| item.id.ordinal <= last)
            {
                return Err(StateDecodeError::Invalid);
            }
            previous = Some(item.id.ordinal);
            entries.push(item);
        }
        let book = Self {
            next,
            entries,
            waiting,
        };
        if book.waiting_hands_are_open() {
            Ok(book)
        } else {
            Err(StateDecodeError::Invalid)
        }
    }

    /// Every waiting reply answers a hand that is dealt and unanswered, and is that hand's only one. The rule
    /// that accepts it takes both by name.
    fn waiting_hands_are_open(&self) -> bool {
        self.waiting().enumerate().all(|(index, reply)| {
            self.waiting()
                .take(index)
                .all(|other| other.key() != reply.key())
                && self.entries.iter().any(|entry| {
                    entry.id == reply.offer
                        && entry.kind == reply.kind()
                        && entry
                            .hands
                            .iter()
                            .any(|hand| hand.player == reply.player && hand.answer.is_none())
                })
        })
    }
}

fn reply(reader: &mut StateReader<'_>, program: &Program) -> Result<Reply, StateDecodeError> {
    let player = read_data(reader)?;
    let offer = read_data(reader)?;
    let schema = u128::decode(reader)?;
    let choice = registered(program, ValueKind::Offer, schema, reader)?;
    Ok(Reply {
        player,
        offer,
        choice,
    })
}

fn offer(
    reader: &mut StateReader<'_>,
    program: &Program,
    scene: usize,
) -> Result<Active, StateDecodeError> {
    let invalid = StateDecodeError::Invalid;
    let id: OfferId = read_data(reader)?;
    let schema = u128::decode(reader)?;
    let &(kind, offer_type_name, _) = program
        .image_readers
        .get(&(ValueKind::Offer, schema))
        .ok_or_else(|| {
            if let Some(old_type) = crate::data::lookup_old_offer_type(schema) {
                crate::data::record_image_issue(format!(
                    "open offer of type {old_type} is not registered in the rebuilt game"
                ));
            }
            invalid
        })?;
    let audience = match u8::decode(reader)? {
        0 => Audience::One(read_data(reader)?),
        1 => Audience::Each,
        2 => Audience::All,
        _ => return Err(invalid),
    };
    let duration = match u8::decode(reader)? {
        0 => Duration::Scene,
        1 => Duration::Phase,
        2 => Duration::Until(TickNumber(u64::decode(reader)?)),
        _ => return Err(invalid),
    };
    let ended = bool::decode(reader)?;
    let name = text(reader)?;
    let deal = if name.is_empty() {
        None
    } else {
        Some(
            program
                .deals(scene)
                .iter()
                .find(|&&(known, _)| known == name)
                .ok_or_else(|| {
                    crate::data::record_image_issue(format!(
                        "open offer of type {offer_type_name} waits for deal function '{name}', which is gone"
                    ));
                    invalid
                })?
                .0,
        )
    };
    let common = cards(reader, program, schema)?;
    let count = read_count::<Hand>(reader, crate::player::SEAT_COUNT)?;
    let mut hands = Vec::with_capacity(count);
    let mut last = None;
    for _ in 0..count {
        let player: Player = read_data(reader)?;
        if last.is_some_and(|seat| player.seat() <= seat) {
            return Err(invalid);
        }
        last = Some(player.seat());
        let cards = cards(reader, program, schema)?;
        let answer = if bool::decode(reader)? {
            let answer = reply(reader, program)?;
            if answer.player != player || answer.offer != id || answer.choice.schema() != schema {
                return Err(invalid);
            }
            Some(answer)
        } else {
            None
        };
        hands.push(Hand {
            player,
            cards,
            answer,
        });
    }
    Ok(Active {
        id,
        kind,
        schema,
        audience,
        duration,
        ended,
        common,
        deal,
        hands,
    })
}

fn cards(
    reader: &mut StateReader<'_>,
    program: &Program,
    schema: u128,
) -> Result<Option<Vec<ValueRef>>, StateDecodeError> {
    if !bool::decode(reader)? {
        return Ok(None);
    }
    let count = read_count::<ValueRef>(reader, usize::MAX)?;
    (0..count)
        .map(|_| registered(program, ValueKind::Offer, schema, reader))
        .collect::<Result<_, _>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use thrum_core::profile::{StateBytes, StateReader};

    use super::{Active, Audience, Book, Duration, Hand, OfferId, Player, Reply, Waiting};
    use crate::prelude::*;

    fn deal(_: Offers<'_, u8>) {}

    fn deal_others(_: Offers<'_, u16>) {}

    const ENTRY: u64 = 4;

    fn id(ordinal: u64) -> OfferId {
        OfferId {
            entry: ENTRY,
            ordinal,
        }
    }

    fn waiting(reply: Reply) -> Waiting {
        Waiting {
            reply,
            holds_hand: true,
            fresh: false,
        }
    }

    fn open(answer: Option<Reply>) -> Active {
        Active {
            id: id(0),
            kind: std::any::TypeId::of::<u8>(),
            schema: u8::SCHEMA_ID,
            audience: Audience::Each,
            duration: Duration::Scene,
            ended: false,
            common: None,
            deal: None,
            hands: vec![Hand {
                player: Player::FIRST,
                cards: Some(vec![std::sync::Arc::new(7_u8)]),
                answer,
            }],
        }
    }

    /// A waiting reply is taken by the rule that reads it, which finds its offer and hand by name.
    #[test]
    fn an_image_whose_reply_answers_nothing_is_refused() {
        let mut game = Game::new("Offers")
            .scene(|scene: &mut Scene| scene.rules((deal, deal_others)))
            .test()
            .unwrap();
        let absent = game.join().unwrap();
        let read = |book: &Book| {
            let mut bytes = StateBytes::new(4096);
            bytes.record(|digest| book.encode_entries(digest));
            let bytes = bytes.into_bytes().unwrap();
            let mut reader = StateReader::new(&bytes, 4096).unwrap();
            Book::read_image(&mut reader, &game.authority.program, 0, ENTRY)
                .map(|read| read == *book)
        };
        let book = |entries: Vec<Active>, replies: Vec<Reply>| Book {
            next: 1,
            entries,
            waiting: replies.into_iter().map(waiting).collect(),
        };
        let reply = || Reply::new(Player::FIRST, id(0), 7_u8);
        let sound = book(vec![open(None)], vec![reply()]);
        assert_eq!(read(&sound), Ok(true));
        for (why, bad) in [
            ("no such offer", book(vec![], vec![reply()])),
            (
                "no such hand",
                book(vec![open(None)], vec![Reply::new(absent, id(0), 7_u8)]),
            ),
            (
                "a choice of another type",
                book(
                    vec![open(None)],
                    vec![Reply::new(Player::FIRST, id(0), 7_u16)],
                ),
            ),
            (
                "a hand already answered",
                book(vec![open(Some(reply()))], vec![reply()]),
            ),
            (
                "two answers for one hand",
                book(vec![open(None)], vec![reply(), reply()]),
            ),
        ] {
            assert!(read(&bad).is_err(), "{why}");
        }
    }
}
