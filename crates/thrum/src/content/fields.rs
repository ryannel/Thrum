use std::{any::TypeId, collections::BTreeMap, marker::PhantomData};

use crate::{Angle, Error, Num, Result, Seconds, Tilemap, Vec2, Vec3, num, seconds, vec2, vec3};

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

enum Stage<'a> {
    Bind {
        key: u128,
        tiles: &'a mut BTreeMap<u128, Tilemap>,
    },
    Validate(&'a Catalog),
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
        glyphs: &'a dyn Fn(char) -> bool,
    ) -> Self {
        Self {
            source,
            path: String::new(),
            stage: Stage::Bind { key, tiles },
            glyphs: Some(glyphs),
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
        for (cell, glyph) in map.cells() {
            if glyph != ' ' && self.glyphs.is_some_and(|names| !names(glyph)) {
                return Err(Error::refused(
                    "T0604",
                    self.location(),
                    format!("unknown glyph {glyph:?} at cell {cell:?}"),
                    "Declare this glyph in the scene's Tileset or replace it in the map.",
                ));
            }
        }
        if let Stage::Bind { key, tiles } = &mut self.stage {
            let key = crate::data::schema_hash(*key, self.path.as_bytes());
            map.bind(key);
            tiles.insert(key, map.clone());
        }
        Ok(())
    }

    fn id<T: ContentType>(&self, id: Id<T>) -> Result {
        if let Stage::Validate(catalog) = &self.stage
            && catalog.read::<T>().by_id(id).is_none()
        {
            return Err(Error::refused(
                "T0602",
                self.location(),
                format!(
                    "the record ID does not name an existing {}",
                    std::any::type_name::<T>()
                ),
                "Use the name of an existing RON record or add that record.",
            ));
        }
        Ok(())
    }
}

macro_rules! serde_fields {
    ($($ty:ty),+ $(,)?) => {$(
        impl ContentField for $ty {
            fn decode(input: ContentInput<'_>) -> Result<Self> {
                input.parse()
            }
        }
    )+};
}

serde_fields!(
    (),
    bool,
    char,
    String,
    u8,
    u16,
    u32,
    u64,
    u128,
    i8,
    i16,
    i32,
    i64,
    i128
);

impl ContentField for Num {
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
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let shape = ContentShape::Tuple(2);
        let fields = input.fields("", shape)?;
        fields.check(shape)?;
        Ok(vec2(fields.indexed::<Num>(0)?, fields.indexed::<Num>(1)?))
    }
}

impl ContentField for Vec3 {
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

impl<T: ContentField> ContentField for Option<T> {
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
    fn decode(input: ContentInput<'_>) -> Result<Self> {
        let rows: Vec<String> = input.parse()?;
        Ok(Self::from_rows(rows))
    }
    fn check(&mut self, check: &mut FieldCheck<'_>) -> Result {
        check.map(self)
    }
}
