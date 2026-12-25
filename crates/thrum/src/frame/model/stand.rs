//! How a model is held at its place, in the one byte that a world writes for it.
use crate::{
    Data,
    data::{DataReader, DataWriter, InvalidData},
};

/// Whether a model stands on its foot, and whether it is only as solid as the box around it.
///
/// This was a `bool`, and worlds, saves and matches know it as one. A model that asks for no box is
/// written as it always was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stand {
    pub(crate) on_foot: bool,
    pub(crate) boxed: bool,
    /// Whether it is solid and not seen, which only a level file asks for.
    pub(crate) unseen: bool,
}

impl Data for Stand {
    const SCHEMA: &'static str = <bool as Data>::SCHEMA;
    const MAX_ENCODED_BYTES: usize = 1;

    fn same_encoding(&self, other: &Self) -> bool {
        self == other
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        let byte = u8::from(self.on_foot) | u8::from(self.boxed) << 1 | u8::from(self.unseen) << 2;
        byte.write(writer);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        match u8::read(reader)? {
            held @ 0..8 => Ok(Self {
                on_foot: held & 1 != 0,
                boxed: held & 2 != 0,
                unseen: held & 4 != 0,
            }),
            _ => Err(InvalidData),
        }
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        match (self.on_foot, self.boxed) {
            (on_foot, false) => on_foot.into(),
            (true, true) => "standing, as a box".into(),
            (false, true) => "as a box".into(),
        }
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        let boxed = |on_foot| Self {
            on_foot,
            boxed: true,
            unseen: false,
        };
        match value.as_str() {
            Some("standing, as a box") => Ok(boxed(true)),
            Some("as a box") => Ok(boxed(false)),
            _ => bool::dev_decode(value).map(|on_foot| Self {
                on_foot,
                boxed: false,
                unseen: false,
            }),
        }
    }
}
