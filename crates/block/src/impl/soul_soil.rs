use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::movement_component::MovementComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;

pub static SOUL_SOIL: BlockDefinition = const_block! {
    identifier: block_id::SOUL_SOIL,
    states: [],
    components: [
        MovementComponent {
            soul_speed_surface: true,
            ..MovementComponent::DEFAULT
        },
        MapColorComponent { r: 102, g: 76, b: 51, a: 255 },
        MineableComponent::hardness(1.0),
        SupportComponent::ALL,
    ],
    permutations: [],
};
