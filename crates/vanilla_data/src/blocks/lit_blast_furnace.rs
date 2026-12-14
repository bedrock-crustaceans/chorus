use crate::block_id;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::cube_shaped_component::CubeShapedComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::furnace_component::{FurnaceComponent, FurnaceType};
use chorus_block::component::inventory_component::InventoryComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::pick_item_component::PickItemComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;
use chorus_block::state::common::MINECRAFT_CARDINAL_DIRECTION;

pub static LIT_BLAST_FURNACE: BlockDefinition = const_block! {
    identifier: block_id::LIT_BLAST_FURNACE,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        ExplosionResistanceComponent { resistance: 3.5 },
        PickItemComponent { item: block_id::BLAST_FURNACE },
        BlockEntityComponent::movable("BlastFurnace"),
        InventoryComponent::furnace(),
        WindowComponent { window: window_kind::BLAST_FURNACE, opening: None },
        FurnaceComponent {
            kind: FurnaceType::Blast,
            lit: true,
            unlit_block: block_id::BLAST_FURNACE,
            lit_block: block_id::LIT_BLAST_FURNACE,
        },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightEmissionComponent { emission: 13 },
        MineableComponent::hardness(3.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        CubeShapedComponent,
    ],
    permutations: [],
};
