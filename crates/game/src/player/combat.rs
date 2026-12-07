use crate::inventory::PlayerInventory;
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::player::health::DamageSource;
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Entity, Resource};
use glam::Vec3;

const MAX_ARMOR_POINTS: f32 = 20.0;

const MAX_ENCHANT_PROTECTION: i32 = 20;

const REDUCTION_PER_ENCHANT_PROTECTION: f32 = 0.04;

#[derive(Resource, Default, Clone, Debug)]
pub struct MagicCriticalEnchantments(pub Vec<u16>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackOutcome {
    Miss,
    Hit,
    Critical,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct Attacked {
    pub attacker: Entity,
    pub target: Entity,
    pub dimension: DimensionId,
    pub position: Vec3,
    pub outcome: AttackOutcome,
    pub magic_critical: bool,
}

pub fn armor_stats(items: &ItemRegistry, stack: &ItemStack) -> (u32, f32) {
    items.armor(stack.id).filter(|_| !stack.is_empty()).map_or((0, 0.0), |armor| (armor.points, armor.toughness))
}

pub fn reduce_for_armor(damage: f32, points: f32, toughness: f32, breach: f32) -> f32 {
    let absorbed = (points / 5.0).max(points - damage / (2.0 + toughness / 4.0)).min(MAX_ARMOR_POINTS);
    let fraction = (absorbed / 25.0 - breach).clamp(0.0, 1.0);
    damage * (1.0 - fraction)
}

pub fn armor_slot(items: &ItemRegistry, stack: &ItemStack) -> Option<usize> {
    items.armor(stack.id).filter(|_| !stack.is_empty()).map(|armor| armor.slot)
}

pub fn armor_of(inventory: &PlayerInventory, items: &ItemRegistry) -> (f32, f32) {
    inventory
        .armor()
        .slots()
        .iter()
        .enumerate()
        .filter(|(slot, stack)| armor_slot(items, stack) == Some(*slot))
        .map(|(_, stack)| armor_stats(items, stack))
        .fold((0.0, 0.0), |(points, toughness), (piece_points, piece_toughness)| {
            (points + piece_points as f32, toughness + piece_toughness)
        })
}

fn protection_per_level(enchantment: u16, source: DamageSource) -> f32 {
    match (enchantment, source) {
        (enchantment::PROTECTION, _) => 1.0,
        (enchantment::FIRE_PROTECTION, DamageSource::Fire) => 2.0,
        (enchantment::FEATHER_FALLING, DamageSource::Fall) => 3.0,
        (enchantment::BLAST_PROTECTION, DamageSource::Explosion(_)) => 2.0,
        _ => 0.0,
    }
}

pub fn reduce_for_enchantments(damage: f32, armor: &[ItemStack], source: DamageSource) -> f32 {
    if source.bypasses_resistance() {
        return damage;
    }
    let protection: i32 = armor
        .iter()
        .filter_map(|stack| stack.data.as_ref())
        .flat_map(|data| data.enchantments.iter())
        .map(|&(id, level)| (level as f32 * protection_per_level(id, source)) as i32)
        .sum();
    damage * (1.0 - protection.min(MAX_ENCHANT_PROTECTION) as f32 * REDUCTION_PER_ENCHANT_PROTECTION)
}
