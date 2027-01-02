use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use crate::shape;
use crate::signal;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_component::ConnectionId;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::signal_component::SignalComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{IN_WALL_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static FENCE_GATE: BlockDefinition = const_block! {
    identifier: block_id::FENCE_GATE,
    states: [IN_WALL_BIT, MINECRAFT_CARDINAL_DIRECTION, OPEN_BIT],
    components: [
        shape::GATE,
        UpdateComponent::Delayed(1),
        placement::FACING_PLAYER,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 3.0 },
        SignalComponent::DEVICE,
        signal::reaction::FENCE_GATE,
        InteractableComponent::always(),
        MapColorComponent { r: 143, g: 119, b: 72, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        MapColorComponent { r: 151, g: 109, b: 77, a: 255 },
        LightDampeningComponent { dampening: 0 },
        FlammableComponent { catch_chance: 5, destroy_chance: 20 },
        MineableComponent::hardness(2.0),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("one_way_collidable"), CowArc::Static("wood")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::FENCE, ConnectionId::NETHER_BRICK_FENCE, ConnectionId::WALL]), ConnectionFaces::NONE.with(BlockFace::West).with(BlockFace::East)),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(1.0, 1.0, 0.25)),
    ],
    permutations: permutation_tables::fence_gate::PERMUTATIONS,
};
