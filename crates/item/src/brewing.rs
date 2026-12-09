use crate::item_stack::ItemStack;
use bedrock::protocol::v662::types::{ContainerMixDataEntry, PotionMixDataEntry};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MixEntry {
    from: String,
    ingredient: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BrewingFile {
    fuel: HashMap<String, u8>,
    bottles: Vec<String>,
    potion_containers: Vec<String>,
    container_mixes: Vec<MixEntry>,
    potion_mixes: Vec<MixEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerMix {
    pub from: i16,
    pub ingredient: i16,
    pub to: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PotionMix {
    pub from: u32,
    pub ingredient: i16,
    pub to: u32,
}

#[derive(Clone, Debug, Default)]
pub struct BrewingTable {
    fuel: HashMap<i16, u8>,
    bottles: HashSet<i16>,
    potion_containers: Vec<i16>,
    container_mixes: Vec<ContainerMix>,
    potion_mixes: Vec<PotionMix>,
    ingredients: HashSet<i16>,
}

impl BrewingTable {
    pub(crate) fn parse(source: &str, resolve: &dyn Fn(&str) -> Option<i16>, potion: &dyn Fn(&str) -> Option<u32>) -> Result<(Self, usize), String> {
        let file: BrewingFile = serde_json::from_str(source).map_err(|error| error.to_string())?;
        let meta = |name: &str| potion(name).ok_or_else(|| format!("unknown potion {name}"));
        let mut skipped = 0;
        let mut known = |names: Vec<String>| {
            names
                .into_iter()
                .filter_map(|name| {
                    let id = resolve(&name);
                    skipped += usize::from(id.is_none());
                    id
                })
                .collect::<Vec<i16>>()
        };

        let bottles = known(file.bottles);
        let potion_containers = known(file.potion_containers);

        let mut container_mixes = Vec::new();
        for entry in file.container_mixes {
            match (resolve(&entry.from), resolve(&entry.ingredient), resolve(&entry.to)) {
                (Some(from), Some(ingredient), Some(to)) => container_mixes.push(ContainerMix { from, ingredient, to }),
                _ => skipped += 1,
            }
        }

        let mut potion_mixes = Vec::new();
        for entry in file.potion_mixes {
            let (from, to) = (meta(&entry.from)?, meta(&entry.to)?);
            match resolve(&entry.ingredient) {
                Some(ingredient) => potion_mixes.push(PotionMix { from, ingredient, to }),
                None => skipped += 1,
            }
        }

        let mut seen = HashSet::new();
        if let Some(duplicate) = container_mixes.iter().find(|mix| !seen.insert((mix.from, mix.ingredient))) {
            return Err(format!("duplicate container mix {} + {}", duplicate.from, duplicate.ingredient));
        }
        let mut seen = HashSet::new();
        if let Some(duplicate) = potion_mixes.iter().find(|mix| !seen.insert((mix.from, mix.ingredient))) {
            return Err(format!("duplicate potion mix {} + {}", duplicate.from, duplicate.ingredient));
        }

        let ingredients = container_mixes.iter().map(|mix| mix.ingredient).chain(potion_mixes.iter().map(|mix| mix.ingredient)).collect();
        let fuel = file.fuel.into_iter().filter_map(|(name, uses)| Some((resolve(&name)?, uses))).collect();

        let table = Self {
            fuel,
            bottles: bottles.into_iter().collect(),
            potion_containers,
            container_mixes,
            potion_mixes,
            ingredients,
        };
        Ok((table, skipped))
    }

    pub fn container_mixes(&self) -> &[ContainerMix] {
        &self.container_mixes
    }

    pub fn potion_mixes(&self) -> &[PotionMix] {
        &self.potion_mixes
    }

    pub fn potion_containers(&self) -> &[i16] {
        &self.potion_containers
    }

    pub fn is_ingredient(&self, stack: &ItemStack) -> bool {
        !stack.is_empty() && self.ingredients.contains(&stack.id)
    }

    pub fn is_bottle(&self, stack: &ItemStack) -> bool {
        !stack.is_empty() && self.bottles.contains(&stack.id)
    }

    pub fn fuel_uses(&self, stack: &ItemStack) -> Option<u8> {
        if stack.is_empty() {
            return None;
        }
        self.fuel.get(&stack.id).copied()
    }

    pub fn mix(&self, ingredient: &ItemStack, bottle: &ItemStack) -> Option<ItemStack> {
        if ingredient.is_empty() || bottle.is_empty() {
            return None;
        }

        if let Some(mix) = self.container_mixes.iter().find(|mix| mix.from == bottle.id && mix.ingredient == ingredient.id) {
            return Some(ItemStack {
                id: mix.to,
                block_runtime_id: 0,
                ..bottle.clone()
            });
        }
        if !self.potion_containers.contains(&bottle.id) {
            return None;
        }
        self.potion_mixes
            .iter()
            .find(|mix| mix.from == bottle.meta && mix.ingredient == ingredient.id)
            .map(|mix| ItemStack { meta: mix.to, ..bottle.clone() })
    }

    pub(crate) fn packet_potion_mixes(&self) -> Vec<PotionMixDataEntry> {
        self.potion_containers
            .iter()
            .flat_map(|container| {
                self.potion_mixes.iter().map(move |mix| PotionMixDataEntry {
                    input_potion_id: i32::from(*container),
                    input_item_aux: mix.from as i32,
                    reagent_item_id: i32::from(mix.ingredient),
                    reagent_item_aux: 0,
                    output_potion_id: i32::from(*container),
                    output_item_aux: mix.to as i32,
                })
            })
            .collect()
    }

    pub(crate) fn packet_container_mixes(&self) -> Vec<ContainerMixDataEntry> {
        self.container_mixes
            .iter()
            .map(|mix| ContainerMixDataEntry {
                input_item_id: i32::from(mix.from),
                reagent_item_id: i32::from(mix.ingredient),
                output_item_id: i32::from(mix.to),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(name: &str) -> Option<i16> {
        match name {
            "bottle" => Some(1),
            "potion" => Some(2),
            "sugar" => Some(3),
            "unknown_item" => None,
            _ => Some(9),
        }
    }

    fn potion(name: &str) -> Option<u32> {
        match name {
            "water" => Some(0),
            "mundane" => Some(1),
            "thick" => Some(3),
            _ => None,
        }
    }

    fn parse(mixes: &str) -> Result<(BrewingTable, usize), String> {
        let source = format!(r#"{{"fuel":{{"sugar":4}},"bottles":["bottle"],"potion_containers":["potion"],"container_mixes":[],"potion_mixes":{mixes}}}"#);
        BrewingTable::parse(&source, &resolve, &potion)
    }

    #[test]
    fn unknown_potions_and_duplicate_mixes_are_rejected() {
        let broken = parse(r#"[{"from":"nonsense","ingredient":"sugar","to":"water"}]"#);
        assert!(broken.unwrap_err().contains("nonsense"));
        let twice = parse(r#"[{"from":"water","ingredient":"sugar","to":"mundane"},{"from":"water","ingredient":"sugar","to":"thick"}]"#);
        assert!(twice.unwrap_err().contains("duplicate"));
    }

    #[test]
    fn mixes_with_unknown_items_are_skipped() {
        let (table, skipped) = parse(r#"[{"from":"water","ingredient":"unknown_item","to":"mundane"},{"from":"water","ingredient":"sugar","to":"thick"}]"#).unwrap();
        assert_eq!(skipped, 1);
        assert_eq!(table.potion_mixes(), [PotionMix { from: 0, ingredient: 3, to: 3 }]);
    }

    #[test]
    fn a_potion_mix_is_sent_once_per_potion_container() {
        let (table, _) = parse(r#"[{"from":"water","ingredient":"sugar","to":"mundane"}]"#).unwrap();
        let sent = table.packet_potion_mixes();
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0].input_potion_id, sent[0].input_item_aux, sent[0].reagent_item_id, sent[0].output_item_aux), (2, 0, 3, 1));
    }
}
