use crate::actor::fire::FireRules;
use crate::item::item_data::enchantment;
use crate::player::combat::{Affliction, MeleeEnchantments};
use crate::player::effect::EffectKind;
use crate::player::smash::{FallBonusSegment, SmashRules, SmashSounds, SmashWeapon};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::prelude::{Res, ResMut};

const MACE: &str = "minecraft:mace";
const MACE_DAMAGE: f32 = 5.0;
const MACE_MIN_FALL: f32 = 1.5;
const MACE_HEAVY_FALL: f32 = 5.0;
const MACE_SOUNDS: SmashSounds = SmashSounds {
    air: "mace.smash_air",
    ground: "mace.smash_ground",
    heavy: "mace.heavy_smash_ground",
};
const GROUND_DUST_EVENT: i32 = 9815;
const GROUND_DUST_BLOCKS: [&str; 1] = ["minecraft:powder_snow"];
const SMASH_KNOCKBACK_RADIUS: f32 = 2.5;
const SMASH_KNOCKBACK_SCALE: f32 = 0.6;
const SMASH_KNOCKBACK_LIFT: f32 = 0.6;
const SPARED_KINDS: [&str; 1] = ["minecraft:armor_stand"];

const DENSITY_PER_LEVEL_PER_BLOCK: f32 = 0.5;
const BREACH_PER_LEVEL: f32 = 0.15;
const FIRE_ASPECT_TICKS_PER_LEVEL: u32 = 80;
const FIRE_PROTECTION_PER_LEVEL: f32 = 0.15;

const BANE_FAMILY: &str = "arthropod";
const BANE_BASE_TICKS: i32 = 20;
const BANE_RANDOM_TICKS_PER_LEVEL: i32 = 10;
const BANE_AMPLIFIER: u8 = 0;

const MACE_FALL_BONUS: [FallBonusSegment; 4] = [
    FallBonusSegment {
        up_to: 1.5,
        from: 0.0,
        base: 0.0,
        slope: 0.0,
    },
    FallBonusSegment {
        up_to: 3.0,
        from: 0.0,
        base: 0.0,
        slope: 4.0,
    },
    FallBonusSegment {
        up_to: 8.0,
        from: 3.0,
        base: 12.0,
        slope: 2.0,
    },
    FallBonusSegment {
        up_to: f32::INFINITY,
        from: 8.0,
        base: 22.0,
        slope: 1.0,
    },
];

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

pub fn vanilla_mace() -> SmashWeapon {
    SmashWeapon {
        damage: MACE_DAMAGE,
        min_fall: MACE_MIN_FALL,
        bonus: MACE_FALL_BONUS.to_vec(),
        heavy_fall: MACE_HEAVY_FALL,
        sounds: MACE_SOUNDS,
        dust_event: GROUND_DUST_EVENT,
        dust_blocks: GROUND_DUST_BLOCKS.to_vec(),
        knockback_radius: SMASH_KNOCKBACK_RADIUS,
        knockback_scale: SMASH_KNOCKBACK_SCALE,
        knockback_lift: SMASH_KNOCKBACK_LIFT,
        spared_kinds: SPARED_KINDS.to_vec(),
    }
}

pub fn register_smash_items(items: Res<ItemRegistry>, mut rules: ResMut<SmashRules>) {
    if let Some(id) = items.get(MACE) {
        rules.weapons.insert(id, vanilla_mace());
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
    fn the_mace_bonus_follows_the_decompiled_table() {
        let mace = vanilla_mace();
        assert_eq!(mace.fall_bonus(1.0), 0.0);
        assert_eq!(mace.fall_bonus(1.5), 0.0);
        assert_eq!(mace.fall_bonus(2.0), 8.0);
        assert_eq!(mace.fall_bonus(3.0), 12.0);
        assert_eq!(mace.fall_bonus(5.0), 16.0);
        assert_eq!(mace.fall_bonus(8.0), 22.0);
        assert_eq!(mace.fall_bonus(10.0), 24.0);
    }

    #[test]
    fn the_smash_picks_its_sound_from_the_victim_footing_and_fall() {
        let mace = vanilla_mace();
        assert_eq!(mace.sound(false, 9.0), "mace.smash_air");
        assert_eq!(mace.sound(true, 5.0), "mace.smash_ground");
        assert_eq!(mace.sound(true, 5.1), "mace.heavy_smash_ground");
    }

    #[test]
    fn the_smash_needs_more_than_one_and_a_half_blocks_of_fall_for_side_effects() {
        let mace = vanilla_mace();
        assert!(mace.smashes(1.5) && !mace.side_effects(1.5));
        assert!(!mace.smashes(1.4));
        assert!(mace.side_effects(1.6));
    }

    #[test]
    fn nearby_push_fades_with_distance_and_reverses_past_the_radius() {
        let mace = vanilla_mace();
        assert!((mace.push(0.0) - 1.5).abs() < 1e-6);
        assert!((mace.push(1.5) - 0.6).abs() < 1e-6);
        assert!(mace.push(3.0) < 0.0);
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
