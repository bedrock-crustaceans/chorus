use crate::block_id;
use crate::signal;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::pick_item_component::PickItemComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static LIT_REDSTONE_LAMP: BlockDefinition = const_block! {
    identifier: block_id::LIT_REDSTONE_LAMP,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.3 },
        PickItemComponent::new(block_id::REDSTONE_LAMP),
        signal::LIT_LAMP,
        signal::reaction::LAMP,
        LightEmissionComponent { emission: 15 },
        MineableComponent::hardness(0.3),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
