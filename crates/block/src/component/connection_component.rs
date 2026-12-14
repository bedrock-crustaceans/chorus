use crate::component::block_component::BlockComponent;
use crate::connection::{ConnectionDerive, derive_side_flags};
use crate::wall::derive_wall;
use atomicow::CowArc;
use std::hash::{Hash, Hasher};

#[derive(Clone, Debug)]
pub struct ConnectionId(pub CowArc<'static, str>);

impl ConnectionId {
    pub const FENCE: Self = Self(CowArc::Static("fence"));
    pub const NETHER_BRICK_FENCE: Self = Self(CowArc::Static("nether_brick_fence"));
    pub const WALL: Self = Self(CowArc::Static("wall"));
    pub const THIN_FENCE: Self = Self(CowArc::Static("thin_fence"));
    pub const TRIP_WIRE: Self = Self(CowArc::Static("trip_wire"));

    pub fn id(&self) -> &str {
        &self.0
    }
}

impl PartialEq for ConnectionId {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl Eq for ConnectionId {}

impl Hash for ConnectionId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id().hash(state);
    }
}

#[derive(Clone, Debug)]
pub struct ConnectionComponent {
    pub id: ConnectionId,
    pub joins_plain_blocks: bool,
    pub derive: ConnectionDerive,
}

impl ConnectionComponent {
    pub const FENCE: Self = Self::new(ConnectionId::FENCE, true, derive_side_flags);
    pub const NETHER_BRICK_FENCE: Self = Self::new(ConnectionId::NETHER_BRICK_FENCE, true, derive_side_flags);
    pub const WALL: Self = Self::new(ConnectionId::WALL, true, derive_wall);
    pub const THIN_FENCE: Self = Self::new(ConnectionId::THIN_FENCE, true, derive_side_flags);
    pub const TRIP_WIRE: Self = Self::new(ConnectionId::TRIP_WIRE, false, derive_side_flags);

    pub const fn new(id: ConnectionId, joins_plain_blocks: bool, derive: ConnectionDerive) -> Self {
        Self { id, joins_plain_blocks, derive }
    }
}

impl BlockComponent for ConnectionComponent {}
