use crate::block_id;
use crate::support_kind;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::flammable_component::FlammableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::redstone_conductivity_component::RedstoneConductivityComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::support_component::SupportFaces;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::{PERSISTENT_BIT, UPDATE_BIT};

pub static AZALEA_LEAVES_FLOWERED: BlockDefinition = const_block! {
    identifier: block_id::AZALEA_LEAVES_FLOWERED,
    states: [PERSISTENT_BIT, UPDATE_BIT],
    components: [
        TransparentComponent { transparent: true },
        RedstoneConductivityComponent { conductor: false },
        ExplosionResistanceComponent { resistance: 0.2 },
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        LightDampeningComponent { dampening: 1 },
        FlammableComponent { catch_chance: 30, destroy_chance: 60 },
        MineableComponent::hardness(0.2),
        MoveableComponent { movement: Movement::Break, sticky: false },
        liquid::BROKEN_BY_LAVA,
        TagsComponent::new(&[CowArc::Static("minecraft:is_hoe_item_destructible"), CowArc::Static("minecraft:leaves")]),
        SupportComponent::new(SupportFaces::NONE, support_kind::LEAVES),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
