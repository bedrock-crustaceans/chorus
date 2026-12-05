use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CARDINAL_DIRECTION, OMINOUS, VAULT_STATE};

pub static VAULT: BlockDefinition = const_block! {
    identifier: block_id::VAULT,
    states: [MINECRAFT_CARDINAL_DIRECTION, OMINOUS, VAULT_STATE],
    components: [
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        SupportComponent::ALL,
    ],
    permutations: [],
};
