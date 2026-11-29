use crate::block::state::block_state::BlockState;
use crate::item::item_stack::ItemStack;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;

const PLACEMENT_STATES: [&str; 8] = [
    "facing_direction",
    "minecraft:cardinal_direction",
    "minecraft:facing_direction",
    "open_bit",
    "weirdo_direction",
    "upside_down_bit",
    "top_slot_bit",
    "direction",
];

/// Resolves the item a block hands out when it is picked. Block and item share the identifier.
pub fn picked_item(blocks: &BlockRegistry, items: &ItemRegistry, block_id: i32) -> Option<ItemStack> {
    let permutation = blocks.get_permutation(block_id)?;
    let identifier = permutation.get_identifier();
    let identifier = identifier
        .strip_prefix("minecraft:lit_")
        .map(|rest| format!("minecraft:{rest}"))
        .filter(|unlit| items.get(unlit).is_some())
        .unwrap_or_else(|| identifier.to_string());
    let id = items.get(&identifier)?;
    let block_runtime_id = if identifier == crate::block::block_id::BED {
        0
    } else {
        let kept: Vec<(&str, BlockState)> = permutation
            .get_states()
            .iter()
            .filter(|(name, _)| !PLACEMENT_STATES.contains(&name.as_ref()))
            .map(|(name, value)| (name.as_ref(), value.clone()))
            .collect();
        blocks.get_block_id_with_states(&identifier, &kept).or_else(|| blocks.get_block_id(&identifier)).unwrap_or(block_id)
    };

    Some(ItemStack {
        id,
        count: 1,
        meta: 0,
        block_runtime_id,
        data: None,
    })
}
