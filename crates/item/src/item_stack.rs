use crate::item_data::ItemData;
use bedrock::protocol::ProtoVersionTypes;
use bedrock::protocol::V2259 as BedrockProtocol;
use bedrock::protocol::v2168::types::{NetworkItemStackDescriptor, NetworkItemStackDescriptorV2};

const EMPTY_USER_DATA: [u8; 10] = [0; 10];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemStack {
    pub id: i16,
    pub count: u16,
    pub meta: u32,
    pub block_runtime_id: i32,
    pub data: Option<Box<ItemData>>,
}

impl ItemStack {
    pub const fn air() -> Self {
        Self {
            id: 0,
            count: 0,
            meta: 0,
            block_runtime_id: 0,
            data: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.id == 0 || self.count == 0
    }

    pub fn with_data(mut self, data: Option<ItemData>) -> Self {
        self.data = data.filter(|data| !data.is_empty()).map(Box::new);
        self
    }

    pub fn damage(&self) -> i32 {
        self.data.as_ref().map_or(0, |data| data.damage)
    }

    pub fn enchantment_level(&self, id: u16) -> u16 {
        self.data.as_ref().map_or(0, |data| data.enchantment_level(id))
    }

    pub fn color(&self) -> Option<u32> {
        self.data.as_ref().and_then(|data| data.color())
    }

    pub fn set_color(&mut self, rgb: Option<u32>) {
        self.edit_data(|data| data.dye(rgb));
    }

    pub fn edit_data(&mut self, edit: impl FnOnce(&mut ItemData)) {
        let mut data = self.data.take().map(|data| *data).unwrap_or_default();
        edit(&mut data);
        self.data = (!data.is_empty()).then(|| Box::new(data));
    }

    pub fn is_same_kind(&self, other: &Self) -> bool {
        self.id == other.id && self.meta == other.meta && self.block_runtime_id == other.block_runtime_id
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.is_same_kind(other) && self.data == other.data
    }

    pub fn from_network(id: i16, count: u16, meta: u32, block_runtime_id: i32, user_data: &[u8]) -> Self {
        Self {
            id,
            count,
            meta,
            block_runtime_id,
            data: None,
        }
        .with_data(ItemData::from_user_data(user_data))
    }

    fn user_data(&self) -> Vec<u8> {
        self.data.as_ref().map_or_else(|| EMPTY_USER_DATA.to_vec(), |data| data.to_user_data())
    }

    pub fn to_descriptor(&self, net_id: Option<i32>) -> <BedrockProtocol as ProtoVersionTypes>::NetworkItemStackDescriptorV2 {
        if self.is_empty() {
            return NetworkItemStackDescriptorV2 {
                id: 0,
                stack_size: 0,
                aux_value: 0,
                net_id: None,
                block_runtime_id: 0,
                user_data_buffer: vec![],
            };
        }

        NetworkItemStackDescriptorV2 {
            id: self.id,
            stack_size: self.count,
            aux_value: self.meta,
            net_id,
            block_runtime_id: self.block_runtime_id as u32,
            user_data_buffer: self.user_data(),
        }
    }

    pub fn to_actor_descriptor(&self) -> <BedrockProtocol as ProtoVersionTypes>::NetworkItemStackDescriptor {
        NetworkItemStackDescriptor {
            id: self.id,
            stack_size: self.count,
            aux_value: self.meta,
            net_id: None,
            block_runtime_id: self.block_runtime_id as u32,
            user_data_buffer: self.user_data(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::enchantment;

    fn sword(damage: i32) -> ItemStack {
        let mut stack = ItemStack {
            id: 5,
            count: 1,
            ..ItemStack::default()
        };
        stack.edit_data(|data| data.damage = damage);
        stack
    }

    #[test]
    fn stacks_only_match_with_identical_data() {
        assert!(sword(3).is_same(&sword(3)));
        assert!(!sword(3).is_same(&sword(4)));
        let mut enchanted = sword(3);
        enchanted.edit_data(|data| data.enchant(enchantment::SHARPNESS, 1));
        assert!(!enchanted.is_same(&sword(3)));
        assert!(enchanted.is_same_kind(&sword(3)));
    }

    #[test]
    fn empty_data_is_dropped() {
        let mut stack = sword(2);
        stack.edit_data(|data| data.damage = 0);
        assert_eq!(stack.data, None);
    }

    #[test]
    fn descriptors_carry_the_user_data() {
        let mut stack = sword(9);
        stack.edit_data(|data| data.enchant(enchantment::EFFICIENCY, 4));
        let descriptor = stack.to_descriptor(Some(3));
        let decoded = ItemStack::from_network(
            descriptor.id,
            descriptor.stack_size,
            descriptor.aux_value,
            descriptor.block_runtime_id as i32,
            &descriptor.user_data_buffer,
        );
        assert_eq!(decoded, stack);
        assert_eq!(
            ItemStack {
                id: 5,
                count: 1,
                ..ItemStack::default()
            }
            .to_descriptor(None)
            .user_data_buffer,
            vec![0; 10]
        );
        assert_eq!(stack.to_actor_descriptor().user_data_buffer, descriptor.user_data_buffer);
    }

    #[test]
    fn a_dyed_stack_keeps_its_colour_over_the_network() {
        let mut chestplate = ItemStack {
            id: 7,
            count: 1,
            ..ItemStack::default()
        };
        assert_eq!(chestplate.color(), None);
        chestplate.set_color(Some(0x1D1D21));
        assert_eq!(chestplate.color(), Some(0x1D1D21));
        let descriptor = chestplate.to_actor_descriptor();
        let decoded = ItemStack::from_network(
            descriptor.id,
            descriptor.stack_size,
            descriptor.aux_value,
            descriptor.block_runtime_id as i32,
            &descriptor.user_data_buffer,
        );
        assert_eq!(decoded.color(), Some(0x1D1D21));
        chestplate.set_color(None);
        assert_eq!(chestplate.data, None);
    }
}
