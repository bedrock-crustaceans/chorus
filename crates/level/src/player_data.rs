use glam::{IVec3, Vec2, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct StoredItem {
    pub name: String,
    pub count: u8,
    pub damage: i16,
    pub block: Option<nbtx::Compound>,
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

const HEALTH_ATTRIBUTE: &str = "minecraft:health";
const HUNGER_ATTRIBUTE: &str = "minecraft:player.hunger";
const SATURATION_ATTRIBUTE: &str = "minecraft:player.saturation";
const EXHAUSTION_ATTRIBUTE: &str = "minecraft:player.exhaustion";

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerData {
    pub position: Vec3,
    /// Pitch and yaw, in the order of the transform. The tag holds yaw then pitch like vanilla does.
    pub rotation: Vec2,
    pub dimension: i32,
    pub gamemode: i32,
    pub selected_slot: u8,
    pub inventory: Vec<StoredSlot>,
    pub armor: Vec<StoredSlot>,
    pub offhand: Vec<StoredSlot>,
    pub vitals: StoredVitals,
    pub spawn: Option<StoredSpawn>,
}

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

fn attribute_to_nbt(name: &str, current: f32, max: f32) -> nbtx::Compound {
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
        let Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) = tag.get("Attributes".as_bytes()) else {
            return Self::default();
        };
        let current = |name: &str| {
            entries.iter().find_map(|entry| match (entry.get("Name".as_bytes()), entry.get("Current".as_bytes())) {
                (Some(nbtx::Value::String(found)), Some(nbtx::Value::Float(value))) if found.as_slice() == name.as_bytes() && value.is_finite() => Some(*value),
                _ => None,
            })
        };
        Self {
            health: current(HEALTH_ATTRIBUTE),
            food: current(HUNGER_ATTRIBUTE),
            saturation: current(SATURATION_ATTRIBUTE),
            exhaustion: current(EXHAUSTION_ATTRIBUTE),
        }
    }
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
            Some(StoredSlot {
                slot: u8::try_from(*slot).ok()?,
                item: StoredItem {
                    name: name.to_string(),
                    count,
                    damage,
                    block,
                },
            })
        })
        .collect()
}

impl PlayerData {
    pub fn to_nbt(&self) -> nbtx::Value {
        let mut tag = nbtx::Compound::new();
        tag.insert("Pos".into(), floats(&self.position.to_array()));
        tag.insert("Rotation".into(), floats(&[self.rotation.y, self.rotation.x]));
        tag.insert("DimensionId".into(), nbtx::Value::Int(self.dimension));
        tag.insert("PlayerGameMode".into(), nbtx::Value::Int(self.gamemode));
        tag.insert("SelectedInventorySlot".into(), nbtx::Value::Int(self.selected_slot as i32));
        tag.insert("Inventory".into(), slots_to_nbt(&self.inventory));
        tag.insert("Armor".into(), slots_to_nbt(&self.armor));
        tag.insert("Offhand".into(), slots_to_nbt(&self.offhand));
        tag.insert("Attributes".into(), self.vitals.to_nbt());
        if let Some(spawn) = &self.spawn {
            spawn.insert_into(&mut tag);
        }
        nbtx::Value::Compound(tag)
    }

    pub fn from_nbt(nbt: &nbtx::Value) -> Option<Self> {
        let nbtx::Value::Compound(tag) = nbt else { return None };
        let position = Vec3::from_array(read_floats::<3>(tag, "Pos")?);
        if !position.is_finite() {
            return None;
        }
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
            vitals: StoredVitals::from_nbt(tag),
            spawn: StoredSpawn::from_nbt(tag),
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
        }
    }

    fn sample() -> PlayerData {
        let mut block = nbtx::Compound::new();
        block.insert("name".into(), nbtx::Value::String("minecraft:stone".into()));
        block.insert("states".into(), nbtx::Value::Compound(nbtx::Compound::new()));
        PlayerData {
            position: Vec3::new(12.5, 70.62, -3.25),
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
    fn rotation_is_stored_as_yaw_then_pitch() {
        let nbtx::Value::Compound(tag) = sample().to_nbt() else { panic!("compound expected") };
        assert_eq!(read_floats::<2>(&tag, "Rotation"), Some([270.0, 15.0]));
    }

    #[test]
    fn data_without_a_position_is_rejected() {
        let nbtx::Value::Compound(mut tag) = sample().to_nbt() else { panic!("compound expected") };
        tag.shift_remove("Pos".as_bytes());
        assert_eq!(PlayerData::from_nbt(&nbtx::Value::Compound(tag)), None);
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
}
