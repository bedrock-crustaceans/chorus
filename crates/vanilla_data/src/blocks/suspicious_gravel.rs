use crate::block_id;
use crate::neighbor;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::gravity_component::GravityComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::{BRUSHED_PROGRESS, HANGING};
use chorus_block::tick::{FallingTick, TickComponent};

pub static SUSPICIOUS_GRAVEL: BlockDefinition = const_block! {
    identifier: block_id::SUSPICIOUS_GRAVEL,
    states: [BRUSHED_PROGRESS, HANGING],
    components: [
        GravityComponent,
        neighbor::FALLS,
        TickComponent::new(2, &FallingTick),
        ExplosionResistanceComponent { resistance: 0.25 },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(0.25),
        TagsComponent::new(&[CowArc::Static("gravel"), CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
