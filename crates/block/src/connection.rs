use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::connection_component::ConnectionComponent;
use crate::shape::connects;
use crate::state::block_state::BlockState;
use atomicow::CowArc;
use chorus_core::math::enums::block_face::BlockFace;
use glam::IVec3;

pub const SIDE_STATES: [(BlockFace, &str); 4] = [
    (BlockFace::North, "minecraft:connection_north"),
    (BlockFace::East, "minecraft:connection_east"),
    (BlockFace::South, "minecraft:connection_south"),
    (BlockFace::West, "minecraft:connection_west"),
];

pub struct ConnectionContext<'a> {
    pub registry: &'a BlockRegistry,
    pub block: BlockId,
    pub position: IVec3,
    pub connection: &'a ConnectionComponent,
    pub block_at: &'a dyn Fn(IVec3) -> Option<BlockId>,
}

impl ConnectionContext<'_> {
    pub fn joined(&self, face: BlockFace) -> bool {
        (self.block_at)(face.step(self.position)).is_some_and(|neighbour| connects(self.registry, neighbour, face.get_opposite(), self.connection))
    }
}

pub type ConnectionDerive = fn(&ConnectionContext) -> Option<Vec<(CowArc<'static, str>, BlockState)>>;

pub fn derive_side_flags(context: &ConnectionContext) -> Option<Vec<(CowArc<'static, str>, BlockState)>> {
    context.registry.get_permutation(context.block)?.get_state_value(SIDE_STATES[0].1)?;
    Some(SIDE_STATES.iter().map(|(face, state)| (CowArc::Static(*state), BlockState::Bool(context.joined(*face)))).collect())
}
