use super::entities::{Emission, Note, PistonArm};
use crate::block::BlockId;
use crate::core::math::enums::block_face::BlockFace;
use atomicow::CowArc;
use glam::IVec3;

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Break(IVec3),
    SetBlock(IVec3, BlockId),
    SetNote(IVec3, Note),
    SetPiston(IVec3, PistonArm),
    Schedule { position: IVec3, delay: i64, priority: i8 },
    Sound { position: IVec3, name: CowArc<'static, str>, data: SoundData },
    ComparatorOutput { position: IVec3, signal: u8 },
    Emit { position: IVec3, emission: Emission },
    Shove(PistonMotion),
    Ignite(IVec3),
    SetMoving(Moving),
    FinishMoving(IVec3),
    Launch { from: IVec3, facing: BlockFace, dropper: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundData {
    Block,
    Value(i32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PistonMotion {
    pub piston: IVec3,
    pub facing: BlockFace,
    pub expanding: bool,
    pub sticky: bool,
    pub blocks: Vec<(IVec3, BlockId)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moving {
    pub position: IVec3,
    pub from: IVec3,
    pub block: BlockId,
    pub piston: IVec3,
    pub expanding: bool,
}

#[derive(Default, Debug)]
pub struct Effects {
    list: Vec<Effect>,
}

impl Effects {
    pub fn set_note(&mut self, position: IVec3, note: Note) {
        self.list.push(Effect::SetNote(position, note));
    }

    pub fn set_piston(&mut self, position: IVec3, piston: PistonArm) {
        self.list.push(Effect::SetPiston(position, piston));
    }

    pub fn set_block(&mut self, position: IVec3, block_id: BlockId) {
        self.list.push(Effect::SetBlock(position, block_id));
    }

    pub fn break_block(&mut self, position: IVec3) {
        self.list.push(Effect::Break(position));
    }

    pub fn schedule(&mut self, position: IVec3, delay: i64) {
        self.schedule_prioritized(position, delay, 0);
    }

    pub fn schedule_prioritized(&mut self, position: IVec3, delay: i64, priority: i8) {
        self.list.push(Effect::Schedule { position, delay, priority });
    }

    pub fn sound(&mut self, position: IVec3, name: impl Into<CowArc<'static, str>>, data: SoundData) {
        self.list.push(Effect::Sound { position, name: name.into(), data });
    }

    pub fn comparator_output(&mut self, position: IVec3, signal: u8) {
        self.list.push(Effect::ComparatorOutput { position, signal });
    }

    pub fn emit(&mut self, position: IVec3, level: u8, until: i64) {
        self.list.push(Effect::Emit {
            position,
            emission: Emission { level, until },
        });
    }

    pub fn shove(&mut self, motion: PistonMotion) {
        self.list.push(Effect::Shove(motion));
    }

    pub fn set_moving(&mut self, moving: Moving) {
        self.list.push(Effect::SetMoving(moving));
    }

    pub fn finish_moving(&mut self, position: IVec3) {
        self.list.push(Effect::FinishMoving(position));
    }

    pub fn ignite(&mut self, position: IVec3) {
        self.list.push(Effect::Ignite(position));
    }

    pub fn launch(&mut self, from: IVec3, facing: BlockFace, dropper: bool) {
        self.list.push(Effect::Launch { from, facing, dropper });
    }

    pub fn drain(&mut self) -> std::vec::Drain<'_, Effect> {
        self.list.drain(..)
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn as_slice(&self) -> &[Effect] {
        &self.list
    }
}
