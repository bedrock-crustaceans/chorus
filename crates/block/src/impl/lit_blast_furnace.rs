use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::furnace_component::{FurnaceComponent, FurnaceType};
use crate::component::inventory_component::InventoryComponent;
use crate::component::light_emission_component::LightEmissionComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::pick_item_component::PickItemComponent;
use crate::component::support_component::SupportComponent;
use crate::component::window_component::{WindowComponent, WindowKind};
use crate::const_block;
use crate::state::common::MINECRAFT_CARDINAL_DIRECTION;

pub static LIT_BLAST_FURNACE: BlockDefinition = const_block! {
    identifier: block_id::LIT_BLAST_FURNACE,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        PickItemComponent { item: block_id::BLAST_FURNACE },
        BlockEntityComponent::movable("BlastFurnace"),
        InventoryComponent::furnace(),
        WindowComponent { window: WindowKind::BlastFurnace, opening: None },
        FurnaceComponent {
            kind: FurnaceType::Blast,
            lit: true,
            unlit_block: block_id::BLAST_FURNACE,
            lit_block: block_id::LIT_BLAST_FURNACE,
        },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightEmissionComponent { emission: 13 },
        MineableComponent::hardness(3.5),
        SupportComponent::ALL,
    ],
    permutations: [],
};
