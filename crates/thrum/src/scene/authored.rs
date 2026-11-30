use std::marker::PhantomData;

use crate::{
    Error, Result,
    content::{ContentField, ContentFields},
};

/// A field type in a scene definition that may accept an authored value.
///
/// ```
/// let _field = thrum::__derive::SceneField::<u32>::default();
/// ```
#[doc(hidden)]
pub struct SceneField<T>(PhantomData<fn() -> T>);

impl<T> Default for SceneField<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

/// Resolve an authored scene field, allowing optional defaults.
///
/// ```
/// use thrum::__derive::{ReadSceneField, SceneField};
/// fn read(fields: &thrum::__derive::ContentFields<'_>) -> thrum::Result<u32> {
///     (&&SceneField::<u32>::default()).named(fields, "score")
/// }
/// ```
#[doc(hidden)]
pub trait ReadSceneField<T> {
    /// Read the named field or its default when available.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape, ReadSceneField, SceneField};
    /// let fields = ContentInput::new("(score: 3)").fields("Play", ContentShape::Named(&["score"])).unwrap();
    /// assert_eq!((&&SceneField::<u32>::default()).named(&fields, "score").unwrap(), 3);
    /// ```
    ///
    /// # Errors
    /// The field is required or cannot be decoded.
    fn named(self, fields: &ContentFields<'_>, name: &str) -> Result<T>;

    /// Read the positional field of a tuple scene.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape, ReadSceneField, SceneField};
    /// let fields = ContentInput::new("(3,)").fields("Play", ContentShape::Tuple(1)).unwrap();
    /// assert_eq!((&&SceneField::<u32>::default()).indexed(&fields, 0).unwrap(), 3);
    /// ```
    ///
    /// # Errors
    /// The field is required or cannot be decoded.
    fn indexed(self, fields: &ContentFields<'_>, index: usize) -> Result<T>;
}

impl<T: ContentField + Default> ReadSceneField<T> for &&SceneField<T> {
    fn named(self, fields: &ContentFields<'_>, name: &str) -> Result<T> {
        fields.optional(name).map(Option::unwrap_or_default)
    }

    fn indexed(self, fields: &ContentFields<'_>, index: usize) -> Result<T> {
        fields.indexed(index)
    }
}

impl<T: ContentField> ReadSceneField<T> for &SceneField<T> {
    fn named(self, fields: &ContentFields<'_>, name: &str) -> Result<T> {
        fields.named(name)
    }

    fn indexed(self, fields: &ContentFields<'_>, index: usize) -> Result<T> {
        fields.indexed(index)
    }
}

impl<T> ReadSceneField<T> for SceneField<T> {
    fn named(self, _: &ContentFields<'_>, name: &str) -> Result<T> {
        Err(not_authored(name))
    }

    fn indexed(self, _: &ContentFields<'_>, index: usize) -> Result<T> {
        Err(not_authored(&index.to_string()))
    }
}

impl<T> Copy for SceneField<T> {}
impl<T> Clone for SceneField<T> {
    fn clone(&self) -> Self {
        *self
    }
}

fn not_authored(name: &str) -> Error {
    Error::invalid(name, "this scene field cannot be read from RON")
}
