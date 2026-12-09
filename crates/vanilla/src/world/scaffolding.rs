use crate::block::BlockId;
use crate::block::state::block_state::BlockState;
use crate::block::support;
use crate::core::math::enums::block_face::BlockFace;
use crate::registry::block_registry::BlockRegistry;
use crate::world::behavior::{NeighborContext, NeighborReactions};
use bevy_app::{App, Plugin};
use chorus_vanilla_data::block_id;
use glam::IVec3;

const MAX_STABILITY: i32 = 7;

const HORIZONTAL: [IVec3; 4] = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X];

pub struct ScaffoldingPlugin;

impl Plugin for ScaffoldingPlugin {
    fn build(&self, app: &mut App) {
        install(&mut app.world_mut().get_resource_or_init::<NeighborReactions>());
    }
}

pub fn install(reactions: &mut NeighborReactions) {
    reactions.register(chorus_vanilla_data::neighbor::UPDATE_SCAFFOLDING, update_scaffolding);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScaffoldingState {
    stability: i32,
    stability_check: bool,
    bottom: bool,
}

impl ScaffoldingState {
    fn read(registry: &BlockRegistry, block: BlockId) -> Option<Self> {
        let permutation = registry.get_permutation(block)?;
        if permutation.get_identifier() != block_id::SCAFFOLDING {
            return None;
        }
        let BlockState::Int(stability) = permutation.get_state_value("stability")? else {
            return None;
        };
        let flag = |name: &str| matches!(permutation.get_state_value(name), Some(BlockState::Bool(true)));
        Some(Self {
            stability: *stability,
            stability_check: flag("stability_check"),
            bottom: flag("bottom"),
        })
    }

    fn block_id(&self, registry: &BlockRegistry) -> Option<BlockId> {
        registry.get_block_id_with_states(
            block_id::SCAFFOLDING,
            &[
                ("stability", BlockState::Int(self.stability)),
                ("stability_check", BlockState::Bool(self.stability_check)),
                ("bottom", BlockState::Bool(self.bottom)),
            ],
        )
    }
}

fn stability_at(registry: &BlockRegistry, position: IVec3, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> Option<i32> {
    ScaffoldingState::read(registry, block_at(position)?).map(|state| state.stability)
}

fn calculate_stability(registry: &BlockRegistry, position: IVec3, min_y: i32, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> i32 {
    let below = position + IVec3::NEG_Y;
    if let Some(stability) = stability_at(registry, below, block_at) {
        return stability.min(MAX_STABILITY);
    }
    if position.y <= min_y || block_at(below).is_some_and(|support| support::holds(registry, support, BlockFace::Up)) {
        return 0;
    }
    HORIZONTAL
        .iter()
        .filter_map(|offset| stability_at(registry, position + offset, block_at))
        .map(|stability| stability + 1)
        .fold(MAX_STABILITY, i32::min)
}

fn is_bottom(registry: &BlockRegistry, position: IVec3, stability: i32, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> bool {
    stability > 0 && stability_at(registry, position + IVec3::NEG_Y, block_at).is_none()
}

fn update_scaffolding(context: &mut NeighborContext) {
    let registry = context.registry;
    let Some(current) = ScaffoldingState::read(registry, context.block) else {
        return;
    };
    let block_at = |position: IVec3| context.block_at(position);
    let stability = calculate_stability(registry, context.position, context.dimension.info().min_y, &block_at);
    let next = ScaffoldingState {
        stability,
        bottom: is_bottom(registry, context.position, stability, &block_at),
        ..current
    };
    if next != current
        && let Some(block) = next.block_id(registry)
    {
        context.set_block(context.position, block);
    }
}
