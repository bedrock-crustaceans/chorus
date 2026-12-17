use super::effects::{Effects, SoundData};
use super::power::Grid;
use super::reaction::SignalContext;
use super::sound;
use crate::block::component::note_block_component::NoteBlockComponent;
use crate::block::component::note_instrument_component::NoteInstrumentComponent;
use glam::IVec3;
use nbtx::{Compound, Value};

pub const NOTE_ENTITY_ID: &str = "Music";
const HIGHEST_NOTE: i8 = 24;

fn entity(position: IVec3, note: i8, powered: bool) -> Value {
    let mut tag = Compound::new();
    tag.insert("id".into(), Value::String(NOTE_ENTITY_ID.into()));
    tag.insert("x".into(), Value::Int(position.x));
    tag.insert("y".into(), Value::Int(position.y));
    tag.insert("z".into(), Value::Int(position.z));
    tag.insert("note".into(), Value::Byte(note));
    tag.insert("powered".into(), Value::Byte(powered as i8));
    Value::Compound(tag)
}

fn stored(grid: &Grid, position: IVec3) -> (i8, bool) {
    match grid.level.get_block_entity(grid.dimension, position.into()) {
        Some(Value::Compound(tag)) => {
            let note = match tag.get("note".as_bytes()) {
                Some(Value::Byte(note)) => (*note).clamp(0, HIGHEST_NOTE),
                _ => 0,
            };
            (note, matches!(tag.get("powered".as_bytes()), Some(Value::Byte(1))))
        }
        _ => (0, false),
    }
}

fn play(grid: &Grid, position: IVec3, note: i8, fx: &mut Effects) {
    if grid.block(position + IVec3::Y) == Some(grid.blocks.air()) {
        let instrument = grid
            .block(position - IVec3::Y)
            .and_then(|below| grid.registries.blocks.component::<NoteInstrumentComponent>(below))
            .map_or(0, |note| note.instrument as i32);
        fx.sound(position, sound::NOTE, SoundData::Value((instrument << 8) | note as i32));
    }
}

pub fn evaluate(grid: &Grid, position: IVec3, fx: &mut Effects) {
    let (note, was_powered) = stored(grid, position);
    let powered = grid.is_powered(position);
    if powered == was_powered {
        return;
    }
    fx.store_entity(position, entity(position, note, powered));
    if powered {
        play(grid, position, note, fx);
    }
}

pub fn tune(grid: &Grid, position: IVec3, fx: &mut Effects) {
    let (note, powered) = stored(grid, position);
    let next = if note >= HIGHEST_NOTE { 0 } else { note + 1 };
    fx.store_entity(position, entity(position, next, powered));
    play(grid, position, next, fx);
}

pub fn note_block_changed(cx: &mut SignalContext, _: &NoteBlockComponent) {
    evaluate(cx.grid, cx.position, cx.fx);
}

pub fn note_block_used(cx: &mut SignalContext, _: &NoteBlockComponent) -> bool {
    tune(cx.grid, cx.position, cx.fx);
    true
}
