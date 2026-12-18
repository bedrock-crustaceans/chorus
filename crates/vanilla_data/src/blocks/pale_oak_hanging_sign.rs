use crate::block_id;
use crate::permutation_tables;
use crate::survival;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::block_entity_component::BlockEntityComponent;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::interactable_component::InteractableComponent;
use chorus_block::component::light_dampening_component::LightDampeningComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::sign_component::SignComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace};
use chorus_block::component::survival_component::{SurvivalComponent, Unmet};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{ATTACHED_BIT, FACING_DIRECTION, GROUND_SIGN_DIRECTION, HANGING};
use chorus_core::math::enums::block_face::BlockFace;
use glam::Vec3;

pub static PALE_OAK_HANGING_SIGN: BlockDefinition = const_block! {
    identifier: block_id::PALE_OAK_HANGING_SIGN,
    states: [ATTACHED_BIT, FACING_DIRECTION, GROUND_SIGN_DIRECTION, HANGING],
    components: [
        SignComponent,
        InteractableComponent::always().yielding_to("minecraft:hanging_sign"),
        BlockEntityComponent::movable("HangingSign"),
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        ExplosionResistanceComponent { resistance: 1.0 },
        MapColorComponent { r: 255, g: 252, b: 245, a: 255 },
        LightDampeningComponent { dampening: 0 },
        MineableComponent::hardness(1.0),
        MoveableComponent { movement: Movement::Break, sticky: false },
        SurvivalComponent::new(survival::HANGING_SIGN, Unmet::Break),
        TagsComponent::new(&[CowArc::Static("minecraft:is_axe_item_destructible"), CowArc::Static("text_sign"), CowArc::Static("wood")]),
        SupportComponent::NONE.with(BlockFace::Down, SupportFace::Inner),
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(1.0, 1.0, 0.25)),
        UpdateComponent::Instant,
    ],
    permutations: permutation_tables::hanging_sign::PERMUTATIONS,
};
