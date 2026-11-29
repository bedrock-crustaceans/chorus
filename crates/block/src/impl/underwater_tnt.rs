use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::explosive_component::ExplosiveComponent;
use crate::component::flammable_component::FlammableComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::placed_by_item_component::PlacedByItemComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::state::common::EXPLODE_BIT;

pub static UNDERWATER_TNT: BlockDefinition = const_block! {
    identifier: block_id::UNDERWATER_TNT,
    states: [EXPLODE_BIT],
    components: [
        ExplosiveComponent { radius: 4.0, fuse: 80 },
        PlacedByItemComponent { item: "minecraft:underwater_tnt" },
        InteractableComponent::with_items(&["minecraft:flint_and_steel", "minecraft:fire_charge"]),
        RedstoneComponent::new(RedstoneDevice::Tnt),
        MapColorComponent { r: 255, g: 0, b: 0, a: 255 },
        FlammableComponent { catch_chance: 15, destroy_chance: 100 },
        MineableComponent::hardness(0.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
