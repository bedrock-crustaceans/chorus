use crate::block_id;
use crate::survival;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::banner_component::BannerComponent;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::loot_component::LootComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::placed_by_item_component::PlacedByItemComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::GROUND_SIGN_DIRECTION;
use glam::Vec3;

pub static STANDING_BANNER: BlockDefinition = const_block! {
    identifier: block_id::STANDING_BANNER,
    states: [GROUND_SIGN_DIRECTION],
    components: [
        BannerComponent,
        BlockEntityComponent::movable("Banner"),
        PlacedByItemComponent::new("minecraft:banner"),
        LootComponent::nothing(),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 1.0 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        SurvivalComponent::new(survival::SOLID_FLOOR, Unmet::Break),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.5, 1.0, 0.5)),
        UpdateComponent::Instant,
    ],
    permutations: [],
};
