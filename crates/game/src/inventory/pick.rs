use crate::block::BlockId;
use crate::block::component::pick_item_component::PickItemComponent;
use crate::block::component::placed_by_item_component::PlacedByItemComponent;
use crate::item::item_stack::ItemStack;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;

/// Resolves the item a block hands out when it is picked, carrying the block state the item has in the creative inventory.
pub fn picked_item(blocks: &BlockRegistry, items: &ItemRegistry, block_id: BlockId) -> Option<ItemStack> {
    let permutation = blocks.get_permutation(block_id)?;
    let identifier = permutation.get_identifier();
    let placed_by = blocks.component::<PlacedByItemComponent>(block_id).map(|placed| placed.item.as_ref());
    let item = blocks.component::<PickItemComponent>(block_id).map(|pick| pick.item.as_ref()).or(placed_by).unwrap_or(identifier);
    let id = items.get(item)?;
    let own_block = (placed_by.is_none() && item == identifier).then(|| blocks.get_block_id(item)).flatten().map(BlockId::raw);

    Some(ItemStack {
        id,
        count: 1,
        meta: 0,
        block_runtime_id: items.block_runtime_id(id).or(own_block).unwrap_or(0),
        data: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::state::block_state::BlockState;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use chorus_vanilla_data::VanillaBlocks;

    #[test]
    fn picking_gives_the_creative_form_of_the_block_item() {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let (blocks, items) = (world.resource::<BlockRegistry>(), world.resource::<ItemRegistry>());
        let pick = |identifier: &str, states: &[(&str, BlockState)]| {
            let block = if states.is_empty() {
                blocks.get_block_id(identifier)
            } else {
                blocks.get_block_id_with_states(identifier, states)
            }
            .unwrap();
            let stack = picked_item(blocks, items, block).unwrap();
            (items.identifier(stack.id).unwrap().to_string(), stack.block_runtime_id)
        };
        let furnace = (String::from("minecraft:furnace"), blocks.get_block_id("minecraft:furnace").unwrap().raw());
        let north = [("minecraft:cardinal_direction", BlockState::Enum("north".into()))];
        assert_eq!(pick("minecraft:lit_furnace", &north), furnace);
        assert_eq!(pick("minecraft:furnace", &north), furnace);
        assert_eq!(pick("minecraft:lit_pumpkin", &north).0, "minecraft:lit_pumpkin");
        assert_eq!(pick("minecraft:redstone_wire", &[]), (String::from("minecraft:redstone"), 0));
        assert_eq!(pick("minecraft:bed", &[]), (String::from("minecraft:bed"), 0));
    }
}
