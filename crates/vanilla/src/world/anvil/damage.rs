use crate::block::BlockId;
use crate::inventory::InventoryActivity;
use crate::inventory::block_window::BlockWindow;
use crate::inventory::window::OpenWindows;
use crate::level::{BlockUpdated, LevelEventRequest};
use crate::level::{DimensionAccess, DimensionAccessMut, DimensionsMut};
use crate::player::gamemode::Gamemode;
use crate::registry::block_registry::BlockRegistry;
use bedrock::protocol::v766::enums::LevelEvent;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res};
use chorus_vanilla_data::window_kind;

const CARDINAL_DIRECTION: &str = "minecraft:cardinal_direction";
const DAMAGE_CHANCE: f32 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wear {
    Used,
    Worn(BlockId),
    Broken,
}

impl Wear {
    pub fn event(self) -> LevelEvent {
        match self {
            Self::Used | Self::Worn(_) => LevelEvent::SoundAnvilUsed,
            Self::Broken => LevelEvent::SoundAnvilBroken,
        }
    }
}

pub fn next_variant(identifier: &str) -> Option<Option<&'static str>> {
    match identifier {
        "minecraft:anvil" => Some(Some("minecraft:chipped_anvil")),
        "minecraft:chipped_anvil" => Some(Some("minecraft:damaged_anvil")),
        "minecraft:damaged_anvil" => Some(None),
        _ => None,
    }
}

pub fn damaged(roll: f32, creative: bool) -> bool {
    !creative && roll < DAMAGE_CHANCE
}

pub fn wear(blocks: &BlockRegistry, block: BlockId, roll: f32, creative: bool) -> Option<Wear> {
    let permutation = blocks.get_permutation(block)?;
    let next = next_variant(permutation.get_identifier())?;
    if !damaged(roll, creative) {
        return Some(Wear::Used);
    }
    let Some(next) = next else {
        return Some(Wear::Broken);
    };
    let direction = permutation.get_state_value(CARDINAL_DIRECTION)?.clone();
    blocks.get_block_id_with_states(next, &[(CARDINAL_DIRECTION, direction)]).map(Wear::Worn)
}

pub fn wear_anvils(
    mut activity: MessageReader<InventoryActivity>,
    players: Query<(&OpenWindows, &Gamemode)>,
    windows: Query<&BlockWindow>,
    mut level: DimensionsMut,
    blocks: Res<BlockRegistry>,
    mut updated: MessageWriter<BlockUpdated>,
    mut events: MessageWriter<LevelEventRequest>,
) {
    for message in activity.read() {
        let InventoryActivity::OfferCrafted { entity, window } = message else {
            continue;
        };
        if *window != window_kind::ANVIL {
            continue;
        }
        let Ok((open, gamemode)) = players.get(*entity) else { continue };
        let Some(BlockWindow(anchor)) = open.current().and_then(|window| windows.get(window).ok()) else {
            continue;
        };
        let Some(block) = level.get_block(anchor.dimension, anchor.position.into(), 0) else { continue };
        let Some(wear) = wear(&blocks, block, rand::random(), *gamemode == Gamemode::Creative) else {
            continue;
        };
        match wear {
            Wear::Worn(next) => {
                level.set_block(anchor.dimension, anchor.position.into(), 0, next, &mut updated);
            }
            Wear::Broken => {
                level.set_block(anchor.dimension, anchor.position.into(), 0, blocks.air(), &mut updated);
            }
            Wear::Used => {}
        }
        events.write(LevelEventRequest {
            dimension: anchor.dimension,
            event_id: wear.event() as i32,
            position: anchor.position.as_vec3(),
            data: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::state::block_state::BlockState;
    use chorus_vanilla_data::VanillaBlocks;

    fn identifier(blocks: &BlockRegistry, block: BlockId) -> &str {
        blocks.get_permutation(block).unwrap().get_identifier()
    }

    fn facing(blocks: &BlockRegistry, block: BlockId) -> BlockState {
        blocks.get_permutation(block).unwrap().get_state_value(CARDINAL_DIRECTION).unwrap().clone()
    }

    fn anvil(blocks: &BlockRegistry, name: &str, direction: &str) -> BlockId {
        blocks.get_block_id_with_states(name, &[(CARDINAL_DIRECTION, BlockState::Enum(direction.to_owned().into()))]).unwrap()
    }

    #[test]
    fn only_rolls_below_the_chance_damage_the_anvil() {
        assert!(damaged(0.0, false));
        assert!(damaged(0.119, false));
        assert!(!damaged(0.12, false));
        assert!(!damaged(0.99, false));
    }

    #[test]
    fn creative_players_never_damage_the_anvil() {
        assert!(!damaged(0.0, true));
    }

    #[test]
    fn the_anvil_wears_through_chipped_and_damaged_until_it_breaks() {
        assert_eq!(next_variant("minecraft:anvil"), Some(Some("minecraft:chipped_anvil")));
        assert_eq!(next_variant("minecraft:chipped_anvil"), Some(Some("minecraft:damaged_anvil")));
        assert_eq!(next_variant("minecraft:damaged_anvil"), Some(None));
        assert_eq!(next_variant("minecraft:stone"), None);
    }

    #[test]
    fn a_damaging_roll_swaps_the_variant_and_keeps_the_direction() {
        let blocks = BlockRegistry::vanilla();
        let anvil = anvil(&blocks, "minecraft:anvil", "west");
        let Some(Wear::Worn(chipped)) = wear(&blocks, anvil, 0.0, false) else {
            panic!("the anvil wears");
        };
        assert_eq!(identifier(&blocks, chipped), "minecraft:chipped_anvil");
        assert_eq!(facing(&blocks, chipped), BlockState::Enum("west".into()));
        let Some(Wear::Worn(damaged)) = wear(&blocks, chipped, 0.0, false) else {
            panic!("the chipped anvil wears");
        };
        assert_eq!(identifier(&blocks, damaged), "minecraft:damaged_anvil");
        assert_eq!(facing(&blocks, damaged), BlockState::Enum("west".into()));
    }

    #[test]
    fn a_damaged_anvil_breaks_on_the_next_damaging_roll() {
        let blocks = BlockRegistry::vanilla();
        let damaged = anvil(&blocks, "minecraft:damaged_anvil", "north");
        assert_eq!(wear(&blocks, damaged, 0.0, false), Some(Wear::Broken));
    }

    #[test]
    fn a_roll_that_misses_or_a_creative_player_only_plays_the_use_sound() {
        let blocks = BlockRegistry::vanilla();
        let anvil = anvil(&blocks, "minecraft:anvil", "south");
        assert_eq!(wear(&blocks, anvil, 0.5, false), Some(Wear::Used));
        assert_eq!(wear(&blocks, anvil, 0.0, true), Some(Wear::Used));
    }

    #[test]
    fn other_blocks_do_not_wear() {
        let blocks = BlockRegistry::vanilla();
        let stone = blocks.get_block_id("minecraft:stone").unwrap();
        assert_eq!(wear(&blocks, stone, 0.0, false), None);
    }

    #[test]
    fn the_events_are_the_used_and_broken_sounds() {
        let blocks = BlockRegistry::vanilla();
        let chipped = anvil(&blocks, "minecraft:chipped_anvil", "east");
        assert_eq!(Wear::Used.event() as i32, 1021);
        assert_eq!(Wear::Worn(chipped).event() as i32, 1021);
        assert_eq!(Wear::Broken.event() as i32, 1020);
    }
}
