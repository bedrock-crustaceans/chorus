use crate::block_id;
use crate::tick::MAGMA_UPDATE;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::tick::{ColumnDrag, FeedsBubbleColumn, ThawsAbove};

pub static MAGMA: BlockDefinition = const_block! {
    identifier: block_id::MAGMA,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.5 },
        FeedsBubbleColumn {
            column: CowArc::Static(block_id::BUBBLE_COLUMN),
            drag: ColumnDrag::Down,
        },
        MAGMA_UPDATE,
        ThawsAbove { one_in: 8, retry: 160 },
        MapColorComponent { r: 112, g: 2, b: 0, a: 255 },
        LightEmissionComponent { emission: 3 },
        MineableComponent::hardness(0.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
