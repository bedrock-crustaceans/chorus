use crate::block_id;
use crate::support_kind;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::AGE_6;
use chorus_core::math::enums::block_face::BlockFace;

pub static CHORUS_FLOWER: BlockDefinition = const_block! {
    identifier: block_id::CHORUS_FLOWER,
    states: [AGE_6],
    components: [
        TransparentComponent { transparent: true },
        ExplosionResistanceComponent { resistance: 0.4 },
        MapColorComponent { r: 153, g: 90, b: 205, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.4),
        MoveableComponent { movement: Movement::Break, sticky: false },
        liquid::BROKEN_BY_WATER_AND_LAVA,
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible")]),
        SupportComponent::new(SupportFaces::NONE.with(BlockFace::Down, SupportFace::Inner), support_kind::HOLDS_CLING),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
