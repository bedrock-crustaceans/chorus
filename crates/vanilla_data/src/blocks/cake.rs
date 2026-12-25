use crate::block_id;
use crate::survival;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::state::common::BITE_COUNTER;
use chorus_block::{const_block, const_permutation};
use glam::Vec3;

pub static CAKE: BlockDefinition = const_block! {
    identifier: block_id::CAKE,
    states: [BITE_COUNTER],
    components: [
        TransparentComponent { transparent: true },
        InteractableComponent::always(),
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 0.5 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(0.5),
        MoveableComponent { movement: Movement::Break, sticky: false },
        CollisionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.5, 0.875)),
        SurvivalComponent::new(survival::SOLID_FLOOR, Unmet::Break),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0625, 0.0, 0.0625), Vec3::new(0.875, 0.5, 0.875)),
        UpdateComponent::Instant,
    ],
    permutations: [
        const_permutation! {
            condition: |it| it["bite_counter"] == 1,
            components: [CollisionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.0625), Vec3::new(0.75, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 2,
            components: [CollisionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.0625), Vec3::new(0.625, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 3,
            components: [CollisionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.0625), Vec3::new(0.5, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 4,
            components: [CollisionBoxComponent::new(Vec3::new(0.5625, 0.0, 0.0625), Vec3::new(0.375, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 5,
            components: [CollisionBoxComponent::new(Vec3::new(0.6875, 0.0, 0.0625), Vec3::new(0.25, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 6,
            components: [CollisionBoxComponent::new(Vec3::new(0.8125, 0.0, 0.0625), Vec3::new(0.125, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 1,
            components: [SelectionBoxComponent::new(Vec3::new(0.1875, 0.0, 0.0625), Vec3::new(0.75, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 2,
            components: [SelectionBoxComponent::new(Vec3::new(0.3125, 0.0, 0.0625), Vec3::new(0.625, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 3,
            components: [SelectionBoxComponent::new(Vec3::new(0.4375, 0.0, 0.0625), Vec3::new(0.5, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 4,
            components: [SelectionBoxComponent::new(Vec3::new(0.5625, 0.0, 0.0625), Vec3::new(0.375, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 5,
            components: [SelectionBoxComponent::new(Vec3::new(0.6875, 0.0, 0.0625), Vec3::new(0.25, 0.5, 0.875))]
        },
        const_permutation! {
            condition: |it| it["bite_counter"] == 6,
            components: [SelectionBoxComponent::new(Vec3::new(0.8125, 0.0, 0.0625), Vec3::new(0.125, 0.5, 0.875))]
        },
    ],
};
