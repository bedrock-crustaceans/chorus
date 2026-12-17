use crate::block_id;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::{OMINOUS, TRIAL_SPAWNER_STATE};
use glam::Vec3;

pub static TRIAL_SPAWNER: BlockDefinition = const_block! {
    identifier: block_id::TRIAL_SPAWNER,
    states: [OMINOUS, TRIAL_SPAWNER_STATE],
    components: [
        BlockEntityComponent::movable("TrialSpawner"),
        ExplosionResistanceComponent { resistance: 50.0 },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("not_feature_replaceable")]),
        SupportComponent::ALL,
        SelectionBoxComponent::new(Vec3::new(0.0001, 0.0001, 0.0001), Vec3::new(0.9998, 0.9998, 0.9998)),
    ],
    permutations: [],
};
