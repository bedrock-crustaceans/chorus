use nbtx::{Compound, Value, ValueList};

pub mod enchantment {
    pub const PROTECTION: u16 = 0;
    pub const FIRE_PROTECTION: u16 = 1;
    pub const FEATHER_FALLING: u16 = 2;
    pub const DEPTH_STRIDER: u16 = 7;
    pub const SHARPNESS: u16 = 9;
    pub const EFFICIENCY: u16 = 15;
    pub const SILK_TOUCH: u16 = 16;
    pub const UNBREAKING: u16 = 17;
    pub const SOUL_SPEED: u16 = 36;
}

const DAMAGE: &str = "Damage";
const ENCHANTMENTS: &str = "ench";
const ENCHANTMENT_ID: &str = "id";
const ENCHANTMENT_LEVEL: &str = "lvl";
const DISPLAY: &str = "display";
const NAME: &str = "Name";
const LORE: &str = "Lore";
const REPAIR_COST: &str = "RepairCost";

const KNOWN_KEYS: [&str; 4] = [DAMAGE, ENCHANTMENTS, DISPLAY, REPAIR_COST];

const USER_DATA_WITH_NBT: [u8; 3] = [0xFF, 0xFF, 1];
const USER_DATA_LISTS: [u8; 8] = [0; 8];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemData {
    pub damage: i32,
    pub enchantments: Vec<(u16, u16)>,
    pub custom_name: Option<String>,
    pub lore: Vec<String>,
    pub repair_cost: i32,
    pub extra: Option<Value>,
}

impl ItemData {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn enchantment_level(&self, id: u16) -> u16 {
        self.enchantments.iter().find(|(known, _)| *known == id).map_or(0, |(_, level)| *level)
    }

    pub fn enchant(&mut self, id: u16, level: u16) {
        match self.enchantments.iter_mut().find(|(known, _)| *known == id) {
            Some(entry) => entry.1 = level,
            None => self.enchantments.push((id, level)),
        }
    }

    pub fn to_tag(&self) -> Compound {
        let mut tag = match &self.extra {
            Some(Value::Compound(extra)) => extra.clone(),
            _ => Compound::new(),
        };
        if self.damage != 0 {
            tag.insert(DAMAGE.into(), Value::Int(self.damage));
        }
        if self.repair_cost != 0 {
            tag.insert(REPAIR_COST.into(), Value::Int(self.repair_cost));
        }
        if !self.enchantments.is_empty() {
            let entries = self
                .enchantments
                .iter()
                .map(|(id, level)| {
                    let mut entry = Compound::new();
                    entry.insert(ENCHANTMENT_ID.into(), Value::Short(*id as i16));
                    entry.insert(ENCHANTMENT_LEVEL.into(), Value::Short(*level as i16));
                    entry
                })
                .collect();
            tag.insert(ENCHANTMENTS.into(), Value::List(ValueList::Compound(entries)));
        }
        if self.custom_name.is_some() || !self.lore.is_empty() {
            let mut display = Compound::new();
            if let Some(name) = &self.custom_name {
                display.insert(NAME.into(), Value::String(name.as_str().into()));
            }
            if !self.lore.is_empty() {
                let lines = self.lore.iter().map(|line| line.as_str().into()).collect();
                display.insert(LORE.into(), Value::List(ValueList::String(lines)));
            }
            tag.insert(DISPLAY.into(), Value::Compound(display));
        }
        tag
    }

    pub fn from_tag(tag: &Compound) -> Self {
        let mut data = Self {
            damage: read_number(tag.get(DAMAGE.as_bytes())).unwrap_or(0),
            repair_cost: read_number(tag.get(REPAIR_COST.as_bytes())).unwrap_or(0),
            ..Self::default()
        };

        if let Some(Value::List(ValueList::Compound(entries))) = tag.get(ENCHANTMENTS.as_bytes()) {
            for entry in entries {
                let id = read_number(entry.get(ENCHANTMENT_ID.as_bytes()));
                let level = read_number(entry.get(ENCHANTMENT_LEVEL.as_bytes()));
                let valid = |value: Option<i32>| value.and_then(|value| i16::try_from(value).ok()).and_then(|value| u16::try_from(value).ok());
                if let (Some(id), Some(level)) = (valid(id), valid(level))
                    && level > 0
                {
                    data.enchantments.push((id, level));
                }
            }
        }

        if let Some(Value::Compound(display)) = tag.get(DISPLAY.as_bytes()) {
            if let Some(Value::String(name)) = display.get(NAME.as_bytes()) {
                data.custom_name = Some(name.to_string());
            }
            if let Some(Value::List(ValueList::String(lines))) = display.get(LORE.as_bytes()) {
                data.lore = lines.iter().map(|line| line.to_string()).collect();
            }
        }

        let extra: Compound = tag
            .iter()
            .filter(|(key, _)| !KNOWN_KEYS.iter().any(|known| known.as_bytes() == key.as_slice()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        if !extra.is_empty() {
            data.extra = Some(Value::Compound(extra));
        }
        data
    }

    pub fn to_user_data(&self) -> Vec<u8> {
        let mut buffer = USER_DATA_WITH_NBT.to_vec();
        buffer.extend(nbtx::to_le_bytes(&Value::Compound(self.to_tag())).unwrap_or_default());
        buffer.extend(USER_DATA_LISTS);
        buffer
    }

    pub fn from_user_data(buffer: &[u8]) -> Option<Self> {
        let rest = buffer.strip_prefix(&USER_DATA_WITH_NBT)?;
        let Value::Compound(tag) = nbtx::from_le_bytes::<Value>(&mut &*rest).ok()? else {
            return None;
        };
        Some(Self::from_tag(&tag)).filter(|data| !data.is_empty())
    }
}

fn read_number(value: Option<&Value>) -> Option<i32> {
    match value? {
        Value::Int(value) => Some(*value),
        Value::Short(value) => Some(*value as i32),
        Value::Byte(value) => Some(*value as i32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> ItemData {
        let mut unknown = Compound::new();
        unknown.insert("Trim".into(), Value::String("silence".into()));
        unknown.insert("Unbreakable".into(), Value::Byte(1));
        ItemData {
            damage: 42,
            enchantments: vec![(enchantment::EFFICIENCY, 3), (enchantment::UNBREAKING, 2)],
            custom_name: Some("Excalibur".to_string()),
            lore: vec!["first".to_string(), "second".to_string()],
            repair_cost: 7,
            extra: Some(Value::Compound(unknown)),
        }
    }

    #[test]
    fn tags_roundtrip_every_field_and_unknown_tags() {
        let data = full();
        assert_eq!(ItemData::from_tag(&data.to_tag()), data);
    }

    #[test]
    fn tags_use_the_vanilla_keys() {
        let tag = full().to_tag();
        assert_eq!(tag.get("Damage".as_bytes()), Some(&Value::Int(42)));
        assert_eq!(tag.get("RepairCost".as_bytes()), Some(&Value::Int(7)));
        let Some(Value::List(ValueList::Compound(enchantments))) = tag.get("ench".as_bytes()) else {
            panic!("ench list")
        };
        assert_eq!(enchantments[0].get("id".as_bytes()), Some(&Value::Short(15)));
        assert_eq!(enchantments[0].get("lvl".as_bytes()), Some(&Value::Short(3)));
        let Some(Value::Compound(display)) = tag.get("display".as_bytes()) else { panic!("display") };
        assert_eq!(display.get("Name".as_bytes()), Some(&Value::String("Excalibur".into())));
        assert!(tag.get("Trim".as_bytes()).is_some());
    }

    #[test]
    fn out_of_range_enchantments_are_dropped() {
        let entry = |id: Value, level: Value| {
            let mut entry = Compound::new();
            entry.insert("id".into(), id);
            entry.insert("lvl".into(), level);
            entry
        };
        let mut tag = Compound::new();
        tag.insert(
            "ench".into(),
            Value::List(ValueList::Compound(vec![
                entry(Value::Short(9), Value::Short(-1)),
                entry(Value::Short(9), Value::Int(70000)),
                entry(Value::Short(-3), Value::Short(2)),
                entry(Value::Short(9), Value::Short(0)),
                entry(Value::Short(9), Value::Short(5)),
            ])),
        );
        assert_eq!(ItemData::from_tag(&tag).enchantments, vec![(9, 5)]);
    }

    #[test]
    fn a_missing_tag_means_no_data() {
        assert!(ItemData::from_tag(&Compound::new()).is_empty());
    }

    #[test]
    fn user_data_roundtrips_over_the_wire_format() {
        let data = full();
        let buffer = data.to_user_data();
        assert_eq!(&buffer[..3], &[0xFF, 0xFF, 1]);
        assert_eq!(&buffer[buffer.len() - 8..], &[0; 8]);
        assert_eq!(ItemData::from_user_data(&buffer), Some(data));
    }

    #[test]
    fn empty_user_data_decodes_to_nothing() {
        assert_eq!(ItemData::from_user_data(&[0; 10]), None);
        assert_eq!(ItemData::from_user_data(&[]), None);
    }
}
