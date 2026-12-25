use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::CameraPresetsPacket;
use bedrock::protocol::v662::types::CameraPresets;
use bedrock::protocol::v2193::types::CameraPreset as NetworkPreset;
use bevy_ecs::prelude::Resource;
use serde::Deserialize;
use tracing::debug;

const VANILLA_PRESETS: &str = include_str!("camera_presets.json");

/// A camera the client can be told to use. What is left out comes from the preset it inherits from.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct CameraPreset {
    pub identifier: String,
    pub inherit_from: String,
    pub pos_x: Option<f32>,
    pub pos_y: Option<f32>,
    pub pos_z: Option<f32>,
    pub rot_x: Option<f32>,
    pub rot_y: Option<f32>,
    pub view_offset: Option<(f32, f32)>,
    pub entity_offset: Option<(f32, f32, f32)>,
    pub radius: Option<f32>,
}

impl CameraPreset {
    pub fn new(identifier: impl Into<String>) -> Self {
        Self {
            identifier: identifier.into(),
            ..Self::default()
        }
    }

    pub fn inheriting(self, parent: impl Into<String>) -> Self {
        Self { inherit_from: parent.into(), ..self }
    }
}

impl From<&CameraPreset> for NetworkPreset<BedrockProtocol> {
    fn from(preset: &CameraPreset) -> Self {
        Self {
            name: preset.identifier.clone(),
            inherit_from: preset.inherit_from.clone(),
            pos_x: preset.pos_x,
            pos_y: preset.pos_y,
            pos_z: preset.pos_z,
            rot_x: preset.rot_x,
            rot_y: preset.rot_y,
            rot_speed: None,
            snap_to_target: None,
            horizontal_rot_limit: None,
            vertical_rot_limit: None,
            continue_targeting: None,
            block_listening_radius: None,
            view_offset: preset.view_offset,
            entity_offset: preset.entity_offset,
            radius: preset.radius,
            min_yaw_limit: None,
            max_yaw_limit: None,
            listener: None,
            player_effects: None,
            aim_assist_preset: None,
            control_scheme: None,
            apply_inherited_starting_rotation: false,
            starting_rotation: None,
        }
    }
}

/// The camera presets clients are sent when they join, which name them by their place in it.
#[derive(Resource, Clone, Debug)]
pub struct CameraRegistry {
    presets: Vec<CameraPreset>,
}

impl Default for CameraRegistry {
    fn default() -> Self {
        Self {
            presets: serde_json::from_str(VANILLA_PRESETS).expect("bundled camera presets are valid json"),
        }
    }
}

impl CameraRegistry {
    /// Replaces a preset of the same name. Players who are already on the server do not get it.
    pub fn register(&mut self, preset: CameraPreset) {
        debug!("registered camera preset {:?}", preset.identifier);
        match self.index(&preset.identifier) {
            Some(index) => self.presets[index] = preset,
            None => self.presets.push(preset),
        }
    }

    pub fn index(&self, identifier: &str) -> Option<usize> {
        self.presets.iter().position(|preset| preset.identifier.eq_ignore_ascii_case(identifier))
    }

    pub fn get(&self, identifier: &str) -> Option<&CameraPreset> {
        self.presets.get(self.index(identifier)?)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.presets.iter().map(|preset| preset.identifier.as_str())
    }

    /// Whether the preset, or one it inherits from, can be moved by view and entity offsets.
    pub fn has_offsets(&self, identifier: &str) -> bool {
        std::iter::successors(self.get(identifier), |preset| self.get(&preset.inherit_from))
            .take(self.presets.len())
            .any(|preset| preset.view_offset.is_some() || preset.entity_offset.is_some())
    }

    pub fn to_packet(&self) -> BedrockProtocol {
        BedrockProtocol::CameraPresetsPacket(
            CameraPresetsPacket {
                camera_presets: CameraPresets {
                    presets: self.presets.iter().map(Into::into).collect(),
                },
            }
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_ignores_case_and_matches_the_packet_order() {
        let mut registry = CameraRegistry::default();
        registry.register(CameraPreset::new("test:eyes").inheriting("minecraft:first_person"));
        let index = registry.index("TEST:eyes").expect("registered preset");
        let BedrockProtocol::CameraPresetsPacket(packet) = registry.to_packet() else {
            panic!("not a presets packet");
        };
        let sent = &packet.camera_presets.presets;
        assert_eq!((sent[index].name.as_str(), sent[index].inherit_from.as_str()), ("test:eyes", "minecraft:first_person"));
        let free = registry.index("MINECRAFT:free").expect("vanilla preset");
        assert_eq!((sent[free].name.as_str(), sent[free].pos_x), ("minecraft:free", Some(0.0)));
        assert_eq!(registry.index("minecraft:missing"), None);
    }

    #[test]
    fn registering_a_name_again_keeps_its_place() {
        let mut registry = CameraRegistry::default();
        let before: Vec<String> = registry.names().map(str::to_owned).collect();
        registry.register(CameraPreset {
            radius: Some(4.0),
            ..CameraPreset::new("minecraft:follow_orbit")
        });
        assert_eq!(registry.names().collect::<Vec<_>>(), before);
        assert_eq!(registry.get("minecraft:follow_orbit").and_then(|preset| preset.radius), Some(4.0));
    }

    #[test]
    fn offsets_go_with_orbit_presets_and_those_that_inherit_from_them() {
        let mut registry = CameraRegistry::default();
        registry.register(CameraPreset::new("test:near").inheriting("minecraft:follow_orbit"));
        registry.register(CameraPreset::new("test:loop").inheriting("test:loop"));
        assert!(registry.has_offsets("minecraft:follow_orbit"));
        assert!(registry.has_offsets("test:near"));
        assert!(!registry.has_offsets("minecraft:free"));
        assert!(!registry.has_offsets("test:loop"));
        assert!(!registry.has_offsets("test:missing"));
    }
}
