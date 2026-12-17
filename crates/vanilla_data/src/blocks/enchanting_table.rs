use crate::block_id;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;
use glam::Vec3;

pub static ENCHANTING_TABLE: BlockDefinition = const_block! {
    identifier: block_id::ENCHANTING_TABLE,
    states: [],
    components: [
        BlockEntityComponent::movable("EnchantTable"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 1200.0 },
        MapColorComponent { r: 153, g: 51, b: 51, a: 255 },
        LightEmissionComponent { emission: 7 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.75, 1.0)),
        WindowComponent { window: window_kind::ENCHANTING_TABLE, opening: None },
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::BOTTOM,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.75, 1.0)),
    ],
    permutations: [],
};
