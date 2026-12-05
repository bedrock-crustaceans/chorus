use crate::block_id;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::const_block;

pub static UNKNOWN: BlockDefinition = const_block! {
    identifier: block_id::UNKNOWN,
    states: [],
    components: [
        SupportComponent::ALL,
    ],
    permutations: [],
};
