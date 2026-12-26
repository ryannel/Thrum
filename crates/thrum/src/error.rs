use crate::{made::Made, names::as_reached};
use std::{borrow::Cow, fmt};

/// The reason a game description, rule or test operation was refused.
/// ```
/// let error = thrum::Error::invalid("health", "must be positive");
/// assert!(error.to_string().contains("health"));
/// ```
pub enum Error {
    /// A game value failed the rule's validation.
    /// ```
    /// assert!(matches!(thrum::Error::invalid("speed", "too high"), thrum::Error::Invalid { .. }));
    /// ```
    Invalid {
        /// The invalid value.
        /// ```
        /// if let thrum::Error::Invalid { object, .. } = thrum::Error::invalid("speed", "too high") {
        ///     assert_eq!(object, "speed");
        /// }
        /// ```
        object: String,
        /// The reason the value was refused.
        /// ```
        /// if let thrum::Error::Invalid { cause, .. } = thrum::Error::invalid("speed", "too high") {
        ///     assert_eq!(cause, "too high");
        /// }
        /// ```
        cause: String,
        /// Where the game refused it. It prints the same in every build.
        /// ```
        /// if let thrum::Error::Invalid { made, .. } = thrum::Error::invalid("speed", "too high") {
        ///     assert_eq!(format!("{made:?}"), "Made");
        /// }
        /// ```
        #[doc(hidden)]
        made: Box<Made>,
    },
    /// A game description or operation must be corrected before retrying.
    /// ```
    /// use thrum::{Error, Game, Scene};
    /// let game = Game::new("Example").scene(|_: &mut Scene| {}).test().unwrap();
    /// let error = game.single::<()>().unwrap_err();
    /// assert!(matches!(error, Error::Refused(_)));
    /// ```
    Refused(
        /// The message, including the stable code and remedy.
        /// ```
        /// use thrum::{Diagnostic, Error, Game, Scene};
        /// let game = Game::new("Example").scene(|_: &mut Scene| {}).test().unwrap();
        /// let Error::Refused(diagnostic): Error = game.single::<()>().unwrap_err() else {
        ///     panic!("expected a harness refusal");
        /// };
        /// let _: Diagnostic = diagnostic;
        /// ```
        Diagnostic,
    ),
}

/// A named game error and its remedy.
/// ```
/// use thrum::{Diagnostic, Error, Game, Scene};
/// let game = Game::new("Example").scene(|_: &mut Scene| {}).test().unwrap();
/// let Error::Refused(diagnostic) = game.single::<()>().unwrap_err() else {
///     panic!("expected a harness refusal");
/// };
/// let diagnostic: Diagnostic = diagnostic;
/// assert!(format!("{diagnostic:?}").contains("T0304"));
/// ```
#[derive(Debug)]
pub struct Diagnostic {
    pub(crate) code: &'static str,
    pub(crate) object: String,
    pub(crate) cause: String,
    pub(crate) remedy: Cow<'static, str>,
    pub(crate) made: Box<Made>,
    /// The line a panic names, which has no caller to track.
    pub(crate) line: Option<Box<crate::fault::Written>>,
    /// The rule or the frame function that this ended.
    pub(crate) fault: Option<Box<crate::fault::Fault>>,
}

/// The outcome of a game operation.
/// ```
/// let result: thrum::Result<i32> = Ok(3);
/// assert_eq!(result.unwrap(), 3);
/// ```
pub type Result<T = ()> = std::result::Result<T, Error>;

impl Error {
    /// Refuse an invalid game value from a rule.
    /// ```
    /// assert!(thrum::Error::invalid("score", "overflow").to_string().contains("overflow"));
    /// ```
    #[cfg_attr(feature = "dev", track_caller)]
    pub fn invalid(object: impl Into<String>, cause: impl Into<String>) -> Self {
        #[cfg(feature = "dev")]
        crate::fault::refused();
        Self::Invalid {
            object: as_reached(object.into()),
            cause: as_reached(cause.into()),
            made: Box::new(Made::here()),
        }
    }

    /// A stable identifier for the mistake and its remedy.
    /// ```
    /// assert_eq!(thrum::Error::invalid("score", "overflow").code(), "T0401");
    /// ```
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid { .. } => "T0401",
            Self::Refused(diagnostic) => diagnostic.code,
        }
    }

    /// The same error, made in this line of the game when it was the engine that made it.
    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn here(self) -> Self {
        self.made_in(Made::here())
    }

    /// The same error, about something that this line of the game made.
    #[cfg_attr(
        not(feature = "dev"),
        expect(
            unused_mut,
            unused_variables,
            clippy::missing_const_for_fn,
            reason = "only dev knows the line"
        )
    )]
    pub(crate) fn made_in(mut self, line: Made) -> Self {
        #[cfg(feature = "dev")]
        {
            let (Self::Invalid { made, .. } | Self::Refused(Diagnostic { made, .. })) = &mut self;
            if made.line().is_none() {
                **made = line;
            }
        }
        self
    }

    /// What was refused and why, for a message that has a code and a remedy of its own.
    pub(crate) fn why(&self) -> String {
        let (Self::Invalid { object, cause, .. } | Self::Refused(Diagnostic { object, cause, .. })) =
            self;
        if object.is_empty() {
            return cause.clone();
        }
        format!("{object}: {cause}")
    }

    #[cfg_attr(feature = "dev", track_caller)]
    pub(crate) fn refused(
        code: &'static str,
        object: impl Into<String>,
        cause: impl Into<String>,
        remedy: impl Into<Cow<'static, str>>,
    ) -> Self {
        #[cfg(feature = "dev")]
        crate::fault::refused();
        Self::Refused(Diagnostic {
            code,
            object: as_reached(object.into()),
            cause: as_reached(cause.into()),
            remedy: remedy.into(),
            made: Box::new(Made::here()),
            line: None,
            fault: None,
        })
    }
}

impl Error {
    /// What is wrong, without where and what to do about it.
    pub(crate) fn cause(&self) -> &str {
        match self {
            Self::Invalid { cause, .. } | Self::Refused(Diagnostic { cause, .. }) => cause,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { object, cause, .. } => {
                write!(
                    output,
                    "{}: {object}: {cause}. Correct the value and retry.",
                    self.code()
                )
            }
            Self::Refused(Diagnostic {
                code,
                object,
                cause,
                remedy,
                fault,
                ..
            }) => {
                write!(output, "{code}: ")?;
                if let Some(fault) = fault {
                    write!(output, "{fault}: ")?;
                }
                if !object.is_empty() || fault.is_none() {
                    write!(output, "{object}: ")?;
                }
                write!(output, "{cause}. {remedy}")
            }
        }
    }
}

/// The message itself. Rust ends a program whose `main` returns an error with its `Debug`, so
/// whoever started a game reads this one, and an `unwrap` in a test shows it too.
impl fmt::Debug for Error {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, output)
    }
}

impl std::error::Error for Error {}

/// Refuse a name the running game does not have, naming the closest ones it does.
pub(crate) fn unknown_name<'a>(
    kind: &str,
    name: &str,
    known: impl IntoIterator<Item = &'a str>,
) -> Error {
    const SHOWN: usize = 5;
    let last = |name: &str| name.rsplit("::").next().unwrap_or(name).to_lowercase();
    let asked = last(name);
    let mut known: Vec<_> = known
        .into_iter()
        .map(|known| {
            let candidate = last(known);
            // A short name that happens to sit inside a longer word says nothing about it.
            let within = asked.contains(&candidate) && candidate.len() * 2 > asked.len();
            let apart = !(candidate.contains(&asked) || within);
            (apart, edit_distance(&asked, &candidate), known)
        })
        .collect();
    known.sort_unstable();
    known.dedup();
    let total = known.len();
    let nearest: Vec<_> = known.iter().take(SHOWN).map(|row| row.2).collect();
    Error::invalid(
        name,
        if nearest.is_empty() {
            format!("no {kind} by that name, and this game has none")
        } else if total <= SHOWN {
            format!(
                "no {kind} by that name. This game has {}",
                nearest.join(", ")
            )
        } else {
            format!(
                "no {kind} by that name. The nearest of {total} are {}",
                nearest.join(", ")
            )
        },
    )
}

pub(crate) fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (index, a) in left.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = index + 1;
        for (column, b) in right.iter().enumerate() {
            let replaced = diagonal + usize::from(a != *b);
            diagonal = row[column + 1];
            row[column + 1] = replaced.min(diagonal + 1).min(row[column] + 1);
        }
    }
    row[right.len()]
}
