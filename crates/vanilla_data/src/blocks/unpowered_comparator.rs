use crate::block_id;
use crate::placement;
use crate::signal;
use crate::survival;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::placed_by_item_component::PlacedByItemComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CARDINAL_DIRECTION, OUTPUT_LIT_BIT, OUTPUT_SUBTRACT_BIT};
use glam::Vec3;

pub static UNPOWERED_COMPARATOR: BlockDefinition = const_block! {
    identifier: block_id::UNPOWERED_COMPARATOR,
    states: [MINECRAFT_CARDINAL_DIRECTION, OUTPUT_LIT_BIT, OUTPUT_SUBTRACT_BIT],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        BlockEntityComponent::new("Comparator"),
        PlacedByItemComponent::new("minecraft:comparator"),
        signal::COMPARATOR,
        signal::reaction::COMPARATOR,
        placement::DIODE,
        SurvivalComponent::new(survival::FLOOR, Unmet::Break),
        InteractableComponent::always(),
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.125, 1.0)),
        liquid::CONTAINS_AND_BROKEN_BY_WATER,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.125, 1.0)),
        UpdateComponent::Instant,
    ],
    permutations: [],
};
