use crate::protocol::{BedrockProtocol, ProtoVersion};
use bedrock::network::codec::{UnreadBytes, compress_packets, decode_packets_each, decompress_packets, decrypt_packets, encrypt_packets, join_batch, split_batch};
use bedrock::network::compression::Compression;
use bedrock::network::encryption::Encryption;
use bedrock::network::error::{LoginError, NetworkCodecError};
use bevy_ecs::prelude::Resource;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProtocolVersion(pub u32);

impl ProtocolVersion {
    pub const CANONICAL: Self = Self(BedrockProtocol::PROTOCOL_VERSION);

    pub fn reported(self) -> i32 {
        i32::try_from(self.0).unwrap_or(i32::MAX)
    }
}

pub const CANONICAL_PALETTE_VERSION: u32 = 0;

pub trait VersionAdapter: Send + Sync {
    fn encode(&mut self, packet: &BedrockProtocol, frame: &mut Vec<u8>);

    fn decode(&mut self, frame: &[u8]) -> Option<BedrockProtocol>;
}

#[derive(Resource, Clone, Debug)]
pub struct SupportedVersions {
    versions: Vec<ProtocolVersion>,
}

impl Default for SupportedVersions {
    fn default() -> Self {
        Self {
            versions: vec![ProtocolVersion::CANONICAL],
        }
    }
}

impl SupportedVersions {
    pub fn add(&mut self, version: ProtocolVersion) {
        if !self.versions.contains(&version) {
            self.versions.push(version);
            self.versions.sort();
        }
    }

    pub fn contains(&self, version: ProtocolVersion) -> bool {
        self.versions.contains(&version)
    }

    pub fn iter(&self) -> impl Iterator<Item = ProtocolVersion> + '_ {
        self.versions.iter().copied()
    }

    pub fn check(&self, client: i32) -> Result<ProtocolVersion, LoginError> {
        let supported = u32::try_from(client).ok().map(ProtocolVersion).filter(|version| self.contains(*version));
        if let Some(version) = supported {
            return Ok(version);
        }
        let nearest = match self.versions.first() {
            Some(oldest) if client < oldest.reported() => *oldest,
            _ => self.versions.last().copied().unwrap_or(ProtocolVersion::CANONICAL),
        };
        Err(LoginError::ProtocolMismatch { client, server: nearest.reported() })
    }
}

pub fn encode(
    packets: &[BedrockProtocol],
    adapter: &mut Option<Box<dyn VersionAdapter>>,
    compression: Option<&Compression>,
    encryption: Option<&mut Encryption>,
) -> Result<Vec<u8>, NetworkCodecError> {
    let Some(adapter) = adapter else {
        return bedrock::network::codec::encode_packets(packets, compression, encryption);
    };
    let frames: Vec<Vec<u8>> = packets
        .iter()
        .map(|packet| {
            let mut frame = Vec::new();
            adapter.encode(packet, &mut frame);
            frame
        })
        .collect();
    encrypt_packets(compress_packets(join_batch(&frames), compression)?, encryption)
}

#[derive(Default)]
pub struct DecodedBatch {
    pub packets: Vec<BedrockProtocol>,
    pub undecodable: Vec<(u16, NetworkCodecError)>,
}

/// Decodes every packet of a batch on its own, so an undecodable one does not take the others with it.
pub fn decode(
    stream: Vec<u8>,
    adapter: &mut Option<Box<dyn VersionAdapter>>,
    compression: Option<&Compression>,
    encryption: Option<&mut Encryption>,
    max_batch_size: usize,
) -> Result<DecodedBatch, NetworkCodecError> {
    let mut decoded = DecodedBatch::default();
    let Some(adapter) = adapter else {
        for (header, packet) in decode_packets_each(stream, compression, encryption, max_batch_size, UnreadBytes::default())? {
            match packet {
                Ok(packet) => decoded.packets.push(packet),
                Err(err) => decoded.undecodable.push((header.packet_id, err)),
            }
        }
        return Ok(decoded);
    };
    let batch = decompress_packets(decrypt_packets(stream, encryption)?, compression, max_batch_size)?;
    decoded.packets = split_batch(&batch)?.into_iter().filter_map(|frame| adapter.decode(frame)).collect();
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::codec::{PacketHeader, Packets};
    use bedrock::protocol::v662::enums::PlayStatus;
    use bedrock::protocol::v662::packets::PlayStatusPacket;

    struct Canonical;

    impl VersionAdapter for Canonical {
        fn encode(&mut self, packet: &BedrockProtocol, frame: &mut Vec<u8>) {
            let header = PacketHeader {
                packet_id: Packets::id(packet),
                ..PacketHeader::default()
            };
            packet.serialize(&header, frame).unwrap();
        }

        fn decode(&mut self, frame: &[u8]) -> Option<BedrockProtocol> {
            BedrockProtocol::deserialize(&mut std::io::Cursor::new(frame)).ok().map(|(packet, _)| packet)
        }
    }

    fn statuses() -> Vec<BedrockProtocol> {
        [PlayStatus::LoginSuccess, PlayStatus::PlayerSpawn]
            .into_iter()
            .map(|status| BedrockProtocol::PlayStatusPacket(PlayStatusPacket { status }.into()))
            .collect()
    }

    #[test]
    fn an_adapter_that_keeps_the_canonical_version_produces_the_same_batch() {
        let compression = Compression::None;
        let plain = encode(&statuses(), &mut None, Some(&compression), None).unwrap();
        let mut adapter: Option<Box<dyn VersionAdapter>> = Some(Box::new(Canonical));
        let adapted = encode(&statuses(), &mut adapter, Some(&compression), None).unwrap();
        assert_eq!(plain, adapted);

        let decoded = decode(adapted, &mut adapter, Some(&compression), None, usize::MAX).unwrap().packets;
        assert_eq!(format!("{decoded:?}"), format!("{:?}", statuses()));
        assert_eq!(
            format!("{:?}", decode(plain, &mut None, Some(&compression), None, usize::MAX).unwrap().packets),
            format!("{:?}", statuses())
        );
    }

    #[test]
    fn only_the_canonical_version_is_supported_by_default() {
        let supported = SupportedVersions::default();
        let canonical = ProtocolVersion::CANONICAL.reported();
        assert_eq!(supported.check(canonical).ok(), Some(ProtocolVersion::CANONICAL));
        assert!(matches!(supported.check(canonical - 1), Err(LoginError::ProtocolMismatch { client, server }) if client == canonical - 1 && server == canonical));
        assert!(matches!(supported.check(canonical + 1), Err(LoginError::ProtocolMismatch { client, server }) if client == canonical + 1 && server == canonical));
    }

    #[test]
    fn a_mismatch_names_the_nearest_supported_version() {
        let mut supported = SupportedVersions::default();
        let canonical = ProtocolVersion::CANONICAL.reported();
        let older = ProtocolVersion(ProtocolVersion::CANONICAL.0 - 10);
        supported.add(older);
        assert_eq!(supported.check(older.reported()).ok(), Some(older));
        assert!(matches!(supported.check(older.reported() - 1), Err(LoginError::ProtocolMismatch { server, .. }) if server == older.reported()));
        assert!(matches!(supported.check(canonical - 1), Err(LoginError::ProtocolMismatch { server, .. }) if server == canonical));
    }
}
