use crate::block_id;
use crate::placement;
use crate::signal;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::inventory_component::{CHEST_SLOTS, InventoryComponent, InventorySharing};
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::trapped_chest_component::TrappedChestComponent;
use chorus_block::component::window_component::{OpeningFeedback, OpeningSounds, WindowComponent};
use chorus_block::const_block;
use chorus_block::state::common::MINECRAFT_CARDINAL_DIRECTION;
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static TRAPPED_CHEST: BlockDefinition = const_block! {
    identifier: block_id::TRAPPED_CHEST,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        signal::TRAPPED_CHEST,
        TrappedChestComponent,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 2.5 },
        NoteInstrumentComponent { instrument: Instrument::Bass },
        BlockEntityComponent::movable("Chest"),
        InventoryComponent::storage(CHEST_SLOTS, InventorySharing::Paired),
        WindowComponent { window: window_kind::CHEST, opening: Some(OpeningFeedback::Lid(OpeningSounds::new("chest.open", "chest.closed"))) },
        placement::CHEST,
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(2.5),
        CollisionBoxComponent::new(Vec3::new(0.025, 0.0, 0.025), Vec3::new(0.95, 0.95, 0.95)),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.025, 0.0, 0.025), Vec3::new(0.95, 0.95, 0.95)),
    ],
    permutations: [],
};
