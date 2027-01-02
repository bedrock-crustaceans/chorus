use crate::block_id;
use crate::placement;
use crate::signal;
use crate::tick::liquid;
use crate::window_kind;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::lectern_component::LecternComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::window_component::WindowComponent;
use chorus_block::const_block;
use chorus_block::state::common::{MINECRAFT_CARDINAL_DIRECTION, POWERED_BIT};
use glam::Vec3;

pub static LECTERN: BlockDefinition = const_block! {
    identifier: block_id::LECTERN,
    states: [MINECRAFT_CARDINAL_DIRECTION, POWERED_BIT],
    components: [
        placement::FACING_PLAYER,
        signal::LECTERN,
        LecternComponent,
        InteractableComponent::always(),
        WindowComponent { window: window_kind::LECTERN, opening: None },
        BlockEntityComponent::movable("Lectern"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 2.5 },
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(2.5),
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.89999, 1.0)),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::BOTTOM,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.9, 1.0)),
    ],
    permutations: [],
};
