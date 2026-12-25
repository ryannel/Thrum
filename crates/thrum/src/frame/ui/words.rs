//! Words of which some are stronger, coloured or a picture, and the words a picture is known by.

use crate::{Color, SpriteAsset};

/// What a text says, where a part of it stands out: stronger, in a colour, or a picture among the
/// letters. Whatever takes words takes a plain string too.
///
/// ```
/// use thrum::prelude::*;
/// # const KEY: SpriteAsset = SpriteAsset::new("items/key");
/// fn found(mut ui: Ui) {
///     ui.bottom_center(|ui| {
///         ui.text(Words::new().plain("You found ").picture(KEY).strong(" the moon key").color(Color::GOLD));
///     });
/// }
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct Words {
    /// All of it, each picture by its words, as a reader has it.
    pub(crate) text: String,
    /// Where each part ends and how it looks. A text with none is plain.
    pub(crate) parts: Vec<Part>,
}

/// One part of a text that is not all alike.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Part {
    /// Where it ends in the text, in bytes.
    pub(crate) end: usize,
    pub(crate) strong: bool,
    pub(crate) color: Option<Color>,
    pub(crate) picture: Option<SpriteAsset>,
}

impl Words {
    /// No words yet.
    ///
    /// ```
    /// let words = thrum::Words::new().plain("Ready");
    /// ```
    pub const fn new() -> Self {
        Self {
            text: String::new(),
            parts: Vec::new(),
        }
    }

    /// Go on in the text's own weight and colour.
    ///
    /// ```
    /// let words = thrum::Words::new().strong("Ada").plain(" joined");
    /// ```
    pub fn plain(self, text: impl AsRef<str>) -> Self {
        self.part(text.as_ref(), Part::default())
    }

    /// Go on in the heavier letters of a title.
    ///
    /// ```
    /// let words = thrum::Words::new().plain("Press ").strong("Start");
    /// ```
    pub fn strong(self, text: impl AsRef<str>) -> Self {
        let strong = Part {
            strong: true,
            ..Part::default()
        };
        self.part(text.as_ref(), strong)
    }

    /// Go on with a picture as tall as a capital letter and a little more. A reader has it by its
    /// words.
    ///
    /// ```
    /// const COIN: thrum::SpriteAsset = thrum::SpriteAsset::new("items/coin");
    /// let price = thrum::Words::new().plain("12 ").picture(COIN);
    /// ```
    pub fn picture(self, picture: SpriteAsset) -> Self {
        let words = words_of(picture);
        // Something stands for it even where it has no name, so that it is drawn.
        let words = if words.is_empty() { "\u{fffc}" } else { &words };
        let part = Part {
            picture: Some(picture),
            ..Part::default()
        };
        self.part(words, part)
    }

    /// Give the last part a colour, a picture's too.
    ///
    /// ```
    /// let words = thrum::Words::new().plain("The ").strong("lava").color(thrum::Color::RED);
    /// ```
    pub fn color(mut self, color: Color) -> Self {
        if let Some(last) = self.parts.last_mut() {
            last.color = Some(color);
        }
        self
    }

    fn part(mut self, text: &str, part: Part) -> Self {
        if !text.is_empty() {
            self.text.push_str(text);
            self.parts.push(Part {
                end: self.text.len(),
                ..part
            });
        }
        self
    }

    /// Its parts, each with its words. A plain text is one.
    #[cfg_attr(
        not(feature = "ui"),
        expect(dead_code, reason = "only a laid-out interface draws parts")
    )]
    pub(crate) fn each(&self) -> impl Iterator<Item = (Part, &str)> {
        let whole = self.parts.is_empty().then(|| Part {
            end: self.text.len(),
            ..Part::default()
        });
        let mut start = 0;
        self.parts.iter().copied().chain(whole).map(move |part| {
            let words = &self.text[start..part.end];
            start = part.end;
            (part, words)
        })
    }
}

impl<T: Into<String>> From<T> for Words {
    fn from(text: T) -> Self {
        Self {
            text: text.into(),
            parts: Vec::new(),
        }
    }
}

/// The words a picture is known by: the last part of its name as somebody would say it, so
/// `items/rusty_sword` is "Rusty sword". A picture that came from saved data has no name.
pub(crate) fn words_of(picture: SpriteAsset) -> String {
    let name = picture.label.unwrap_or_default();
    let last = name.rsplit('/').next().unwrap_or_default();
    let mut words = String::with_capacity(last.len());
    for letter in last.chars() {
        match letter {
            '_' | '-' => words.push(' '),
            _ if words.is_empty() => words.extend(letter.to_uppercase()),
            _ => words.push(letter),
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_says_its_name_and_words_keep_their_parts() {
        const SWORD: SpriteAsset = SpriteAsset::new("art/items/rusty_sword");
        assert_eq!(words_of(SWORD), "Rusty sword");
        let words = Words::new()
            .plain("Take ")
            .picture(SWORD)
            .strong(" now")
            .color(Color::GOLD);
        assert_eq!(words.text, "Take Rusty sword now");
        let parts: Vec<_> = words.each().map(|(_, said)| said).collect();
        assert_eq!(parts, ["Take ", "Rusty sword", " now"]);
        assert_eq!(
            words.each().last().map(|(part, _)| part.color),
            Some(Some(Color::GOLD))
        );
        let plain = Words::from("Ready");
        assert_eq!(
            plain.each().map(|(_, said)| said).collect::<Vec<_>>(),
            ["Ready"]
        );
    }
}
