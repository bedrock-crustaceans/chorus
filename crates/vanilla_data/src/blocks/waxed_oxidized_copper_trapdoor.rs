use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use crate::signal;
use crate::support_kind;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::signal_component::SignalComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{DIRECTION, OPEN_BIT, UPSIDE_DOWN_BIT};
use glam::Vec3;

pub static WAXED_OXIDIZED_COPPER_TRAPDOOR: BlockDefinition = const_block! {
    identifier: block_id::WAXED_OXIDIZED_COPPER_TRAPDOOR,
    states: [DIRECTION, OPEN_BIT, UPSIDE_DOWN_BIT],
    components: [
        placement::TRAPDOOR,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 6.0 },
        SignalComponent::DEVICE,
        signal::reaction::TRAPDOOR,
        InteractableComponent::always(),
        MapColorComponent { r: 167, g: 167, b: 167, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(3.0),
        liquid::CONTAINS_WATER,
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible"), CowArc::Static("minecraft:stone_tier_destructible"), CowArc::Static("one_way_collidable"), CowArc::Static("trapdoors")]),
        SupportComponent::new(SupportFaces::BOTTOM, support_kind::REFUSES_CLING),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::ALL),
        SelectionBoxComponent::new(Vec3::new(0.0005, 0.0005, 0.0005), Vec3::new(0.999, 0.182, 0.999)),
    ],
    permutations: permutation_tables::trapdoor::PERMUTATIONS,
};
