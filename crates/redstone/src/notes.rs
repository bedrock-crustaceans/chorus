use super::effects::{Effects, SoundData};
use super::entities::Note;
use super::power::Grid;
use super::reaction::SignalContext;
use super::sound;
use crate::block::component::note_block_component::NoteBlockComponent;
use crate::block::component::note_instrument_component::NoteInstrumentComponent;
use glam::IVec3;

const HIGHEST_NOTE: i8 = 24;

fn stored(grid: &Grid, position: IVec3) -> Note {
    let note = grid.containers.note(grid.dimension, position).unwrap_or_default();
    Note {
        pitch: note.pitch.clamp(0, HIGHEST_NOTE),
        ..note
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
    let note = stored(grid, position);
    let powered = grid.is_powered(position);
    if powered == note.powered {
        return;
    }
    fx.set_note(position, Note { powered, ..note });
    if powered {
        play(grid, position, note.pitch, fx);
    }
}

pub fn tune(grid: &Grid, position: IVec3, fx: &mut Effects) {
    let note = stored(grid, position);
    let pitch = if note.pitch >= HIGHEST_NOTE { 0 } else { note.pitch + 1 };
    fx.set_note(position, Note { pitch, ..note });
    play(grid, position, pitch, fx);
}

pub fn note_block_changed(cx: &mut SignalContext, _: &NoteBlockComponent) {
    evaluate(cx.grid, cx.position, cx.fx);
}

pub fn note_block_used(cx: &mut SignalContext, _: &NoteBlockComponent) -> bool {
    tune(cx.grid, cx.position, cx.fx);
    true
}
