use crate::block_id;
use crate::neighbor;
use crate::permutation_tables;
use crate::tick::LAVA_FLOW;
use crate::tick::liquid;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::bucket_component::BucketComponent;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::fluid_component::FluidComponent;
use chorus_block::component::internal_friction_component::InternalFrictionComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::light_emission_component::LightEmissionComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::const_block;
use chorus_block::state::common::LIQUID_DEPTH;
use chorus_block::tick::TickComponent;

pub static LAVA: BlockDefinition = const_block! {
    identifier: block_id::LAVA,
    states: [LIQUID_DEPTH],
    components: [
        SolidComponent { solid: false },
        TransparentComponent { transparent: true },
        ObstacleComponent::PASSABLE,
        ExplosionResistanceComponent { resistance: 100.0 },
        TickComponent::new(30, &LAVA_FLOW),
        neighbor::FLUID,
        FluidComponent { liquid_type: liquid::LAVA },
        BucketComponent::new("minecraft:bucket", "minecraft:lava_bucket", "bucket.fill_lava", "bucket.empty_lava", false, false),
        MapColorComponent { r: 255, g: 0, b: 0, a: 255 },
        InternalFrictionComponent { internal_friction: 0.3 },
        LightEmissionComponent { emission: 15 },
        LightDampeningComponent { dampening: 2 },
        ReplaceableComponent { replaceable: true },
        MineableComponent::hardness(100.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::Disabled,
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: permutation_tables::liquid::PERMUTATIONS,
};
