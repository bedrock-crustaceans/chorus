use crate::block_id;
use crate::placement;
use crate::signal;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::piston_arm_component::PistonArmComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::FACING_DIRECTION;

pub static STICKY_PISTON: BlockDefinition = const_block! {
    identifier: block_id::STICKY_PISTON,
    states: [FACING_DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        ExplosionResistanceComponent { resistance: 1.5 },
        BlockEntityComponent::movable("PistonArm"),
        signal::STICKY_PISTON,
        PistonArmComponent,
        placement::PISTON,
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightDampeningComponent { dampening: 15 },
        MineableComponent::hardness(1.5),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
