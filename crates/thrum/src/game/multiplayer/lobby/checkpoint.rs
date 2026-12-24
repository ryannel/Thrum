use std::sync::Arc;

use crate::{
    Data, Resource, Result, SaveType, Slot, Tick, TickNumber,
    data::{DataReader, DataWriter, InvalidData},
    game::save::{Decoder, Storage},
    rule::access::Column,
    runtime::{Authority, Candidate},
    save::{SlotBytes, params::RestoredValue},
};

// Lobby-local and never copied per picture. Leaving the scene releases the
// active state; the rollback history can retain cheap references to its bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LobbyCheckpoint {
    bytes: Arc<[u8]>,
    schema: u128,
}

const MAX: usize = 64 * 1024 + crate::save::HEADER_BYTES;

impl Data for LobbyCheckpoint {
    const SCHEMA: &'static str = "thrum::LobbyCheckpoint";
    const MAX_ENCODED_BYTES: usize = MAX + 20;

    fn same_encoding(&self, other: &Self) -> bool {
        self == other
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.schema.write(writer);
        u32::try_from(self.bytes.len())
            .expect("bounded lobby checkpoint")
            .write(writer);
        writer.digest.bytes(&self.bytes);
    }

    fn read(reader: &mut DataReader<'_, '_>) -> std::result::Result<Self, InvalidData> {
        let schema = u128::read(reader)?;
        let len = usize::try_from(u32::read(reader)?).map_err(|_| InvalidData)?;
        if len > MAX {
            return Err(InvalidData);
        }
        reader.0.charge_allocation(len).map_err(|_| InvalidData)?;
        let bytes = reader.0.read_slice(len).map_err(|_| InvalidData)?;
        Ok(Self {
            schema,
            bytes: Arc::from(bytes),
        })
    }
}

impl Resource for LobbyCheckpoint {}

impl LobbyCheckpoint {
    pub(crate) fn held(&self) -> bool {
        !self.bytes.is_empty()
    }
}

type Choose = dyn Fn(&RestoredValue) -> Result<crate::runtime::ValueRef> + Send + Sync;

pub(crate) struct Selector {
    pub(crate) name: &'static str,
    pub(crate) scene: std::any::TypeId,
    named: bool,
    choose: Box<Choose>,
}

impl Selector {
    pub(crate) fn pick(&self, save: &RestoredValue) -> Result<crate::runtime::ValueRef> {
        (self.choose)(save)
    }
}

pub(in crate::game) struct Continue {
    slot: Slot,
    decoder: Decoder,
    columns: Vec<Column>,
    pub(super) selector: Option<Selector>,
}

impl Continue {
    pub(super) fn of<T: SaveType>(slot: Slot) -> Self {
        let mut columns = Vec::new();
        T::__kept_columns(&mut columns);
        Self {
            slot,
            decoder: Decoder::of::<T>(),
            columns,
            selector: None,
        }
    }

    pub(super) fn select<T, S, F>(slot: Slot, function: F) -> Self
    where
        T: SaveType,
        S: crate::SceneType,
        F: Fn(&T) -> S + Send + Sync + 'static,
    {
        let mut result = Self::of::<T>(slot);
        result.selector = Some(Selector {
            name: crate::names::type_name::<F>(),
            scene: std::any::TypeId::of::<S>(),
            named: crate::rule::RuleIdentity::of::<F>().id().is_some(),
            choose: Box::new(move |save| {
                let typed = save.downcast_ref::<T>().ok_or_else(|| {
                    crate::Error::invalid(
                        "Continue",
                        "checkpoint type differs from its scene selector",
                    )
                })?;
                Ok(Arc::new(function(typed)))
            }),
        });
        result
    }

    pub(in crate::game) fn check(&self, module: Option<crate::RulesModule>) -> Result {
        self.slot.check()?;
        if let Some(selector) = &self.selector {
            let module = module.ok_or_else(|| {
                crate::Error::invalid(selector.name, "continues_with needs a checked rules module")
            })?;
            module.check(selector.name, selector.named, "continues_with")?;
        }
        Ok(())
    }

    pub(in crate::game) fn take_selector(&mut self) -> Option<Selector> {
        self.selector.take()
    }

    pub(in crate::game) fn manifest(&self) -> (&str, &str, u128, usize, Option<&str>) {
        (
            self.slot.name(),
            self.decoder.name,
            self.decoder.layout,
            self.decoder.max,
            self.selector.as_ref().map(|selector| selector.name),
        )
    }

    pub(in crate::game) fn register(&self, decoders: &mut Vec<Decoder>, columns: &mut Vec<Column>) {
        if !decoders.iter().any(|known| known.name == self.decoder.name) {
            decoders.push(self.decoder);
        }
        for &column in &self.columns {
            if !columns.iter().any(|known| known.key == column.key) {
                columns.push(column);
            }
        }
    }

    pub(in crate::game) fn seed(
        &self,
        authority: &mut Authority,
        storage: &mut Storage,
        report: bool,
    ) {
        if authority.state.resources.get::<LobbyCheckpoint>().is_none() {
            return;
        }
        let message = match storage.slot_bytes(self.slot) {
            Ok(None) => format!("Lobby save {}: empty slot", self.slot.name()),
            Err(error) => format!("Lobby save {}: {error}", self.slot.name()),
            Ok(Some(bytes)) => {
                let tick = lobby_tick(1, authority.program.rate());
                match (self.decoder.read)(
                    &bytes,
                    &authority.program.content,
                    &authority.program.prefabs,
                    tick,
                ) {
                    Ok(_) if bytes.0.len() <= MAX => {
                        storage
                            .starting
                            .insert(self.slot.name().into(), bytes.clone());
                        authority.state.resources.replace(LobbyCheckpoint {
                            bytes: bytes.0.into(),
                            schema: decoder_key(self.decoder),
                        });
                        format!(
                            "Lobby save {}: holding a valid checkpoint",
                            self.slot.name()
                        )
                    }
                    Ok(_) => format!(
                        "Lobby save {}: checkpoint exceeds the match limit",
                        self.slot.name()
                    ),
                    Err(error) => format!("Lobby save {}: {error}", self.slot.name()),
                }
            }
        };
        if report {
            use std::io::Write as _;
            let _reported = writeln!(std::io::stdout().lock(), "{message}");
        }
    }
}

pub(crate) fn read_checkpoint(
    authority: &Authority,
    candidate: &Candidate,
    tick: u64,
) -> Result<RestoredValue> {
    let missing = || crate::Error::invalid("Continue", "the lobby has no compatible checkpoint");
    let checkpoint = candidate
        .state
        .resources
        .get::<LobbyCheckpoint>()
        .filter(|save| save.held())
        .ok_or_else(missing)?;
    let decoder = authority
        .program
        .save_decoders
        .iter()
        .find(|&&decoder| decoder_key(decoder) == checkpoint.schema)
        .ok_or_else(missing)?;
    (decoder.read)(
        &SlotBytes(checkpoint.bytes.to_vec()),
        &authority.program.content,
        &authority.program.prefabs,
        lobby_tick(tick, authority.program.rate()),
    )
}

fn decoder_key(decoder: Decoder) -> u128 {
    crate::data::schema_id(decoder.name, &[])
}

fn lobby_tick(tick: u64, rate: u32) -> Tick {
    Tick {
        number: TickNumber(tick),
        rate,
        scene_entered: TickNumber(tick),
        phase_time: crate::Seconds::ZERO,
    }
}
