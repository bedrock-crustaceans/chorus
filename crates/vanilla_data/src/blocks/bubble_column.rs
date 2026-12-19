use crate::block_id;
use crate::tick::COLUMN_UPDATE;
use crate::tick::liquid;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::DRAG_DOWN;
use chorus_block::tick::{ColumnDrag, FeedsBubbleColumn};

pub static BUBBLE_COLUMN: BlockDefinition = const_block! {
    identifier: block_id::BUBBLE_COLUMN,
    states: [DRAG_DOWN],
    components: [
        SolidComponent { solid: false },
        FeedsBubbleColumn {
            column: CowArc::Static(block_id::BUBBLE_COLUMN),
            drag: ColumnDrag::Inherited,
        },
        COLUMN_UPDATE,
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        PorousComponent,
        ExplosionResistanceComponent { resistance: 0.0 },
        MovementComponent { bubble_column_drag_state: Some(CowArc::Static("drag_down")), ..MovementComponent::DEFAULT },
        MapColorComponent { r: 64, g: 64, b: 255, a: 255 },
        InternalFrictionComponent { internal_friction: 0.95 },
        LightDampeningComponent { dampening: 1 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(100.0),
        liquid::BROKEN_BY_WATER_AND_LAVA,
        CollisionBoxComponent::Disabled,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
