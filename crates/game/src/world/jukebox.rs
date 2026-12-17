use crate::block::component::record_player_component::RecordPlayerComponent;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::Stored;
use crate::level::player_data::{item_from_nbt, item_to_nbt};
use crate::player::persistence::{item_stack, stored_item};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::prelude::{Component, Res};

const RECORD_KEY: &str = "RecordItem";

#[derive(Component, Clone, Debug, PartialEq)]
pub struct Record {
    pub disc: ItemStack,
    original: Option<nbtx::Compound>,
}

impl Record {
    pub fn new(disc: ItemStack) -> Self {
        Self { disc, original: None }
    }

    pub fn load(_: &RecordPlayerComponent, stored: &Stored, items: Res<ItemRegistry>) -> Option<Self> {
        let Some(nbtx::Value::Compound(tag)) = stored.get(RECORD_KEY) else {
            return None;
        };
        let disc = item_stack(&item_from_nbt(tag)?, &items, &|tag| stored.resolve_block_tag(tag))?;
        Some(Self { disc, original: Some(tag.clone()) })
    }

    pub fn save(&self, tag: &mut nbtx::Compound, (items, blocks): (Res<ItemRegistry>, Res<BlockRegistry>)) {
        let saved = match &self.original {
            Some(original) => Some(original.clone()),
            None => stored_item(&self.disc, &items, &blocks).map(|item| item_to_nbt(&item)),
        };
        if let Some(saved) = saved {
            tag.insert(RECORD_KEY.into(), nbtx::Value::Compound(saved));
        }
    }
}
