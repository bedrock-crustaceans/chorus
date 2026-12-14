use atomicow::CowArc;
use chorus_block::component::connection_component::ConnectionId;

pub const BLOCK_CONNECTORS: CowArc<'static, [ConnectionId]> = CowArc::Static(&[ConnectionId::FENCE, ConnectionId::NETHER_BRICK_FENCE, ConnectionId::WALL, ConnectionId::THIN_FENCE]);
