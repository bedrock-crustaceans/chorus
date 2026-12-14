use crate::block_id;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::experience_drop_component::ExperienceDropComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::pick_item_component::PickItemComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;

pub static LIT_DEEPSLATE_REDSTONE_ORE: BlockDefinition = const_block! {
    identifier: block_id::LIT_DEEPSLATE_REDSTONE_ORE,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 3.0 },
        PickItemComponent::new(block_id::DEEPSLATE_REDSTONE_ORE),
        ExperienceDropComponent { min: 1, max: 5 },
        MapColorComponent { r: 100, g: 100, b: 100, a: 255 },
        LightEmissionComponent { emission: 9 },
        MineableComponent::hardness(4.5),
        TagsComponent::new(&[CowArc::Static("diamond_pick_diggable"), CowArc::Static("iron_pick_diggable"), CowArc::Static("minecraft:iron_tier_destructible"), CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
