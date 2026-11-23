use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::component::loot_component::LootComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::const_block;
use crate::tick::{GrassSpreadTick, RandomTickComponent};

pub static GRASS_BLOCK: BlockDefinition = const_block! {
    identifier: block_id::GRASS_BLOCK,
    states: [],
    components: [
        BlockMechanicComponent::new(BlockMechanic::GrassSpread { bare: block_id::DIRT }),
        RandomTickComponent::new(&GrassSpreadTick { bare: block_id::DIRT }),
        MineableComponent::hardness(0.6),
        LootComponent::item(block_id::DIRT),
        SupportComponent::ALL,
    ],
    permutations: [],
};
