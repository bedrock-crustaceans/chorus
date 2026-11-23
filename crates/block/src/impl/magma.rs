use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::tick::{BubbleColumnTick, TickComponent};

pub static MAGMA: BlockDefinition = const_block! {
    identifier: block_id::MAGMA,
    states: [],
    components: [
        TickComponent::new(20, &BubbleColumnTick { column: block_id::BUBBLE_COLUMN }),
        MapColorComponent { r: 112, g: 2, b: 0, a: 255 },
        LightEmissionComponent { emission: 3 },
        MineableComponent::hardness(0.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
