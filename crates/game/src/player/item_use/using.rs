use crate::actor::wetness::Wetness;
use crate::entity::components::transform::Transform;
use crate::inventory::{InventoryChanged, PlayerInventory};
use crate::item::component::ItemComponent;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelSoundRequest};
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::item_use::{ConsumingReported, ItemConsuming, ItemUseKind, ItemUsed};
use crate::player::shield::ItemCooldownStarted;
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::*;

const NO_SOUND_DATA: i32 = -1;

#[derive(Clone, Debug, PartialEq)]
pub enum UseRequirement {
    Always,
    Ammo(Vec<i16>),
    UnchargedWithAmmo { ammo: Vec<i16>, charge_key: &'static str },
    Undamaged,
    WetWhenEnchanted { enchantment: u16 },
    All(Vec<UseRequirement>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UseDuration {
    UntilReleased,
    Ticks(u32),
    Enchanted { base: u32, per_level: u32, enchantment: u16 },
}

impl UseDuration {
    fn ticks(self, stack: &ItemStack) -> Option<u32> {
        match self {
            Self::UntilReleased => None,
            Self::Ticks(ticks) => Some(ticks),
            Self::Enchanted { base, per_level, enchantment } => Some(base.saturating_sub(per_level * u32::from(stack.enchantment_level(enchantment)))),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum UseAction {
    Sound(&'static str),
    VariantSound(&'static [&'static str]),
    Cooldown { category: &'static str, ticks: u32 },
    ClearEffects,
    ConsumeInto { item: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnchantedSound {
    pub enchantment: u16,
    pub sound: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProgressSound {
    pub remaining_percent: u32,
    pub sound: &'static str,
    pub enchanted: Option<EnchantedSound>,
}

impl ProgressSound {
    pub fn due(&self, total: u32, remaining: u32) -> bool {
        remaining == (total as f32 * self.remaining_percent as f32 / 100.0) as u32
    }

    pub fn sound_for(&self, stack: &ItemStack) -> &'static str {
        match self.enchanted {
            Some(enchanted) if stack.enchantment_level(enchanted.enchantment) > 0 => enchanted.sound,
            _ => self.sound,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UseComponent {
    pub requirement: UseRequirement,
    pub duration: UseDuration,
    pub on_start: Vec<UseAction>,
    pub on_release: Vec<UseAction>,
    pub on_complete: Vec<UseAction>,
    pub progress: Vec<ProgressSound>,
}

impl ItemComponent for UseComponent {}

impl UseComponent {
    pub fn new(requirement: UseRequirement, duration: UseDuration) -> Self {
        Self {
            requirement,
            duration,
            on_start: Vec::new(),
            on_release: Vec::new(),
            on_complete: Vec::new(),
            progress: Vec::new(),
        }
    }

    pub fn on_start(mut self, actions: impl IntoIterator<Item = UseAction>) -> Self {
        self.on_start.extend(actions);
        self
    }

    pub fn on_release(mut self, actions: impl IntoIterator<Item = UseAction>) -> Self {
        self.on_release.extend(actions);
        self
    }

    pub fn on_complete(mut self, actions: impl IntoIterator<Item = UseAction>) -> Self {
        self.on_complete.extend(actions);
        self
    }

    pub fn with_progress(mut self, progress: impl IntoIterator<Item = ProgressSound>) -> Self {
        self.progress.extend(progress);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseStage {
    Start,
    Release,
    Complete,
    Tick { remaining: u32 },
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ItemUseStageChanged {
    pub entity: Entity,
    pub item: i16,
    pub slot: u8,
    pub stage: UseStage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveUse {
    pub item: i16,
    pub slot: u8,
    pub remaining: Option<u32>,
    pub since: i64,
}

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemInUse(pub Option<ActiveUse>);

impl ItemInUse {
    pub fn held_ticks(&self, item: i16, slot: u8, now: i64) -> Option<u32> {
        self.0
            .filter(|active| active.item == item && active.slot == slot)
            .map(|active| u32::try_from(now - active.since).unwrap_or(0))
    }
}

impl UseRequirement {
    fn met(&self, stack: &ItemStack, inventory: &PlayerInventory, items: &ItemRegistry, creative: bool, wet: bool) -> bool {
        let has_ammo = |ammo: &[i16]| {
            creative
                || inventory
                    .offhand()
                    .slots()
                    .iter()
                    .chain(inventory.main().slots())
                    .any(|candidate| !candidate.is_empty() && ammo.contains(&candidate.id))
        };
        match self {
            UseRequirement::Always => true,
            UseRequirement::Ammo(ammo) => has_ammo(ammo),
            UseRequirement::UnchargedWithAmmo { ammo, charge_key } => !charged(stack, charge_key) && has_ammo(ammo),
            UseRequirement::Undamaged => items.max_durability(stack.id).is_none_or(|max| stack.data.as_ref().map_or(0, |data| data.damage) < max),
            UseRequirement::WetWhenEnchanted { enchantment } => wet || stack.enchantment_level(*enchantment) == 0,
            UseRequirement::All(requirements) => requirements.iter().all(|requirement| requirement.met(stack, inventory, items, creative, wet)),
        }
    }
}

fn charged(stack: &ItemStack, key: &str) -> bool {
    let Some(nbtx::Value::Compound(extra)) = stack.data.as_ref().and_then(|data| data.extra.as_ref()) else {
        return false;
    };
    extra.get(key.as_bytes()).is_some()
}

type Using = (&'static mut ItemInUse, &'static PlayerInventory, &'static Gamemode);

pub fn start_item_use(
    mut reader: MessageReader<ItemUsed>,
    items: Res<ItemRegistry>,
    server: Res<ServerState>,
    wetness: Wetness,
    mut players: Query<Using>,
    mut stages: MessageWriter<ItemUseStageChanged>,
) {
    let now = server.tick();
    for message in reader.read() {
        let Ok((mut using, inventory, gamemode)) = players.get_mut(message.entity) else {
            continue;
        };
        match message.kind {
            ItemUseKind::Release => {
                if let Some(active) = using.0.take() {
                    stages.write(ItemUseStageChanged {
                        entity: message.entity,
                        item: active.item,
                        slot: active.slot,
                        stage: UseStage::Release,
                    });
                }
            }
            ItemUseKind::Start => {
                let held = inventory.held_item();
                let slot = inventory.held_slot();
                if held.is_empty() || using.0.is_some_and(|active| active.item == held.id && active.slot == slot) {
                    continue;
                }
                let Some(rule) = items.component::<UseComponent>(held.id) else { continue };
                if rule.requirement.met(held, inventory, &items, *gamemode == Gamemode::Creative, wetness.wet(message.entity)) {
                    using.0 = Some(ActiveUse {
                        item: held.id,
                        slot,
                        remaining: rule.duration.ticks(held),
                        since: now,
                    });
                    stages.write(ItemUseStageChanged {
                        entity: message.entity,
                        item: held.id,
                        slot,
                        stage: UseStage::Start,
                    });
                }
            }
        }
    }
}

pub fn tick_item_use(mut players: Query<(Entity, &mut ItemInUse, &PlayerInventory)>, mut stages: MessageWriter<ItemUseStageChanged>) {
    for (entity, mut using, inventory) in &mut players {
        let Some(active) = using.0 else { continue };
        let held = inventory.held_item();
        if held.is_empty() || held.id != active.item || inventory.held_slot() != active.slot {
            using.0 = None;
            continue;
        }
        let stage = |stage| ItemUseStageChanged {
            entity,
            item: active.item,
            slot: active.slot,
            stage,
        };
        match active.remaining.map(|ticks| ticks.saturating_sub(1)) {
            Some(0) => {
                using.0 = None;
                stages.write(stage(UseStage::Complete));
            }
            remaining @ Some(left) => {
                using.0 = Some(ActiveUse { remaining, ..active });
                stages.write(stage(UseStage::Tick { remaining: left }));
            }
            None => {}
        }
    }
}

type Acting = (&'static Transform, &'static DimensionId, &'static mut PlayerInventory, &'static mut Effects, &'static Gamemode);

#[allow(clippy::too_many_arguments)]
pub fn apply_use_actions(
    mut stages: MessageReader<ItemUseStageChanged>,
    items: Res<ItemRegistry>,
    mut players: Query<Acting>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut cooldowns: MessageWriter<ItemCooldownStarted>,
    mut changed: MessageWriter<InventoryChanged>,
) {
    for message in stages.read() {
        let Some(rule) = items.component::<UseComponent>(message.item) else { continue };
        let Ok((transform, dimension, mut inventory, mut effects, gamemode)) = players.get_mut(message.entity) else {
            continue;
        };
        let stack = inventory.main().get(message.slot as usize).cloned().unwrap_or_else(ItemStack::air);
        let mut play = |name: &'static str| {
            sounds.write(LevelSoundRequest {
                dimension: *dimension,
                name,
                position: transform.position,
                data: NO_SOUND_DATA,
                source: None,
            });
        };
        let actions = match message.stage {
            UseStage::Start => &rule.on_start,
            UseStage::Release => &rule.on_release,
            UseStage::Complete => &rule.on_complete,
            UseStage::Tick { remaining } => {
                let total = rule.duration.ticks(&stack).unwrap_or(0);
                for progress in rule.progress.iter().filter(|progress| progress.due(total, remaining)) {
                    play(progress.sound_for(&stack));
                }
                continue;
            }
        };
        for action in actions {
            match action {
                UseAction::Sound(name) => play(name),
                UseAction::VariantSound(names) => {
                    if let Some(name) = names.get((stack.meta as usize).min(names.len().saturating_sub(1))) {
                        play(name);
                    }
                }
                UseAction::Cooldown { category, ticks } => {
                    cooldowns.write(ItemCooldownStarted {
                        entity: message.entity,
                        category: (*category).to_owned(),
                        ticks: *ticks,
                    });
                }
                UseAction::ClearEffects => {
                    effects.clear();
                }
                UseAction::ConsumeInto { item } => {
                    if *gamemode == Gamemode::Creative && stack.data.is_none() {
                        continue;
                    }
                    let Some(replacement) = items.get(item) else { continue };
                    let replacement = ItemStack {
                        id: replacement,
                        count: 1,
                        ..ItemStack::default()
                    };
                    let remaining = ItemStack {
                        count: stack.count.saturating_sub(1),
                        ..stack.clone()
                    };
                    let slot = message.slot as usize;
                    if remaining.is_empty() {
                        inventory.main_mut().set(slot, replacement);
                    } else {
                        inventory.main_mut().set(slot, remaining);
                        let max = items.max_stack_size(replacement.id);
                        inventory.main_mut().add(replacement, max);
                    }
                    changed.write(InventoryChanged { entity: message.entity });
                }
            }
        }
    }
}

/// Ticks and starts item use, in [`crate::schedule::PlayerStage::Act`]. Systems that react to a started use run after it.
#[derive(bevy_ecs::schedule::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemUseSystems;

pub struct ItemUsePlugin;

pub fn show_reported_consumption(mut reported: MessageReader<ConsumingReported>, players: Query<(&PlayerInventory, Has<crate::player::health::Dead>)>, mut consuming: MessageWriter<ItemConsuming>) {
    for report in reported.read() {
        let Ok((inventory, dead)) = players.get(report.entity) else { continue };
        let held = inventory.held_item();
        if dead || held.is_empty() {
            continue;
        }
        consuming.write(ItemConsuming {
            entity: report.entity,
            item: held.id,
            meta: held.meta,
            audience: crate::actor::viewers::Audience::ViewersAndSelf,
        });
    }
}

impl Plugin for ItemUsePlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, ItemInUse>();
        app.init_resource::<crate::actor::wetness::WetnessRules>()
            .add_message::<ItemUsed>()
            .add_message::<ItemUseStageChanged>()
            .add_message::<ConsumingReported>()
            .add_message::<ItemConsuming>()
            .add_systems(
                crate::schedule::Players,
                (
                    tick_item_use.in_set(ItemUseSystems),
                    start_item_use.in_set(ItemUseSystems),
                    apply_use_actions,
                    show_reported_consumption,
                )
                    .chain()
                    .in_set(crate::schedule::PlayerStage::Act),
            )
            .add_message::<super::ItemUsedOnBlock>()
            .add_message::<crate::player::shield::ItemCooldownStarted>()
            .route_packet::<InventoryTransactionPacket<BedrockProtocol>>()
            .route_packet::<PlayerAuthInputPacket<BedrockProtocol>>()
            .add_systems(
                crate::schedule::Receive,
                (super::decode::decode_item_use, super::decode::decode_item_use_on_block).in_set(crate::schedule::ReceiveStage::Decode),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_data::enchantment;
    use bevy_ecs::system::RunSystemOnce;

    fn stack(id: i16) -> ItemStack {
        ItemStack { id, count: 1, ..ItemStack::default() }
    }

    #[test]
    fn enchanted_durations_shorten_per_level_and_never_underflow() {
        let duration = UseDuration::Enchanted {
            base: 25,
            per_level: 5,
            enchantment: enchantment::QUICK_CHARGE,
        };
        let mut quick = stack(1);
        assert_eq!(duration.ticks(&quick), Some(25));
        quick.data = Some(Box::new(crate::item::item_data::ItemData {
            enchantments: vec![(enchantment::QUICK_CHARGE, 3)],
            ..Default::default()
        }));
        assert_eq!(duration.ticks(&quick), Some(10));
        quick.data.as_mut().unwrap().enchantments = vec![(enchantment::QUICK_CHARGE, 9)];
        assert_eq!(duration.ticks(&quick), Some(0));
        assert_eq!(UseDuration::UntilReleased.ticks(&quick), None);
    }

    #[test]
    fn use_ends_when_the_held_item_or_slot_changes_or_the_time_runs_out() {
        let mut world = World::new();
        world.init_resource::<bevy_ecs::message::Messages<ItemUseStageChanged>>();
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(0, stack(7));
        let player = world
            .spawn((
                inventory,
                ItemInUse(Some(ActiveUse {
                    item: 7,
                    slot: 0,
                    remaining: Some(2),
                    since: 0,
                })),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(tick_item_use);
        schedule.run(&mut world);
        assert_eq!(world.get::<ItemInUse>(player).unwrap().0.and_then(|active| active.remaining), Some(1));
        schedule.run(&mut world);
        assert_eq!(world.get::<ItemInUse>(player).unwrap().0, None);

        world.get_mut::<ItemInUse>(player).unwrap().0 = Some(ActiveUse {
            item: 7,
            slot: 0,
            remaining: None,
            since: 0,
        });
        world.get_mut::<PlayerInventory>(player).unwrap().set_held_slot(1);
        schedule.run(&mut world);
        assert_eq!(world.get::<ItemInUse>(player).unwrap().0, None);
    }

    #[test]
    fn a_release_reports_how_long_the_same_item_was_held() {
        let using = ItemInUse(Some(ActiveUse {
            item: 5,
            slot: 2,
            remaining: None,
            since: 100,
        }));
        assert_eq!(using.held_ticks(5, 2, 132), Some(32));
        assert_eq!(using.held_ticks(5, 3, 132), None);
        assert_eq!(using.held_ticks(6, 2, 132), None);
        assert_eq!(ItemInUse::default().held_ticks(5, 2, 132), None);
    }

    #[test]
    fn a_clock_that_went_backwards_is_not_a_negative_hold() {
        let using = ItemInUse(Some(ActiveUse {
            item: 1,
            slot: 0,
            remaining: None,
            since: 100,
        }));
        assert_eq!(using.held_ticks(1, 0, 90), Some(0));
    }

    #[test]
    fn a_finished_use_reports_completion_and_each_tick_reports_what_is_left() {
        let mut world = World::new();
        world.init_resource::<bevy_ecs::message::Messages<ItemUseStageChanged>>();
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(0, stack(7));
        let player = world
            .spawn((
                inventory,
                ItemInUse(Some(ActiveUse {
                    item: 7,
                    slot: 0,
                    remaining: Some(2),
                    since: 0,
                })),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(tick_item_use);
        schedule.run(&mut world);
        schedule.run(&mut world);
        let stages: Vec<UseStage> = world.resource_mut::<bevy_ecs::message::Messages<ItemUseStageChanged>>().drain().map(|message| message.stage).collect();
        assert_eq!(stages, vec![UseStage::Tick { remaining: 1 }, UseStage::Complete]);
        assert_eq!(world.get::<ItemInUse>(player).unwrap().0, None);
    }

    #[test]
    fn progress_sounds_fire_at_a_share_of_the_total_and_follow_the_enchantment() {
        let progress = ProgressSound {
            remaining_percent: 90,
            sound: "plain",
            enchanted: Some(EnchantedSound {
                enchantment: crate::item::item_data::enchantment::QUICK_CHARGE,
                sound: "quick",
            }),
        };
        assert!(progress.due(25, 22));
        assert!(!progress.due(25, 23));
        assert!(progress.due(10, 9));
        let mut quick = stack(1);
        assert_eq!(progress.sound_for(&quick), "plain");
        quick.edit_data(|data| data.enchant(crate::item::item_data::enchantment::QUICK_CHARGE, 2));
        assert_eq!(progress.sound_for(&quick), "quick");
    }

    #[test]
    fn a_completed_use_applies_its_actions_to_the_player() {
        let mut world = World::new();
        let mut items_world = World::new();
        items_world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let mut items = items_world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        let (milk, bucket) = (items.get("minecraft:milk_bucket").unwrap(), items.get("minecraft:bucket").unwrap());
        items.insert_component(
            milk,
            UseComponent::new(UseRequirement::Always, UseDuration::Ticks(32)).on_complete([
                UseAction::ClearEffects,
                UseAction::Cooldown { category: "milk", ticks: 5 },
                UseAction::ConsumeInto { item: "minecraft:bucket" },
            ]),
        );
        world.insert_resource(items);
        world.init_resource::<bevy_ecs::message::Messages<ItemUseStageChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<LevelSoundRequest>>();
        world.init_resource::<bevy_ecs::message::Messages<ItemCooldownStarted>>();
        world.init_resource::<bevy_ecs::message::Messages<InventoryChanged>>();
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(
            0,
            ItemStack {
                id: milk,
                count: 1,
                ..ItemStack::default()
            },
        );
        let mut effects = Effects::default();
        effects.apply(crate::player::effect::EffectKind::Speed, crate::player::effect::ActiveEffect::new(0, 100));
        let player = world.spawn((inventory, effects, Gamemode::Survival, Transform::default(), DimensionId(0))).id();
        world.resource_mut::<bevy_ecs::message::Messages<ItemUseStageChanged>>().write(ItemUseStageChanged {
            entity: player,
            item: milk,
            slot: 0,
            stage: UseStage::Complete,
        });
        let mut schedule = Schedule::default();
        schedule.add_systems(apply_use_actions);
        schedule.run(&mut world);
        assert!(world.get::<Effects>(player).unwrap().is_empty());
        assert_eq!(world.get::<PlayerInventory>(player).unwrap().main().get(0).unwrap().id, bucket);
        assert_eq!(
            world.resource_mut::<bevy_ecs::message::Messages<ItemCooldownStarted>>().drain().next().map(|started| started.ticks),
            Some(5)
        );
    }

    #[test]
    fn creative_players_keep_their_milk() {
        let mut world = World::new();
        let mut items_world = World::new();
        items_world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let mut items = items_world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        let milk = items.get("minecraft:milk_bucket").unwrap();
        items.insert_component(
            milk,
            UseComponent::new(UseRequirement::Always, UseDuration::Ticks(32)).on_complete([UseAction::ConsumeInto { item: "minecraft:bucket" }]),
        );
        world.insert_resource(items);
        world.init_resource::<bevy_ecs::message::Messages<ItemUseStageChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<LevelSoundRequest>>();
        world.init_resource::<bevy_ecs::message::Messages<ItemCooldownStarted>>();
        world.init_resource::<bevy_ecs::message::Messages<InventoryChanged>>();
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(
            0,
            ItemStack {
                id: milk,
                count: 1,
                ..ItemStack::default()
            },
        );
        let player = world.spawn((inventory, Effects::default(), Gamemode::Creative, Transform::default(), DimensionId(0))).id();
        world.resource_mut::<bevy_ecs::message::Messages<ItemUseStageChanged>>().write(ItemUseStageChanged {
            entity: player,
            item: milk,
            slot: 0,
            stage: UseStage::Complete,
        });
        let mut schedule = Schedule::default();
        schedule.add_systems(apply_use_actions);
        schedule.run(&mut world);
        assert_eq!(world.get::<PlayerInventory>(player).unwrap().main().get(0).unwrap().id, milk);
    }

    #[test]
    fn riptide_use_needs_water_or_rain_but_a_plain_trident_does_not() {
        let mut items_world = World::new();
        items_world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let items = items_world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        let inventory = PlayerInventory::new();
        let requirement = UseRequirement::WetWhenEnchanted {
            enchantment: crate::item::item_data::enchantment::RIPTIDE,
        };
        let mut trident = stack(1);
        assert!(requirement.met(&trident, &inventory, &items, false, false));
        trident.edit_data(|data| data.enchant(crate::item::item_data::enchantment::RIPTIDE, 1));
        assert!(!requirement.met(&trident, &inventory, &items, false, false));
        assert!(requirement.met(&trident, &inventory, &items, false, true));
        let both = UseRequirement::All(vec![requirement, UseRequirement::Always]);
        assert!(!both.met(&trident, &inventory, &items, true, false));
    }
}
