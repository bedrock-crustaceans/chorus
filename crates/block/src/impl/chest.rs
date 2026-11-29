use crate::block_definition::BlockDefinition;
use crate::block_id;
use crate::component::block_entity_component::BlockEntityComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::inventory_component::{CHEST_SLOTS, InventoryComponent, InventorySharing};
use crate::component::light_dampening_component::LightDampeningComponent;
use crate::component::map_color_component::MapColorComponent;
use crate::component::mineable_component::MineableComponent;
use crate::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use crate::component::placement_component::{PlacementComponent, PlacementOrientation};
use crate::component::transparent_component::TransparentComponent;
use crate::component::window_component::{OpeningFeedback, WindowComponent, WindowKind};
use crate::const_block;
use crate::state::common::MINECRAFT_CARDINAL_DIRECTION;
use crate::tick::vanilla::liquid;
use glam::Vec3;

pub static CHEST: BlockDefinition = const_block! {
    identifier: block_id::CHEST,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        NoteInstrumentComponent { instrument: Instrument::Bass },
        BlockEntityComponent::movable("Chest"),
        InventoryComponent::storage(CHEST_SLOTS, InventorySharing::Paired),
        WindowComponent { window: WindowKind::Chest, opening: Some(OpeningFeedback::Lid) },
        PlacementComponent { orientation: PlacementOrientation::Cardinal },
        TransparentComponent { transparent: true },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        LightDampeningComponent { dampening: 1 },
        MineableComponent::hardness(2.5),
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.9475, 0.875)),
        liquid::CONTAINS_WATER,
    ],
    permutations: [],
};
