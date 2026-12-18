use crate::block_id;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::bed_component::BedComponent;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::bounce_component::BounceComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::fall_damage_component::FallDamageComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::placed_by_item_component::PlacedByItemComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{DIRECTION, HEAD_PIECE_BIT, OCCUPIED_BIT};
use glam::Vec3;

pub static BED: BlockDefinition = const_block! {
    identifier: block_id::BED,
    states: [DIRECTION, HEAD_PIECE_BIT, OCCUPIED_BIT],
    components: [
        BlockEntityComponent::movable("Bed"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.2 },
        FallDamageComponent { multiplier: 0.5 },
        PlacedByItemComponent::new("minecraft:bed"),
        BedComponent,
        InteractableComponent::always(),
        BounceComponent { bounciness: 0.75 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5625, 1.0)),
        liquid::CONTAINS_WATER,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.5625, 1.0)),
        UpdateComponent::Instant,
    ],
    permutations: [],
};
