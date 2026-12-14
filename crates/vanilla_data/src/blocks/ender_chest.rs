use crate::block_id;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::inventory_component::{CHEST_SLOTS, InventoryComponent, InventorySharing};
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::placement_component::{PlacementComponent, PlacementOrientation};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::window_component::{OpeningFeedback, OpeningSounds, WindowComponent};
use chorus_block::const_block;
use chorus_block::state::common::MINECRAFT_CARDINAL_DIRECTION;
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static ENDER_CHEST: BlockDefinition = const_block! {
    identifier: block_id::ENDER_CHEST,
    states: [MINECRAFT_CARDINAL_DIRECTION],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 600.0 },
        BlockEntityComponent::movable("EnderChest"),
        InventoryComponent::storage(CHEST_SLOTS, InventorySharing::PerPlayer),
        WindowComponent { window: window_kind::ENDER_CHEST, opening: Some(OpeningFeedback::Lid(OpeningSounds::new("enderchest.open", "enderchest.closed"))) },
        PlacementComponent { orientation: PlacementOrientation::Cardinal },
        MapColorComponent { r: 112, g: 112, b: 112, a: 255 },
        LightEmissionComponent { emission: 7 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(22.5),
        MoveableComponent { movement: Movement::None, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.025, 0.0, 0.025), Vec3::new(0.95, 0.95, 0.95)),
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.025, 0.0, 0.025), Vec3::new(0.95, 0.95, 0.95)),
    ],
    permutations: [],
};
