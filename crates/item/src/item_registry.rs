use crate::armor::{Armor, parse_armor};
use crate::component::{ItemComponent, ItemComponents};
use crate::durability::parse_durability;
use crate::item_stack::ItemStack;
use crate::recipe::{self, Recipe};
use crate::smelting::SmeltingTable;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use bedrock::protocol::ProtoVersionPackets;
use bedrock::protocol::V2259 as BedrockProtocol;
use bedrock::protocol::v776::enums::ItemVersion;
use bedrock::protocol::v776::packets::{ItemComponentPacket, ItemsEntry};
use bedrock::protocol::v2168::packets::{CreativeContentPacket, CreativeItemCategory, CreativeItemData, CreativeItemGroup};
use bedrock::protocol::v2168::types::NetworkItemInstanceDescriptor;
use bevy_ecs::prelude::{Commands, Resource};
use indexmap::IndexMap;
use rustc_hash::FxHashMap;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use tracing::{info, warn};

/// The item table the client resolves every item id against, and the creative menu built on top of
/// it. Both are vanilla data for the protocol chorus speaks.
const ITEM_PALETTE: &str = include_str!("../resources/item_palette.json");
const CREATIVE_ITEMS: &str = include_str!("../resources/creative_items.json");
const ITEM_COMPONENTS: &[u8] = include_bytes!("../resources/item_components.nbt");
const RECIPES: &str = include_str!("../resources/recipes.json");
const ITEM_TAGS: &str = include_str!("../resources/item_tags.json");
const SMELTING: &str = include_str!("../resources/smelting.json");
const RECORDS: &str = include_str!("../resources/records.json");
const ARMOR: &str = include_str!("../resources/armor.json");
const DURABILITY: &str = include_str!("../resources/durability.json");

#[derive(Deserialize)]
struct ItemPalette {
    pub items: Vec<ItemState>,
}

#[derive(Deserialize)]
struct ItemState {
    name: String,
    id: i16,
    version: i32,
    component_based: bool,
}

#[derive(Deserialize)]
struct CreativeData {
    groups: Vec<CreativeGroupData>,
    items: Vec<CreativeItemEntry>,
}

#[derive(Deserialize)]
struct CreativeGroupData {
    creative_category: i32,
    name: String,
    icon: CreativeItemEntry,
}

#[derive(Deserialize)]
struct CreativeItemEntry {
    id: String,
    #[serde(default)]
    damage: u32,
    #[serde(default)]
    block_state_b64: Option<String>,
    #[serde(default)]
    group_index: u32,
}

#[derive(Clone, Debug)]
pub struct CustomItem {
    pub identifier: String,
    pub components: nbtx::Compound,
    pub server_components: ItemComponents,
    pub max_stack_size: u16,
}

impl CustomItem {
    pub fn new(identifier: impl Into<String>, components: nbtx::Compound) -> Self {
        Self {
            identifier: identifier.into(),
            components,
            server_components: ItemComponents::new(),
            max_stack_size: 64,
        }
    }

    pub fn max_stack_size(mut self, size: u16) -> Self {
        self.max_stack_size = size;
        self
    }

    pub fn with_component<T: ItemComponent>(mut self, component: T) -> Self {
        self.server_components.insert(component);
        self
    }
}

pub struct ItemDefinition {
    pub identifier: String,
    pub runtime_id: i16,
    pub version: ItemVersion,
    pub component_based: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemThrowable {
    pub launch_power_scale: f32,
    pub max_launch_power: f32,
    pub min_draw_duration: f32,
    pub max_draw_duration: f32,
    pub scale_power_by_draw_duration: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemProjectile {
    pub entity: String,
    pub minimum_critical_power: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemCooldown {
    pub category: String,
    pub duration: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemFood {
    pub nutrition: f32,
    pub saturation: f32,
    pub always_edible: bool,
    pub converts_to: Option<i16>,
    pub effects: Vec<FoodEffect>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FoodEffect {
    pub name: String,
    pub id: Option<i32>,
    pub amplifier: u8,
    pub duration_seconds: f32,
    pub chance: f32,
}

const TICKS_PER_SECOND: f32 = 20.0;

fn nbt_number(compound: &nbtx::Compound, key: &str) -> Option<f32> {
    match compound.get(key.as_bytes())? {
        nbtx::Value::Byte(value) => Some(f32::from(*value)),
        nbtx::Value::Short(value) => Some(f32::from(*value)),
        nbtx::Value::Int(value) => Some(*value as f32),
        nbtx::Value::Long(value) => Some(*value as f32),
        nbtx::Value::Float(value) => Some(*value),
        nbtx::Value::Double(value) => Some(*value as f32),
        _ => None,
    }
}

fn nbt_string(compound: &nbtx::Compound, key: &str) -> Option<String> {
    match compound.get(key.as_bytes())? {
        nbtx::Value::String(value) => Some(value.to_string()).filter(|value| !value.is_empty()),
        _ => None,
    }
}

fn namespaced(name: &str) -> String {
    if name.contains(':') { name.to_string() } else { format!("minecraft:{name}") }
}

fn food_effect(effect: &nbtx::Compound) -> Option<FoodEffect> {
    Some(FoodEffect {
        name: nbt_string(effect, "name")?,
        id: nbt_number(effect, "id").map(|id| id as i32),
        amplifier: nbt_number(effect, "amplifier").unwrap_or(0.0) as u8,
        duration_seconds: nbt_number(effect, "duration").unwrap_or(0.0),
        chance: nbt_number(effect, "chance").unwrap_or(1.0),
    })
}

#[derive(Resource, Default)]
pub struct ItemRegistry {
    items: Vec<ItemDefinition>,
    index: HashMap<String, i16>,
    positions: HashMap<i16, usize>,
    max_stacks: HashMap<i16, u16>,
    components: HashMap<String, nbtx::Value>,

    durability: HashMap<i16, i32>,

    creative: CreativeContent,
    creative_keys: HashSet<(i16, u32, i32)>,
    block_runtime_ids: HashMap<i16, i32>,

    tags: HashMap<String, Box<[i16]>>,
    recipes: Vec<Recipe>,
    smelting: SmeltingTable,
    records: HashMap<String, u8>,
    armor: HashMap<i16, Armor>,
    server_components: FxHashMap<i16, ItemComponents>,
}

#[derive(Default)]
struct CreativeContent {
    groups: Vec<CreativeItemGroup<BedrockProtocol>>,
    contents: Vec<CreativeItemData<BedrockProtocol>>,
}

impl ItemRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn identifier(&self, runtime_id: i16) -> Option<&str> {
        self.positions.get(&runtime_id).map(|&position| self.items[position].identifier.as_str())
    }

    pub fn max_stack_size(&self, runtime_id: i16) -> u16 {
        self.max_stacks.get(&runtime_id).copied().unwrap_or(64)
    }

    pub fn vanilla() -> Self {
        let mut registry = Self::new();
        registry.load_vanilla();
        registry
    }

    #[tracing::instrument(name = "registry", skip_all)]
    pub fn load_vanilla(&mut self) {
        self.load_items();
        self.load_components();
        self.load_creative();
        self.load_tags();
        self.load_recipes();
        self.load_smelting();
        self.load_records();
        self.load_armor();
        self.load_durability();

        info!(
            "registered {} items, {} creative entries, {} recipes",
            self.items.len(),
            self.creative.contents.len(),
            self.recipes.len()
        );
    }

    pub fn init(mut commands: Commands) {
        commands.insert_resource(Self::vanilla());
    }

    fn load_items(&mut self) {
        let palette = match serde_json::from_str::<ItemPalette>(ITEM_PALETTE) {
            Ok(palette) => palette.items,
            Err(err) => {
                warn!("failed to read the item table: {}", err);
                return;
            }
        };

        for item in palette {
            self.index.insert(item.name.clone(), item.id);
            self.max_stacks.insert(item.id, crate::stack_size::max_stack_size(&item.name));
            self.positions.insert(item.id, self.items.len());
            self.items.push(ItemDefinition {
                identifier: item.name,
                runtime_id: item.id,
                version: item_version(item.version),
                component_based: item.component_based,
            });
        }
    }

    fn load_components(&mut self) {
        let mut bytes = ITEM_COMPONENTS;
        let entries: HashMap<String, HashMap<String, nbtx::Value>> = match nbtx::from_be_bytes(&mut bytes) {
            Ok(entries) => entries,
            Err(err) => {
                warn!("failed to read the item components: {}", err);
                return;
            }
        };
        for (identifier, mut entry) in entries {
            if let Some(components) = entry.remove("components") {
                self.components.insert(identifier, components);
            }
        }
    }

    fn load_creative(&mut self) {
        let creative: CreativeData = match serde_json::from_str(CREATIVE_ITEMS) {
            Ok(creative) => creative,
            Err(err) => {
                warn!("failed to read the creative contents: {}", err);
                return;
            }
        };

        self.creative.groups = creative
            .groups
            .iter()
            .map(|group| CreativeItemGroup {
                category: creative_category(group.creative_category),
                name: group.name.clone(),
                icon: self.describe(&group.icon).unwrap_or_else(air_instance),
            })
            .collect();

        self.creative.contents = creative
            .items
            .iter()
            .filter_map(|item| {
                Some(CreativeItemData {
                    creative_net_id: 0,
                    item_instance: self.describe(item)?,
                    group_id: item.group_index,
                })
            })
            .enumerate()
            .map(|(index, mut item)| {
                item.creative_net_id = index as u32 + 1;
                item
            })
            .collect();

        self.creative_keys = self
            .creative
            .contents
            .iter()
            .map(|content| (content.item_instance.id as i16, content.item_instance.aux_value, content.item_instance.block_runtime_id))
            .collect();

        self.block_runtime_ids = self
            .creative
            .contents
            .iter()
            .filter(|content| content.item_instance.aux_value == 0 && content.item_instance.block_runtime_id != 0)
            .rev()
            .map(|content| (content.item_instance.id as i16, content.item_instance.block_runtime_id))
            .collect()
    }

    fn load_records(&mut self) {
        match serde_json::from_str(RECORDS) {
            Ok(records) => self.records = records,
            Err(err) => warn!("failed to read the records: {err}"),
        }
    }

    fn load_smelting(&mut self) {
        let block_runtime_ids = self.block_runtime_ids.clone();
        let resolve = |name: &str| self.index.get(name).copied();
        let output = |id: i16, count: u16| ItemStack {
            id,
            count,
            meta: 0,
            block_runtime_id: block_runtime_ids.get(&id).copied().unwrap_or(0),
            data: None,
        };

        match SmeltingTable::parse(SMELTING, &resolve, &output) {
            Ok((table, skipped)) => {
                if skipped > 0 {
                    warn!("skipped {} smelting entries that use unknown items", skipped);
                }
                self.smelting = table;
            }
            Err(err) => warn!("failed to read the smelting table: {}", err),
        }
    }

    fn load_durability(&mut self) {
        match parse_durability(DURABILITY, &|name| self.get(name)) {
            Ok(durability) => self.durability = durability,
            Err(err) => warn!("failed to read the durability table: {}", err),
        }
        let from_components: Vec<(i16, i32)> = self
            .components
            .iter()
            .filter_map(|(name, components)| {
                let nbtx::Value::Compound(components) = components else { return None };
                let nbtx::Value::Compound(durability) = components.get("minecraft:durability".as_bytes())? else {
                    return None;
                };
                Some((self.get(name)?, nbt_number(durability, "max_durability")? as i32))
            })
            .collect();
        self.durability.extend(from_components);
    }

    fn load_armor(&mut self) {
        match parse_armor(ARMOR, &|name| self.get(name)) {
            Ok(armor) => self.armor = armor,
            Err(err) => warn!("failed to read the armor table: {}", err),
        }
    }

    pub fn armor(&self, runtime_id: i16) -> Option<&Armor> {
        self.armor.get(&runtime_id)
    }

    fn load_tags(&mut self) {
        let tags: HashMap<String, Vec<String>> = match serde_json::from_str(ITEM_TAGS) {
            Ok(tags) => tags,
            Err(err) => {
                warn!("failed to read the item tags: {err}");
                return;
            }
        };
        self.tags = tags
            .into_iter()
            .map(|(tag, items)| {
                let mut ids: Vec<i16> = items.iter().filter_map(|item| self.index.get(item).copied()).collect();
                ids.sort_unstable();
                ids.dedup();
                (tag, ids.into_boxed_slice())
            })
            .collect();
    }

    pub fn tag_items(&self, tag: &str) -> Option<&[i16]> {
        self.tags.get(tag).map(|items| &**items)
    }

    pub fn insert_tag(&mut self, tag: impl Into<String>, mut items: Vec<i16>) {
        items.sort_unstable();
        items.dedup();
        self.tags.insert(tag.into(), items.into_boxed_slice());
    }

    pub fn has_tag(&self, id: i16, tag: &str) -> bool {
        self.tag_items(tag).is_some_and(|items| items.binary_search(&id).is_ok())
    }

    fn load_recipes(&mut self) {
        let block_runtime_ids = self.block_runtime_ids.clone();

        let item = |name: &str| self.index.get(name).copied();
        let tag = |name: &str| self.tag_items(name).map(Box::from);
        let output = |id: i16, count: u16, meta: u32| ItemStack {
            id,
            count,
            meta,
            block_runtime_id: if meta == 0 { block_runtime_ids.get(&id).copied().unwrap_or(0) } else { 0 },
            data: None,
        };
        let context = recipe::RecipeContext {
            item: &item,
            tag: &tag,
            output: &output,
        };

        match recipe::parse_recipes(RECIPES, &context) {
            Ok((recipes, skipped)) => {
                if skipped > 0 {
                    warn!("skipped {} recipes that use unknown items", skipped);
                }
                self.recipes = recipes;
            }
            Err(err) => warn!("failed to read the recipes: {}", err),
        }
    }

    fn describe(&self, entry: &CreativeItemEntry) -> Option<NetworkItemInstanceDescriptor> {
        let runtime_id = *self.index.get(&entry.id)?;

        Some(NetworkItemInstanceDescriptor {
            id: runtime_id as i32,
            stack_size: 1,
            aux_value: entry.damage,
            block_runtime_id: entry.block_state_b64.as_deref().and_then(block_runtime_id).unwrap_or(0),
            user_data_buffer: vec![],
        })
    }

    pub fn register_item(&mut self, item: CustomItem) -> i16 {
        let runtime_id = match self.get(&item.identifier) {
            Some(runtime_id) => runtime_id,
            None => {
                let runtime_id = self.items.iter().map(|definition| definition.runtime_id).max().unwrap_or(0).saturating_add(1);
                self.index.insert(item.identifier.clone(), runtime_id);
                self.positions.insert(runtime_id, self.items.len());
                self.items.push(ItemDefinition {
                    identifier: item.identifier.clone(),
                    runtime_id,
                    version: ItemVersion::DataDriven,
                    component_based: true,
                });
                runtime_id
            }
        };
        self.max_stacks.insert(runtime_id, item.max_stack_size);
        self.components.insert(item.identifier, nbtx::Value::Compound(item.components));
        if item.server_components.is_empty() {
            self.server_components.remove(&runtime_id);
        } else {
            self.server_components.insert(runtime_id, item.server_components);
        }
        runtime_id
    }

    pub fn components(&self, item: i16) -> Option<&ItemComponents> {
        self.server_components.get(&item)
    }

    pub fn component<T: ItemComponent>(&self, item: i16) -> Option<&T> {
        self.server_components.get(&item)?.get::<T>()
    }

    pub fn has_component<T: ItemComponent>(&self, item: i16) -> bool {
        self.server_components.get(&item).is_some_and(ItemComponents::contains::<T>)
    }

    pub fn stack_component<T: ItemComponent>(&self, stack: &ItemStack) -> Option<&T> {
        if stack.is_empty() { None } else { self.component::<T>(stack.id) }
    }

    pub fn insert_component<T: ItemComponent>(&mut self, item: i16, component: T) {
        self.server_components.entry(item).or_default().insert(component);
    }

    pub fn insert_component_for<T: ItemComponent>(&mut self, identifier: &str, component: T) -> Option<i16> {
        let item = self.get(identifier)?;
        self.insert_component(item, component);
        Some(item)
    }

    pub fn remove_component<T: ItemComponent>(&mut self, item: i16) -> bool {
        self.server_components.get_mut(&item).is_some_and(ItemComponents::remove::<T>)
    }

    pub fn items(&self) -> &[ItemDefinition] {
        &self.items
    }

    pub fn get(&self, identifier: &str) -> Option<i16> {
        self.index.get(identifier).copied()
    }

    pub fn creative_item(&self, creative_net_id: u32) -> Option<ItemStack> {
        let content = self.creative.contents.get(creative_net_id.checked_sub(1)? as usize)?;
        let descriptor = &content.item_instance;

        Some(ItemStack {
            id: i16::try_from(descriptor.id).ok()?,
            count: 1,
            meta: descriptor.aux_value,
            block_runtime_id: descriptor.block_runtime_id,
            data: None,
        })
    }

    pub fn max_durability(&self, id: i16) -> Option<i32> {
        self.durability.get(&id).copied()
    }

    pub fn block_runtime_id(&self, id: i16) -> Option<i32> {
        self.block_runtime_ids.get(&id).copied()
    }

    pub fn is_creative_item(&self, id: i16, meta: u32, block_runtime_id: i32) -> bool {
        self.creative_keys.contains(&(id, meta, block_runtime_id))
    }

    pub fn to_packet(&self) -> ItemComponentPacket<BedrockProtocol> {
        ItemComponentPacket {
            items: self
                .items
                .iter()
                .filter_map(|item| {
                    let components = self.components.get(&item.identifier)?;
                    Some(ItemsEntry {
                        component_item_name: item.identifier.clone(),
                        runtime_id: item.runtime_id,
                        is_component_based: item.component_based,
                        version: item.version.clone(),
                        component_data: nbtx::Value::Compound(IndexMap::from([("components".into(), components.clone())])),
                    })
                })
                .collect(),
        }
    }

    pub fn client_component(&self, runtime_id: i16, name: &str) -> Option<&nbtx::Compound> {
        let nbtx::Value::Compound(components) = self.components.get(self.identifier(runtime_id)?)? else {
            return None;
        };
        match components.get(name.as_bytes())? {
            nbtx::Value::Compound(component) => Some(component),
            _ => None,
        }
    }

    pub fn throwable(&self, runtime_id: i16) -> Option<ItemThrowable> {
        let throwable = self.client_component(runtime_id, "minecraft:throwable")?;
        Some(ItemThrowable {
            launch_power_scale: nbt_number(throwable, "launch_power_scale").unwrap_or(1.0),
            max_launch_power: nbt_number(throwable, "max_launch_power").unwrap_or(1.0),
            min_draw_duration: nbt_number(throwable, "min_draw_duration").unwrap_or(0.0),
            max_draw_duration: nbt_number(throwable, "max_draw_duration").unwrap_or(0.0),
            scale_power_by_draw_duration: nbt_number(throwable, "scale_power_by_draw_duration").is_some_and(|value| value != 0.0),
        })
    }

    pub fn projectile(&self, runtime_id: i16) -> Option<ItemProjectile> {
        let projectile = self.client_component(runtime_id, "minecraft:projectile")?;
        let entity = nbt_string(projectile, "projectile_entity")?;
        let entity = entity.split('<').next().unwrap_or_default();
        Some(ItemProjectile {
            entity: namespaced(entity),
            minimum_critical_power: nbt_number(projectile, "minimum_critical_power").unwrap_or(0.0),
        })
    }

    pub fn cooldown(&self, runtime_id: i16) -> Option<ItemCooldown> {
        let cooldown = self.client_component(runtime_id, "minecraft:cooldown")?;
        Some(ItemCooldown {
            category: nbt_string(cooldown, "category").unwrap_or_default(),
            duration: nbt_number(cooldown, "duration")?,
        })
    }

    pub fn swing_ticks(&self, runtime_id: i16) -> Option<i64> {
        let swing = self.client_component(runtime_id, "minecraft:swing_duration")?;
        nbt_number(swing, "value").map(|seconds| (seconds * TICKS_PER_SECOND).round() as i64)
    }

    pub fn food(&self, runtime_id: i16) -> Option<ItemFood> {
        let identifier = self.identifier(runtime_id)?;
        let nbtx::Value::Compound(components) = self.components.get(identifier)? else {
            return None;
        };
        let nbtx::Value::Compound(food) = components.get("minecraft:food".as_bytes())? else {
            return None;
        };
        let nutrition = nbt_number(food, "nutrition")?;
        let effects = match food.get("effects".as_bytes()) {
            Some(nbtx::Value::List(nbtx::ValueList::Compound(effects))) => effects.iter().filter_map(food_effect).collect(),
            _ => Vec::new(),
        };
        Some(ItemFood {
            nutrition,
            saturation: nutrition * nbt_number(food, "saturation_modifier").unwrap_or(0.0) * 2.0,
            always_edible: nbt_number(food, "can_always_eat").is_some_and(|value| value != 0.0),
            converts_to: nbt_string(food, "using_converts_to").and_then(|name| self.get(&namespaced(&name))),
            effects,
        })
    }

    pub fn use_movement_modifier(&self, runtime_id: i16) -> Option<f32> {
        let identifier = self.identifier(runtime_id)?;
        let nbtx::Value::Compound(components) = self.components.get(identifier)? else {
            return None;
        };
        let nbtx::Value::Compound(modifiers) = components.get("minecraft:use_modifiers".as_bytes())? else {
            return None;
        };
        nbt_number(modifiers, "movement_modifier")
    }

    pub fn smelting(&self) -> &SmeltingTable {
        &self.smelting
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn is_smeltable(&self, identifier: &str) -> bool {
        self.get(identifier).is_some_and(|id| self.smelting.recipe(id).is_some())
    }

    pub fn is_fuel(&self, identifier: &str) -> bool {
        self.get(identifier).is_some_and(|id| self.smelting.fuel(id).is_some())
    }

    pub fn smelting_experience(&self, identifier: &str) -> f32 {
        self.get(identifier).map_or(0.0, |id| self.smelting.experience(id))
    }

    pub fn durability_of(&self, identifier: &str) -> Option<i32> {
        self.max_durability(self.get(identifier)?)
    }

    pub fn record_signal(&self, identifier: &str) -> Option<u8> {
        self.records.get(identifier).copied()
    }

    pub fn recipe(&self, network_id: u32) -> Option<&Recipe> {
        self.recipes.get(network_id.checked_sub(1)? as usize)
    }

    pub fn to_crafting_packet(&self) -> <BedrockProtocol as ProtoVersionPackets>::CraftingDataPacket {
        recipe::crafting_packet(&self.recipes, &|id| self.identifier(id).map(str::to_string))
    }

    pub fn to_creative_packet(&self) -> <BedrockProtocol as ProtoVersionPackets>::CreativeContentPacket {
        CreativeContentPacket {
            groups: self.creative.groups.clone(),
            contents: self.creative.contents.clone(),
        }
    }
}

/// The block state the item places carries its own network id, so it does not have to be derived.
fn block_runtime_id(block_state_b64: &str) -> Option<i32> {
    let bytes = BASE64_STANDARD.decode(block_state_b64).ok()?;
    let state: HashMap<String, nbtx::Value> = nbtx::from_le_bytes(&mut bytes.as_slice()).ok()?;

    match state.get("network_id")? {
        nbtx::Value::Int(id) => Some(*id),
        _ => None,
    }
}

fn item_version(version: i32) -> ItemVersion {
    match version {
        0 => ItemVersion::Legacy,
        1 => ItemVersion::DataDriven,
        _ => ItemVersion::None,
    }
}

fn creative_category(category: i32) -> CreativeItemCategory {
    match category {
        1 => CreativeItemCategory::Construction,
        2 => CreativeItemCategory::Nature,
        3 => CreativeItemCategory::Equipment,
        4 => CreativeItemCategory::Items,
        _ => CreativeItemCategory::All,
    }
}

fn air_instance() -> NetworkItemInstanceDescriptor {
    NetworkItemInstanceDescriptor {
        id: 0,
        stack_size: 0,
        aux_value: 0,
        block_runtime_id: 0,
        user_data_buffer: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn custom_items_get_a_free_id_and_reach_the_component_packet() {
        let mut registry = registry();
        let highest = registry.items().iter().map(|item| item.runtime_id).max().unwrap();
        let components = nbtx::Compound::from([("item_properties".into(), nbtx::Value::Compound(nbtx::Compound::new()))]);
        let id = registry.register_item(CustomItem::new("game:ruby", components.clone()).max_stack_size(16));
        assert_eq!(id, highest + 1);
        assert_eq!(registry.get("game:ruby"), Some(id));
        assert_eq!(registry.identifier(id), Some("game:ruby"));
        assert_eq!(registry.max_stack_size(id), 16);
        assert!(registry.to_packet().items.iter().any(|entry| entry.component_item_name == "game:ruby" && entry.runtime_id == id));
        assert_eq!(registry.register_item(CustomItem::new("game:ruby", components)), id);
        assert_eq!(registry.max_stack_size(id), 64);
    }

    #[derive(Debug, PartialEq)]
    struct Sharpness(u8);
    impl ItemComponent for Sharpness {}

    #[derive(Debug)]
    struct Glows;
    impl ItemComponent for Glows {}

    #[test]
    fn components_attach_look_up_and_replace_after_startup() {
        let mut registry = registry();
        let stick = registry.get("minecraft:stick").unwrap();
        assert_eq!(registry.component::<Sharpness>(stick), None);
        assert_eq!(registry.insert_component_for("minecraft:stick", Sharpness(1)), Some(stick));
        assert_eq!(registry.insert_component_for("game:missing", Sharpness(1)), None);
        registry.insert_component(stick, Glows);
        assert_eq!(registry.component::<Sharpness>(stick), Some(&Sharpness(1)));
        assert!(registry.has_component::<Glows>(stick));

        registry.insert_component(stick, Sharpness(4));
        assert_eq!(registry.component::<Sharpness>(stick), Some(&Sharpness(4)));
        assert_eq!(registry.components(stick).map(ItemComponents::len), Some(2));

        let stack = ItemStack {
            id: stick,
            count: 1,
            ..ItemStack::default()
        };
        assert_eq!(registry.stack_component::<Sharpness>(&stack), Some(&Sharpness(4)));
        assert_eq!(registry.stack_component::<Sharpness>(&ItemStack { count: 0, ..stack }), None);

        assert!(registry.remove_component::<Glows>(stick));
        assert!(!registry.has_component::<Glows>(stick));
        assert!(!registry.remove_component::<Glows>(stick));
    }

    #[test]
    fn custom_items_carry_server_components_and_reregistering_replaces_them() {
        let mut registry = registry();
        let id = registry.register_item(CustomItem::new("game:blade", nbtx::Compound::new()).with_component(Sharpness(2)).with_component(Glows));
        assert_eq!(registry.component::<Sharpness>(id), Some(&Sharpness(2)));
        assert!(registry.has_component::<Glows>(id));
        assert_eq!(registry.register_item(CustomItem::new("game:blade", nbtx::Compound::new()).with_component(Sharpness(3))), id);
        assert_eq!(registry.component::<Sharpness>(id), Some(&Sharpness(3)));
        assert!(!registry.has_component::<Glows>(id));
        registry.register_item(CustomItem::new("game:blade", nbtx::Compound::new()));
        assert!(registry.components(id).is_none());
    }

    fn registry() -> ItemRegistry {
        let mut registry = ItemRegistry::new();
        registry.load_items();
        registry.load_components();
        registry.load_creative();
        registry.load_tags();
        registry.load_recipes();
        registry.load_smelting();
        registry.load_records();
        registry.load_armor();
        registry.load_durability();
        registry
    }

    #[test]
    fn wind_charges_read_their_launch_components() {
        let registry = registry();
        let id = registry.get("minecraft:wind_charge").unwrap();
        let throwable = registry.throwable(id).unwrap();
        assert_eq!((throwable.launch_power_scale, throwable.max_launch_power, throwable.scale_power_by_draw_duration), (1.5, 1.5, false));
        assert_eq!(registry.projectile(id).unwrap().entity, "minecraft:wind_charge_projectile");
        assert_eq!(
            registry.cooldown(id).unwrap(),
            ItemCooldown {
                category: "wind_charge".into(),
                duration: 0.5
            }
        );
        assert_eq!(registry.throwable(registry.get("minecraft:stone").unwrap()), None);
    }

    #[test]
    fn swing_duration_comes_from_item_data() {
        let registry = registry();
        assert_eq!(registry.swing_ticks(registry.get("minecraft:diamond_spear").unwrap()), Some(21));
        assert_eq!(registry.swing_ticks(registry.get("minecraft:stone").unwrap()), None);
    }

    #[test]
    fn known_items_resolve_by_identifier() {
        let registry = registry();
        for identifier in ["minecraft:stone", "minecraft:apple", "minecraft:diamond"] {
            assert!(registry.get(identifier).is_some(), "{identifier}");
        }
        assert_eq!(registry.get("minecraft:not_an_item"), None);
    }

    #[test]
    fn lookups_agree_with_the_item_list() {
        let registry = registry();
        assert!(!registry.items().is_empty());
        for item in registry.items() {
            assert_eq!(registry.get(&item.identifier), Some(item.runtime_id), "{}", item.identifier);
        }
    }

    #[test]
    fn identifiers_and_runtime_ids_are_unique() {
        let registry = registry();
        let identifiers: HashSet<&str> = registry.items().iter().map(|item| item.identifier.as_str()).collect();
        let ids: HashSet<i16> = registry.items().iter().map(|item| item.runtime_id).collect();
        assert_eq!(identifiers.len(), registry.items().len());
        assert_eq!(ids.len(), registry.items().len());
    }

    #[test]
    fn spears_keep_their_full_speed_while_used() {
        let registry = registry();
        let spear = registry.get("minecraft:iron_spear").expect("a spear");
        assert_eq!(registry.use_movement_modifier(spear), Some(1.0));
        assert_eq!(registry.use_movement_modifier(registry.get("minecraft:bow").expect("a bow")), None);
    }

    #[test]
    fn the_item_packet_lists_the_items_that_have_components() {
        let registry = registry();
        let packet = registry.to_packet();
        assert!(!packet.items.is_empty() && packet.items.len() < registry.items().len());
        let apple = packet.items.iter().find(|item| item.component_item_name == "minecraft:apple").unwrap();
        assert_eq!(Some(apple.runtime_id), registry.get("minecraft:apple"));
    }

    fn child<'a>(value: &'a nbtx::Value, key: &str) -> &'a nbtx::Value {
        let nbtx::Value::Compound(compound) = value else { panic!("{key}: not a compound") };
        compound
            .iter()
            .find(|(name, _)| name.as_slice() == key.as_bytes())
            .map(|(_, value)| value)
            .unwrap_or_else(|| panic!("{key} is missing"))
    }

    #[test]
    fn a_golden_apple_can_always_be_eaten() {
        let registry = registry();
        let packet = registry.to_packet();
        let apple = packet.items.iter().find(|item| item.component_item_name == "minecraft:golden_apple").unwrap();
        let components = child(&apple.component_data, "components");
        let food = child(components, "minecraft:food");
        assert!(matches!(child(food, "can_always_eat"), nbtx::Value::Byte(1)));
    }

    #[test]
    fn creative_blocks_are_known_to_the_block_registry() {
        let mut blocks = chorus_block::block_registry::BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let registry = registry();
        let unknown: Vec<i32> = registry
            .creative
            .contents
            .iter()
            .map(|entry| entry.item_instance.block_runtime_id)
            .filter(|id| *id != 0 && blocks.get_permutation(chorus_block::BlockId(*id)).is_none())
            .collect();
        assert!(unknown.is_empty(), "{} creative blocks are not in the block registry, first {:?}", unknown.len(), unknown.first());
    }

    #[test]
    fn the_creative_list_is_not_empty_and_has_sequential_net_ids() {
        let registry = registry();
        let packet = registry.to_creative_packet();
        assert!(!packet.contents.is_empty());
        assert!(!packet.groups.is_empty());
        for (index, entry) in packet.contents.iter().enumerate() {
            assert_eq!(entry.creative_net_id, index as u32 + 1);
            assert!((entry.group_id as usize) < packet.groups.len());
        }
    }

    #[test]
    fn creative_entries_point_at_registered_items() {
        let registry = registry();
        let ids: HashSet<i32> = registry.items().iter().map(|item| item.runtime_id as i32).collect();
        for entry in registry.to_creative_packet().contents {
            assert!(ids.contains(&entry.item_instance.id), "creative entry {}", entry.creative_net_id);
        }
    }

    #[test]
    fn an_empty_registry_has_no_items_and_no_creative_entries() {
        let registry = ItemRegistry::new();
        assert!(registry.items().is_empty());
        assert_eq!(registry.get("minecraft:stone"), None);
        assert!(registry.to_creative_packet().contents.is_empty());
    }

    #[test]
    fn exactly_the_seven_axes_carry_the_axe_tag() {
        let registry = registry();
        let mut tagged: Vec<&str> = registry.tag_items("minecraft:is_axe").unwrap().iter().map(|id| registry.identifier(*id).unwrap()).collect();
        tagged.sort_unstable();
        let expected = ["copper", "diamond", "golden", "iron", "netherite", "stone", "wooden"].map(|material| format!("minecraft:{material}_axe"));
        assert_eq!(tagged, expected.iter().map(String::as_str).collect::<Vec<_>>());
    }

    #[test]
    fn creative_items_are_recognised_exactly() {
        let registry = registry();
        let first = &registry.creative.contents[0].item_instance;
        let (id, meta, block) = (first.id as i16, first.aux_value, first.block_runtime_id);

        assert!(registry.is_creative_item(id, meta, block));
        assert!(!registry.is_creative_item(id, meta.wrapping_add(12345), block));
        assert!(!registry.is_creative_item(i16::MAX, 0, 0));
    }

    #[test]
    fn damageable_items_do_not_stack() {
        let registry = registry();
        let id = |name: &str| registry.get(name).unwrap();
        assert_eq!(registry.max_stack_size(id("minecraft:diamond_pickaxe")), 1);
        assert_eq!(registry.max_stack_size(id("minecraft:iron_chestplate")), 1);
        assert_eq!(registry.max_stack_size(id("minecraft:apple")), 64);
        assert_eq!(registry.max_stack_size(id("minecraft:lava_bucket")), 1);
        assert_eq!(registry.max_stack_size(id("minecraft:bucket")), 16);
        assert_eq!(registry.max_stack_size(id("minecraft:snowball")), 16);
        assert_eq!(registry.max_stack_size(id("minecraft:crossbow")), 1);
        assert_eq!(registry.max_durability(id("minecraft:diamond_pickaxe")), Some(1561));
        assert_eq!(registry.max_durability(id("minecraft:golden_shovel")), Some(32));
        assert_eq!(registry.max_durability(id("minecraft:leather_helmet")), Some(55));
        assert_eq!(registry.max_durability(id("minecraft:netherite_boots")), Some(481));
        assert_eq!(registry.max_durability(id("minecraft:copper_pickaxe")), Some(190));
        assert_eq!(registry.max_durability(id("minecraft:flint_and_steel")), Some(64));
        assert_eq!(registry.max_durability(id("minecraft:iron_spear")), Some(250));
        assert_eq!(registry.max_durability(id("minecraft:stick")), None);
    }

    #[test]
    fn every_recipe_loads_with_registered_items() {
        let registry = registry();
        let expected = RECIPES.lines().filter(|line| line.contains("\"type\"")).count();
        assert_eq!(registry.recipes().len(), expected);

        let ids: HashSet<i16> = registry.items().iter().map(|item| item.runtime_id).collect();
        for (index, recipe) in registry.recipes().iter().enumerate() {
            assert_eq!(recipe.network_id as usize, index + 1);
            assert!(ids.contains(&recipe.output.id));
            assert!(recipe.output.count > 0);
            assert_eq!(registry.recipe(recipe.network_id).map(|found| found.network_id), Some(recipe.network_id));
        }
        assert!(registry.recipe(0).is_none());

        let packet = registry.to_crafting_packet();
        assert_eq!(packet.shaped_recipes.len() + packet.shapeless_recipes.len(), expected);
    }

    #[test]
    fn crafting_a_table_needs_four_planks() {
        let registry = registry();
        let planks = registry.get("minecraft:oak_planks").unwrap();
        let table = registry.get("minecraft:crafting_table").unwrap();
        let recipe = registry.recipes().iter().find(|recipe| recipe.output.id == table).unwrap();
        assert_ne!(recipe.output.block_runtime_id, 0);

        let mut grid = vec![ItemStack::air(); recipe::GRID_SIZE];
        for slot in [0, 1, 3, 4] {
            grid[slot] = ItemStack {
                id: planks,
                count: 1,
                ..ItemStack::default()
            };
        }
        assert!(recipe.matches(&grid));
        grid[4] = ItemStack::air();
        assert!(!recipe.matches(&grid));
    }

    #[test]
    fn mixed_planks_craft_sticks_through_the_planks_tag() {
        let registry = registry();
        let id = |name: &str| registry.get(name).unwrap();
        assert!(registry.has_tag(id("minecraft:spruce_planks"), "minecraft:planks"));
        assert!(!registry.has_tag(id("minecraft:stone"), "minecraft:planks"));

        let plank = |name: &str| ItemStack {
            id: id(name),
            count: 1,
            ..ItemStack::default()
        };
        let mut grid = vec![ItemStack::air(); recipe::GRID_SIZE];
        grid[1] = plank("minecraft:oak_planks");
        grid[4] = plank("minecraft:spruce_planks");
        let stick = id("minecraft:stick");
        assert!(registry.recipes().iter().any(|recipe| recipe.output.id == stick && recipe.output.count == 4 && recipe.matches(&grid)));
        grid[4] = ItemStack {
            id: id("minecraft:stone"),
            count: 1,
            ..ItemStack::default()
        };
        assert!(!registry.recipes().iter().any(|recipe| recipe.output.id == stick && recipe.matches(&grid)));
    }

    #[test]
    fn creative_items_resolve_by_network_id() {
        let registry = registry();
        let first = &registry.creative.contents[0];
        let item = registry.creative_item(first.creative_net_id).expect("first entry resolves");

        assert!(registry.is_creative_item(item.id, item.meta, item.block_runtime_id));
        assert_eq!(item.count, 1);
        assert!(registry.creative_item(0).is_none());
        assert!(registry.creative_item(u32::MAX).is_none());
    }

    #[test]
    fn every_smelting_entry_loads_with_registered_items() {
        let registry = registry();
        let recipes = SMELTING.lines().filter(|line| line.contains("\"group\"")).count();
        let fuels = SMELTING.lines().filter(|line| line.contains("\"ticks\"")).count();
        assert_eq!(registry.smelting().recipe_count(), recipes);
        assert_eq!(registry.smelting().fuel_count(), fuels);

        let id = |name: &str| registry.get(name).unwrap();
        let glass = registry.smelting().recipe(id("minecraft:sand")).unwrap();
        assert_eq!(glass.output.id, id("minecraft:glass"));
        assert_ne!(glass.output.block_runtime_id, 0);
        assert_eq!(registry.smelting().fuel(id("minecraft:coal")).map(|fuel| fuel.ticks), Some(1600));
        assert_eq!(registry.smelting().experience(id("minecraft:iron_ingot")), 0.7);
        assert_eq!(registry.armor.len(), ARMOR.lines().filter(|line| line.contains("\"slot\"")).count());
        assert_eq!(registry.smelting().experience(id("minecraft:glass")), 0.1);
        assert_eq!(
            registry.smelting().fuel(id("minecraft:lava_bucket")).and_then(|fuel| fuel.remainder.as_ref()).map(|stack| stack.id),
            Some(id("minecraft:bucket"))
        );
        assert!(registry.smelting().fuel(id("minecraft:stone")).is_none());
    }
}
