use super::devices::{Contacts, Environment};
use super::effects::{Effects, SoundData};
use super::power::Grid;
use super::signal::{Signal, SignalTable};
use crate::block::BlockId;
use crate::core::math::enums::block_face::BlockFace;
use bevy_ecs::prelude::Resource;
use glam::IVec3;
use rustc_hash::FxHashMap;
use std::fmt::Debug;
use std::sync::Arc;

pub trait SignalReaction: Debug + Send + Sync {
    fn input_changed(&self, _cx: &mut SignalContext) {}

    fn scheduled(&self, _cx: &mut SignalContext) {}

    fn used(&self, _cx: &mut SignalContext) -> bool {
        false
    }

    fn touched(&self, _cx: &mut SignalContext, _contacts: Contacts) {}

    fn observed(&self, _cx: &mut SignalContext) {}

    fn toggle_window(&self) -> i64 {
        0
    }
}

pub trait AnalogOutput: Debug + Send + Sync {
    fn level(&self, grid: &Grid, position: IVec3) -> u8;
}

#[derive(Resource, Default, Clone, Debug)]
pub struct SignalReactions {
    reactions: FxHashMap<String, Arc<dyn SignalReaction>>,
    analogs: FxHashMap<String, Arc<dyn AnalogOutput>>,
}

impl SignalReactions {
    pub fn register_analog(&mut self, key: impl Into<String>, analog: impl AnalogOutput + 'static) -> &mut Self {
        self.analogs.insert(key.into(), Arc::new(analog));
        self
    }

    pub fn analog(&self, key: &str) -> Option<&Arc<dyn AnalogOutput>> {
        self.analogs.get(key)
    }

    pub fn register(&mut self, key: impl Into<String>, reaction: impl SignalReaction + 'static) -> &mut Self {
        self.reactions.insert(key.into(), Arc::new(reaction));
        self
    }

    pub fn get(&self, key: &str) -> Option<&Arc<dyn SignalReaction>> {
        self.reactions.get(key)
    }

    pub fn len(&self) -> usize {
        self.reactions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.reactions.is_empty()
    }
}

pub struct SignalContext<'c, 'a> {
    pub grid: &'c Grid<'a>,
    pub position: IVec3,
    pub block: BlockId,
    pub signal: &'a Signal,
    pub now: i64,
    pub environment: Environment,
    pub contacts: Contacts,
    pub recent_toggles: usize,
    pub fx: &'c mut Effects,
}

impl<'a> SignalContext<'_, 'a> {
    pub fn signals(&self) -> &'a SignalTable {
        self.grid.blocks.signals()
    }

    pub fn is_powered(&self) -> bool {
        self.grid.is_powered(self.position)
    }

    pub fn is_powered_at(&self, position: IVec3) -> bool {
        self.grid.is_powered(position)
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        self.grid.blocks.flag(self.block, name)
    }

    pub fn number(&self, name: &str) -> Option<i32> {
        self.grid.blocks.number(self.block, name)
    }

    pub fn facing(&self) -> BlockFace {
        self.signal.facing.unwrap_or(BlockFace::Down)
    }

    pub fn is_same_kind(&self, position: IVec3) -> bool {
        let other = self.grid.signal(position);
        other.reaction.is_some() && other.reaction == self.signal.reaction
    }

    pub fn set(&mut self, block: BlockId) {
        self.fx.set_block(self.position, block);
    }

    pub fn set_flag(&mut self, name: &str, value: bool) -> bool {
        let wanted = self.signals().with_flag(self.block, name, value);
        wanted.inspect(|block| self.fx.set_block(self.position, *block)).is_some()
    }

    pub fn switch(&mut self, active: bool) {
        if let Some(block) = self.signals().with_active(self.block, active) {
            self.fx.set_block(self.position, block);
        }
    }

    pub fn schedule(&mut self, delay: i64) {
        self.fx.schedule(self.position, delay);
    }

    pub fn sound(&mut self, name: &'static str) {
        self.fx.sound(self.position, name, SoundData::Block);
    }
}
