use crate::block_id;
use crate::neighbor;
use crate::support_kind;
use crate::survival;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFaces};
use chorus_block::component::survival_component::SurvivalComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;

pub static FLOWERING_AZALEA: BlockDefinition = const_block! {
    identifier: block_id::FLOWERING_AZALEA,
    states: [],
    components: [
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        neighbor::NEEDS_SUPPORT,
        MapColorComponent { r: 0, g: 124, b: 0, a: 255 },
        MineableComponent::hardness(0.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::default(),
        SurvivalComponent::new(survival::AZALEA),
        SupportComponent::new(SupportFaces::NONE, support_kind::MULTIFACE_ON_TOP),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
