use crate::properties::{ActorProperties, ActorPropertyRegistry, PLAYER_ENTITY_TYPE};
use bedrock::protocol::v662::packets::SyncActorPropertyPacket;
use bedrock::protocol::v662::types::FloatEntry;
use bedrock::protocol::v662::types::IntEntry;
use bedrock::protocol::v662::types::PropertySyncData;
use chorus_network::protocol::BedrockProtocol;

impl ActorPropertyRegistry {
    pub fn sync_packets(&self) -> Vec<BedrockProtocol> {
        self.types
            .iter()
            .filter(|(entity_type, _)| entity_type != PLAYER_ENTITY_TYPE)
            .filter_map(|(entity_type, _)| self.network_data(entity_type))
            .map(|property_data| BedrockProtocol::SyncActorPropertyPacket(SyncActorPropertyPacket { property_data }.into()))
            .collect()
    }
}

impl ActorProperties {
    pub fn sync_data(&self) -> PropertySyncData {
        PropertySyncData {
            int_entries_list: self.ints.iter().map(|(&property_index, &data)| IntEntry { property_index, data }).collect(),
            float_entries_list: self.floats.iter().map(|(&property_index, &data)| FloatEntry { property_index, data }).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::properties::PropertyDefinition;

    fn registry() -> ActorPropertyRegistry {
        let mut registry = ActorPropertyRegistry::default();
        registry.register(
            "test:thing",
            vec![
                PropertyDefinition::int("a:head", 0, 100),
                PropertyDefinition::float("a:glow", 0.0, 1.0),
                PropertyDefinition::bool("a:flag"),
            ],
        );
        registry
    }

    fn field<'a>(tag: &'a nbtx::Compound, key: &str) -> Option<&'a nbtx::Value> {
        tag.iter().find(|(name, _)| *name == key).map(|(_, value)| value)
    }

    #[test]
    fn sync_packet_uses_the_network_layout() {
        let packets = registry().sync_packets();
        assert_eq!(packets.len(), 1);
        let BedrockProtocol::SyncActorPropertyPacket(packet) = &packets[0] else { panic!("wrong packet") };
        assert!(matches!(packet.property_data.get("type"), Some(nbtx::Value::String(name)) if *name == "test:thing"));
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(properties))) = packet.property_data.get("properties") else {
            panic!("no property list")
        };
        assert_eq!(properties.len(), 3);
        assert!(matches!(field(&properties[0], "type"), Some(nbtx::Value::Int(0))));
        assert!(matches!(field(&properties[0], "max"), Some(nbtx::Value::Int(100))));
        assert!(matches!(field(&properties[1], "type"), Some(nbtx::Value::Int(1))));
        assert!(matches!(field(&properties[2], "type"), Some(nbtx::Value::Int(2))));
    }

    #[test]
    fn sync_data_lists_every_value() {
        let mut properties = ActorProperties::default();
        properties.set_int(2, 1);
        properties.set_int(0, 7);
        properties.set_float(1, 0.5);
        let data = properties.sync_data();
        assert_eq!(data.int_entries_list.iter().map(|entry| (entry.property_index, entry.data)).collect::<Vec<_>>(), vec![(0, 7), (2, 1)]);
        assert_eq!(data.float_entries_list.len(), 1);
    }

    #[test]
    fn the_player_type_is_left_out_of_the_sync_packets() {
        let mut registry = registry();
        registry.register(PLAYER_ENTITY_TYPE, vec![PropertyDefinition::int("a:head", 0, 100)]);
        assert_eq!(registry.sync_packets().len(), 1);
        let data = registry.network_data(PLAYER_ENTITY_TYPE).expect("player data");
        assert!(matches!(data.get("type"), Some(nbtx::Value::String(name)) if *name == PLAYER_ENTITY_TYPE));
        assert!(registry.network_data("test:missing").is_none());
    }
}
