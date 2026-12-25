//! The grass that stands on a soil.
use std::fmt;

use super::soil::{Soil, SoilAsset};
use crate::{Color, Data, Num, num};

/// What was said of the grass on a soil. Whatever was not is as meadow grass has it.
#[derive(Data, Copy)]
pub(crate) struct Grass {
    /// How tall it stands in metres, and zero for none.
    height: Option<Num>,
    thick: Option<Num>,
    dry: Option<Num>,
    flowers: Option<Flowers>,
}

#[derive(Data, Copy)]
struct Flowers {
    colour: Color,
    /// How many there are on a square metre.
    many: Num,
}

impl Grass {
    /// How tall meadow grass stands, in metres.
    const TALL: Num = num(0.4);
    /// How much of it is dead.
    const DRY: Num = num(0.2);
    /// The tallest there can be, in metres.
    const TALLEST: f32 = 2.5;
    /// The most flowers on a square metre.
    const MOST: i32 = 60;
}

impl fmt::Display for Grass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut apart = "";
        for (name, number) in [
            ("grass", self.height),
            ("thick", self.thick),
            ("dry", self.dry),
        ] {
            if let Some(number) = number {
                write!(f, "{apart}{name}({})", number.float())?;
                apart = " ";
            }
        }
        if let Some(flowers) = &self.flowers {
            let colour = flowers.colour.0.map(Num::float);
            write!(f, "{apart}flowers({colour:?}, {})", flowers.many.float())?;
        }
        Ok(())
    }
}

/// Grass as it is drawn.
#[cfg(feature = "play")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grown {
    pub(crate) height: f32,
    pub(crate) thick: f32,
    pub(crate) dry: f32,
    /// A flower's colour, and how many there are on a square metre.
    pub(crate) flowers: Option<([f32; 3], f32)>,
}

impl Soil {
    fn with_grass(mut self, say: impl FnOnce(&mut Grass)) -> Self {
        let mut grass = self.grass.unwrap_or(Grass {
            height: None,
            thick: None,
            dry: None,
            flowers: None,
        });
        say(&mut grass);
        self.grass = Some(grass);
        self
    }

    /// Let grass so many metres tall stand on it, or none with 0. [`SoilAsset::GRASS`] has 0.4 m
    /// until it is told otherwise, and any other soil has none.
    ///
    /// Its blades are as green as the soil they stand on, or as meadow grass where that is not
    /// green. The wind of the scene's [`Weather`](crate::Weather) bends them, and they part round
    /// whatever walks through. No rule can feel them.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _hay = Soil::new(SoilAsset::GRASS).grass(0.9);
    /// let _lawn = Soil::new(SoilAsset::GRASS).grass(0);
    /// let _dune = Soil::new(SoilAsset::SAND).above(4, 9).grass(0.6).thick(0.2);
    /// ```
    #[must_use]
    pub fn grass(self, height: impl Into<Num>) -> Self {
        let height = height.into();
        self.with_grass(|grass| grass.height = Some(height))
    }

    /// Say how thick its grass stands, from 0 to 1 for a meadow as thick as there is. It is 1 until
    /// then.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _heath = Soil::new(SoilAsset::GRASS).thick(0.3);
    /// ```
    #[must_use]
    pub fn thick(self, share: impl Into<Num>) -> Self {
        let share = share.into();
        self.with_grass(|grass| grass.thick = Some(share))
    }

    /// Say how much of its grass is dead straw, from 0 in spring to 1 at the end of a dry summer.
    /// It is 0.2 until then.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _savanna = Soil::new(SoilAsset::GRASS).grass(0.8).dry(0.9);
    /// ```
    #[must_use]
    pub fn dry(self, share: impl Into<Num>) -> Self {
        let share = share.into();
        self.with_grass(|grass| grass.dry = Some(share))
    }

    /// Let flowers of a colour stand in its grass, so many on a square metre and up to 60.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _spring = Soil::new(SoilAsset::GRASS).flowers(Color::hex(0xf2c91d), 8);
    /// ```
    #[must_use]
    pub fn flowers(self, colour: impl Into<Color>, on_a_square_metre: impl Into<Num>) -> Self {
        let (colour, many) = (colour.into(), on_a_square_metre.into());
        self.with_grass(|grass| grass.flowers = Some(Flowers { colour, many }))
    }

    /// How tall the grass on it is, in metres, or none.
    fn grass_height(&self) -> Option<Num> {
        let said = self.grass.and_then(|grass| grass.height);
        let own = || (self.made_of == SoilAsset::GRASS).then_some(Grass::TALL);
        said.or_else(own).filter(|height| *height > 0)
    }

    /// What is wrong with what was said of its grass.
    pub(super) fn grass_fault(&self) -> Option<String> {
        let grass = self.grass?;
        let soil = self.made_of;
        let many = grass.flowers.map(|flowers| flowers.many);
        let ranges = [
            ("grass", grass.height, Grass::TALLEST),
            ("thick", grass.thick, 1.0),
            ("dry", grass.dry, 1.0),
            ("flowers", many, Grass::MOST as f32),
        ];
        for (name, number, most) in ranges {
            if let Some(number) = number.map(Num::float)
                && !(0.0..=most).contains(&number)
            {
                return Some(format!("{soil} has {name}({number}), from 0 to {most}"));
            }
        }
        let said = [
            ("thick", grass.thick.is_some()),
            ("dry", grass.dry.is_some()),
            ("flowers", grass.flowers.is_some()),
        ];
        let (name, _) = said.into_iter().find(|(_, said)| *said)?;
        let bare = grass.height.is_none() && self.grass_height().is_none();
        bare.then(|| format!("{soil} says {name} of its grass and has none; add .grass(0.4)"))
    }

    /// The grass that stands on it.
    #[cfg(feature = "play")]
    pub(crate) fn grown(&self) -> Option<Grown> {
        let height = self.grass_height()?;
        let said = self.grass;
        let or = |said: Option<Num>, own: Num| said.unwrap_or(own).float();
        let flowers = said.and_then(|grass| grass.flowers).map(|flowers| {
            let [r, g, b, _] = flowers.colour.0.map(Num::float);
            ([r, g, b], flowers.many.float())
        });
        Some(Grown {
            height: height.float(),
            thick: or(said.and_then(|grass| grass.thick), Num::ONE),
            dry: or(said.and_then(|grass| grass.dry), Grass::DRY),
            flowers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soil_that_is_grass_grows_it_and_another_grows_what_it_is_told() {
        let height = |soil: &Soil| soil.grass_height().map(Num::float);
        assert_eq!(height(&Soil::new(SoilAsset::GRASS)), Some(0.4));
        assert_eq!(height(&Soil::new(SoilAsset::GRASS).dry(1)), Some(0.4));
        assert_eq!(height(&Soil::new(SoilAsset::GRASS).grass(0)), None);
        assert_eq!(height(&Soil::new(SoilAsset::SAND)), None);
        assert_eq!(height(&Soil::new(Color::GREEN).grass(0.5)), Some(0.5));
    }

    #[test]
    fn grass_that_cannot_be_names_the_number() {
        let fault = |soil: Soil| soil.fault().unwrap_or_default();
        assert_eq!(
            fault(
                Soil::new(SoilAsset::GRASS)
                    .grass(2)
                    .flowers(Color::WHITE, 6)
            ),
            ""
        );
        let tall = fault(Soil::new(SoilAsset::GRASS).grass(40));
        assert!(tall.contains("grass(40), from 0 to 2.5"), "{tall}");
        let thick = fault(Soil::new(SoilAsset::GRASS).thick(-1));
        assert!(thick.contains("thick(-1), from 0 to 1"), "{thick}");
        let bare = fault(Soil::new(SoilAsset::MUD).flowers(Color::WHITE, 6));
        assert!(bare.contains("add .grass(0.4)"), "{bare}");
        // One that is told to have none may keep the rest of its line.
        assert_eq!(fault(Soil::new(SoilAsset::GRASS).grass(0).dry(1)), "");
    }

    #[test]
    fn what_is_said_of_grass_reads_as_it_was_written() {
        let soil = Soil::new(SoilAsset::GRASS).above(9, 12).grass(0.5).dry(1);
        let written = format!("{soil:?}");
        assert!(
            written.ends_with("above(9, 12) grass(0.5) dry(1)"),
            "{written}"
        );
    }
}
