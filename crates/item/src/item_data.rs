use chorus_core::nbt::{self, ITEM_HEADER as USER_DATA_WITH_NBT};
use nbtx::{Compound, Value, ValueList};

pub mod enchantment {
    pub const PROTECTION: u16 = 0;
    pub const FIRE_PROTECTION: u16 = 1;
    pub const FEATHER_FALLING: u16 = 2;
    pub const BLAST_PROTECTION: u16 = 3;
    pub const RESPIRATION: u16 = 6;
    pub const DEPTH_STRIDER: u16 = 7;
    pub const SHARPNESS: u16 = 9;
    pub const SMITE: u16 = 10;
    pub const BANE_OF_ARTHROPODS: u16 = 11;
    pub const FIRE_ASPECT: u16 = 13;
    pub const EFFICIENCY: u16 = 15;
    pub const SILK_TOUCH: u16 = 16;
    pub const UNBREAKING: u16 = 17;
    pub const INFINITY: u16 = 22;
    pub const LUCK_OF_THE_SEA: u16 = 23;
    pub const LURE: u16 = 24;
    pub const IMPALING: u16 = 29;
    pub const RIPTIDE: u16 = 30;
    pub const LOYALTY: u16 = 31;
    pub const CHANNELING: u16 = 32;
    pub const MULTISHOT: u16 = 33;
    pub const PIERCING: u16 = 34;
    pub const QUICK_CHARGE: u16 = 35;
    pub const SOUL_SPEED: u16 = 36;
    pub const DENSITY: u16 = 39;
    pub const BREACH: u16 = 40;
}

const DAMAGE: &str = "Damage";
const ENCHANTMENTS: &str = "ench";
const ENCHANTMENT_ID: &str = "id";
const ENCHANTMENT_LEVEL: &str = "lvl";
const DISPLAY: &str = "display";
const NAME: &str = "Name";
const LORE: &str = "Lore";
const REPAIR_COST: &str = "RepairCost";
const CAN_PLACE_ON: &str = "CanPlaceOn";
const CAN_DESTROY: &str = "CanDestroy";
const ITEM_LOCK: &str = "minecraft:item_lock";
const KEEP_ON_DEATH: &str = "minecraft:keep_on_death";
const UNBREAKABLE: &str = "Unbreakable";
const CUSTOM_COLOR: &str = "customColor";

const KNOWN_KEYS: [&str; 10] = [
    DAMAGE,
    ENCHANTMENTS,
    DISPLAY,
    REPAIR_COST,
    CAN_PLACE_ON,
    CAN_DESTROY,
    ITEM_LOCK,
    KEEP_ON_DEATH,
    UNBREAKABLE,
    CUSTOM_COLOR,
];
const OPAQUE: u32 = 0xFF00_0000;
const RGB: u32 = 0x00FF_FFFF;

const USER_DATA_WITHOUT_NBT: [u8; 2] = [0, 0];
const MAX_NAME_LENGTH: usize = 0x7fff;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemLock {
    #[default]
    None,
    InSlot,
    InInventory,
}

impl ItemLock {
    pub fn byte(self) -> i8 {
        match self {
            Self::None => 0,
            Self::InSlot => 1,
            Self::InInventory => 2,
        }
    }

    pub fn from_byte(byte: i32) -> Self {
        match byte {
            1 => Self::InSlot,
            2 => Self::InInventory,
            _ => Self::None,
        }
    }

    pub fn allows_drop(self) -> bool {
        self == Self::None
    }

    pub fn allows_moving_slots(self) -> bool {
        self != Self::InSlot
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemData {
    pub damage: i32,
    pub enchantments: Vec<(u16, u16)>,
    pub custom_name: Option<String>,
    pub lore: Vec<String>,
    pub repair_cost: i32,
    pub can_place_on: Vec<String>,
    pub can_destroy: Vec<String>,
    pub lock: ItemLock,
    pub keep_on_death: bool,
    pub unbreakable: bool,
    pub custom_color: Option<u32>,
    pub extra: Option<Value>,
}

impl ItemData {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.custom_name = Some(name.into());
        self
    }

    pub fn with_lore<S: Into<String>>(mut self, lines: impl IntoIterator<Item = S>) -> Self {
        self.lore.extend(lines.into_iter().map(Into::into));
        self
    }

    pub fn enchanted(mut self, id: u16, level: u16) -> Self {
        self.enchant(id, level);
        self
    }

    pub fn placeable_on<S: Into<String>>(mut self, blocks: impl IntoIterator<Item = S>) -> Self {
        self.can_place_on.extend(blocks.into_iter().map(Into::into));
        self
    }

    pub fn destroys<S: Into<String>>(mut self, blocks: impl IntoIterator<Item = S>) -> Self {
        self.can_destroy.extend(blocks.into_iter().map(Into::into));
        self
    }

    pub fn locked(mut self, lock: ItemLock) -> Self {
        self.lock = lock;
        self
    }

    pub fn kept_on_death(mut self, keep: bool) -> Self {
        self.keep_on_death = keep;
        self
    }

    pub fn made_unbreakable(mut self, unbreakable: bool) -> Self {
        self.unbreakable = unbreakable;
        self
    }

    pub fn dyed(mut self, rgb: u32) -> Self {
        self.dye(Some(rgb));
        self
    }

    pub fn dye(&mut self, rgb: Option<u32>) {
        self.custom_color = rgb.map(|rgb| OPAQUE | (rgb & RGB));
    }

    pub fn color(&self) -> Option<u32> {
        self.custom_color.map(|argb| argb & RGB)
    }

    pub fn may_place_on(&self, block: &str) -> bool {
        self.can_place_on.iter().any(|name| name == block)
    }

    pub fn may_destroy(&self, block: &str) -> bool {
        self.can_destroy.iter().any(|name| name == block)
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
        let mut tag = self.to_wire_tag();
        if !self.can_place_on.is_empty() {
            tag.insert(CAN_PLACE_ON.into(), string_list(&self.can_place_on));
        }
        if !self.can_destroy.is_empty() {
            tag.insert(CAN_DESTROY.into(), string_list(&self.can_destroy));
        }
        tag
    }

    fn to_wire_tag(&self) -> Compound {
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
        if self.lock != ItemLock::None {
            tag.insert(ITEM_LOCK.into(), Value::Byte(self.lock.byte()));
        }
        if self.keep_on_death {
            tag.insert(KEEP_ON_DEATH.into(), Value::Byte(1));
        }
        if self.unbreakable {
            tag.insert(UNBREAKABLE.into(), Value::Byte(1));
        }
        if let Some(argb) = self.custom_color {
            tag.insert(CUSTOM_COLOR.into(), Value::Int(argb as i32));
        }
        tag
    }

    pub fn from_tag(tag: &Compound) -> Self {
        let mut data = Self {
            damage: read_number(tag.get(DAMAGE.as_bytes())).unwrap_or(0),
            repair_cost: read_number(tag.get(REPAIR_COST.as_bytes())).unwrap_or(0),
            can_place_on: read_strings(tag.get(CAN_PLACE_ON.as_bytes())),
            can_destroy: read_strings(tag.get(CAN_DESTROY.as_bytes())),
            lock: ItemLock::from_byte(read_number(tag.get(ITEM_LOCK.as_bytes())).unwrap_or(0)),
            keep_on_death: read_number(tag.get(KEEP_ON_DEATH.as_bytes())).is_some_and(|value| value != 0),
            unbreakable: read_number(tag.get(UNBREAKABLE.as_bytes())).is_some_and(|value| value != 0),
            custom_color: read_number(tag.get(CUSTOM_COLOR.as_bytes())).map(|argb| argb as u32),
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
        let tag = self.to_wire_tag();
        let mut buffer = if tag.is_empty() {
            USER_DATA_WITHOUT_NBT.to_vec()
        } else {
            let mut buffer = USER_DATA_WITH_NBT.to_vec();
            buffer.extend(nbtx::to_le_bytes(&Value::Compound(tag)).unwrap_or_default());
            buffer
        };
        write_names(&mut buffer, &self.can_place_on);
        write_names(&mut buffer, &self.can_destroy);
        buffer
    }

    pub fn from_user_data(buffer: &[u8]) -> Option<Self> {
        if buffer.len() > nbt::MAX_BYTES {
            return None;
        }
        let (mut data, mut rest) = match buffer.strip_prefix(&USER_DATA_WITH_NBT) {
            Some(mut rest) => {
                let tag = nbt::read_item_tag(&mut rest)?;
                (Self::from_tag(&tag), rest)
            }
            None => (Self::default(), buffer.strip_prefix(&USER_DATA_WITHOUT_NBT)?),
        };
        if let Some(names) = read_names(&mut rest) {
            data.can_place_on = names;
        }
        if let Some(names) = read_names(&mut rest) {
            data.can_destroy = names;
        }
        Some(data).filter(|data| !data.is_empty())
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

fn string_list(names: &[String]) -> Value {
    Value::List(ValueList::String(names.iter().map(|name| name.as_str().into()).collect()))
}

fn read_strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::List(ValueList::String(names))) => names.iter().map(|name| name.to_string()).collect(),
        _ => Vec::new(),
    }
}

fn write_names(buffer: &mut Vec<u8>, names: &[String]) {
    buffer.extend((names.len() as i32).to_le_bytes());
    for name in names {
        let bytes = &name.as_bytes()[..name.len().min(MAX_NAME_LENGTH)];
        buffer.extend((bytes.len() as u16).to_le_bytes());
        buffer.extend(bytes);
    }
}

fn read_names(rest: &mut &[u8]) -> Option<Vec<String>> {
    let (count, mut cursor) = rest.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_le_bytes(*count)).ok()?;
    if count > 4096 {
        return None;
    }
    let mut names = Vec::with_capacity(count.min(cursor.len() / 2));
    for _ in 0..count {
        let (length, after) = cursor.split_first_chunk::<2>()?;
        let length = usize::from(u16::from_le_bytes(*length)) & MAX_NAME_LENGTH;
        let name = after.get(..length)?;
        names.push(String::from_utf8_lossy(name).into_owned());
        cursor = &after[length..];
    }
    *rest = cursor;
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> ItemData {
        let mut unknown = Compound::new();
        unknown.insert("Trim".into(), Value::String("silence".into()));
        ItemData {
            damage: 42,
            enchantments: vec![(enchantment::EFFICIENCY, 3), (enchantment::UNBREAKING, 2)],
            custom_name: Some("Excalibur".to_string()),
            lore: vec!["first".to_string(), "second".to_string()],
            repair_cost: 7,
            can_place_on: vec!["minecraft:grass_block".to_string()],
            can_destroy: vec!["minecraft:stone".to_string(), "minecraft:dirt".to_string()],
            lock: ItemLock::InInventory,
            keep_on_death: true,
            unbreakable: true,
            custom_color: Some(0xFFB0_2E26),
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
    fn stored_tags_keep_the_place_and_destroy_lists_and_the_lock() {
        let tag = full().to_tag();
        assert_eq!(tag.get("CanPlaceOn".as_bytes()), Some(&Value::List(ValueList::String(vec!["minecraft:grass_block".into()]))));
        assert!(tag.get("CanDestroy".as_bytes()).is_some());
        assert_eq!(tag.get("minecraft:item_lock".as_bytes()), Some(&Value::Byte(2)));
        assert_eq!(tag.get("minecraft:keep_on_death".as_bytes()), Some(&Value::Byte(1)));
        assert_eq!(tag.get("Unbreakable".as_bytes()), Some(&Value::Byte(1)));
    }

    #[test]
    fn leather_colour_is_an_opaque_argb_int_under_the_vanilla_key() {
        let data = ItemData::default().dyed(0x3AB3DA);
        assert_eq!(data.color(), Some(0x3AB3DA));
        let tag = data.to_tag();
        assert_eq!(tag.get("customColor".as_bytes()), Some(&Value::Int(0xFF3A_B3DAu32 as i32)));
        assert_eq!(ItemData::from_tag(&tag), data);
        assert_eq!(ItemData::from_user_data(&data.to_user_data()), Some(data.clone()));
        let mut cleared = data;
        cleared.dye(None);
        assert!(cleared.is_empty());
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
        assert_eq!(ItemData::from_user_data(&buffer), Some(data));
    }

    #[test]
    fn user_data_writes_place_and_destroy_lists_after_the_nbt() {
        let data = ItemData::default().placeable_on(["minecraft:stone"]).destroys(["minecraft:dirt"]);
        let buffer = data.to_user_data();
        let mut expected = vec![0, 0];
        expected.extend(1i32.to_le_bytes());
        expected.extend(15u16.to_le_bytes());
        expected.extend(b"minecraft:stone");
        expected.extend(1i32.to_le_bytes());
        expected.extend(14u16.to_le_bytes());
        expected.extend(b"minecraft:dirt");
        assert_eq!(buffer, expected);
        assert_eq!(ItemData::from_user_data(&buffer), Some(data));
    }

    #[test]
    fn empty_user_data_decodes_to_nothing() {
        assert_eq!(ItemData::from_user_data(&[0; 10]), None);
        assert_eq!(ItemData::from_user_data(&[]), None);
    }

    #[test]
    fn item_locks_follow_the_bedrock_drop_and_move_rules() {
        assert!(ItemLock::None.allows_drop() && ItemLock::None.allows_moving_slots());
        assert!(!ItemLock::InSlot.allows_drop() && !ItemLock::InSlot.allows_moving_slots());
        assert!(!ItemLock::InInventory.allows_drop() && ItemLock::InInventory.allows_moving_slots());
    }

    #[test]
    fn the_builder_sets_adventure_lists_and_locks() {
        let data = ItemData::default()
            .named("Pick")
            .placeable_on(["minecraft:stone"])
            .destroys(["minecraft:dirt"])
            .locked(ItemLock::InSlot)
            .kept_on_death(true);
        assert!(data.may_place_on("minecraft:stone") && !data.may_place_on("minecraft:dirt"));
        assert!(data.may_destroy("minecraft:dirt"));
        assert_eq!(data.lock, ItemLock::InSlot);
        assert!(data.keep_on_death);
    }
}
