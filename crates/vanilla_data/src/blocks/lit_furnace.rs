use crate::block_id;
use crate::placement;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::furnace_component::FurnaceComponent;
use chorus_block::component::inventory_component::InventoryComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::pick_item_component::PickItemComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;
use chorus_block::state::common::MINECRAFT_CARDINAL_DIRECTION;

pub static LIT_FURNACE: BlockDefinition = const_block! {
    identifier: block_id::LIT_FURNACE,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        placement::FACING_PLAYER,
        ExplosionResistanceComponent { resistance: 3.5 },
        PickItemComponent::new(block_id::FURNACE),
        BlockEntityComponent::movable("Furnace"),
        InventoryComponent::furnace(),
        WindowComponent { window: window_kind::FURNACE, opening: None },
        FurnaceComponent::new(200, &[CowArc::Static("ore"), CowArc::Static("food"), CowArc::Static("misc")], window_kind::FURNACE, true, block_id::FURNACE, block_id::LIT_FURNACE),
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightEmissionComponent { emission: 13 },
        MineableComponent::hardness(3.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
