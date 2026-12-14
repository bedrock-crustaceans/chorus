use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::LazyLock;

use atomicow::CowArc;
use rustc_hash::FxHashMap;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Eq)]
pub struct Biome(CowArc<'static, str>);

include!(concat!(env!("OUT_DIR"), "/biome_constants.rs"));

#[derive(Debug)]
pub struct BiomeRegistry {
    ids_by_name: FxHashMap<String, i32>,
    names_by_id: FxHashMap<i32, String>,
    generated_by_id: FxHashMap<i32, usize>,
}

impl BiomeRegistry {
    pub fn parse(ids_json: &str, generated: &[Biome]) -> Result<Self, String> {
        let ids: FxHashMap<String, i32> = serde_json::from_str(ids_json).map_err(|error| error.to_string())?;
        let mut names_by_id = FxHashMap::default();
        for (name, &id) in &ids {
            if names_by_id.insert(id, name.clone()).is_some() {
                return Err(format!("biome {name} repeats the id {id}"));
            }
        }
        let mut generated_by_id = FxHashMap::default();
        for (position, biome) in generated.iter().enumerate() {
            let id = *ids.get(biome.name()).ok_or_else(|| format!("the generated biome {} has no id", biome.name()))?;
            generated_by_id.insert(id, position);
        }
        Ok(Self {
            ids_by_name: ids,
            names_by_id,
            generated_by_id,
        })
    }

    pub fn vanilla() -> &'static Self {
        static VANILLA: LazyLock<BiomeRegistry> = LazyLock::new(|| {
            let ids = bedrock_vanilla::text(bedrock_vanilla::ids(), "ids/biomes.json").expect("the vanilla pack has ids/biomes.json");
            BiomeRegistry::parse(ids, &Biome::ALL).unwrap_or_else(|error| panic!("ids/biomes.json: {error}"))
        });
        &VANILLA
    }

    pub fn pack_id(&self, name: &str) -> Option<i32> {
        self.ids_by_name.get(name).copied()
    }

    pub fn pack_name(&self, id: i32) -> Option<&str> {
        self.names_by_id.get(&id).map(String::as_str)
    }

    fn generated_position(&self, id: i32) -> Option<usize> {
        self.generated_by_id.get(&id).copied()
    }
}

impl Biome {
    pub const fn new(name: &'static str) -> Self {
        Self(CowArc::Static(name))
    }

    pub fn name(&self) -> &str {
        &self.0
    }

    pub fn bedrock_id(&self) -> i32 {
        BiomeRegistry::vanilla().pack_id(self.name()).unwrap_or_else(|| panic!("the biome {} has no id", self.name()))
    }

    pub fn from_id(id: i32) -> Option<Biome> {
        BiomeRegistry::vanilla().generated_position(id).map(|position| Biome::ALL[position].clone())
    }

    pub fn generated(id: i32) -> Biome {
        Self::from_id(id).unwrap_or_else(|| panic!("the biome id {id} is not a generated biome"))
    }

    pub fn from_name(name: &str) -> Option<Biome> {
        let bare = name.strip_prefix("minecraft:").unwrap_or(name);
        Self::ALL.into_iter().find(|biome| biome.name() == bare)
    }
}

impl PartialEq for Biome {
    fn eq(&self, other: &Self) -> bool {
        let (left, right) = (self.name(), other.name());
        (std::ptr::eq(left.as_ptr(), right.as_ptr()) && left.len() == right.len()) || left == right
    }
}

impl Hash for Biome {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name().hash(state);
    }
}

impl fmt::Debug for Biome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for word in self.name().split('_') {
            let mut letters = word.chars();
            if let Some(first) = letters.next() {
                write!(formatter, "{}{}", first.to_ascii_uppercase(), letters.as_str())?;
            }
        }
        Ok(())
    }
}

impl Serialize for Biome {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for Biome {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::from_name(&name).ok_or_else(|| D::Error::custom(format!("unknown biome \"{name}\"")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_biome_has_a_pack_document_and_ids_are_unique() {
        let registry = BiomeRegistry::vanilla();
        let mut ids: Vec<i32> = Biome::ALL.iter().map(Biome::bedrock_id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Biome::ALL.len());
        for biome in Biome::ALL {
            assert_eq!(registry.pack_name(biome.bedrock_id()), Some(biome.name()));
            assert_eq!(Biome::from_id(biome.bedrock_id()), Some(biome.clone()));
        }
        assert_eq!(registry.pack_id("the_end"), Some(9));
        assert_eq!(registry.pack_id("hell"), Some(8));
        assert_eq!(registry.pack_id("not_a_biome"), None);
    }

    #[test]
    fn names_resolve_with_or_without_the_namespace_and_debug_is_camel_case() {
        assert_eq!(Biome::from_name("minecraft:extreme_hills"), Some(Biome::EXTREME_HILLS));
        assert_eq!(Biome::from_name("deep_dark"), Some(Biome::DEEP_DARK));
        assert_eq!(Biome::from_name("deep dark"), None);
        assert_eq!(Biome::from_name("minecraft:mesa"), Some(Biome::MESA));
        assert_eq!(Biome::from_name("hell"), None);
        assert_eq!(format!("{:?}", Biome::MEGA_TAIGA), "MegaTaiga");
    }

    #[test]
    fn keys_compare_by_name_whatever_their_storage() {
        let owned = Biome(CowArc::Owned(std::sync::Arc::from("plains")));
        assert_eq!(owned, Biome::PLAINS);
        assert_ne!(owned, Biome::FOREST);
        assert_eq!(owned.bedrock_id(), Biome::PLAINS.bedrock_id());
        let mut set = std::collections::HashSet::new();
        set.insert(owned);
        assert!(set.contains(&Biome::PLAINS));
    }

    #[test]
    fn a_registry_with_a_repeated_id_or_a_generated_biome_without_id_is_refused() {
        assert!(BiomeRegistry::parse(r#"{"a": 1, "b": 1}"#, &[]).is_err());
        assert!(BiomeRegistry::parse(r#"{"a": 1}"#, &[Biome::new("b")]).is_err());
        assert!(BiomeRegistry::parse(r#"{"a": 1, "b": 2}"#, &[Biome::new("b")]).is_ok());
    }
}
