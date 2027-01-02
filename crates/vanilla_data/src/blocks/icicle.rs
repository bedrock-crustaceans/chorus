use crate::block_id;
use crate::permutation_tables;
use crate::placement;
use crate::shape;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::connection_rule_component::{Accepts, ConnectionFaces, ConnectionRuleComponent};
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::moveable_component::{MoveableComponent, Movement};
use chorus_block::component::obstacle_component::ObstacleComponent;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::component::update_component::UpdateComponent;
use chorus_block::const_block;
use chorus_block::state::common::{ATTACHED_BIT, DRIPSTONE_THICKNESS, HANGING};

pub static ICICLE: BlockDefinition = const_block! {
    identifier: block_id::ICICLE,
    states: [ATTACHED_BIT, DRIPSTONE_THICKNESS, HANGING],
    components: [
        placement::SPIKE,
        shape::SPIKE,
        UpdateComponent::Instant,
        TransparentComponent { transparent: true },
        ObstacleComponent::PARTIAL,
        MineableComponent::hardness(1.5),
        MoveableComponent { movement: Movement::None, sticky: false },
        TagsComponent::new(&[CowArc::Static("minecraft:is_pickaxe_item_destructible")]),
        SupportComponent::NONE,
        ConnectionRuleComponent::new(Accepts::None, ConnectionFaces::HORIZONTAL),
        SelectionBoxComponent::full(),
    ],
    permutations: permutation_tables::icicle::PERMUTATIONS,
};
