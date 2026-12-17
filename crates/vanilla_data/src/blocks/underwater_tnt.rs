use crate::block_id;
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::explosive_component::ExplosiveComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::placed_by_item_component::PlacedByItemComponent;
use chorus_block::component::redstone_conductivity_component::RedstoneConductivityComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::signal_component::SignalComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::const_block;
use chorus_block::state::common::EXPLODE_BIT;

pub static UNDERWATER_TNT: BlockDefinition = const_block! {
    identifier: block_id::UNDERWATER_TNT,
    states: [EXPLODE_BIT],
    components: [
        RedstoneConductivityComponent { conductor: false },
        ExplosionResistanceComponent { resistance: 0.0 },
        ExplosiveComponent { radius: 4.0, fuse: 80 },
        PlacedByItemComponent::new("minecraft:underwater_tnt"),
        InteractableComponent::with_items(&[CowArc::Static("minecraft:flint_and_steel"), CowArc::Static("minecraft:fire_charge")]),
        SignalComponent::DEVICE,
        MapColorComponent { r: 255, g: 0, b: 0, a: 255 },
        FlammableComponent { catch_chance: 15, destroy_chance: 100 },
        MineableComponent::hardness(0.0),
        SupportComponent::new(SupportFaces::ALL, support_kind::REFUSES_BUILDABLE),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
