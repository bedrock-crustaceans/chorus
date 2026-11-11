use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Harp = 0,
    BassDrum = 1,
    Snare = 2,
    Hat = 3,
    Bass = 4,
    Flute = 5,
    Bell = 6,
    Guitar = 7,
    Chime = 8,
    Xylophone = 9,
    IronXylophone = 10,
    CowBell = 11,
    Didgeridoo = 12,
    Bit = 13,
    Banjo = 14,
    Pling = 15,
}

#[derive(Clone, Copy, Debug)]
pub struct NoteInstrumentComponent {
    pub instrument: Instrument,
}

impl BlockComponent for NoteInstrumentComponent {}
