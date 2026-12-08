use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct RepairTable {
    tiers: HashMap<String, Vec<String>>,
    items: HashMap<String, Vec<String>>,
}

pub(crate) fn parse_repair(
    source: &str,
    resolve: &dyn Fn(&str) -> Option<i16>,
    tag_items: &dyn Fn(&str) -> Option<Vec<i16>>,
) -> Result<HashMap<i16, Box<[i16]>>, serde_json::Error> {
    let table: RepairTable = serde_json::from_str(source)?;
    let materials = |names: &[String]| -> Box<[i16]> {
        let mut ids: Vec<i16> = names
            .iter()
            .flat_map(|name| tag_items(name).unwrap_or_else(|| resolve(name).into_iter().collect()))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.into_boxed_slice()
    };

    let mut repair = HashMap::new();
    for (tier, names) in &table.tiers {
        let tier_materials = materials(names);
        for id in tag_items(tier).unwrap_or_default() {
            repair.insert(id, tier_materials.clone());
        }
    }
    for (item, names) in &table.items {
        if let Some(id) = resolve(item) {
            repair.insert(id, materials(names));
        }
    }
    Ok(repair)
}
