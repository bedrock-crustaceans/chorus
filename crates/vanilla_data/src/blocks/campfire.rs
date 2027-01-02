use crate::block_id;
use crate::placement;
use crate::tick::liquid;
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
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::state::common::{EXTINGUISHED, MINECRAFT_CARDINAL_DIRECTION};
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static CAMPFIRE: BlockDefinition = const_block! {
    identifier: block_id::CAMPFIRE,
    states: [EXTINGUISHED, MINECRAFT_CARDINAL_DIRECTION],
    components: [
        placement::FACING_PLAYER,
        BlockEntityComponent::movable("Campfire"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 2.0 },
        MapColorComponent { r: 129, g: 86, b: 49, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(5.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.4375, 1.0)),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::BOTTOM,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.4375, 1.0)),
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["extinguished"] == false,
            components: [LightEmissionComponent { emission: 15 }]
        },
    ],
};
