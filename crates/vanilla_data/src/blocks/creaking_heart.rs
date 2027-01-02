use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::state::common::{CREAKING_HEART_STATE, NATURAL, PILLAR_AXIS};
use chorus_block::{const_block, const_permutation};

pub static CREAKING_HEART: BlockDefinition = const_block! {
    identifier: block_id::CREAKING_HEART,
    states: [CREAKING_HEART_STATE, NATURAL, PILLAR_AXIS],
    components: [
        placement::PILLAR,
        BlockEntityComponent::movable("CreakingHeart"),
        ExplosionResistanceComponent { resistance: 10.0 },
        MapColorComponent { r: 216, g: 127, b: 51, a: 255 },
        MoveableComponent { movement: Movement::None, sticky: false },
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [
        const_permutation! {
            condition: |it| (it["creaking_heart_state"] == "dormant") || (it["creaking_heart_state"] == "awake"),
            components: [LightEmissionComponent { emission: 15 }]
        },
    ],
};
