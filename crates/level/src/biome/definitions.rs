use std::collections::HashMap;
use std::sync::LazyLock;

use bedrock::protocol::v800::packets::{BiomeDefinitionListPacket, BiomeEntry};
use bedrock::protocol::v844::types::{BiomeDefinition, BiomeTagList};
use serde::Deserialize;

use bedrock::protocol::V2259 as BedrockProtocol;

const BIOME_DEFINITIONS: &str = include_str!("../../resources/biome_definitions.json");

#[derive(Deserialize)]
struct ClientBiome {
    name: String,
    id: i16,
    temperature: f32,
    downfall: f32,
    foliage_snow: f32,
    depth: f32,
    scale: f32,
    map_water_color: i32,
    rain: bool,
    tags: Option<Vec<String>>,
}

static DEFINITION_LIST: LazyLock<BiomeDefinitionListPacket<BedrockProtocol>> = LazyLock::new(|| {
    let biomes: Vec<ClientBiome> = serde_json::from_str(BIOME_DEFINITIONS).expect("bundled biome definitions are valid json");
    let mut strings = Vec::new();
    let mut indices = HashMap::new();
    let mut intern = |value: &str| -> u16 {
        *indices.entry(value.to_owned()).or_insert_with(|| {
            strings.push(value.to_owned());
            (strings.len() - 1) as u16
        })
    };
    let entries = biomes
        .iter()
        .map(|biome| BiomeEntry {
            name_index: intern(&biome.name),
            definition: BiomeDefinition {
                id: biome.id as u16,
                temperature: biome.temperature,
                downfall: biome.downfall,
                foliage_snow: biome.foliage_snow,
                depth: biome.depth,
                scale: biome.scale,
                map_water_color: biome.map_water_color,
                rain: biome.rain,
                tags: biome.tags.as_ref().map(|tags| BiomeTagList {
                    tags: tags.iter().map(|tag| intern(tag)).collect(),
                }),
                chunk_gen_data: None,
            },
        })
        .collect();
    BiomeDefinitionListPacket { biomes: entries, strings }
});

static TAGS: LazyLock<HashMap<String, Vec<String>>> = LazyLock::new(|| {
    let biomes: Vec<ClientBiome> = serde_json::from_str(BIOME_DEFINITIONS).expect("bundled biome definitions are valid json");
    biomes.into_iter().map(|biome| (biome.name, biome.tags.unwrap_or_default())).collect()
});

pub fn has_tag(biome: &str, tag: &str) -> bool {
    TAGS.get(biome).is_some_and(|tags| tags.iter().any(|candidate| candidate == tag))
}

pub fn definition_list() -> BiomeDefinitionListPacket<BedrockProtocol> {
    DEFINITION_LIST.clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn tags_are_looked_up_by_biome_name() {
        assert!(super::has_tag("minecraft:ocean", "fast_fishing"));
        assert!(super::has_tag("minecraft:jungle", "jungle"));
        assert!(!super::has_tag("minecraft:plains", "fast_fishing"));
        assert!(!super::has_tag("minecraft:missing", "fast_fishing"));
    }

    #[test]
    fn bundled_definitions_cover_every_biome_id() {
        let packet = super::definition_list();
        let names: Vec<&str> = packet.biomes.iter().map(|biome| packet.strings[biome.name_index as usize].as_str()).collect();
        assert_eq!(names.len(), 90);
        for name in ["minecraft:jungle", "minecraft:dappled_forest", "minecraft:sulfur_caves", "minecraft:pale_garden", "minecraft:ice_caves"] {
            assert!(names.contains(&name), "{name} missing");
        }
    }
}
