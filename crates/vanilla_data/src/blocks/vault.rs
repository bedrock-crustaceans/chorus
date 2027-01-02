use crate::block_id;
use crate::placement;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CARDINAL_DIRECTION, OMINOUS, VAULT_STATE};

pub static VAULT: BlockDefinition = const_block! {
    identifier: block_id::VAULT,
    states: [MINECRAFT_CARDINAL_DIRECTION, OMINOUS, VAULT_STATE],
    components: [
        placement::FACING_PLAYER,
        BlockEntityComponent::movable("Vault"),
        ExplosionResistanceComponent { resistance: 50.0 },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        TagsComponent::new(&[CowArc::Static("not_feature_replaceable")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
