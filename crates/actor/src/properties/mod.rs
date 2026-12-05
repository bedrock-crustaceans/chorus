mod sync;

use bevy_ecs::prelude::{Component, Resource};
use std::collections::{BTreeMap, HashMap};

pub const PLAYER_ENTITY_TYPE: &str = chorus_network::protocol::identifiers::PLAYER_ACTOR;

#[derive(Clone, Debug, PartialEq)]
pub enum PropertyKind {
    Int { min: i32, max: i32 },
    Float { min: f32, max: f32 },
    Bool,
    Enum(Vec<String>),
}

impl PropertyKind {
    fn network_type(&self) -> i32 {
        match self {
            Self::Int { .. } => 0,
            Self::Float { .. } => 1,
            Self::Bool => 2,
            Self::Enum(_) => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropertyDefinition {
    pub name: String,
    pub kind: PropertyKind,
}

impl PropertyDefinition {
    pub fn int(name: impl Into<String>, min: i32, max: i32) -> Self {
        Self {
            name: name.into(),
            kind: PropertyKind::Int { min, max },
        }
    }

    pub fn float(name: impl Into<String>, min: f32, max: f32) -> Self {
        Self {
            name: name.into(),
            kind: PropertyKind::Float { min, max },
        }
    }

    pub fn bool(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: PropertyKind::Bool,
        }
    }

    pub fn enumeration(name: impl Into<String>, values: Vec<String>) -> Self {
        Self {
            name: name.into(),
            kind: PropertyKind::Enum(values),
        }
    }

    fn to_nbt(&self) -> nbtx::Compound {
        let mut tag = nbtx::Compound::new();
        tag.insert("name".into(), nbtx::Value::String(self.name.as_str().into()));
        tag.insert("type".into(), nbtx::Value::Int(self.kind.network_type()));
        match &self.kind {
            PropertyKind::Int { min, max } => {
                tag.insert("min".into(), nbtx::Value::Int(*min));
                tag.insert("max".into(), nbtx::Value::Int(*max));
            }
            PropertyKind::Float { min, max } => {
                tag.insert("min".into(), nbtx::Value::Float(*min));
                tag.insert("max".into(), nbtx::Value::Float(*max));
            }
            PropertyKind::Bool => {}
            PropertyKind::Enum(values) => {
                let values = values.iter().map(|value| value.as_str().into()).collect();
                tag.insert("enum".into(), nbtx::Value::List(nbtx::ValueList::String(values)));
            }
        }
        tag
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct ActorPropertyRegistry {
    pub(crate) types: Vec<(String, Vec<PropertyDefinition>)>,
}

impl ActorPropertyRegistry {
    pub fn register(&mut self, entity_type: impl Into<String>, definitions: Vec<PropertyDefinition>) {
        let entity_type = entity_type.into();
        match self.types.iter_mut().find(|(existing, _)| *existing == entity_type) {
            Some((_, existing)) => *existing = definitions,
            None => self.types.push((entity_type, definitions)),
        }
    }

    pub fn definitions(&self, entity_type: &str) -> Option<&[PropertyDefinition]> {
        self.types.iter().find(|(existing, _)| existing == entity_type).map(|(_, definitions)| definitions.as_slice())
    }

    pub fn index_of(&self, entity_type: &str, name: &str) -> Option<u32> {
        self.definitions(entity_type)?.iter().position(|definition| definition.name == name).map(|index| index as u32)
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    pub fn network_data(&self, entity_type: &str) -> Option<HashMap<String, nbtx::Value>> {
        let definitions = self.definitions(entity_type).filter(|definitions| !definitions.is_empty())?;
        let mut root: HashMap<String, nbtx::Value> = HashMap::new();
        root.insert("type".to_string(), nbtx::Value::String(entity_type.into()));
        let properties = definitions.iter().map(PropertyDefinition::to_nbt).collect();
        root.insert("properties".to_string(), nbtx::Value::List(nbtx::ValueList::Compound(properties)));
        Some(root)
    }
}

#[derive(Component, Default, Clone, Debug, PartialEq)]
pub struct ActorProperties {
    pub(crate) ints: BTreeMap<u32, i32>,
    pub(crate) floats: BTreeMap<u32, f32>,
}

impl ActorProperties {
    pub fn set_int(&mut self, index: u32, value: i32) -> bool {
        self.ints.insert(index, value) != Some(value)
    }

    pub fn set_float(&mut self, index: u32, value: f32) -> bool {
        self.floats.insert(index, value) != Some(value)
    }

    pub fn get_int(&self, index: u32) -> Option<i32> {
        self.ints.get(&index).copied()
    }

    pub fn get_float(&self, index: u32) -> Option<f32> {
        self.floats.get(&index).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.ints.is_empty() && self.floats.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn indices_follow_definition_order() {
        let registry = registry();
        assert_eq!(registry.index_of("test:thing", "a:head"), Some(0));
        assert_eq!(registry.index_of("test:thing", "a:flag"), Some(2));
        assert_eq!(registry.index_of("test:thing", "missing"), None);
        assert_eq!(registry.index_of("test:other", "a:head"), None);
    }

    #[test]
    fn registering_a_type_again_replaces_it() {
        let mut registry = registry();
        registry.register("test:thing", vec![PropertyDefinition::bool("only")]);
        assert_eq!(registry.definitions("test:thing").unwrap().len(), 1);
    }

    #[test]
    fn setting_the_same_value_reports_no_change() {
        let mut properties = ActorProperties::default();
        assert!(properties.set_int(0, 5));
        assert!(!properties.set_int(0, 5));
        assert!(properties.set_int(0, 6));
        assert_eq!(properties.get_int(0), Some(6));
    }
}
