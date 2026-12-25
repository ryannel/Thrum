//! Words in and out of the file.

use std::fmt;

use crate::{Kind, Lamp, Place, Thing, Value, Wish};

/// How deep a property may hold others.
const DEEPEST: usize = 8;

/// Why bytes are no scenery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// Another version of the format wrote it.
    Version(u32),
    /// It ends before all that it says it holds.
    Short,
    /// It is something else, or was changed.
    Other,
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version(version) => write!(
                f,
                "it has version {version} of its format, and this engine reads version {}",
                crate::VERSION
            ),
            Self::Short => f.write_str("it is cut short"),
            Self::Other => f.write_str("it is no such file, or was changed by hand"),
        }
    }
}

impl std::error::Error for Broken {}

#[derive(Default)]
pub(crate) struct Writer {
    pub(crate) bytes: Vec<u8>,
}

impl Writer {
    pub(crate) fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub(crate) fn word(&mut self, word: u32) {
        self.raw(&word.to_le_bytes());
    }

    pub(crate) fn long(&mut self, long: u64) {
        self.raw(&long.to_le_bytes());
    }

    fn count(&mut self, count: usize) {
        self.word(u32::try_from(count).expect("fewer than four billion entries"));
    }

    pub(crate) fn numbers(&mut self, numbers: &[f32]) {
        for number in numbers {
            self.word(number.to_bits());
        }
    }

    pub(crate) fn words(&mut self, words: &str) {
        self.count(words.len());
        self.raw(words.as_bytes());
    }

    pub(crate) fn list<T>(&mut self, list: &[T], mut each: impl FnMut(&mut Self, &T)) {
        self.count(list.len());
        for entry in list {
            each(self, entry);
        }
    }

    pub(crate) fn option<T>(&mut self, held: Option<T>, write: impl FnOnce(&mut Self, T)) {
        self.raw(&[u8::from(held.is_some())]);
        if let Some(held) = held {
            write(self, held);
        }
    }

    pub(crate) fn thing(&mut self, thing: &Thing) {
        self.words(&thing.name);
        self.list(&thing.under, |out, name| out.words(name));
        self.numbers(&thing.place.at);
        self.numbers(&thing.place.turn);
        self.numbers(&thing.place.size);
        match &thing.kind {
            Kind::Mark => self.raw(&[0]),
            Kind::Model { model, solid } => {
                self.raw(&[1]);
                self.word(*model);
                self.raw(&[match solid {
                    Wish::AsItLooks => 0,
                    Wish::Box => 1,
                    Wish::Nothing => 2,
                    Wish::Unseen => 3,
                }]);
            }
            Kind::Lamp(lamp) => {
                self.raw(&[2]);
                self.numbers(&lamp.color);
                self.numbers(&[lamp.candela]);
                self.option(lamp.reach, |out, reach| out.numbers(&[reach]));
                self.option(lamp.cone, |out, cone| out.numbers(&cone));
            }
            Kind::Camera { tall, near } => {
                self.raw(&[3]);
                self.numbers(&[*tall, *near]);
            }
        }
        self.group(&thing.values);
    }

    fn group(&mut self, group: &[(String, Value)]) {
        self.list(group, |out, (name, value)| {
            out.words(name);
            out.value(value);
        });
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Bool(is) => self.raw(&[0, u8::from(*is)]),
            Value::Whole(whole) => {
                self.raw(&[1]);
                self.raw(&whole.to_le_bytes());
            }
            Value::Number(number) => {
                self.raw(&[2]);
                self.raw(&number.to_le_bytes());
            }
            Value::Words(words) => {
                self.raw(&[3]);
                self.words(words);
            }
            Value::List(list) => {
                self.raw(&[4]);
                self.list(list, Self::value);
            }
            Value::Group(group) => {
                self.raw(&[5]);
                self.group(group);
            }
        }
    }
}

pub(crate) struct Reader<'b> {
    bytes: &'b [u8],
}

impl<'b> Reader<'b> {
    pub(crate) fn new(bytes: &'b [u8]) -> Self {
        Self { bytes }
    }

    fn take(&mut self, count: usize) -> Result<&'b [u8], Broken> {
        let (taken, rest) = self.bytes.split_at_checked(count).ok_or(Broken::Short)?;
        self.bytes = rest;
        Ok(taken)
    }

    pub(crate) fn raw<const N: usize>(&mut self) -> Result<[u8; N], Broken> {
        let taken = self.take(N)?;
        Ok(taken.try_into().expect("as many as were taken"))
    }

    pub(crate) fn word(&mut self) -> Result<u32, Broken> {
        self.raw().map(u32::from_le_bytes)
    }

    pub(crate) fn long(&mut self) -> Result<u64, Broken> {
        self.raw().map(u64::from_le_bytes)
    }

    pub(crate) fn numbers<const N: usize>(&mut self) -> Result<[f32; N], Broken> {
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = f32::from_bits(self.word()?);
            if !number.is_finite() {
                return Err(Broken::Other);
            }
        }
        Ok(numbers)
    }

    pub(crate) fn words(&mut self) -> Result<String, Broken> {
        let count = self.word()? as usize;
        let words = std::str::from_utf8(self.take(count)?).map_err(|_| Broken::Other)?;
        Ok(words.to_owned())
    }

    pub(crate) fn list<T>(
        &mut self,
        mut each: impl FnMut(&mut Self) -> Result<T, Broken>,
    ) -> Result<Vec<T>, Broken> {
        let count = self.word()? as usize;
        // Every entry takes a byte at least, so a count that is made up asks for no memory.
        let mut list = Vec::with_capacity(count.min(self.bytes.len() / size_of::<T>().max(1)));
        for _ in 0..count {
            list.push(each(self)?);
        }
        Ok(list)
    }

    pub(crate) fn option<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, Broken>,
    ) -> Result<Option<T>, Broken> {
        match self.raw::<1>()?[0] {
            0 => Ok(None),
            1 => read(self).map(Some),
            _ => Err(Broken::Other),
        }
    }

    pub(crate) fn thing(&mut self) -> Result<Thing, Broken> {
        Ok(Thing {
            name: self.words()?,
            under: self.list(Self::words)?,
            place: Place {
                at: self.numbers()?,
                turn: self.numbers()?,
                size: self.numbers()?,
            },
            kind: match self.raw::<1>()?[0] {
                0 => Kind::Mark,
                1 => Kind::Model {
                    model: self.word()?,
                    solid: match self.raw::<1>()?[0] {
                        0 => Wish::AsItLooks,
                        1 => Wish::Box,
                        2 => Wish::Nothing,
                        3 => Wish::Unseen,
                        _ => return Err(Broken::Other),
                    },
                },
                2 => Kind::Lamp(Lamp {
                    color: self.numbers()?,
                    candela: self.numbers::<1>()?[0],
                    reach: self.option(|from| Ok(from.numbers::<1>()?[0]))?,
                    cone: self.option(Self::numbers)?,
                }),
                3 => {
                    let [tall, near] = self.numbers()?;
                    Kind::Camera { tall, near }
                }
                _ => return Err(Broken::Other),
            },
            values: self.group(0)?,
        })
    }

    fn group(&mut self, depth: usize) -> Result<Vec<(String, Value)>, Broken> {
        if depth > DEEPEST {
            return Err(Broken::Other);
        }
        self.list(|from| Ok((from.words()?, from.value(depth)?)))
    }

    fn value(&mut self, depth: usize) -> Result<Value, Broken> {
        if depth > DEEPEST {
            return Err(Broken::Other);
        }
        Ok(match self.raw::<1>()?[0] {
            0 => Value::Bool(self.raw::<1>()?[0] != 0),
            1 => Value::Whole(i64::from_le_bytes(self.raw()?)),
            2 => Value::Number(f64::from_le_bytes(self.raw()?)),
            3 => Value::Words(self.words()?),
            4 => Value::List(self.list(|from| from.value(depth + 1))?),
            5 => Value::Group(self.group(depth + 1)?),
            _ => return Err(Broken::Other),
        })
    }

    pub(crate) fn end(&self) -> Result<(), Broken> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(Broken::Other)
        }
    }
}
