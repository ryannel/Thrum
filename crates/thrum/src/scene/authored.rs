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
///     (&&SceneField::<u32>::default()).named(fields, "score", None)
/// }
/// ```
#[doc(hidden)]
pub trait ReadSceneField<T> {
    /// Read the named field. Left out, it is what the scene's own default says, or else its type's.
    ///
    /// ```
    /// use thrum::__derive::{ContentInput, ContentShape, ReadSceneField, SceneField};
    /// let fields = ContentInput::new("(score: 3)").fields("Play", ContentShape::Named(&["score"])).unwrap();
    /// assert_eq!((&&SceneField::<u32>::default()).named(&fields, "score", None).unwrap(), 3);
    /// ```
    ///
    /// # Errors
    /// The field is required or cannot be decoded.
    fn named(self, fields: &ContentFields<'_>, name: &str, own: Option<T>) -> Result<T>;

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

    /// Say how the field is written, given its name and its type's.
    ///
    /// ```
    /// use thrum::__derive::{ReadSceneField, SceneField};
    /// let field = (&&SceneField::<u32>::default()).describe(Some("score"), "u32");
    /// assert_eq!(field.sample.unwrap(), "3");
    /// ```
    fn describe(self, name: Option<&'static str>, kind: &'static str) -> AuthoredField;
}

/// One field of a scene, as somebody who names the scene has to write it.
///
/// ```
/// use thrum::{Scene, SceneType};
/// #[derive(Scene, Default)] struct Ended { score: u32 }
/// assert_eq!(Ended::__fields()[0].kind, "u32");
/// ```
#[doc(hidden)]
#[derive(Debug)]
pub struct AuthoredField {
    /// Its name, or none in a tuple.
    ///
    /// ```
    /// fn name(field: &thrum::__derive::AuthoredField) -> Option<&str> { field.name }
    /// ```
    pub name: Option<&'static str>,
    /// Its type, as the game's Rust writes it.
    ///
    /// ```
    /// fn kind(field: &thrum::__derive::AuthoredField) -> &str { field.kind }
    /// ```
    pub kind: &'static str,
    /// A value of it, where any value can be shown.
    ///
    /// ```
    /// fn value(field: &thrum::__derive::AuthoredField) -> Option<&str> { field.sample.as_deref() }
    /// ```
    pub sample: Option<String>,
    /// Whether it may be left out.
    ///
    /// ```
    /// fn optional(field: &thrum::__derive::AuthoredField) -> bool { field.optional }
    /// ```
    pub optional: bool,
}

impl AuthoredField {
    /// It may be left out as well where the scene itself has a default.
    ///
    /// ```
    /// use thrum::__derive::{ReadSceneField, SceneField};
    /// let field = (&&SceneField::<thrum::Side>::default()).describe(Some("side"), "Side");
    /// assert!(!field.optional && field.or(true).optional);
    /// ```
    #[must_use]
    pub fn or(self, scene_has_a_default: bool) -> Self {
        Self {
            optional: self.optional || scene_has_a_default,
            ..self
        }
    }
}

/// What a scene's own `Default` says, or nothing for a scene without one.
///
/// ```
/// use thrum::__derive::{OwnDefault, SceneField};
/// assert_eq!((&SceneField::<u32>::default()).own(), Some(0));
/// ```
#[doc(hidden)]
pub trait OwnDefault<T> {
    /// Make the scene's default.
    ///
    /// ```
    /// use thrum::__derive::{OwnDefault, SceneField};
    /// struct Unsaid;
    /// assert!((&SceneField::<Unsaid>::default()).own().is_none());
    /// ```
    fn own(self) -> Option<T>;
}

impl<T: Default> OwnDefault<T> for &SceneField<T> {
    fn own(self) -> Option<T> {
        Some(T::default())
    }
}

impl<T> OwnDefault<T> for SceneField<T> {
    fn own(self) -> Option<T> {
        None
    }
}

/// Say what a scene's value was refused for, which fields it has and how one is written.
pub(crate) fn refused(label: &str, text: &str, fields: &[AuthoredField], why: &Error) -> Error {
    if fields.is_empty() {
        return Error::refused(
            "T0601",
            format!("scene {label}"),
            why.why(),
            format!("The scene has no fields, so write {label} alone."),
        );
    }
    let listed: Vec<_> = fields
        .iter()
        .map(|field| {
            let kind = field.kind;
            field
                .name
                .map_or_else(|| kind.to_owned(), |name| format!("{name}: {kind}"))
        })
        .collect();
    let listed = listed.join(", ");
    let cause = if text.contains('(') {
        format!("{}. Its fields are {listed}", why.why())
    } else {
        format!("it is entered with values, and none were given: {listed}")
    };
    let values: Vec<_> = fields
        .iter()
        .map(|field| (field.name, field.sample.clone()))
        .collect();
    let mut remedy = crate::content::written(label, &values).map_or_else(
        || format!("Give them in the parentheses of {label}(..)."),
        |example| format!("Write it as '{example}', quoted for the shell."),
    );
    if fields
        .iter()
        .any(|field| field.optional && field.name.is_some())
    {
        let all = fields.iter().all(|field| field.optional);
        remedy.push_str(if all {
            " A field that is left out takes its default."
        } else {
            " A field that has a default may be left out."
        });
    }
    Error::refused("T0601", format!("scene {label}"), cause, remedy)
}

impl<T: ContentField + Default> ReadSceneField<T> for &&SceneField<T> {
    fn describe(self, name: Option<&'static str>, kind: &'static str) -> AuthoredField {
        AuthoredField {
            name,
            kind,
            sample: T::sample(),
            optional: true,
        }
    }

    fn named(self, fields: &ContentFields<'_>, name: &str, own: Option<T>) -> Result<T> {
        let read = fields.optional(name)?;
        Ok(read.or(own).unwrap_or_default())
    }

    fn indexed(self, fields: &ContentFields<'_>, index: usize) -> Result<T> {
        fields.indexed(index)
    }
}

impl<T: ContentField> ReadSceneField<T> for &SceneField<T> {
    fn describe(self, name: Option<&'static str>, kind: &'static str) -> AuthoredField {
        AuthoredField {
            name,
            kind,
            sample: T::sample(),
            optional: false,
        }
    }

    fn named(self, fields: &ContentFields<'_>, name: &str, own: Option<T>) -> Result<T> {
        match own {
            Some(own) => Ok(fields.optional(name)?.unwrap_or(own)),
            None => fields.named(name),
        }
    }

    fn indexed(self, fields: &ContentFields<'_>, index: usize) -> Result<T> {
        fields.indexed(index)
    }
}

impl<T> ReadSceneField<T> for SceneField<T> {
    fn describe(self, name: Option<&'static str>, kind: &'static str) -> AuthoredField {
        AuthoredField {
            name,
            kind,
            sample: None,
            optional: false,
        }
    }

    fn named(self, fields: &ContentFields<'_>, name: &str, own: Option<T>) -> Result<T> {
        own.filter(|_| !fields.has(name))
            .ok_or_else(|| not_authored(name))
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
