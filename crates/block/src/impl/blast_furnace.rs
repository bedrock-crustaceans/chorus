use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::furnace_component::{FurnaceComponent, FurnaceType};
use crate::component::inventory_component::InventoryComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::support_component::SupportComponent;
use crate::component::window_component::{WindowComponent, WindowKind};
use crate::const_block;
use crate::state::common::MINECRAFT_CARDINAL_DIRECTION;

pub static BLAST_FURNACE: BlockDefinition = const_block! {
    identifier: block_id::BLAST_FURNACE,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        BlockEntityComponent::movable("BlastFurnace"),
        InventoryComponent::furnace(),
        WindowComponent { window: WindowKind::BlastFurnace, opening: None },
        FurnaceComponent {
            kind: FurnaceType::Blast,
            lit: false,
            unlit_block: block_id::BLAST_FURNACE,
            lit_block: block_id::LIT_BLAST_FURNACE,
        },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        MineableComponent::hardness(3.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
