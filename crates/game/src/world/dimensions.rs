use crate::level::dimension_definition::{DefinitionError, DimensionDefinition};
use bevy_ecs::prelude::Resource;
use std::fmt;

pub const FIRST_CUSTOM_NETWORK_ID: i32 = 1000;
const RESERVED_NAME: &str = "minecraft:overworld";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegisteredDimension {
    network_id: i32,
    definition: DimensionDefinition,
}

impl RegisteredDimension {
    pub fn network_id(self) -> i32 {
        self.network_id
    }

    pub fn definition(self) -> DimensionDefinition {
        self.definition
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RegisterError {
    Duplicate(String),
    Reserved(String),
    Invalid(DefinitionError),
}

impl fmt::Display for RegisterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(name) => write!(formatter, "the dimension {name} is already registered"),
            Self::Reserved(name) => write!(formatter, "the dimension name {name} is reserved"),
            Self::Invalid(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for RegisterError {}

impl From<DefinitionError> for RegisterError {
    fn from(error: DefinitionError) -> Self {
        Self::Invalid(error)
    }
}

#[derive(Resource, Default)]
pub struct DimensionRegistry {
    entries: Vec<(String, RegisteredDimension)>,
}

impl DimensionRegistry {
    pub fn register(&mut self, name: impl Into<String>, definition: DimensionDefinition) -> Result<RegisteredDimension, RegisterError> {
        let name = name.into();
        if name == RESERVED_NAME {
            return Err(RegisterError::Reserved(name));
        }
        if self.entries.iter().any(|(existing, _)| *existing == name) {
            return Err(RegisterError::Duplicate(name));
        }
        let registered = RegisteredDimension {
            network_id: FIRST_CUSTOM_NETWORK_ID + self.entries.len() as i32,
            definition: definition.validate()?,
        };
        self.entries.push((name, registered));
        Ok(registered)
    }

    pub fn get(&self, name: &str) -> Option<RegisteredDimension> {
        self.entries.iter().find(|(existing, _)| existing == name).map(|(_, registered)| *registered)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, RegisteredDimension)> + '_ {
        self.entries.iter().map(|(name, registered)| (name.as_str(), *registered))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_handed_out_sequentially_from_1000() {
        let mut registry = DimensionRegistry::default();
        let first = registry.register("plugin:arena", DimensionDefinition::OVERWORLD).unwrap();
        let second = registry.register("plugin:hub", DimensionDefinition::NETHER).unwrap();
        assert_eq!((first.network_id(), second.network_id()), (1000, 1001));
        assert_eq!(second.definition(), DimensionDefinition::NETHER);
        assert_eq!(registry.get("plugin:hub"), Some(second));
        assert_eq!(registry.iter().count(), 2);
    }

    #[test]
    fn a_duplicate_name_is_rejected_without_using_an_id() {
        let mut registry = DimensionRegistry::default();
        registry.register("plugin:arena", DimensionDefinition::OVERWORLD).unwrap();
        assert_eq!(registry.register("plugin:arena", DimensionDefinition::END), Err(RegisterError::Duplicate("plugin:arena".into())));
        assert_eq!(registry.register("plugin:next", DimensionDefinition::END).unwrap().network_id(), 1001);
    }

    #[test]
    fn the_overworld_name_and_invalid_definitions_are_rejected() {
        let mut registry = DimensionRegistry::default();
        assert!(matches!(registry.register("minecraft:overworld", DimensionDefinition::OVERWORLD), Err(RegisterError::Reserved(_))));
        assert!(matches!(registry.register("plugin:bad", DimensionDefinition::new(3, 100)), Err(RegisterError::Invalid(_))));
        assert!(registry.is_empty());
    }
}
