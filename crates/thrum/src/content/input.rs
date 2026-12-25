use std::fmt;

use ron::{de::Deserializer, value::RawValue};
use serde::{
    Deserialize,
    de::{Deserializer as _, EnumAccess, Error as _, MapAccess, SeqAccess, VariantAccess, Visitor},
};

use crate::{Error, Result};

use super::ContentField;

/// A value read by the generated implementation of a content record.
///
/// ```
/// use thrum::__derive::{ContentField, ContentInput};
/// assert_eq!(u32::decode(ContentInput::new("42")).unwrap(), 42);
/// ```
#[doc(hidden)]
#[derive(Clone)]
pub struct ContentInput<'a> {
    text: &'a str,
    path: String,
}

/// The fields of an authored record read by the content derive.
///
/// ```
/// use thrum::__derive::{ContentFields, ContentInput, ContentShape};
/// let fields: ContentFields = ContentInput::new("Point(x: 3)")
///     .fields("Point", ContentShape::Named(&["x"])).unwrap();
/// assert_eq!(fields.named::<i32>("x").unwrap(), 3);
/// ```
#[doc(hidden)]
pub struct ContentFields<'a> {
    values: Entries<'a>,
    path: String,
}

/// The representation expected by the content derive.
///
/// ```
/// use thrum::__derive::ContentShape;
/// let _ = ContentShape::Tuple(2);
/// ```
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum ContentShape {
    /// An empty value.
    /// ```
    /// let _ = thrum::__derive::ContentShape::Unit;
    /// ```
    Unit,
    /// A value with named fields.
    /// ```
    /// let _ = thrum::__derive::ContentShape::Named(&["x", "y"]);
    /// ```
    Named(
        /// The expected field names.
        /// ```
        /// let _ = thrum::__derive::ContentShape::Named(&["speed"]);
        /// ```
        &'static [&'static str],
    ),
    /// A value with positional fields.
    /// ```
    /// let _ = thrum::__derive::ContentShape::Tuple(2);
    /// ```
    Tuple(
        /// Number of positional fields.
        /// ```
        /// let _ = thrum::__derive::ContentShape::Tuple(2);
        /// ```
        usize,
    ),
}

impl<'a> ContentInput<'a> {
    /// Read from a RON expression.
    ///
    /// ```
    /// let _ = thrum::__derive::ContentInput::new("(x: 3)");
    /// ```
    pub const fn new(text: &'a str) -> Self {
        Self {
            text,
            path: String::new(),
        }
    }

    fn nested(&self, text: &'a str, suffix: &str) -> Self {
        Self {
            text,
            path: join(&self.path, suffix),
        }
    }

    pub(super) fn parse<T: Deserialize<'a>>(&self) -> Result<T> {
        ron::from_str(self.text).map_err(|error| self.error("T0601", error.to_string()))
    }

    pub(crate) fn error(&self, code: &'static str, cause: impl Into<String>) -> Error {
        let object = if self.path.is_empty() {
            String::from("record")
        } else {
            format!("field {}", self.path)
        };
        Error::refused(
            code,
            object,
            cause,
            "Correct the named field in the RON record.",
        )
    }

    pub(super) fn option<T: ContentField>(&self) -> Result<Option<T>> {
        let raw: Option<&RawValue> = self.parse()?;
        raw.map(|raw| {
            T::decode(Self {
                text: raw.get_ron(),
                path: self.path.clone(),
            })
        })
        .transpose()
    }

    pub(super) fn sequence<T: ContentField>(&self) -> Result<Vec<T>> {
        let raw: Vec<&RawValue> = self.parse()?;
        self.sequence_items(raw)
    }

    pub(super) fn array<T: ContentField, const N: usize>(&self) -> Result<[T; N]> {
        // RON sequences use brackets. Its serializer writes fixed arrays
        // as tuples, so accept both spellings for the fixed-size field.
        let raw: Vec<&RawValue> = self.parse().or_else(|_| {
            self.read(|decoder| decoder.deserialize_tuple(N, ReadEntries))
                .map(|entries| entries.positional)
        })?;
        self.sequence_items(raw)?
            .try_into()
            .map_err(|values: Vec<T>| {
                self.error(
                    "T0601",
                    format!("expected {N} array elements, found {}", values.len()),
                )
            })
    }

    fn sequence_items<T: ContentField>(&self, raw: Vec<&'a RawValue>) -> Result<Vec<T>> {
        raw.into_iter()
            .enumerate()
            .map(|(index, raw)| T::decode(self.nested(raw.get_ron(), &format!("[{index}]"))))
            .collect()
    }

    /// Read the specified record form.
    ///
    /// # Errors
    /// The value does not have this record's fields.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape};
    /// assert!(ContentInput::new("Point(x: 3)").fields("Point", ContentShape::Named(&["x"])).is_ok());
    /// ```
    pub fn fields(self, name: &'static str, shape: ContentShape) -> Result<ContentFields<'a>> {
        let values = self.read(|decoder| match shape {
            ContentShape::Unit => decoder.deserialize_unit_struct(name, ReadEntries),
            ContentShape::Tuple(count) => {
                decoder.deserialize_tuple_struct(name, count, ReadEntries)
            }
            ContentShape::Named(fields) => decoder.deserialize_struct(name, fields, ReadEntries),
        })?;
        Ok(ContentFields {
            values,
            path: self.path,
        })
    }

    /// Read a variant and its own fields.
    ///
    /// # Errors
    /// The value does not match a variant's name and field form.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape};
    /// let (_, payload) = ContentInput::new("Right").variant("Side", &[("Right", ContentShape::Unit)]).unwrap();
    /// ```
    pub fn variant(
        self,
        name: &'static str,
        variants: &'static [(&'static str, ContentShape)],
    ) -> Result<(usize, ContentFields<'a>)> {
        let (index, values) =
            self.read(|decoder| decoder.deserialize_enum(name, &[], ReadVariant(variants)))?;
        let path = join(&self.path, variants[index].0);
        Ok((index, ContentFields { values, path }))
    }

    fn read<T>(
        &self,
        decode: impl FnOnce(&mut Deserializer<'a>) -> ron::error::Result<T>,
    ) -> Result<T> {
        let mut decoder = Deserializer::from_str(self.text)
            .map_err(|error| self.error("T0601", error.to_string()))?;
        let value = decode(&mut decoder)
            .map_err(|error| self.error("T0601", decoder.span_error(error).to_string()))?;
        decoder
            .end()
            .map_err(|error| self.error("T0601", decoder.span_error(error).to_string()))?;
        Ok(value)
    }
}

impl ContentFields<'_> {
    /// Decode a named field of the record.
    ///
    /// # Errors
    /// The named field is missing or contains the wrong value type.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape};
    /// let point = ContentInput::new("(x: 3)").fields("Point", ContentShape::Named(&["x"])).unwrap();
    /// assert_eq!(point.named::<i32>("x").unwrap(), 3);
    /// ```
    pub fn named<T: ContentField>(&self, name: &str) -> Result<T> {
        let raw = self
            .values
            .named
            .iter()
            .find_map(|&(key, value)| (key == name).then_some(value));
        self.field(name, raw)
    }

    /// Whether the record names this field.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.values.named.iter().any(|&(key, _)| key == name)
    }

    pub(crate) fn optional<T: ContentField>(&self, name: &str) -> Result<Option<T>> {
        self.values
            .named
            .iter()
            .find_map(|&(key, raw)| (key == name).then(|| self.field(name, Some(raw))))
            .transpose()
    }

    /// Decode a positional field of the record.
    ///
    /// # Errors
    /// The field is missing or contains the wrong value type.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape};
    /// let point = ContentInput::new("(3, 4)").fields("Point", ContentShape::Tuple(2)).unwrap();
    /// assert_eq!(point.indexed::<i32>(0).unwrap(), 3);
    /// ```
    pub fn indexed<T: ContentField>(&self, index: usize) -> Result<T> {
        self.field(
            &format!("[{index}]"),
            self.values.positional.get(index).copied(),
        )
    }

    /// Refuse unrecognised named fields and surplus positional fields.
    ///
    /// # Errors
    /// The input has fields outside the declared record shape.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape};
    /// let shape = ContentShape::Named(&["x"]);
    /// let point = ContentInput::new("(x: 3)").fields("Point", shape).unwrap();
    /// point.check(shape).unwrap();
    /// ```
    pub fn check(&self, shape: ContentShape) -> Result {
        match shape {
            ContentShape::Named(expected) => {
                for (index, &(key, _)) in self.values.named.iter().enumerate() {
                    if !expected.contains(&key) {
                        let nearest = super::nearest(key, expected.iter().copied());
                        return Err(Error::invalid(
                            join(&self.path, key),
                            super::missing("field", key, nearest),
                        ));
                    }
                    if self.values.named[..index]
                        .iter()
                        .any(|&(prior, _)| prior == key)
                    {
                        return Err(Error::invalid(join(&self.path, key), "duplicate field"));
                    }
                }
            }
            ContentShape::Tuple(expected) if self.values.positional.len() != expected => {
                return Err(Error::invalid(
                    &self.path,
                    format!("expected {expected} positional fields"),
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn field<T: ContentField>(&self, name: &str, value: Option<&RawValue>) -> Result<T> {
        let path = join(&self.path, name);
        let value = value.ok_or_else(|| Error::invalid(&path, "missing required field"))?;
        T::decode(ContentInput {
            text: value.get_ron(),
            path,
        })
    }
}

fn join(path: &str, field: &str) -> String {
    if path.is_empty() {
        field.to_owned()
    } else if field.starts_with('[') {
        format!("{path}{field}")
    } else {
        format!("{path}.{field}")
    }
}

#[derive(Default)]
struct Entries<'a> {
    named: Vec<(&'a str, &'a RawValue)>,
    positional: Vec<&'a RawValue>,
}

struct ReadEntries;
impl<'de> Visitor<'de> for ReadEntries {
    type Value = Entries<'de>;
    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a content record")
    }

    fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(Entries::default())
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut input: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let mut entries = Entries::default();
        while let Some((key, value)) = input.next_entry::<Identifier<'de>, &RawValue>()? {
            entries.named.push((key.0, value));
        }
        Ok(entries)
    }

    fn visit_seq<A: SeqAccess<'de>>(
        self,
        mut input: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let mut entries = Entries::default();
        while let Some(value) = input.next_element::<&RawValue>()? {
            entries.positional.push(value);
        }
        Ok(entries)
    }
}

struct Identifier<'a>(&'a str);
impl<'de> Deserialize<'de> for Identifier<'de> {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> std::result::Result<Self, D::Error> {
        struct Ident;
        impl<'a> Visitor<'a> for Ident {
            type Value = Identifier<'a>;
            fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                out.write_str("a field or variant name")
            }
            fn visit_borrowed_str<E: serde::de::Error>(
                self,
                value: &'a str,
            ) -> std::result::Result<Self::Value, E> {
                Ok(Identifier(value))
            }
        }
        input.deserialize_identifier(Ident)
    }
}

struct ReadVariant(&'static [(&'static str, ContentShape)]);
impl<'de> Visitor<'de> for ReadVariant {
    type Value = (usize, Entries<'de>);
    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a content variant")
    }
    fn visit_enum<A: EnumAccess<'de>>(
        self,
        input: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let (Identifier(name), variant) = input.variant()?;
        let (index, &(_, shape)) = self
            .0
            .iter()
            .enumerate()
            .find(|(_, (expected, _))| *expected == name)
            .ok_or_else(|| {
                let nearest = super::nearest(name, self.0.iter().map(|(choice, _)| *choice));
                A::Error::custom(super::missing("variant", name, nearest))
            })?;
        let values = match shape {
            ContentShape::Unit => {
                variant.unit_variant()?;
                Entries::default()
            }
            ContentShape::Named(fields) => variant.struct_variant(fields, ReadEntries)?,
            ContentShape::Tuple(1) => Entries {
                positional: vec![variant.newtype_variant()?],
                ..Entries::default()
            },
            ContentShape::Tuple(count) => variant.tuple_variant(count, ReadEntries)?,
        };
        Ok((index, values))
    }
}
