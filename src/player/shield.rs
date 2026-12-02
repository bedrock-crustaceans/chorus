use crate::Tick;
use crate::actor::ai::AiRng;
use crate::actor::locomotion::MobMovement;
use crate::actor::projectile::tick_projectiles;
use crate::actor::riding::Riding;
use crate::actor::storage::ActorIdentifier;
use crate::actor::viewers::ActorSet;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelSoundMessage};
use crate::player::combat::{KnockbackParameters, knockback};
use crate::player::effect::{EffectKind, Effects};
use crate::player::gamemode::Gamemode;
use crate::player::health::{CancelDamage, DamageRequest, DamageSet, DamageSource, Dead};
use crate::player::wear::{ItemWearMessage, WearTarget};
use crate::player::{Player, PlayerFlags, PlayerImpulseMessage};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::AuthoritativeMovement;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Component, Entity, Has, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{Vec2, Vec3};
use std::collections::HashMap;

const NO_SOUND_DATA: i32 = -1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShieldFlags {
    pub blocking: bool,
    pub transition: bool,
    pub blocked: bool,
    pub damaged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockingItem {
    pub cooldown_ticks: u32,
    pub cooldown_category: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConditionalCause {
    pub cause: u8,
    pub damagers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlockedChoice {
    pub weight: u32,
    pub event: Option<String>,
    pub strength: f32,
}

#[derive(Component, Clone, Debug, PartialEq)]
pub struct BlockedKnockback {
    pub strength: f32,
    pub choices: Vec<BlockedChoice>,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct BlockedReactionMessage {
    pub entity: Entity,
    pub event: String,
}

const BLOCKED_KNOCKBACK_SCALE: f32 = 0.4;
const BLOCKED_KNOCKBACK_HEIGHT_CAP: f32 = 0.4;
const BLOCKED_KNOCKBACK_RETENTION: f32 = 0.5;

impl BlockedKnockback {
    pub fn choose(&self, rng: &mut AiRng) -> (f32, Option<&str>) {
        let total: u32 = self.choices.iter().map(|choice| choice.weight).sum();
        if total == 0 {
            return (self.strength, None);
        }
        let mut roll = rng.below(total);
        for choice in &self.choices {
            if roll < choice.weight {
                return (choice.strength, choice.event.as_deref());
            }
            roll -= choice.weight;
        }
        (self.strength, None)
    }

    pub fn parameters(strength: f32) -> KnockbackParameters {
        KnockbackParameters {
            power: strength * BLOCKED_KNOCKBACK_SCALE,
            height: strength * BLOCKED_KNOCKBACK_SCALE,
            height_cap: BLOCKED_KNOCKBACK_HEIGHT_CAP,
            retention: BLOCKED_KNOCKBACK_RETENTION,
        }
    }
}

#[derive(Resource, Clone, Debug)]
pub struct ShieldRules {
    pub items: HashMap<i16, BlockingItem>,
    pub breaker_tag: Option<String>,
    pub activation_delay: i64,
    pub default_swing_ticks: i64,
    pub blocked_causes: u64,
    pub conditional_causes: Vec<ConditionalCause>,
    pub block_sound: &'static str,
    pub break_sound: &'static str,
    pub attacker_knockback: KnockbackParameters,
    pub piercing_enchantment: Option<u16>,
    pub loyalty_enchantment: Option<u16>,
}

impl Default for ShieldRules {
    fn default() -> Self {
        Self {
            items: HashMap::new(),
            breaker_tag: None,
            activation_delay: 0,
            default_swing_ticks: 0,
            blocked_causes: 0,
            conditional_causes: Vec::new(),
            block_sound: "",
            break_sound: "",
            attacker_knockback: KnockbackParameters {
                power: 0.0,
                height: 0.0,
                height_cap: 0.0,
                retention: 0.0,
            },
            piercing_enchantment: None,
            loyalty_enchantment: None,
        }
    }
}

impl ShieldRules {
    pub fn pierces(&self, stack: &ItemStack) -> bool {
        self.piercing_enchantment.is_some_and(|enchantment| stack.enchantment_level(enchantment) > 0)
    }

    pub fn keeps_owner(&self, stack: &ItemStack) -> bool {
        self.loyalty_enchantment.is_some_and(|enchantment| stack.enchantment_level(enchantment) > 0)
    }

    pub fn blocks(&self, request: &DamageRequest, damager: Option<&str>) -> bool {
        let cause = request.cause_id();
        if cause < u64::BITS as u8 && self.blocked_causes & (1 << cause) != 0 {
            return true;
        }
        self.conditional_causes
            .iter()
            .any(|conditional| conditional.cause == cause && damager.is_some_and(|name| conditional.damagers.iter().any(|allowed| allowed == name)))
    }

    fn breaks_shields(&self, held: &ItemStack, items: &ItemRegistry) -> bool {
        !held.is_empty() && self.breaker_tag.as_deref().is_some_and(|tag| items.has_tag(held.id, tag))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShieldSlot {
    Offhand,
    Mainhand(u8),
}

impl ShieldSlot {
    fn wear_target(self) -> WearTarget {
        match self {
            Self::Offhand => WearTarget::Offhand(0),
            Self::Mainhand(slot) => WearTarget::Main(usize::from(slot)),
        }
    }
}

#[derive(Component, Default, Clone, Debug)]
pub struct Shield {
    active: bool,
    started: Option<(ShieldSlot, i64)>,
    last_started: Option<i64>,
    swinging_until: i64,
    swing_started: i64,
    swing_length: i64,
    cooldowns: HashMap<i16, i64>,
    echoed: ShieldFlags,
}

impl Shield {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn started(&self) -> Option<i64> {
        self.started.map(|(_, tick)| tick)
    }

    pub fn swinging(&self, now: i64) -> bool {
        now < self.swinging_until
    }

    pub fn swing(&mut self, now: i64, ticks: i64) {
        if self.swinging(now) && now - self.swing_started < self.swing_length / 2 {
            return;
        }
        self.swing_started = now;
        self.swing_length = ticks;
        self.swinging_until = now + ticks;
    }

    pub fn on_cooldown(&self, item: i16, now: i64) -> bool {
        self.cooldowns.get(&item).is_some_and(|until| now < *until)
    }

    pub fn start_cooldown(&mut self, item: i16, ticks: u32, now: i64) {
        self.cooldowns.insert(item, now + i64::from(ticks));
    }

    pub fn echoed(&self) -> ShieldFlags {
        self.echoed
    }

    pub fn set_echoed(&mut self, flags: ShieldFlags) {
        self.echoed = flags;
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerSwungMessage {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ShieldBlockedMessage {
    pub blocker: Entity,
    pub source: DamageSource,
    pub damage: f32,
    pub piercing: bool,
}

#[derive(Message, Clone, Debug)]
pub struct ItemCooldownStartedMessage {
    pub entity: Entity,
    pub category: String,
    pub ticks: u32,
}

pub fn active_slot(inventory: &PlayerInventory, rules: &ShieldRules) -> Option<(ShieldSlot, i16)> {
    let carries = |stack: &ItemStack| !stack.is_empty() && rules.items.contains_key(&stack.id);
    if let Some(offhand) = inventory.offhand().get(0).filter(|stack| carries(stack)) {
        return Some((ShieldSlot::Offhand, offhand.id));
    }
    let held = inventory.held_item();
    carries(held).then(|| (ShieldSlot::Mainhand(inventory.held_slot()), held.id))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ShieldInput {
    pub sneaking: bool,
    pub swimming: bool,
    pub using_item: bool,
    pub riding: bool,
    pub dead: bool,
}

pub fn step_shield(shield: &mut Shield, mut flags: ShieldFlags, slot: Option<(ShieldSlot, i16)>, input: ShieldInput, rules: &ShieldRules, now: i64) -> ShieldFlags {
    flags.blocked = false;
    flags.damaged = false;
    shield.cooldowns.retain(|_, until| now < *until);
    let selected = slot.map(|(slot, _)| slot);

    let mut cooling = false;
    if let Some((_, item)) = slot {
        let stamp = shield.started.filter(|(started, _)| Some(*started) == selected).map(|(_, tick)| tick);
        flags.transition = stamp != shield.last_started;
        shield.last_started = stamp;
        cooling = shield.on_cooldown(item, now);
    }

    let busy = input.using_item || shield.swinging(now);
    let want = !cooling && !input.dead && !busy && !input.swimming && (input.sneaking || input.riding);
    if !flags.blocking && want {
        flags.transition = true;
    }
    flags.blocking = want;

    if shield.started.is_some_and(|(started, _)| Some(started) != selected) {
        shield.started = None;
    }
    match (shield.started, selected) {
        (None, Some(slot)) if want => shield.started = Some((slot, now)),
        (Some(_), _) if !want => shield.started = None,
        _ => {}
    }
    shield.active = want && shield.started.is_some_and(|(_, started)| now - started > rules.activation_delay);
    flags
}

pub fn faces(view: Vec3, blocker: Vec3, source: Vec3) -> bool {
    (source.x - blocker.x) * view.x + (source.z - blocker.z) * view.z > 0.0
}

pub fn swing_duration(base: i64, effects: Option<&Effects>) -> i64 {
    let level = |kind| effects.map_or(0, |effects| i64::from(effects.level(kind)));
    let quickening = level(EffectKind::Haste).max(level(EffectKind::ConduitPower));
    if quickening > 0 {
        return (base - quickening).max(0);
    }
    match level(EffectKind::MiningFatigue) {
        0 => base,
        fatigue => base + 2 * fatigue,
    }
}

pub fn track_swings(
    mut reader: MessageReader<PlayerSwungMessage>,
    state: Res<ServerState>,
    rules: Res<ShieldRules>,
    items: Res<ItemRegistry>,
    mut players: Query<(&mut Shield, &PlayerInventory, Option<&Effects>)>,
) {
    for swung in reader.read() {
        let Ok((mut shield, inventory, effects)) = players.get_mut(swung.entity) else { continue };
        let held = inventory.held_item();
        let base = if held.is_empty() { None } else { items.swing_ticks(held.id) }.unwrap_or(rules.default_swing_ticks);
        shield.swing(state.tick(), swing_duration(base, effects));
    }
}

type Shielded = (&'static PlayerInventory, &'static mut PlayerFlags, &'static mut Shield, Has<Riding>, Has<Dead>);

pub fn update_shield(state: Res<ServerState>, rules: Res<ShieldRules>, mut players: Query<Shielded, With<Player>>) {
    let now = state.tick();
    for (inventory, mut flags, mut shield, riding, dead) in &mut players {
        let input = ShieldInput {
            sneaking: flags.sneaking,
            swimming: flags.swimming,
            using_item: flags.using_item,
            riding,
            dead,
        };
        let next = step_shield(&mut shield, flags.shield, active_slot(inventory, &rules), input, &rules, now);
        if flags.shield != next {
            flags.shield = next;
        }
    }
}

type Blocker = (
    &'static Transform,
    &'static DimensionId,
    &'static PlayerInventory,
    &'static Gamemode,
    &'static mut PlayerFlags,
    &'static Shield,
);

pub fn resolve_shield_blocks(
    rules: Res<ShieldRules>,
    mut requests: MessageReader<DamageRequest>,
    mut vetoes: MessageWriter<CancelDamage>,
    mut blocked: MessageWriter<ShieldBlockedMessage>,
    mut wear: MessageWriter<ItemWearMessage>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    positions: Query<&Transform>,
    identifiers: Query<&ActorIdentifier>,
    mut blockers: Query<Blocker, Without<Dead>>,
) {
    for request in requests.read() {
        let damager = request
            .damager
            .or(request.source.attacker())
            .and_then(|entity| identifiers.get(entity).ok())
            .map(|identifier| identifier.0);
        if !rules.blocks(request, damager) {
            continue;
        }
        let Ok((transform, dimension, inventory, gamemode, mut flags, shield)) = blockers.get_mut(request.entity) else {
            continue;
        };
        if !shield.active() {
            continue;
        }
        let origin = request.origin().and_then(|origin| positions.get(origin).ok()).map(|transform| transform.position);
        if origin.is_some_and(|origin| !faces(crate::actor::projectile::look_direction(transform.rotation), transform.position, origin)) {
            continue;
        }
        let Some((slot, _)) = active_slot(inventory, &rules) else { continue };

        sounds.write(LevelSoundMessage {
            dimension_id: dimension.0,
            name: rules.block_sound,
            position: transform.position,
            data: NO_SOUND_DATA,
        });
        let mut next = flags.shield;
        next.blocked = true;
        if !gamemode.invulnerable() {
            wear.write(ItemWearMessage {
                entity: request.entity,
                target: slot.wear_target(),
                amount: request.amount as i32 + 1,
            });
            next.damaged = true;
        }
        if flags.shield != next {
            flags.shield = next;
        }
        blocked.write(ShieldBlockedMessage {
            blocker: request.entity,
            source: request.source,
            damage: request.amount,
            piercing: request.piercing,
        });
        if !request.piercing {
            vetoes.write(CancelDamage { id: request.id });
        }
    }
}

type AttackerBody = (&'static Transform, Option<&'static mut AuthoritativeMovement>, &'static PlayerInventory);

#[allow(clippy::too_many_arguments)]
pub fn punish_attackers(
    rules: Res<ShieldRules>,
    items: Res<ItemRegistry>,
    state: Res<ServerState>,
    mut blocked: MessageReader<ShieldBlockedMessage>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut cooldowns: MessageWriter<ItemCooldownStartedMessage>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    mut blockers: Query<(&Transform, &DimensionId, &PlayerInventory, &mut Shield), With<Player>>,
    mut players: Query<AttackerBody, (With<Player>, Without<Dead>)>,
    mut mobs: Query<(&mut Transform, Option<&MobMovement>), (Without<Player>, Without<Dead>)>,
) {
    let now = state.tick();
    for message in blocked.read() {
        if !message.source.is_melee() {
            continue;
        }
        let Some(attacker) = message.source.attacker() else { continue };
        let Ok((blocker_transform, dimension, inventory, mut shield)) = blockers.get_mut(message.blocker) else {
            continue;
        };
        let (blocker_position, dimension) = (blocker_transform.position, dimension.0);

        let mut disables = false;
        if let Ok((transform, movement, attacker_inventory)) = players.get_mut(attacker) {
            let toward_blocker = Vec2::new(blocker_position.x - transform.position.x, blocker_position.z - transform.position.z);
            let current = movement.as_ref().map_or(Vec3::ZERO, |movement| movement.state.velocity);
            let motion = knockback(current, toward_blocker, 0.0, rules.attacker_knockback);
            if let Some(mut movement) = movement {
                movement.set_knockback(motion);
            }
            impulses.write(PlayerImpulseMessage { entity: attacker, velocity: motion });
            disables = rules.breaks_shields(attacker_inventory.held_item(), &items);
        } else if let Ok((mut transform, mob)) = mobs.get_mut(attacker) {
            let toward_blocker = Vec2::new(blocker_position.x - transform.position.x, blocker_position.z - transform.position.z);
            let resistance = mob.map_or(0.0, |mob| mob.knockback_resistance);
            transform.velocity = knockback(transform.velocity, toward_blocker, resistance, rules.attacker_knockback);
        }

        if !disables {
            continue;
        }
        let Some((_, item)) = active_slot(inventory, &rules) else { continue };
        let Some(blocking) = rules.items.get(&item) else { continue };
        shield.start_cooldown(item, blocking.cooldown_ticks, now);
        sounds.write(LevelSoundMessage {
            dimension_id: dimension,
            name: rules.break_sound,
            position: blocker_position,
            data: NO_SOUND_DATA,
        });
        cooldowns.write(ItemCooldownStartedMessage {
            entity: message.blocker,
            category: blocking.cooldown_category.clone(),
            ticks: blocking.cooldown_ticks,
        });
    }
}

pub fn knock_blockers(
    mut blocked: MessageReader<ShieldBlockedMessage>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    reactions: Query<&BlockedKnockback>,
    mut rng: ResMut<AiRng>,
    mut events: MessageWriter<BlockedReactionMessage>,
    positions: Query<&Transform, Without<Player>>,
    mut blockers: Query<(&Transform, Option<&mut AuthoritativeMovement>), With<Player>>,
) {
    for message in blocked.read() {
        if !message.source.is_melee() {
            continue;
        }
        let Some(attacker) = message.source.attacker() else { continue };
        let Ok(reaction) = reactions.get(attacker) else { continue };
        let (strength, event) = reaction.choose(&mut rng);
        if let Some(event) = event {
            events.write(BlockedReactionMessage {
                entity: attacker,
                event: event.to_string(),
            });
        }
        let Ok(origin) = positions.get(attacker).map(|transform| transform.position) else { continue };
        let Ok((transform, movement)) = blockers.get_mut(message.blocker) else { continue };
        let toward_attacker = Vec2::new(origin.x - transform.position.x, origin.z - transform.position.z);
        let current = movement.as_ref().map_or(Vec3::ZERO, |movement| movement.state.velocity);
        let motion = knockback(current, toward_attacker, 0.0, BlockedKnockback::parameters(strength));
        if let Some(mut movement) = movement {
            movement.set_knockback(motion);
        }
        impulses.write(PlayerImpulseMessage {
            entity: message.blocker,
            velocity: motion,
        });
    }
}

pub struct ShieldPlugin;

impl Plugin for ShieldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShieldRules>()
            .add_message::<PlayerSwungMessage>()
            .add_message::<ShieldBlockedMessage>()
            .add_message::<ItemCooldownStartedMessage>()
            .add_message::<LevelSoundMessage>()
            .add_message::<ItemWearMessage>()
            .add_message::<PlayerImpulseMessage>()
            .add_message::<BlockedReactionMessage>()
            .init_resource::<AiRng>()
            .add_systems(
                Tick,
                (track_swings, update_shield).chain().in_set(ActorSet::Simulate).before(tick_projectiles).before(DamageSet::Resolve),
            )
            .add_systems(
                Tick,
                (resolve_shield_blocks, punish_attackers, knock_blockers)
                    .chain()
                    .in_set(DamageSet::Resolve)
                    .before(crate::vanilla::actor::broadcast_player_flags),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::health::DamageId;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;

    const SHIELD_ID: i16 = 7;
    const AXE_ID: i16 = 9;

    fn rules() -> ShieldRules {
        ShieldRules {
            items: HashMap::from([(
                SHIELD_ID,
                BlockingItem {
                    cooldown_ticks: 100,
                    cooldown_category: "shield".to_string(),
                },
            )]),
            breaker_tag: Some("test:breaks_shields".to_string()),
            activation_delay: 4,
            default_swing_ticks: 6,
            blocked_causes: 0x84_0c0c,
            conditional_causes: vec![ConditionalCause {
                cause: 1,
                damagers: vec!["test:puffer".to_string()],
            }],
            block_sound: "block",
            break_sound: "break",
            attacker_knockback: KnockbackParameters {
                power: 0.6,
                height: 0.6,
                height_cap: 0.4,
                retention: 0.5,
            },
            piercing_enchantment: Some(34),
            loyalty_enchantment: Some(31),
        }
    }

    fn shield_stack() -> ItemStack {
        ItemStack {
            id: SHIELD_ID,
            count: 1,
            ..ItemStack::default()
        }
    }

    fn sneaking() -> ShieldInput {
        ShieldInput {
            sneaking: true,
            ..ShieldInput::default()
        }
    }

    fn offhand_slot() -> Option<(ShieldSlot, i16)> {
        Some((ShieldSlot::Offhand, SHIELD_ID))
    }

    fn world() -> World {
        let mut world = World::new();
        world.insert_resource(rules());
        world.insert_resource(ServerState::new());
        world.insert_resource(ItemRegistry::default());
        world.init_resource::<Messages<DamageRequest>>();
        world.init_resource::<Messages<CancelDamage>>();
        world.init_resource::<Messages<ShieldBlockedMessage>>();
        world.init_resource::<Messages<ItemWearMessage>>();
        world.init_resource::<Messages<LevelSoundMessage>>();
        world.init_resource::<Messages<ItemCooldownStartedMessage>>();
        world.init_resource::<Messages<PlayerImpulseMessage>>();
        world.init_resource::<Messages<BlockedReactionMessage>>();
        world.insert_resource(AiRng::new(1));
        world
    }

    fn spawn_blocker(world: &mut World, mainhand: bool, gamemode: Gamemode) -> Entity {
        let mut inventory = PlayerInventory::new();
        if mainhand {
            inventory.main_mut().set(2, shield_stack());
            inventory.set_held_slot(2);
        } else {
            inventory.offhand_mut().set(0, shield_stack());
        }
        world
            .spawn((
                Player,
                Transform::at(Vec3::new(0.0, 64.0, 0.0)),
                DimensionId(0),
                inventory,
                gamemode,
                PlayerFlags::default(),
                Shield { active: true, ..Shield::default() },
            ))
            .id()
    }

    fn spawn_attacker(world: &mut World, position: Vec3, held: ItemStack) -> Entity {
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(0, held);
        world.spawn((Player, Transform::at(position), DimensionId(0), inventory)).id()
    }

    fn request(world: &mut World, blocker: Entity, amount: f32, source: DamageSource, piercing: bool) -> DamageId {
        let id = DamageId(1);
        world.write_message(DamageRequest::new(id, blocker, amount, source).piercing(piercing));
        id
    }

    fn drain<M: Message>(world: &mut World) -> Vec<M> {
        world.resource_mut::<Messages<M>>().drain().collect()
    }

    #[test]
    fn blocking_becomes_effective_on_the_fifth_tick_after_it_starts() {
        let rules = rules();
        let mut shield = Shield::default();
        let mut flags = ShieldFlags::default();
        let mut effective = Vec::new();
        for now in 100..108 {
            flags = step_shield(&mut shield, flags, offhand_slot(), sneaking(), &rules, now);
            effective.push((flags.blocking, shield.active()));
        }
        assert_eq!(shield.started(), Some(100));
        assert_eq!(
            effective,
            vec![(true, false), (true, false), (true, false), (true, false), (true, false), (true, true), (true, true), (true, true)]
        );
    }

    #[test]
    fn the_flag_needs_no_shield_but_the_effective_state_does() {
        let rules = rules();
        let mut shield = Shield::default();
        let mut flags = ShieldFlags::default();
        for now in 0..10 {
            flags = step_shield(&mut shield, flags, None, sneaking(), &rules, now);
        }
        assert!(flags.blocking);
        assert!(!shield.active());
    }

    #[test]
    fn blocking_needs_sneaking_or_riding_and_nothing_busy() {
        let rules = rules();
        let blocks = |input: ShieldInput| step_shield(&mut Shield::default(), ShieldFlags::default(), offhand_slot(), input, &rules, 10).blocking;
        assert!(blocks(sneaking()));
        assert!(blocks(ShieldInput {
            riding: true,
            ..ShieldInput::default()
        }));
        assert!(!blocks(ShieldInput::default()));
        assert!(!blocks(ShieldInput { using_item: true, ..sneaking() }));
        assert!(!blocks(ShieldInput { swimming: true, ..sneaking() }));
        assert!(!blocks(ShieldInput { dead: true, ..sneaking() }));

        let mut swinging = Shield::default();
        swinging.swing(10, rules.default_swing_ticks);
        assert!(!step_shield(&mut swinging, ShieldFlags::default(), offhand_slot(), sneaking(), &rules, 12).blocking);
        assert!(step_shield(&mut swinging, ShieldFlags::default(), offhand_slot(), sneaking(), &rules, 16).blocking);
    }

    #[test]
    fn a_cooldown_forces_the_flag_off_and_clears_the_start() {
        let rules = rules();
        let mut shield = Shield::default();
        let mut flags = ShieldFlags::default();
        for now in 0..6 {
            flags = step_shield(&mut shield, flags, offhand_slot(), sneaking(), &rules, now);
        }
        assert!(shield.active());
        shield.start_cooldown(SHIELD_ID, 100, 6);
        flags = step_shield(&mut shield, flags, offhand_slot(), sneaking(), &rules, 7);
        assert!(!flags.blocking && !shield.active() && shield.started().is_none());
        flags = step_shield(&mut shield, flags, offhand_slot(), sneaking(), &rules, 106);
        assert!(flags.blocking);
    }

    #[test]
    fn the_transition_flag_marks_the_rising_edge_and_clears_the_hit_flags() {
        let rules = rules();
        let mut shield = Shield::default();
        let mut flags = ShieldFlags {
            blocked: true,
            damaged: true,
            ..ShieldFlags::default()
        };
        flags = step_shield(&mut shield, flags, offhand_slot(), sneaking(), &rules, 1);
        assert!(flags.transition && flags.blocking && !flags.blocked && !flags.damaged);
        flags = step_shield(&mut shield, flags, offhand_slot(), sneaking(), &rules, 2);
        assert!(flags.transition);
        flags = step_shield(&mut shield, flags, offhand_slot(), sneaking(), &rules, 3);
        assert!(!flags.transition);
    }

    #[test]
    fn only_attacks_from_the_front_half_are_blocked() {
        let view = crate::actor::projectile::look_direction(Vec2::ZERO);
        let blocker = Vec3::new(0.0, 64.0, 0.0);
        assert!(faces(view, blocker, Vec3::new(0.0, 64.0, 3.0)));
        assert!(faces(view, blocker, Vec3::new(5.0, 64.0, 0.5)));
        assert!(!faces(view, blocker, Vec3::new(0.0, 64.0, -3.0)));
        assert!(!faces(view, blocker, Vec3::new(5.0, 64.0, 0.0)));
    }

    #[test]
    fn a_front_melee_hit_is_vetoed_and_wears_the_offhand_shield_by_damage_plus_one() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), ItemStack::air());
        let id = request(&mut world, blocker, 6.9, DamageSource::Player(attacker), false);
        world.run_system_once(resolve_shield_blocks).unwrap();

        let vetoes: Vec<CancelDamage> = drain(&mut world);
        assert_eq!(vetoes.len(), 1);
        assert_eq!(vetoes[0].id, id);
        let wear: Vec<ItemWearMessage> = drain(&mut world);
        assert_eq!(wear.len(), 1);
        assert_eq!((wear[0].amount, wear[0].target), (7, WearTarget::Offhand(0)));
        let sounds: Vec<LevelSoundMessage> = drain(&mut world);
        assert_eq!(sounds.len(), 1);
        assert_eq!(sounds[0].name, "block");
        let flags = world.get::<PlayerFlags>(blocker).unwrap().shield;
        assert!(flags.blocked && flags.damaged);
    }

    #[test]
    fn a_mainhand_shield_wears_its_hotbar_slot() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, true, Gamemode::Survival);
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), ItemStack::air());
        request(&mut world, blocker, 0.0, DamageSource::Mob(attacker), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        let wear: Vec<ItemWearMessage> = drain(&mut world);
        assert_eq!((wear[0].amount, wear[0].target), (1, WearTarget::Main(2)));
    }

    #[test]
    fn creative_blockers_keep_their_shield_intact() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Creative);
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), ItemStack::air());
        request(&mut world, blocker, 6.0, DamageSource::Player(attacker), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert_eq!(drain::<CancelDamage>(&mut world).len(), 1);
        assert!(drain::<ItemWearMessage>(&mut world).is_empty());
        let flags = world.get::<PlayerFlags>(blocker).unwrap().shield;
        assert!(flags.blocked && !flags.damaged);
    }

    #[test]
    fn hits_from_behind_and_unblockable_causes_go_through() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let behind = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, -2.0), ItemStack::air());
        request(&mut world, blocker, 6.0, DamageSource::Player(behind), false);
        request(&mut world, blocker, 6.0, DamageSource::Fall, false);
        request(&mut world, blocker, 6.0, DamageSource::Fire, false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert!(drain::<CancelDamage>(&mut world).is_empty());
        assert!(drain::<ItemWearMessage>(&mut world).is_empty());
    }

    #[test]
    fn sourceless_blockable_damage_is_blocked_without_an_angle_check() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let id = DamageId(1);
        world.write_message(DamageRequest::new(id, blocker, 6.0, DamageSource::Generic).explosion(true));
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert_eq!(drain::<CancelDamage>(&mut world).len(), 1);
    }

    #[test]
    fn an_inactive_shield_blocks_nothing() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        world.get_mut::<Shield>(blocker).unwrap().active = false;
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), ItemStack::air());
        request(&mut world, blocker, 6.0, DamageSource::Player(attacker), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert!(drain::<CancelDamage>(&mut world).is_empty());
    }

    #[test]
    fn piercing_arrows_wear_the_shield_and_still_deal_damage() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let archer = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 8.0), ItemStack::air());
        request(&mut world, blocker, 9.0, DamageSource::Projectile(Some(archer)), true);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert!(drain::<CancelDamage>(&mut world).is_empty());
        let wear: Vec<ItemWearMessage> = drain(&mut world);
        assert_eq!(wear[0].amount, 10);
        assert_eq!(drain::<LevelSoundMessage>(&mut world).len(), 1);
        let blocked: Vec<ShieldBlockedMessage> = drain(&mut world);
        assert!(blocked[0].piercing);

        request(&mut world, blocker, 9.0, DamageSource::Projectile(Some(archer)), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert_eq!(drain::<CancelDamage>(&mut world).len(), 1);
    }

    #[test]
    fn piercing_and_loyalty_come_from_enchantments() {
        let rules = rules();
        let mut stack = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        assert!(!rules.pierces(&stack) && !rules.keeps_owner(&stack));
        stack.edit_data(|data| data.enchant(34, 1));
        stack.edit_data(|data| data.enchant(31, 2));
        assert!(rules.pierces(&stack) && rules.keeps_owner(&stack));
    }

    fn blocked_message(blocker: Entity, attacker: Entity) -> ShieldBlockedMessage {
        ShieldBlockedMessage {
            blocker,
            source: DamageSource::Player(attacker),
            damage: 4.0,
            piercing: false,
        }
    }

    #[test]
    fn a_blocked_player_attacker_is_pushed_away_from_the_blocker() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), ItemStack::air());
        world.write_message(blocked_message(blocker, attacker));
        world.run_system_once(punish_attackers).unwrap();

        let impulses: Vec<PlayerImpulseMessage> = drain(&mut world);
        assert_eq!(impulses.len(), 1);
        assert_eq!(impulses[0].entity, attacker);
        let velocity = impulses[0].velocity;
        assert!((velocity.z - 0.6).abs() < 1e-5 && velocity.x.abs() < 1e-5);
        assert!((velocity.y - 0.4).abs() < 1e-5);
        assert!(drain::<LevelSoundMessage>(&mut world).is_empty());
    }

    #[test]
    fn a_blocked_mob_attacker_keeps_half_its_velocity_before_the_push() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let mob = world
            .spawn(Transform {
                position: Vec3::new(2.0, 64.0, 0.0),
                velocity: Vec3::new(1.0, 0.0, 0.0),
                ..Transform::default()
            })
            .id();
        world.write_message(ShieldBlockedMessage {
            blocker,
            source: DamageSource::Mob(mob),
            damage: 3.0,
            piercing: false,
        });
        world.run_system_once(punish_attackers).unwrap();
        let velocity = world.get::<Transform>(mob).unwrap().velocity;
        assert!((velocity.x - 1.1).abs() < 1e-5);
        assert!((velocity.y - 0.4).abs() < 1e-5);
    }

    #[test]
    fn projectiles_do_not_knock_their_owner_back() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let archer = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 8.0), ItemStack::air());
        world.write_message(ShieldBlockedMessage {
            blocker,
            source: DamageSource::Projectile(Some(archer)),
            damage: 4.0,
            piercing: false,
        });
        world.run_system_once(punish_attackers).unwrap();
        assert!(drain::<PlayerImpulseMessage>(&mut world).is_empty());
    }

    #[test]
    fn a_tagged_weapon_disables_the_shield_for_its_cooldown() {
        let mut world = world();
        let mut items = ItemRegistry::default();
        items.insert_tag("test:breaks_shields", vec![AXE_ID]);
        world.insert_resource(items);
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let axe = ItemStack {
            id: AXE_ID,
            count: 1,
            ..ItemStack::default()
        };
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), axe);
        world.write_message(blocked_message(blocker, attacker));
        world.run_system_once(punish_attackers).unwrap();

        let shield = world.get::<Shield>(blocker).unwrap();
        let now = world.resource::<ServerState>().tick();
        assert!(shield.on_cooldown(SHIELD_ID, now) && shield.on_cooldown(SHIELD_ID, now + 99) && !shield.on_cooldown(SHIELD_ID, now + 100));
        let sounds: Vec<LevelSoundMessage> = drain(&mut world);
        assert_eq!(sounds[0].name, "break");
        let started: Vec<ItemCooldownStartedMessage> = drain(&mut world);
        assert_eq!((started[0].category.as_str(), started[0].ticks), ("shield", 100));
    }

    #[test]
    fn ordinary_weapons_do_not_disable_the_shield() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), ItemStack::air());
        world.write_message(blocked_message(blocker, attacker));
        world.run_system_once(punish_attackers).unwrap();
        assert!(!world.get::<Shield>(blocker).unwrap().on_cooldown(SHIELD_ID, 0));
        assert!(drain::<ItemCooldownStartedMessage>(&mut world).is_empty());
    }

    #[test]
    fn mace_smashes_are_not_blocked_but_thorns_and_fireworks_are() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let attacker = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, 2.0), ItemStack::air());
        request(&mut world, blocker, 6.0, DamageSource::MaceSmash(attacker), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert!(drain::<CancelDamage>(&mut world).is_empty());

        request(&mut world, blocker, 3.0, DamageSource::Thorns(attacker), false);
        request(&mut world, blocker, 3.0, DamageSource::Fireworks(attacker), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert_eq!(drain::<CancelDamage>(&mut world).len(), 2);
    }

    #[test]
    fn contact_damage_is_blocked_only_when_the_damager_is_a_listed_kind() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let puffer = world.spawn((Transform::at(Vec3::new(0.0, 64.0, 2.0)), ActorIdentifier("test:puffer"))).id();
        let cactus = world.spawn((Transform::at(Vec3::new(0.0, 64.0, 2.0)), ActorIdentifier("test:cactus"))).id();
        request(&mut world, blocker, 1.0, DamageSource::Contact(cactus), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert!(drain::<CancelDamage>(&mut world).is_empty());
        request(&mut world, blocker, 1.0, DamageSource::Contact(puffer), false);
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert_eq!(drain::<CancelDamage>(&mut world).len(), 1);
    }

    #[test]
    fn an_ownerless_projectile_is_the_angle_origin() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let behind = world.spawn(Transform::at(Vec3::new(0.0, 64.0, -5.0))).id();
        let front = world.spawn(Transform::at(Vec3::new(0.0, 64.0, 5.0))).id();
        world.write_message(DamageRequest::new(DamageId(1), blocker, 4.0, DamageSource::Projectile(None)).damaged_by(behind));
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert!(drain::<CancelDamage>(&mut world).is_empty());
        world.write_message(DamageRequest::new(DamageId(2), blocker, 4.0, DamageSource::Projectile(None)).damaged_by(front));
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert_eq!(drain::<CancelDamage>(&mut world).len(), 1);
    }

    #[test]
    fn an_owned_projectile_uses_the_shooter_as_the_origin() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let shooter_behind = spawn_attacker(&mut world, Vec3::new(0.0, 64.0, -9.0), ItemStack::air());
        let arrow_in_front = world.spawn(Transform::at(Vec3::new(0.0, 64.0, 3.0))).id();
        world.write_message(DamageRequest::new(DamageId(1), blocker, 4.0, DamageSource::Projectile(Some(shooter_behind))).damaged_by(arrow_in_front));
        world.run_system_once(resolve_shield_blocks).unwrap();
        assert!(drain::<CancelDamage>(&mut world).is_empty());
    }

    #[test]
    fn explosions_use_the_exploding_entity_as_the_origin() {
        let request = DamageRequest::new(DamageId(1), Entity::PLACEHOLDER, 4.0, DamageSource::Generic).explosion(true);
        assert_eq!(request.origin(), None);
        let tnt = Entity::from_raw_u32(7).unwrap();
        assert_eq!(request.damaged_by(tnt).origin(), Some(tnt));
    }

    #[test]
    fn thorns_and_fireworks_use_their_own_entity_as_the_origin() {
        let wearer = Entity::from_raw_u32(3).unwrap();
        let rocket = Entity::from_raw_u32(4).unwrap();
        assert_eq!(DamageRequest::new(DamageId(1), Entity::PLACEHOLDER, 1.0, DamageSource::Thorns(wearer)).origin(), Some(wearer));
        assert_eq!(DamageRequest::new(DamageId(1), Entity::PLACEHOLDER, 1.0, DamageSource::Fireworks(rocket)).origin(), Some(rocket));
    }

    #[test]
    fn swing_durations_follow_haste_conduit_power_and_mining_fatigue() {
        let mut effects = Effects::default();
        assert_eq!(swing_duration(6, None), 6);
        assert_eq!(swing_duration(6, Some(&effects)), 6);
        effects.set(EffectKind::Haste, crate::player::effect::ActiveEffect::new(1, 100));
        assert_eq!(swing_duration(6, Some(&effects)), 4);
        effects.set(EffectKind::ConduitPower, crate::player::effect::ActiveEffect::new(2, 100));
        assert_eq!(swing_duration(6, Some(&effects)), 3);
        let mut tired = Effects::default();
        tired.set(EffectKind::MiningFatigue, crate::player::effect::ActiveEffect::new(1, 100));
        assert_eq!(swing_duration(6, Some(&tired)), 10);
    }

    #[test]
    fn a_new_swing_in_the_first_half_is_ignored_and_a_later_one_restarts() {
        let mut shield = Shield::default();
        shield.swing(10, 6);
        shield.swing(12, 6);
        assert!(shield.swinging(15) && !shield.swinging(16));
        shield.swing(13, 6);
        assert!(shield.swinging(18) && !shield.swinging(19));
    }

    #[test]
    fn swings_without_item_data_use_the_default_duration() {
        let mut world = world();
        world.init_resource::<Messages<PlayerSwungMessage>>();
        let blocker = spawn_blocker(&mut world, true, Gamemode::Survival);
        let now = world.resource::<ServerState>().tick();
        world.write_message(PlayerSwungMessage { entity: blocker });
        world.run_system_once(track_swings).unwrap();
        let shield = world.get::<Shield>(blocker).unwrap();
        assert!(shield.swinging(now + 5) && !shield.swinging(now + 6));
    }

    #[test]
    fn a_blocked_attacker_with_the_hook_pushes_the_blocker_back() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let beast = world.spawn((Transform::at(Vec3::new(0.0, 64.0, 2.0)), BlockedKnockback { strength: 1.5, choices: Vec::new() })).id();
        world.write_message(ShieldBlockedMessage {
            blocker,
            source: DamageSource::Mob(beast),
            damage: 4.0,
            piercing: false,
        });
        world.run_system_once(knock_blockers).unwrap();
        let impulses: Vec<PlayerImpulseMessage> = drain(&mut world);
        assert_eq!(impulses.len(), 1);
        assert_eq!(impulses[0].entity, blocker);
        assert!((impulses[0].velocity.z + 0.6).abs() < 1e-5);
        assert!((impulses[0].velocity.y - 0.4).abs() < 1e-5);
    }

    #[test]
    fn attackers_without_the_hook_leave_the_blocker_alone() {
        let mut world = world();
        let blocker = spawn_blocker(&mut world, false, Gamemode::Survival);
        let mob = world.spawn(Transform::at(Vec3::new(0.0, 64.0, 2.0))).id();
        world.write_message(ShieldBlockedMessage {
            blocker,
            source: DamageSource::Mob(mob),
            damage: 4.0,
            piercing: false,
        });
        world.run_system_once(knock_blockers).unwrap();
        assert!(drain::<PlayerImpulseMessage>(&mut world).is_empty());
    }
}
