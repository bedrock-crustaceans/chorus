use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::interactable_component::InteractableComponent;
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::moveable_component::{MoveableComponent, Movement};
use crate::component::placed_by_item_component::PlacedByItemComponent;
use crate::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::component::solid_component::SolidComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::const_block;
use crate::state::common::{MINECRAFT_CARDINAL_DIRECTION, OUTPUT_LIT_BIT, OUTPUT_SUBTRACT_BIT};
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static UNPOWERED_COMPARATOR: BlockDefinition = const_block! {
    identifier: block_id::UNPOWERED_COMPARATOR,
    states: [MINECRAFT_CARDINAL_DIRECTION, OUTPUT_LIT_BIT, OUTPUT_SUBTRACT_BIT],
    components: [
        BlockEntityComponent::new("Comparator"),
        PlacedByItemComponent { item: "minecraft:comparator" },
        RedstoneComponent::new(RedstoneDevice::Comparator { powered: false }),
        InteractableComponent::always(),
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.125, 1.0)),
        liquid::CONTAINS_AND_BROKEN_BY_WATER,
    ],
    permutations: [],
};
