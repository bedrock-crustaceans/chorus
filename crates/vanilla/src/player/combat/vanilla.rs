use crate::actor::fire::FireRules;
use crate::item::item_data::enchantment;
use crate::player::combat::{Affliction, FIST_DAMAGE, MeleeDamageComponent, MeleeEnchantments};
use crate::player::effect::EffectKind;
use crate::player::tool::{Tool, ToolKind, ToolTier};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::prelude::ResMut;

const TRIDENT: &str = "minecraft:trident";
const TRIDENT_BONUS: f32 = 8.0;

const DENSITY_PER_LEVEL_PER_BLOCK: f32 = 0.5;
const BREACH_PER_LEVEL: f32 = 0.15;
const FIRE_ASPECT_TICKS_PER_LEVEL: u32 = 80;
const FIRE_PROTECTION_PER_LEVEL: f32 = 0.15;

const BANE_FAMILY: &str = "arthropod";
const BANE_BASE_TICKS: i32 = 20;
const BANE_RANDOM_TICKS_PER_LEVEL: i32 = 10;
const BANE_AMPLIFIER: u8 = 0;

fn tier_damage(tier: ToolTier) -> f32 {
    match tier {
        ToolTier::Wood | ToolTier::Gold => 0.0,
        ToolTier::Stone | ToolTier::Copper => 1.0,
        ToolTier::Iron => 2.0,
        ToolTier::Diamond => 3.0,
        ToolTier::Netherite => 4.0,
    }
}

fn kind_damage(kind: ToolKind) -> Option<f32> {
    match kind {
        ToolKind::Sword => Some(4.0),
        ToolKind::Axe => Some(3.0),
        ToolKind::Pickaxe | ToolKind::Hoe => Some(2.0),
        ToolKind::Shovel => Some(1.0),
        ToolKind::Shears => None,
    }
}

pub fn vanilla_melee_damage(identifier: &str) -> Option<MeleeDamageComponent> {
    if identifier == TRIDENT {
        return Some(MeleeDamageComponent { damage: FIST_DAMAGE + TRIDENT_BONUS });
    }
    let Tool { kind, tier: Some(tier) } = Tool::from_item(identifier)? else {
        return None;
    };
    kind_damage(kind).map(|bonus| MeleeDamageComponent {
        damage: FIST_DAMAGE + bonus + tier_damage(tier),
    })
}

pub fn attach_melee_damage_components(mut items: ResMut<ItemRegistry>) {
    let melee: Vec<(i16, MeleeDamageComponent)> = items
        .items()
        .iter()
        .filter_map(|item| vanilla_melee_damage(&item.identifier).map(|component| (item.runtime_id, component)))
        .collect();
    for (item, component) in melee {
        items.insert_component(item, component);
    }
}

pub fn vanilla_melee_enchantments() -> MeleeEnchantments {
    MeleeEnchantments {
        fall_damage: vec![(enchantment::DENSITY, DENSITY_PER_LEVEL_PER_BLOCK)],
        armor_breach: vec![(enchantment::BREACH, BREACH_PER_LEVEL)],
        ignite: vec![(enchantment::FIRE_ASPECT, FIRE_ASPECT_TICKS_PER_LEVEL)],
        afflictions: vec![Affliction {
            enchantment: enchantment::BANE_OF_ARTHROPODS,
            family: BANE_FAMILY.to_string(),
            effect: EffectKind::Slowness,
            amplifier: BANE_AMPLIFIER,
            base_ticks: BANE_BASE_TICKS,
            random_per_level: BANE_RANDOM_TICKS_PER_LEVEL,
        }],
    }
}

pub fn vanilla_fire_rules() -> FireRules {
    FireRules {
        protection_enchantment: Some(enchantment::FIRE_PROTECTION),
        protection_per_level: FIRE_PROTECTION_PER_LEVEL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_stack::ItemStack;

    fn enchanted(id: u16, level: u16) -> ItemStack {
        let mut stack = ItemStack {
            id: 5,
            count: 1,
            ..ItemStack::default()
        };
        stack.edit_data(|data| data.enchant(id, level));
        stack
    }

    #[test]
    fn held_items_set_the_base_damage() {
        let damage = |identifier| vanilla_melee_damage(identifier).map(|melee| melee.damage);
        assert_eq!(damage("minecraft:stick"), None);
        assert_eq!(damage("minecraft:shears"), None);
        assert_eq!(damage("minecraft:wooden_sword"), Some(5.0));
        assert_eq!(damage("minecraft:golden_sword"), Some(5.0));
        assert_eq!(damage("minecraft:stone_sword"), Some(6.0));
        assert_eq!(damage("minecraft:iron_sword"), Some(7.0));
        assert_eq!(damage("minecraft:diamond_sword"), Some(8.0));
        assert_eq!(damage("minecraft:netherite_sword"), Some(9.0));
        assert_eq!(damage("minecraft:wooden_axe"), Some(4.0));
        assert_eq!(damage("minecraft:diamond_axe"), Some(7.0));
        assert_eq!(damage("minecraft:stone_pickaxe"), Some(4.0));
        assert_eq!(damage("minecraft:netherite_shovel"), Some(6.0));
        assert_eq!(damage("minecraft:iron_hoe"), Some(5.0));
        assert_eq!(damage("minecraft:trident"), Some(9.0));
    }

    #[test]
    fn unarmed_and_unlisted_items_hit_for_the_fist_damage() {
        let mut items = ItemRegistry::new();
        items.insert_component(5, MeleeDamageComponent { damage: 8.0 });
        let held = |id| ItemStack { id, count: 1, ..ItemStack::default() };
        assert_eq!(crate::player::combat::attack_damage(&items, &ItemStack::air()), FIST_DAMAGE);
        assert_eq!(crate::player::combat::attack_damage(&items, &held(6)), FIST_DAMAGE);
        assert_eq!(crate::player::combat::attack_damage(&items, &held(5)), 8.0);
    }

    #[test]
    fn density_adds_half_a_point_per_level_and_block_floored() {
        let enchantments = vanilla_melee_enchantments();
        let stack = enchanted(enchantment::DENSITY, 3);
        assert_eq!(enchantments.fall_damage_bonus(&stack, 4.0), 6.0);
        assert_eq!(enchantments.fall_damage_bonus(&stack, 3.1), 4.0);
        assert_eq!(enchantments.fall_damage_bonus(&ItemStack::air(), 4.0), 0.0);
    }

    #[test]
    fn breach_and_fire_aspect_scale_with_level() {
        let enchantments = vanilla_melee_enchantments();
        assert!((enchantments.armor_breach(&enchanted(enchantment::BREACH, 4)) - 0.6).abs() < 1e-6);
        assert_eq!(enchantments.ignite_ticks(&enchanted(enchantment::FIRE_ASPECT, 2)), 160);
        assert_eq!(enchantments.ignite_ticks(&enchanted(enchantment::SHARPNESS, 2)), 0);
    }

    #[test]
    fn bane_slows_for_twenty_plus_a_roll_below_ten_per_level() {
        let enchantments = vanilla_melee_enchantments();
        let stack = enchanted(enchantment::BANE_OF_ARTHROPODS, 3);
        let (affliction, level) = enchantments.afflictions_for(&stack).next().unwrap();
        assert_eq!((affliction.effect, level, affliction.base_ticks), (EffectKind::Slowness, 3, 20));
        let bound = affliction.random_per_level * i32::from(level);
        assert_eq!(crate::player::combat::affliction_ticks(affliction.base_ticks, bound, 0), 20);
        assert_eq!(crate::player::combat::affliction_ticks(affliction.base_ticks, bound, 29), 49);
        assert_eq!(crate::player::combat::affliction_ticks(affliction.base_ticks, bound, 31), 21);
    }
}
