pub mod identifiers;
pub mod permission;
pub mod routing;
pub mod version;

pub use bedrock::protocol::codec;
pub use bedrock::protocol::{ProtoVersion, ProtoVersionEnums, ProtoVersionPackets, ProtoVersionTypes};
pub use routing::{PacketReceived, PacketRoutingAppExt, in_arrival_order, write_in_arrival_order};
pub use version::{ProtocolVersion, SupportedVersions, VersionAdapter};

pub type BedrockProtocol = bedrock::protocol::V2225;
