use crate::block::component::record_player_component::RecordPlayerComponent;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::Stored;
use crate::level::player_data::{item_from_nbt, item_to_nbt};
use crate::player::persistence::{item_stack, stored_item};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::prelude::{Component, Res};

const RECORD_KEY: &str = "RecordItem";
const TICKS_PLAYING_KEY: &str = "TicksPlaying";
const PLAYLIST_POSITION_KEY: &str = "PlaylistPosition";

#[derive(Component, Clone, Debug, PartialEq)]
pub struct Record {
    pub disc: ItemStack,
    pub ticks_playing: i64,
    pub playlist_position: Option<i32>,
    original: Option<nbtx::Compound>,
}

impl Record {
    pub fn new(disc: ItemStack) -> Self {
        Self {
            disc,
            ticks_playing: 0,
            playlist_position: None,
            original: None,
        }
    }

    pub fn finished(&self, duration_ticks: i64) -> bool {
        self.ticks_playing >= duration_ticks
    }

    pub fn advance(&mut self, duration_ticks: i64) -> bool {
        if self.finished(duration_ticks) {
            return false;
        }
        self.ticks_playing += 1;
        self.finished(duration_ticks)
    }

    pub fn load(_: &RecordPlayerComponent, stored: &Stored, items: Res<ItemRegistry>) -> Option<Self> {
        let Some(nbtx::Value::Compound(tag)) = stored.get(RECORD_KEY) else {
            return None;
        };
        let disc = item_stack(&item_from_nbt(tag)?, &items, &|tag| stored.resolve_block_tag(tag))?;
        let ticks_playing = match stored.get(TICKS_PLAYING_KEY) {
            Some(nbtx::Value::Long(ticks)) => *ticks,
            _ => 0,
        };
        let playlist_position = match stored.get(PLAYLIST_POSITION_KEY) {
            Some(nbtx::Value::Int(position)) => Some(*position),
            _ => None,
        };
        Some(Self {
            disc,
            ticks_playing,
            playlist_position,
            original: Some(tag.clone()),
        })
    }

    pub fn save(&self, tag: &mut nbtx::Compound, (items, blocks): (Res<ItemRegistry>, Res<BlockRegistry>)) {
        let saved = match &self.original {
            Some(original) => Some(original.clone()),
            None => stored_item(&self.disc, &items, &blocks).map(|item| item_to_nbt(&item)),
        };
        if let Some(saved) = saved {
            tag.insert(RECORD_KEY.into(), nbtx::Value::Compound(saved));
        }
        if self.ticks_playing != 0 {
            tag.insert(TICKS_PLAYING_KEY.into(), nbtx::Value::Long(self.ticks_playing));
        }
        if let Some(position) = self.playlist_position {
            tag.insert(PLAYLIST_POSITION_KEY.into(), nbtx::Value::Int(position));
        }
    }
}
