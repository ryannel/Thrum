//! What stands on the screen, in words: for the reader of a player who does not see it, and for the
//! system's own keyboard. The shell hands it on, and sends back what was asked of it.

/// What stands on the screen at one time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spoken {
    /// Every part, in the order it is read.
    pub parts: Vec<SpokenPart>,
    /// The control the keys work.
    pub focus: Option<u64>,
    /// The field letters go to, and how many of its letters stand before the caret.
    pub writing: Option<(u64, usize)>,
    /// The title of the menu that takes the controls from play, while there is one.
    pub menu: Option<String>,
}

impl Spoken {
    /// The part with this identity.
    pub fn part(&self, id: u64) -> Option<&SpokenPart> {
        self.parts.iter().find(|part| part.id == id)
    }
}

/// One text, picture or control.
#[derive(Clone, Debug, PartialEq)]
pub struct SpokenPart {
    /// The same from one time to the next for the same part.
    pub id: u64,
    /// What it is.
    pub role: SpokenRole,
    /// What it is called: a text's own words, a control's name, what a picture shows.
    pub words: String,
    /// What more it says: a slider's value, a card's detail.
    pub value: Option<String>,
    /// Whether it can be worked.
    pub enabled: bool,
    /// Whether it is the chosen one of several.
    pub chosen: bool,
    /// Its left and top edge, width and height, in output pixels.
    pub bounds: [f64; 4],
}

/// What a part of a screen is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpokenRole {
    /// Words.
    Text,
    /// The words over what follows.
    Heading,
    /// Something to look at.
    Picture,
    /// Something to press.
    Button,
    /// Something to turn on and off, and whether it is on.
    Switch(bool),
    /// A value between two others.
    Slider {
        /// The least it can be.
        low: f64,
        /// The most it can be.
        high: f64,
        /// What it is.
        now: f64,
    },
    /// One of several, changed a step at a time.
    Choice,
    /// A line to write in.
    Field,
    /// How full something is, from nothing to one.
    Meter(f64),
}

impl SpokenRole {
    /// Whether a player can work it.
    pub const fn works(self) -> bool {
        matches!(
            self,
            Self::Button | Self::Switch(_) | Self::Slider { .. } | Self::Choice | Self::Field
        )
    }
}

/// What a reader or the system's own keyboard asks of a part.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Press it.
    Press(u64),
    /// Have the keys work it.
    Focus(u64),
    /// Move its value by so many steps.
    Step(u64, i16),
    /// Have it hold this text, with the caret after so many letters.
    Write(u64, String, usize),
    /// The player is done writing in it.
    Enter(u64),
}
