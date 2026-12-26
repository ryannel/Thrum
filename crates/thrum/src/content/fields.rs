use std::{any::TypeId, collections::BTreeMap, marker::PhantomData};

use crate::{
    Angle, Cooldown, Error, Layer, Mark, Num, Part, PhaseClock, Result, Rot3, Seconds, Side, Text,
    TickNumber, Tilemap, Timer, Vec2, Vec3, num, seconds, vec2, vec3,
};

use super::{Catalog, ContentInput, ContentShape, ContentType, Id};

#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "T0601: {Self} is not a permitted field in Content",
    note = "Use Num for a decimal and Content for a nested record."
)]
///
/// ```
/// use thrum::__derive::{ContentField, ContentInput};
/// let value = u32::decode(ContentInput::new("7")).unwrap();
/// assert_eq!(value, 7);
/// ```
pub trait ContentField: Send + Sync + Sized + 'static {
    ///
    /// ```
    /// use thrum::__derive::{ContentField, ContentInput};
    /// let value = u32::decode(ContentInput::new("7")).unwrap();
    /// assert_eq!(value, 7);
    /// ```
    fn decode(input: ContentInput<'_>) -> Result<Self>;
    /// A value of this type as RON, to show how one is written. None for a type whose values only
    /// the game knows, such as the ID of a record.
    ///
    /// ```
    /// use thrum::__derive::ContentField;
    /// assert_eq!(<(thrum::Num, bool)>::sample().unwrap(), "(1.5, true)");
    /// ```
    fn sample() -> Option<String> {
        None
    }
    ///
    /// ```
    /// use thrum::__derive::{ContentField, FieldCheck};
    /// fn check(value: &mut u32, fields: &mut FieldCheck) -> thrum::Result { value.check(fields) }
    /// ```
    fn check(&mut self, _: &mut FieldCheck<'_>) -> Result {
        Ok(())
    }
    ///
    /// ```
    /// use thrum::__derive::{ContentField, FieldCheck};
    /// fn check(value: &u32, fields: &mut FieldCheck) -> thrum::Result { value.references(fields) }
    /// ```
    fn references(&self, _: &mut FieldCheck<'_>) -> Result {
        Ok(())
    }
}

/// A record or a variant as RON writes it, from its name and its fields' names and values.
///
/// ```
/// let fields = [(Some("score"), Some("3".to_owned()))];
/// assert_eq!(thrum::__derive::written("Ended", &fields).unwrap(), "Ended(score: 3)");
/// ```
#[doc(hidden)]
pub fn written(name: &str, fields: &[(Option<&str>, Option<String>)]) -> Option<String> {
    if fields.is_empty() {
        return Some(name.to_owned());
    }
    let fields = fields.iter().map(|(field, value)| {
        let value = value.as_ref()?;
        Some(field.map_or_else(|| value.clone(), |field| format!("{field}: {value}")))
    });
    Some(format!(
        "{name}({})",
        fields.collect::<Option<Vec<_>>>()?.join(", ")
    ))
}

enum Stage<'a> {
    Bind {
        key: u128,
        tiles: &'a mut BTreeMap<u128, Tilemap>,
        tile_names: &'a mut BTreeMap<u128, String>,
    },
    Validate(&'a Catalog),
    GameValidators(&'a Catalog),
}

#[doc(hidden)]
///
/// ```
/// use thrum::__derive::FieldCheck;
/// fn check(fields: &mut FieldCheck) -> thrum::Result { fields.field("speed", |_| Ok(())) }
/// ```
pub struct FieldCheck<'a> {
    source: &'a str,
    path: String,
    stage: Stage<'a>,
    glyphs: Option<&'a dyn Fn(char) -> bool>,
}

impl<'a> FieldCheck<'a> {
    pub(super) fn bind(
        source: &'a str,
        key: u128,
        tiles: &'a mut BTreeMap<u128, Tilemap>,
        tile_names: &'a mut BTreeMap<u128, String>,
        glyphs: Option<&'a dyn Fn(char) -> bool>,
    ) -> Self {
        Self {
            source,
            path: String::new(),
            stage: Stage::Bind {
                key,
                tiles,
                tile_names,
            },
            glyphs,
        }
    }

    pub(super) fn validate(source: &'a str, catalog: &'a Catalog) -> Self {
        Self {
            source,
            path: String::new(),
            stage: Stage::Validate(catalog),
            glyphs: None,
        }
    }

    pub(super) fn game_validators(source: &'a str, catalog: &'a Catalog) -> Self {
        Self {
            stage: Stage::GameValidators(catalog),
            ..Self::validate(source, catalog)
        }
    }

    /// Run a record's validator in the final startup pass.
    ///
    /// # Errors
    /// The record's validator refused its value.
    ///
    /// ```
    /// use thrum::{ContentType, __derive::FieldCheck};
    /// fn check(value: &impl ContentType, fields: &FieldCheck) -> thrum::Result {
    ///     fields.record(value)
    /// }
    /// ```
    pub fn record(&self, value: &impl ContentType) -> Result {
        if self.path.is_empty() {
            return Ok(()); // The catalog calls the root's validator directly.
        }
        self.validate_record(value)
    }

    pub(super) fn validate_record(&self, value: &impl ContentType) -> Result {
        let Stage::GameValidators(catalog) = &self.stage else {
            return Ok(());
        };
        value.validate(catalog).map_err(|error| {
            let (object, cause) = match error {
                Error::Invalid { object, cause, .. } => {
                    let field = if self.path.is_empty() {
                        object
                    } else {
                        format!("{}.{object}", self.path)
                    };
                    (format!("{} field {field}", self.source), cause)
                }
                other @ Error::Refused(_) => {
                    let object = if self.path.is_empty() {
                        self.source.to_owned()
                    } else {
                        self.location()
                    };
                    (object, other.to_string())
                }
            };
            Error::refused(
                "T0605",
                object,
                cause,
                "Correct the record to meet the content validator.",
            )
        })
    }

    ///
    /// ```
    /// use thrum::__derive::FieldCheck;
    /// fn check(fields: &mut FieldCheck) -> thrum::Result { fields.field("speed", |_| Ok(())) }
    /// ```
    ///
    /// # Errors
    /// The supplied check refused this field.
    pub fn field(&mut self, field: &str, check: impl FnOnce(&mut Self) -> Result) -> Result {
        let end = self.path.len();
        if end > 0 {
            self.path.push('.');
        }
        self.path.push_str(field);
        let result = check(self);
        self.path.truncate(end);
        result
    }

    fn index(&mut self, index: usize, check: impl FnOnce(&mut Self) -> Result) -> Result {
        use std::fmt::Write;
        let end = self.path.len();
        write!(&mut self.path, "[{index}]").expect("string formatting");
        let result = check(self);
        self.path.truncate(end);
        result
    }

    fn location(&self) -> String {
        format!("{} field {}", self.source, self.path)
    }

    pub(crate) fn map(&mut self, map: &mut Tilemap) -> Result {
        if let Some(glyphs) = self.glyphs {
            check_glyphs(map, glyphs, || self.location())?;
        }
        if let Stage::Bind {
            key,
            tiles,
            tile_names,
        } = &mut self.stage
        {
            let location = format!("{} field {}", self.source, self.path);
            let key = crate::data::schema_hash(*key, self.path.as_bytes());
            map.bind(key);
            tiles.insert(key, map.clone());
            tile_names.insert(key, location);
        }
        Ok(())
    }

    fn id<T: ContentType>(&self, id: Id<T>) -> Result {
        if let Stage::Validate(catalog) = &self.stage {
            catalog.check_key(TypeId::of::<T>(), id.key, || self.location())?;
        }
        Ok(())
    }
}

pub(super) fn check_glyphs(
    map: &Tilemap,
    names: &dyn Fn(char) -> bool,
    location: impl FnOnce() -> String,
) -> Result {
    for (cell, glyph) in map.cells() {
        if glyph != ' ' && !names(glyph) {
            return Err(Error::refused(
                "T0604",
                location(),
                format!("unknown glyph {glyph:?} at cell {cell:?}"),
                "Declare this glyph in the scene's Tileset or replace it in the map.",
            ));
        }
    }
    Ok(())
}

macro_rules! serde_fields {
    ($sample:literal: $($ty:ty),+) => {$(
        impl ContentField for $ty {
            fn decode(input: ContentInput<'_>) -> Result<Self> {
                input.parse()
            }
            fn sample() -> Option<String> {
                Some($sample.into())
            }
        }
    )+};
}

serde_fields!("()": ());
serde_fields!("true": bool);
serde_fields!("'a'": char);
serde_fields!("\"name\"": String);
serde_fields!("3": u8, u16, u32, u64, u128, i8, i16, i32, i64, i128);

impl ContentField for Num {
    fn sample() -> Option<String> {
        Some("1.5".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let value: f32 = input.parse()?;
        if value.is_finite() {
            Ok(num(value))
        } else {
            Err(input.error("T0601", "expected a finite decimal"))
        }
    }
}

impl ContentField for Seconds {
    fn sample() -> Option<String> {
        Some("2.5".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let value: f64 = input.parse()?;
        if value.is_finite() && value >= 0.0 {
            Ok(seconds(value))
        } else {
            Err(input.error("T0601", "expected a finite, nonnegative duration"))
        }
    }
}

impl ContentField for Vec2 {
    fn sample() -> Option<String> {
        Some("(1.5, 2.0)".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let shape = ContentShape::Tuple(2);
        let fields = input.fields("", shape)?;
        fields.check(shape)?;
        Ok(vec2(fields.indexed::<Num>(0)?, fields.indexed::<Num>(1)?))
    }
}

impl ContentField for Vec3 {
    fn sample() -> Option<String> {
        Some("(1.5, 2.0, 3.0)".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let shape = ContentShape::Tuple(3);
        let fields = input.fields("", shape)?;
        fields.check(shape)?;
        Ok(vec3(
            fields.indexed::<Num>(0)?,
            fields.indexed::<Num>(1)?,
            fields.indexed::<Num>(2)?,
        ))
    }
}

impl ContentField for Angle {
    fn sample() -> Option<String> {
        Some("Degrees(90.0)".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let (kind, fields) = input.variant(
            "Angle",
            &[
                ("Degrees", ContentShape::Tuple(1)),
                ("Turns", ContentShape::Tuple(1)),
            ],
        )?;
        let number = fields.indexed::<Num>(0)?;
        Ok(if kind == 0 {
            Self::degrees(number)
        } else {
            Self::turns(number)
        })
    }
}

impl ContentField for Rot3 {
    fn sample() -> Option<String> {
        Angle::sample()
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        Angle::decode(input).map(Self::about_y)
    }
}

impl ContentField for TickNumber {
    fn sample() -> Option<String> {
        u64::sample()
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        input.parse().map(Self)
    }
}

impl ContentField for PhaseClock {
    fn sample() -> Option<String> {
        Some("(elapsed: 2.5, remaining: None)".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let shape = ContentShape::Named(&["elapsed", "remaining"]);
        let fields = input.fields("PhaseClock", shape)?;
        fields.check(shape)?;
        let clock = Self::at(fields.named::<Seconds>("elapsed")?);
        Ok(match fields.named::<Option<Seconds>>("remaining")? {
            Some(left) => clock.ending_in(left),
            None => clock,
        })
    }
}

impl ContentField for Timer {
    fn sample() -> Option<String> {
        Some("Idle".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        input.variant("Timer", &[("Idle", ContentShape::Unit)])?;
        Ok(Self::IDLE)
    }
}

impl ContentField for Cooldown {
    fn sample() -> Option<String> {
        Some("Ready".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        input.variant("Cooldown", &[("Ready", ContentShape::Unit)])?;
        Ok(Self::READY)
    }
}

impl ContentField for Side {
    fn sample() -> Option<String> {
        Some("Left".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let (variant, _) = input.variant(
            "Side",
            &[("Left", ContentShape::Unit), ("Right", ContentShape::Unit)],
        )?;
        Ok(if variant == 0 {
            Self::Left
        } else {
            Self::Right
        })
    }
}

impl ContentField for Layer {
    fn sample() -> Option<String> {
        String::sample()
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let name: String = input.parse()?;
        Ok(Self::new(&name))
    }
}

impl ContentField for Mark {
    fn sample() -> Option<String> {
        String::sample()
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let name: String = input.parse()?;
        Ok(Self::from_name(&name))
    }
}

impl ContentField for Part {
    fn sample() -> Option<String> {
        String::sample()
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let name: String = input.parse()?;
        Ok(Self::from_name(&name))
    }
}

impl<const N: usize> ContentField for Text<N> {
    fn sample() -> Option<String> {
        Some(if N < 4 { "\"\"" } else { "\"name\"" }.into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let value: String = input.parse()?;
        Ok(Self::from(value.as_str()))
    }
}

impl<T: ContentField> ContentField for Option<T> {
    fn sample() -> Option<String> {
        Some(T::sample().map_or("None".into(), |some| format!("Some({some})")))
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        input.option()
    }
    fn check(&mut self, check: &mut FieldCheck<'_>) -> Result {
        self.as_mut().map_or(Ok(()), |value| value.check(check))
    }
    fn references(&self, check: &mut FieldCheck<'_>) -> Result {
        self.as_ref()
            .map_or(Ok(()), |value| value.references(check))
    }
}

impl<T: ContentField> ContentField for Vec<T> {
    fn sample() -> Option<String> {
        Some(format!("[{}]", T::sample().unwrap_or_default()))
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        input.sequence()
    }
    fn check(&mut self, check: &mut FieldCheck<'_>) -> Result {
        self.iter_mut()
            .enumerate()
            .try_for_each(|(index, value)| check.index(index, |check| value.check(check)))
    }
    fn references(&self, check: &mut FieldCheck<'_>) -> Result {
        self.iter()
            .enumerate()
            .try_for_each(|(index, value)| check.index(index, |check| value.references(check)))
    }
}

impl<T: ContentField, const N: usize> ContentField for [T; N] {
    fn sample() -> Option<String> {
        Some(format!("[{}]", vec![T::sample()?; N].join(", ")))
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        input.array()
    }
    fn check(&mut self, check: &mut FieldCheck<'_>) -> Result {
        self.iter_mut()
            .enumerate()
            .try_for_each(|(index, value)| check.index(index, |check| value.check(check)))
    }
    fn references(&self, check: &mut FieldCheck<'_>) -> Result {
        self.iter()
            .enumerate()
            .try_for_each(|(index, value)| check.index(index, |check| value.references(check)))
    }
}

macro_rules! tuple_fields {
    ($($($ty:ident $index:tt),+);+ $(;)?) => {$(
        impl<$($ty: ContentField),+> ContentField for ($($ty,)+) {
            fn sample() -> Option<String> {
                Some(format!("({})", [$($ty::sample()?),+].join(", ")))
            }
            fn decode(input: ContentInput<'_>) -> Result<Self> {
                let shape = ContentShape::Tuple([$(stringify!($index)),+].len());
                let fields = input.fields("", shape)?;
                fields.check(shape)?;
                Ok(($(fields.indexed::<$ty>($index)?,)+))
            }
            fn check(&mut self, check: &mut FieldCheck<'_>) -> Result {
                $(check.index($index, |check| self.$index.check(check))?;)+
                Ok(())
            }
            fn references(&self, check: &mut FieldCheck<'_>) -> Result {
                $(check.index($index, |check| self.$index.references(check))?;)+
                Ok(())
            }
        }
    )+};
}

tuple_fields!(
    A 0;
    A 0, B 1;
    A 0, B 1, C 2;
    A 0, B 1, C 2, D 3;
    A 0, B 1, C 2, D 3, E 4;
    A 0, B 1, C 2, D 3, E 4, F 5;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10;
    A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11;
);

impl<T: ContentType> ContentField for Id<T> {
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let name: String = input.parse()?;
        RECORD_NAMES.with(|names| {
            names
                .borrow_mut()
                .insert((TypeId::of::<T>(), Self::new(&name).key), name.clone())
        });
        Ok(Self {
            key: Self::new(&name).key,
            marker: PhantomData,
        })
    }
    fn references(&self, check: &mut FieldCheck<'_>) -> Result {
        RECORD_NAMES.with(|names| {
            if let Some(name) = names.borrow().get(&(TypeId::of::<T>(), self.key))
                && let Stage::Validate(catalog) = &check.stage
            {
                catalog.check_id(TypeId::of::<T>(), name, &check.location())
            } else {
                check.id(*self)
            }
        })
    }
}

thread_local! {
    static RECORD_NAMES: std::cell::RefCell<BTreeMap<(TypeId, u128), String>> = const {
        std::cell::RefCell::new(BTreeMap::new())
    };
}

pub(super) fn scope<R>(run: impl FnOnce() -> R) -> R {
    struct Restore(BTreeMap<(TypeId, u128), String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            RECORD_NAMES.with(|slot| slot.replace(std::mem::take(&mut self.0)));
        }
    }
    let _restore = Restore(RECORD_NAMES.with(|names| names.replace(BTreeMap::new())));
    run()
}

impl<N: crate::prefab::Fields + crate::Data> ContentField for crate::Prefab<N> {
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let name: String = input.parse()?;
        Self::content_name(&name).map_err(|cause| input.error("T0603", cause))
    }
}

impl ContentField for Tilemap {
    fn sample() -> Option<String> {
        Some("[\"\"]".into())
    }
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let rows: Vec<String> = input.parse()?;
        Ok(Self::from_rows(rows))
    }
    fn check(&mut self, check: &mut FieldCheck<'_>) -> Result {
        check.map(self)
    }
}

impl<T: ContentField, const N: usize> ContentField for crate::List<T, N> {
    fn sample() -> Option<String> {
        Some("[]".into())
    }
    fn decode(value: ContentInput<'_>) -> Result<Self> {
        let mut list = Self::new();
        for item in value.sequence()? {
            if !list.push(item) {
                return Err(value.error("T0601", format!("this list holds at most {N} entries")));
            }
        }
        Ok(list)
    }

    fn check(&mut self, check: &mut FieldCheck<'_>) -> Result {
        self.iter_mut()
            .enumerate()
            .try_for_each(|(index, item)| check.index(index, |check| item.check(check)))
    }

    fn references(&self, check: &mut FieldCheck<'_>) -> Result {
        self.iter()
            .enumerate()
            .try_for_each(|(index, item)| check.index(index, |check| item.references(check)))
    }
}
