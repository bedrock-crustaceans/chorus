use glam::{IVec3, Vec2, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct StoredItem {
    pub name: String,
    pub count: u8,
    pub damage: i16,
    pub block: Option<nbtx::Compound>,
    pub tag: Option<nbtx::Compound>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredSlot {
    pub slot: u8,
    pub item: StoredItem,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StoredVitals {
    pub health: Option<f32>,
    pub food: Option<f32>,
    pub saturation: Option<f32>,
    pub exhaustion: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StoredExperience {
    pub level: i32,
    pub progress: f32,
    pub total: i32,
}

impl StoredExperience {
    fn insert_into(&self, tag: &mut nbtx::Compound) {
        tag.insert("XpLevel".into(), nbtx::Value::Int(self.level));
        tag.insert("XpP".into(), nbtx::Value::Float(self.progress));
        tag.insert("XpTotal".into(), nbtx::Value::Int(self.total));
    }

    fn from_nbt(tag: &nbtx::Compound) -> Self {
        let progress = match tag.get("XpP".as_bytes()) {
            Some(nbtx::Value::Float(progress)) if progress.is_finite() => *progress,
            _ => 0.0,
        };
        Self {
            level: read_int(tag, "XpLevel").unwrap_or(0),
            progress,
            total: read_int(tag, "XpTotal").unwrap_or(0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredSpawn {
    pub position: IVec3,
    pub dimension: i32,
    pub forced: bool,
}

impl StoredSpawn {
    fn insert_into(&self, tag: &mut nbtx::Compound) {
        tag.insert("SpawnX".into(), nbtx::Value::Int(self.position.x));
        tag.insert("SpawnY".into(), nbtx::Value::Int(self.position.y));
        tag.insert("SpawnZ".into(), nbtx::Value::Int(self.position.z));
        tag.insert("SpawnDimension".into(), nbtx::Value::Int(self.dimension));
        tag.insert("SpawnForced".into(), nbtx::Value::Byte(self.forced as i8));
    }

    fn from_nbt(tag: &nbtx::Compound) -> Option<Self> {
        Some(Self {
            position: IVec3::new(read_int(tag, "SpawnX")?, read_int(tag, "SpawnY")?, read_int(tag, "SpawnZ")?),
            dimension: read_int(tag, "SpawnDimension").unwrap_or(0),
            forced: matches!(tag.get("SpawnForced".as_bytes()), Some(nbtx::Value::Byte(forced)) if *forced != 0),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredEffect {
    pub id: u8,
    pub amplifier: u8,
    pub duration: i32,
    pub show_particles: bool,
    pub ambient: bool,
}

impl StoredEffect {
    fn to_nbt(self) -> nbtx::Compound {
        let mut tag = nbtx::Compound::new();
        tag.insert("Id".into(), nbtx::Value::Byte(self.id as i8));
        tag.insert("Amplifier".into(), nbtx::Value::Byte(self.amplifier as i8));
        tag.insert("Duration".into(), nbtx::Value::Int(self.duration));
        tag.insert("ShowParticles".into(), nbtx::Value::Byte(self.show_particles as i8));
        tag.insert("Ambient".into(), nbtx::Value::Byte(self.ambient as i8));
        tag
    }

    fn from_nbt(tag: &nbtx::Compound) -> Option<Self> {
        let read_byte = |key: &str| match tag.get(key.as_bytes()) {
            Some(nbtx::Value::Byte(value)) => Some(*value),
            _ => None,
        };
        Some(Self {
            id: u8::try_from(read_byte("Id")?).ok()?,
            amplifier: read_byte("Amplifier").unwrap_or(0) as u8,
            duration: read_int(tag, "Duration")?,
            show_particles: read_byte("ShowParticles").is_none_or(|value| value != 0),
            ambient: read_byte("Ambient").is_some_and(|value| value != 0),
        })
    }
}

fn effects_to_nbt(effects: &[StoredEffect]) -> nbtx::Value {
    nbtx::Value::List(nbtx::ValueList::Compound(effects.iter().map(|effect| effect.to_nbt()).collect()))
}

fn effects_from_nbt(tag: &nbtx::Compound) -> Vec<StoredEffect> {
    let Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) = tag.get("ActiveEffects".as_bytes()) else {
        return Vec::new();
    };
    entries.iter().filter_map(StoredEffect::from_nbt).collect()
}

pub const HEALTH_ATTRIBUTE: &str = "minecraft:health";
const HUNGER_ATTRIBUTE: &str = "minecraft:player.hunger";
const SATURATION_ATTRIBUTE: &str = "minecraft:player.saturation";
const EXHAUSTION_ATTRIBUTE: &str = "minecraft:player.exhaustion";

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerData {
    pub position: Option<Vec3>,
    /// Pitch and yaw, in the order of the transform. The tag holds yaw then pitch like vanilla does.
    pub rotation: Vec2,
    pub dimension: i32,
    pub gamemode: i32,
    pub selected_slot: u8,
    pub inventory: Vec<StoredSlot>,
    pub armor: Vec<StoredSlot>,
    pub offhand: Vec<StoredSlot>,
    pub ender_chest: Vec<StoredSlot>,
    pub vitals: StoredVitals,
    pub spawn: Option<StoredSpawn>,
    pub effects: Vec<StoredEffect>,
    pub experience: StoredExperience,
    pub components: nbtx::Compound,
}

const COMPONENTS_TAG: &str = "ChorusComponents";

fn floats(values: &[f32]) -> nbtx::Value {
    nbtx::Value::List(nbtx::ValueList::Float(values.to_vec()))
}

fn read_floats<const N: usize>(tag: &nbtx::Compound, key: &str) -> Option<[f32; N]> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::List(nbtx::ValueList::Float(values))) if values.len() >= N => values[..N].try_into().ok(),
        _ => None,
    }
}

fn read_int(tag: &nbtx::Compound, key: &str) -> Option<i32> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    }
}

pub fn attribute_to_nbt(name: &str, current: f32, max: f32) -> nbtx::Compound {
    let mut tag = nbtx::Compound::new();
    tag.insert("Name".into(), nbtx::Value::String(name.into()));
    tag.insert("Base".into(), nbtx::Value::Float(current));
    tag.insert("Current".into(), nbtx::Value::Float(current));
    tag.insert("DefaultMax".into(), nbtx::Value::Float(max));
    tag.insert("DefaultMin".into(), nbtx::Value::Float(0.0));
    tag.insert("Max".into(), nbtx::Value::Float(max));
    tag.insert("Min".into(), nbtx::Value::Float(0.0));
    tag
}

impl StoredVitals {
    fn to_nbt(self) -> nbtx::Value {
        let entries = [
            (HEALTH_ATTRIBUTE, self.health, 20.0),
            (HUNGER_ATTRIBUTE, self.food, 20.0),
            (SATURATION_ATTRIBUTE, self.saturation, 20.0),
            (EXHAUSTION_ATTRIBUTE, self.exhaustion, 5.0),
        ]
        .into_iter()
        .filter_map(|(name, current, max)| Some(attribute_to_nbt(name, current?, max)))
        .collect();
        nbtx::Value::List(nbtx::ValueList::Compound(entries))
    }

    fn from_nbt(tag: &nbtx::Compound) -> Self {
        let current = |name: &str| read_attribute(tag, name);
        Self {
            health: current(HEALTH_ATTRIBUTE),
            food: current(HUNGER_ATTRIBUTE),
            saturation: current(SATURATION_ATTRIBUTE),
            exhaustion: current(EXHAUSTION_ATTRIBUTE),
        }
    }
}

pub fn read_attribute(tag: &nbtx::Compound, name: &str) -> Option<f32> {
    let Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) = tag.get("Attributes".as_bytes()) else {
        return None;
    };
    entries.iter().find_map(|entry| match (entry.get("Name".as_bytes()), entry.get("Current".as_bytes())) {
        (Some(nbtx::Value::String(found)), Some(nbtx::Value::Float(value))) if found.as_slice() == name.as_bytes() && value.is_finite() => Some(*value),
        _ => None,
    })
}

pub fn slots_to_nbt(slots: &[StoredSlot]) -> nbtx::Value {
    let entries = slots
        .iter()
        .map(|StoredSlot { slot, item }| {
            let mut tag = nbtx::Compound::new();
            tag.insert("Slot".into(), nbtx::Value::Byte(*slot as i8));
            tag.insert("Name".into(), nbtx::Value::String(item.name.as_str().into()));
            tag.insert("Count".into(), nbtx::Value::Byte(item.count.min(i8::MAX as u8) as i8));
            tag.insert("Damage".into(), nbtx::Value::Short(item.damage));
            if let Some(block) = &item.block {
                tag.insert("Block".into(), nbtx::Value::Compound(block.clone()));
            }
            if let Some(user_data) = &item.tag {
                tag.insert("tag".into(), nbtx::Value::Compound(user_data.clone()));
            }
            tag
        })
        .collect();
    nbtx::Value::List(nbtx::ValueList::Compound(entries))
}

pub fn slots_from_nbt(tag: &nbtx::Compound, key: &str) -> Vec<StoredSlot> {
    let Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) = tag.get(key.as_bytes()) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let Some(nbtx::Value::Byte(slot)) = entry.get("Slot".as_bytes()) else { return None };
            let Some(nbtx::Value::String(name)) = entry.get("Name".as_bytes()) else { return None };
            let count = match entry.get("Count".as_bytes()) {
                Some(nbtx::Value::Byte(count)) if *count > 0 => *count as u8,
                _ => return None,
            };
            let damage = match entry.get("Damage".as_bytes()) {
                Some(nbtx::Value::Short(damage)) => *damage,
                _ => 0,
            };
            let block = match entry.get("Block".as_bytes()) {
                Some(nbtx::Value::Compound(block)) => Some(block.clone()),
                _ => None,
            };
            let user_data = match entry.get("tag".as_bytes()) {
                Some(nbtx::Value::Compound(user_data)) => Some(user_data.clone()),
                _ => None,
            };
            Some(StoredSlot {
                slot: u8::try_from(*slot).ok()?,
                item: StoredItem {
                    name: name.to_string(),
                    count,
                    damage,
                    block,
                    tag: user_data,
                },
            })
        })
        .collect()
}

impl PlayerData {
    pub fn to_nbt(&self) -> nbtx::Value {
        let mut tag = nbtx::Compound::new();
        if let Some(position) = self.position {
            tag.insert("Pos".into(), floats(&position.to_array()));
        }
        tag.insert("Rotation".into(), floats(&[self.rotation.y, self.rotation.x]));
        tag.insert("DimensionId".into(), nbtx::Value::Int(self.dimension));
        tag.insert("PlayerGameMode".into(), nbtx::Value::Int(self.gamemode));
        tag.insert("SelectedInventorySlot".into(), nbtx::Value::Int(self.selected_slot as i32));
        tag.insert("Inventory".into(), slots_to_nbt(&self.inventory));
        tag.insert("Armor".into(), slots_to_nbt(&self.armor));
        tag.insert("Offhand".into(), slots_to_nbt(&self.offhand));
        tag.insert("EnderChestInventory".into(), slots_to_nbt(&self.ender_chest));
        tag.insert("Attributes".into(), self.vitals.to_nbt());
        if !self.effects.is_empty() {
            tag.insert("ActiveEffects".into(), effects_to_nbt(&self.effects));
        }
        self.experience.insert_into(&mut tag);
        if let Some(spawn) = &self.spawn {
            spawn.insert_into(&mut tag);
        }
        if !self.components.is_empty() {
            tag.insert(COMPONENTS_TAG.into(), nbtx::Value::Compound(self.components.clone()));
        }
        nbtx::Value::Compound(tag)
    }

    pub fn from_nbt(nbt: &nbtx::Value) -> Option<Self> {
        let nbtx::Value::Compound(tag) = nbt else { return None };
        let position = read_floats::<3>(tag, "Pos").map(Vec3::from_array).filter(|position| position.is_finite());
        let rotation = read_floats::<2>(tag, "Rotation").map_or(Vec2::ZERO, |[yaw, pitch]| Vec2::new(pitch, yaw));
        Some(Self {
            position,
            rotation: if rotation.is_finite() { rotation } else { Vec2::ZERO },
            dimension: read_int(tag, "DimensionId").unwrap_or(0),
            gamemode: read_int(tag, "PlayerGameMode").unwrap_or(0),
            selected_slot: read_int(tag, "SelectedInventorySlot").and_then(|slot| u8::try_from(slot).ok()).unwrap_or(0),
            inventory: slots_from_nbt(tag, "Inventory"),
            armor: slots_from_nbt(tag, "Armor"),
            offhand: slots_from_nbt(tag, "Offhand"),
            ender_chest: slots_from_nbt(tag, "EnderChestInventory"),
            vitals: StoredVitals::from_nbt(tag),
            spawn: StoredSpawn::from_nbt(tag),
            effects: effects_from_nbt(tag),
            experience: StoredExperience::from_nbt(tag),
            components: match tag.get(COMPONENTS_TAG.as_bytes()) {
                Some(nbtx::Value::Compound(components)) => components.clone(),
                _ => nbtx::Compound::new(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, count: u8) -> StoredItem {
        StoredItem {
            name: name.to_string(),
            count,
            damage: 3,
            block: None,
            tag: None,
        }
    }

    fn sample() -> PlayerData {
        let mut block = nbtx::Compound::new();
        block.insert("name".into(), nbtx::Value::String("minecraft:stone".into()));
        block.insert("states".into(), nbtx::Value::Compound(nbtx::Compound::new()));
        let mut user_data = nbtx::Compound::new();
        user_data.insert("Damage".into(), nbtx::Value::Int(30));
        PlayerData {
            position: Some(Vec3::new(12.5, 70.62, -3.25)),
            rotation: Vec2::new(15.0, 270.0),
            dimension: 1,
            gamemode: 6,
            selected_slot: 4,
            inventory: vec![
                StoredSlot {
                    slot: 0,
                    item: item("minecraft:apple", 12),
                },
                StoredSlot {
                    slot: 35,
                    item: StoredItem {
                        block: Some(block),
                        tag: Some(user_data),
                        ..item("minecraft:stone", 64)
                    },
                },
            ],
            armor: vec![StoredSlot {
                slot: 1,
                item: item("minecraft:iron_chestplate", 1),
            }],
            offhand: vec![StoredSlot {
                slot: 0,
                item: item("minecraft:shield", 1),
            }],
            ender_chest: vec![StoredSlot {
                slot: 4,
                item: item("minecraft:diamond", 2),
            }],
            vitals: StoredVitals {
                health: Some(13.5),
                food: Some(9.0),
                saturation: Some(2.5),
                exhaustion: Some(1.25),
            },
            spawn: Some(StoredSpawn {
                position: IVec3::new(-40, 64, 12),
                dimension: 1,
                forced: true,
            }),
            effects: vec![
                StoredEffect {
                    id: 10,
                    amplifier: 1,
                    duration: 600,
                    show_particles: true,
                    ambient: false,
                },
                StoredEffect {
                    id: 1,
                    amplifier: 0,
                    duration: 40,
                    show_particles: false,
                    ambient: true,
                },
            ],
            experience: StoredExperience { level: 12, progress: 0.5, total: 160 },
            components: nbtx::Compound::from([("game:coins".into(), nbtx::Value::Long(40))]),
        }
    }

    #[test]
    fn round_trips_through_nbt() {
        let data = sample();
        assert_eq!(PlayerData::from_nbt(&data.to_nbt()), Some(data));
    }

    #[test]
    fn round_trips_through_bytes() {
        let data = sample();
        let bytes = nbtx::to_le_bytes(&data.to_nbt()).unwrap();
        let decoded: nbtx::Value = nbtx::from_le_bytes(&mut bytes.as_slice()).unwrap();
        assert_eq!(PlayerData::from_nbt(&decoded), Some(data));
    }

    #[test]
    fn slots_written_before_item_data_existed_have_no_tag() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        let nbtx::Value::List(nbtx::ValueList::Compound(entries)) = tag.get_mut("Inventory".as_bytes()).unwrap() else {
            panic!("list expected")
        };
        entries.iter_mut().for_each(|entry| {
            entry.shift_remove("tag".as_bytes());
        });
        let data = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap();
        assert!(data.inventory.iter().all(|slot| slot.item.tag.is_none()));
        assert_eq!(data.inventory.len(), 2);
    }

    #[test]
    fn rotation_is_stored_as_yaw_then_pitch() {
        let nbtx::Value::Compound(tag) = sample().to_nbt() else { panic!("compound expected") };
        assert_eq!(read_floats::<2>(&tag, "Rotation"), Some([270.0, 15.0]));
    }

    #[test]
    fn data_without_a_usable_position_keeps_everything_else() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        tag.shift_remove("Pos".as_bytes());
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Compound(tag.clone())), Some(PlayerData { position: None, ..sample() }));
        tag.insert("Pos".into(), floats(&[f32::NAN, 0.0, 0.0]));
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Compound(tag)), Some(PlayerData { position: None, ..sample() }));
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Int(1)), None);
    }

    #[test]
    fn malformed_slots_are_skipped() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        let mut no_name = nbtx::Compound::new();
        no_name.insert("Slot".into(), nbtx::Value::Byte(2));
        no_name.insert("Count".into(), nbtx::Value::Byte(1));
        let mut empty = nbtx::Compound::new();
        empty.insert("Slot".into(), nbtx::Value::Byte(3));
        empty.insert("Name".into(), nbtx::Value::String("minecraft:apple".into()));
        empty.insert("Count".into(), nbtx::Value::Byte(0));
        let mut negative = nbtx::Compound::new();
        negative.insert("Slot".into(), nbtx::Value::Byte(-1));
        negative.insert("Name".into(), nbtx::Value::String("minecraft:apple".into()));
        negative.insert("Count".into(), nbtx::Value::Byte(1));
        tag.insert("Inventory".into(), nbtx::Value::List(nbtx::ValueList::Compound(vec![no_name, empty, negative])));
        let data = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap();
        assert!(data.inventory.is_empty());
        assert_eq!(data.armor.len(), 1);
    }

    #[test]
    fn missing_optional_fields_fall_back() {
        let mut tag = nbtx::Compound::new();
        tag.insert("Pos".into(), floats(&[1.0, 2.0, 3.0]));
        let data = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap();
        assert_eq!((data.rotation, data.dimension, data.gamemode, data.selected_slot), (Vec2::ZERO, 0, 0, 0));
        assert!(data.inventory.is_empty());
    }

    #[test]
    fn data_written_before_vitals_existed_keeps_them_unset() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        tag.shift_remove("Attributes".as_bytes());
        let data = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap();
        assert_eq!(data.vitals, StoredVitals::default());
        assert_eq!(data.inventory.len(), 2);
    }

    #[test]
    fn partial_and_malformed_attributes_only_set_what_is_valid() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        let broken = attribute_to_nbt(HUNGER_ATTRIBUTE, f32::NAN, 20.0);
        let unrelated = attribute_to_nbt("minecraft:movement", 0.1, 1.0);
        tag.insert(
            "Attributes".into(),
            nbtx::Value::List(nbtx::ValueList::Compound(vec![attribute_to_nbt(HEALTH_ATTRIBUTE, 4.0, 20.0), broken, unrelated])),
        );
        let data = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap();
        assert_eq!(
            data.vitals,
            StoredVitals {
                health: Some(4.0),
                ..StoredVitals::default()
            }
        );
    }

    #[test]
    fn spawn_uses_the_vanilla_keys() {
        let nbtx::Value::Compound(tag) = sample().to_nbt() else { panic!("compound expected") };
        assert_eq!([read_int(&tag, "SpawnX"), read_int(&tag, "SpawnY"), read_int(&tag, "SpawnZ")], [Some(-40), Some(64), Some(12)]);
        assert_eq!(read_int(&tag, "SpawnDimension"), Some(1));
    }

    #[test]
    fn data_without_spawn_keys_has_no_spawn() {
        let without = PlayerData { spawn: None, ..sample() };
        let nbtx::Value::Compound(tag) = without.to_nbt() else { panic!("compound expected") };
        assert!(!tag.contains_key("SpawnX".as_bytes()));
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Compound(tag)), Some(without));

        let nbtx::Value::Compound(mut partial) = sample().to_nbt() else { panic!("compound expected") };
        partial.shift_remove("SpawnZ".as_bytes());
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Compound(partial)).unwrap().spawn, None);
    }

    #[test]
    fn spawn_without_dimension_or_force_defaults_to_the_overworld() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        tag.shift_remove("SpawnDimension".as_bytes());
        tag.shift_remove("SpawnForced".as_bytes());
        let spawn = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap().spawn.unwrap();
        assert_eq!((spawn.dimension, spawn.forced), (0, false));
    }

    #[test]
    fn effects_use_the_vanilla_keys_and_are_omitted_when_empty() {
        let nbtx::Value::Compound(tag) = sample().to_nbt() else { panic!("compound expected") };
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) = tag.get("ActiveEffects".as_bytes()) else {
            panic!("effects expected")
        };
        assert_eq!(entries.len(), 2);
        assert!(entries[0].contains_key("Id".as_bytes()) && entries[0].contains_key("Amplifier".as_bytes()) && entries[0].contains_key("Duration".as_bytes()));

        let without = PlayerData { effects: Vec::new(), ..sample() };
        let nbtx::Value::Compound(tag) = without.to_nbt() else { panic!("compound expected") };
        assert!(!tag.contains_key("ActiveEffects".as_bytes()));
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Compound(tag)), Some(without));
    }

    #[test]
    fn data_written_before_effects_existed_has_none() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        tag.shift_remove("ActiveEffects".as_bytes());
        let data = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap();
        assert!(data.effects.is_empty());
        assert_eq!(data.inventory.len(), 2);
    }

    #[test]
    fn malformed_effects_are_skipped() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        let mut broken = nbtx::Compound::new();
        broken.insert("Id".into(), nbtx::Value::Byte(3));
        let good = StoredEffect {
            id: 5,
            amplifier: 2,
            duration: 100,
            show_particles: true,
            ambient: false,
        };
        tag.insert("ActiveEffects".into(), nbtx::Value::List(nbtx::ValueList::Compound(vec![broken, good.to_nbt()])));
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap().effects, vec![good]);
    }

    #[test]
    fn experience_uses_the_vanilla_keys() {
        let nbtx::Value::Compound(tag) = sample().to_nbt() else { panic!("compound expected") };
        assert_eq!((read_int(&tag, "XpLevel"), read_int(&tag, "XpTotal")), (Some(12), Some(160)));
        assert_eq!(tag.get("XpP".as_bytes()), Some(&nbtx::Value::Float(0.5)));
    }

    #[test]
    fn data_without_experience_keys_has_none() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        for key in ["XpLevel", "XpP", "XpTotal"] {
            tag.shift_remove(key.as_bytes());
        }
        let data = PlayerData::from_nbt(&nbtx::Value::Compound(tag)).unwrap();
        assert_eq!(data.experience, StoredExperience::default());
        assert_eq!(data.inventory.len(), 2);
    }
}
