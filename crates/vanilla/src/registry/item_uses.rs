use crate::item::item_data::enchantment;
use crate::player::item_use::using::{EnchantedSound, ProgressSound, UseAction, UseComponent, UseDuration, UseRequirement};
use crate::registry::item_registry::ItemRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::ResMut;

pub struct VanillaItemUsesPlugin;

impl Plugin for VanillaItemUsesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(bevy_app::Startup, attach_use_components);
    }
}

const HELD_UNTIL_RELEASED: UseDuration = UseDuration::UntilReleased;
const CROSSBOW_CHARGE: UseDuration = UseDuration::Enchanted {
    base: 25,
    per_level: 5,
    enchantment: enchantment::QUICK_CHARGE,
};
const CHARGED_ITEM_KEY: &str = "chargedItem";
const SPYGLASS_USE_SOUND: &str = "item.spyglass.use";
const SPYGLASS_STOP_SOUND: &str = "item.spyglass.stop_using";
const GOAT_HORN_CALLS: [&str; 8] = ["horn_call0", "horn_call1", "horn_call2", "horn_call3", "horn_call4", "horn_call5", "horn_call6", "horn_call7"];
const GOAT_HORN_COOLDOWN_CATEGORY: &str = "goat_horn";
const GOAT_HORN_COOLDOWN_TICKS: u32 = 140;
const GOAT_HORN_USE_TICKS: u32 = 20;
const MILK_DRINK_TICKS: u32 = 32;
const EMPTY_BUCKET: &str = "minecraft:bucket";
const CROSSBOW_STAGES: [(u32, &str, &str); 3] = [
    (90, "crossbow.loading.start", "crossbow.quick_charge.start"),
    (50, "crossbow.loading.middle", "crossbow.quick_charge.middle"),
    (10, "crossbow.loading.end", "crossbow.quick_charge.end"),
];

fn crossbow_progress() -> impl Iterator<Item = ProgressSound> {
    CROSSBOW_STAGES.into_iter().map(|(remaining_percent, sound, quick_sound)| ProgressSound {
        remaining_percent,
        sound,
        enchanted: Some(EnchantedSound {
            enchantment: enchantment::QUICK_CHARGE,
            sound: quick_sound,
        }),
    })
}

pub fn attach_use_components(mut items: ResMut<ItemRegistry>) {
    let ids = |names: &[&str]| names.iter().filter_map(|name| items.get(name)).collect::<Vec<_>>();
    let arrows = ids(&["minecraft:arrow"]);
    let crossbow_ammunition = ids(&["minecraft:arrow", "minecraft:firework_rocket"]);
    let table = [
        ("minecraft:bow", UseComponent::new(UseRequirement::Ammo(arrows.clone()), HELD_UNTIL_RELEASED)),
        (
            "minecraft:crossbow",
            UseComponent::new(
                UseRequirement::UnchargedWithAmmo {
                    ammo: crossbow_ammunition,
                    charge_key: CHARGED_ITEM_KEY,
                },
                CROSSBOW_CHARGE,
            )
            .with_progress(crossbow_progress()),
        ),
        (
            "minecraft:trident",
            UseComponent::new(
                UseRequirement::All(vec![UseRequirement::Undamaged, UseRequirement::WetWhenEnchanted { enchantment: enchantment::RIPTIDE }]),
                HELD_UNTIL_RELEASED,
            ),
        ),
        (
            "minecraft:spyglass",
            UseComponent::new(UseRequirement::Always, HELD_UNTIL_RELEASED)
                .on_start([UseAction::Sound(SPYGLASS_USE_SOUND)])
                .on_release([UseAction::Sound(SPYGLASS_STOP_SOUND)]),
        ),
        (
            "minecraft:goat_horn",
            UseComponent::new(UseRequirement::Always, UseDuration::Ticks(GOAT_HORN_USE_TICKS)).on_start([
                UseAction::VariantSound(&GOAT_HORN_CALLS),
                UseAction::Cooldown {
                    category: GOAT_HORN_COOLDOWN_CATEGORY,
                    ticks: GOAT_HORN_COOLDOWN_TICKS,
                },
            ]),
        ),
        (
            "minecraft:milk_bucket",
            UseComponent::new(UseRequirement::Always, UseDuration::Ticks(MILK_DRINK_TICKS)).on_complete([UseAction::ClearEffects, UseAction::ConsumeInto { item: EMPTY_BUCKET }]),
        ),
    ];
    for (name, component) in table {
        items.insert_component_for(name, component);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    fn items() -> ItemRegistry {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.run_system_once(attach_use_components).expect("use components attach");
        world.remove_resource::<ItemRegistry>().expect("item registry inserted")
    }

    fn component<'a>(items: &'a ItemRegistry, identifier: &str) -> &'a UseComponent {
        items.component::<UseComponent>(items.get(identifier).unwrap()).unwrap()
    }

    #[test]
    fn the_goat_horn_calls_a_variant_and_starts_a_140_tick_cooldown_on_use() {
        let items = items();
        let rule = component(&items, "minecraft:goat_horn");
        assert_eq!(rule.duration, UseDuration::Ticks(20));
        assert!(rule.on_start.contains(&UseAction::Cooldown { category: "goat_horn", ticks: 140 }));
        assert!(matches!(rule.on_start[0], UseAction::VariantSound(names) if names.len() == 8 && names[0] == "horn_call0"));
    }

    #[test]
    fn milk_clears_effects_and_returns_a_bucket_when_the_drink_completes() {
        let items = items();
        let rule = component(&items, "minecraft:milk_bucket");
        assert_eq!(rule.on_complete, vec![UseAction::ClearEffects, UseAction::ConsumeInto { item: "minecraft:bucket" }]);
    }

    #[test]
    fn the_spyglass_sounds_on_use_and_on_stop_and_the_trident_is_silent_on_start() {
        let items = items();
        let spyglass = component(&items, "minecraft:spyglass");
        assert_eq!(spyglass.on_start, vec![UseAction::Sound("item.spyglass.use")]);
        assert_eq!(spyglass.on_release, vec![UseAction::Sound("item.spyglass.stop_using")]);
        let trident = component(&items, "minecraft:trident");
        assert!(trident.on_start.is_empty());
    }

    #[test]
    fn crossbow_loading_sounds_follow_ninety_fifty_and_ten_percent_of_the_charge() {
        let items = items();
        let crossbow = component(&items, "minecraft:crossbow");
        let total = 25;
        let due: Vec<u32> = (0..=total).filter(|remaining| crossbow.progress.iter().any(|progress| progress.due(total, *remaining))).collect();
        assert_eq!(due, vec![2, 12, 22]);
        let plain = crate::item::item_stack::ItemStack::default();
        let mut quick = plain.clone();
        quick.edit_data(|data| data.enchant(enchantment::QUICK_CHARGE, 1));
        assert_eq!(crossbow.progress[0].sound_for(&plain), "crossbow.loading.start");
        assert_eq!(crossbow.progress[2].sound_for(&quick), "crossbow.quick_charge.end");
    }

    #[test]
    fn the_trident_needs_to_be_undamaged_and_wet_when_it_carries_riptide() {
        let items = items();
        let trident = component(&items, "minecraft:trident");
        assert_eq!(
            trident.requirement,
            UseRequirement::All(vec![UseRequirement::Undamaged, UseRequirement::WetWhenEnchanted { enchantment: enchantment::RIPTIDE }])
        );
    }
}
