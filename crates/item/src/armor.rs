use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Armor {
    pub slot: usize,
    #[serde(default)]
    pub points: u32,
    #[serde(default)]
    pub toughness: f32,
    #[serde(default)]
    pub knockback_resistance: f32,
}

pub(crate) fn parse_armor(source: &str, resolve: &dyn Fn(&str) -> Option<i16>) -> Result<HashMap<i16, Armor>, serde_json::Error> {
    let entries: HashMap<String, Armor> = serde_json::from_str(source)?;
    Ok(entries.into_iter().filter_map(|(name, armor)| Some((resolve(&name)?, armor))).collect())
}
