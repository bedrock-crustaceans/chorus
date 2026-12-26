pub mod vanilla;

use crate::actor::ai::AiRng;
use crate::actor::fire::SetOnFireRequest;
use crate::actor::kind::ActorRegistry;
use crate::actor::locomotion::ArmorKnockbackResistance;
use crate::actor::projectile::Projectiles;
use crate::actor::query::{Actor, ActorView};
use crate::actor::riding::Riding;
use crate::actor::storage::ActorIdentifier;
use crate::inventory::PlayerInventory;
use crate::item::component::ItemComponent;
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::{Dimensions, LevelStates};
use crate::math::Aabb;
use crate::movement::ActorSize;
use crate::player::Player;
use crate::player::effect::{ActiveEffect, EffectKind, Effects};
use crate::player::fall::FallTracker;
use crate::player::fall::on_climbable;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealt, DamageIds, DamageRequest, DamageSource, DamageStage, Dead, Health};
use crate::player::hunger::Hunger;
use crate::player::interaction::{AttackRejectReason, AttackRejected, PlayerAttacked};
use crate::player::movement::locomotion::Locomotion;
use crate::player::wear::{ItemWearRequest, WearTarget, attack_wear, held_wear};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use bevy_app::{App, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Changed, Component, Entity, Has, Local, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::{Vec2, Vec3};
use tracing::debug;

pub use chorus_game::player::combat::*;

pub const FIST_DAMAGE: f32 = 1.0;
pub const CRITICAL_MULTIPLIER: f32 = 1.5;
pub const ATTACK_COOLDOWN_TICKS: i64 = 10;
pub const CREATIVE_REACH: f32 = 6.0;
pub const SURVIVAL_REACH: f32 = 3.0;
pub const REACH_TOLERANCE: f32 = 1.0;
pub const KNOCKBACK: KnockbackParameters = KnockbackParameters {
    power: 0.4,
    height: 0.4,
    height_cap: 0.4,
    retention: 0.5,
};
const KNOCKBACK_LIFT_SCALE: f32 = 1.2;
const KNOCKBACK_MIN_DIRECTION: f32 = 1e-4;
const KNOCKBACK_MAX_HORIZONTAL: f32 = 128.0;
const EXTRA_KNOCKBACK_POWER: f32 = 0.4;
const EXTRA_KNOCKBACK_HEIGHT: f32 = 0.1;
const SPRINT_EXTRA_KNOCKBACK: f32 = 1.0;
const PUNCH_POWER: f32 = 0.4;
const PUNCH_HEIGHT: f32 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnockbackParameters {
    pub power: f32,
    pub height: f32,
    pub height_cap: f32,
    pub retention: f32,
}

impl KnockbackParameters {
    pub fn extra(power: f32) -> Self {
        Self {
            power: EXTRA_KNOCKBACK_POWER * power,
            height: EXTRA_KNOCKBACK_HEIGHT * power,
            ..KNOCKBACK
        }
    }

    pub fn punch(force: f32) -> Self {
        Self {
            power: PUNCH_POWER * force,
            height: PUNCH_HEIGHT * force,
            ..KNOCKBACK
        }
    }
}

const SHARPNESS_PER_LEVEL: f32 = 1.25;

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct AttackCooldown(Option<i64>);

impl AttackCooldown {
    pub fn ready(&self, tick: i64) -> bool {
        self.0.is_none_or(|last| tick - last >= ATTACK_COOLDOWN_TICKS)
    }

    pub fn elapsed(&self, tick: i64) -> Option<i64> {
        self.0.map(|last| tick - last)
    }

    pub fn start(&mut self, tick: i64) {
        self.0 = Some(tick);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeleeDamageComponent {
    pub damage: f32,
}

impl ItemComponent for MeleeDamageComponent {}

pub struct MeleeAttack<'a> {
    pub attacker: Entity,
    pub held: &'a ItemStack,
    pub items: &'a ItemRegistry,
    pub fall_distance: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeleeBonus {
    pub damage: f32,
    pub source: Option<DamageSource>,
}

pub type MeleeModifier = fn(&MeleeAttack) -> Option<MeleeBonus>;

#[derive(Resource, Default)]
pub struct MeleeModifiers(Vec<MeleeModifier>);

impl MeleeModifiers {
    pub fn add(&mut self, modifier: MeleeModifier) {
        self.0.push(modifier);
    }

    pub fn apply(&self, attack: &MeleeAttack) -> MeleeBonus {
        self.0.iter().filter_map(|modifier| modifier(attack)).fold(MeleeBonus::default(), |total, bonus| MeleeBonus {
            damage: total.damage + bonus.damage,
            source: bonus.source.or(total.source),
        })
    }
}

pub fn attack_damage(items: &ItemRegistry, held: &ItemStack) -> f32 {
    items.stack_component::<MeleeDamageComponent>(held).map_or(FIST_DAMAGE, |melee| melee.damage)
}

pub fn sharpness_bonus(level: u16) -> f32 {
    f32::from(level) * SHARPNESS_PER_LEVEL
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CriticalContext {
    pub fall_distance: f32,
    pub on_ground: bool,
    pub on_climbable: bool,
    pub in_water: bool,
    pub blind: bool,
    pub riding: bool,
    pub target_is_mob: bool,
}

impl CriticalContext {
    pub fn allows(&self) -> bool {
        self.fall_distance > 0.0 && !self.on_ground && !self.on_climbable && !self.in_water && !self.blind && !self.riding && self.target_is_mob
    }
}

pub fn critical_damage(damage: f32, critical: bool) -> f32 {
    if critical { damage * CRITICAL_MULTIPLIER } else { damage }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Affliction {
    pub enchantment: u16,
    pub family: String,
    pub effect: EffectKind,
    pub amplifier: u8,
    pub base_ticks: i32,
    pub random_per_level: i32,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct MeleeEnchantments {
    pub fall_damage: Vec<(u16, f32)>,
    pub armor_breach: Vec<(u16, f32)>,
    pub ignite: Vec<(u16, u32)>,
    pub afflictions: Vec<Affliction>,
}

fn weighted_levels(table: &[(u16, f32)], stack: &ItemStack) -> f32 {
    if stack.is_empty() {
        return 0.0;
    }
    table.iter().map(|&(enchantment, weight)| f32::from(stack.enchantment_level(enchantment)) * weight).sum()
}

impl MeleeEnchantments {
    pub fn fall_damage_bonus(&self, stack: &ItemStack, fall: f32) -> f32 {
        (weighted_levels(&self.fall_damage, stack) * fall).floor()
    }

    pub fn armor_breach(&self, stack: &ItemStack) -> f32 {
        weighted_levels(&self.armor_breach, stack)
    }

    pub fn ignite_ticks(&self, stack: &ItemStack) -> u32 {
        if stack.is_empty() {
            return 0;
        }
        self.ignite.iter().map(|&(enchantment, ticks)| u32::from(stack.enchantment_level(enchantment)) * ticks).sum()
    }

    pub fn afflictions_for<'a>(&'a self, stack: &'a ItemStack) -> impl Iterator<Item = (&'a Affliction, u16)> + 'a {
        self.afflictions
            .iter()
            .map(move |affliction| (affliction, if stack.is_empty() { 0 } else { stack.enchantment_level(affliction.enchantment) }))
            .filter(|(_, level)| *level > 0)
    }
}

#[derive(Message, Clone, Debug)]
pub struct AfflictionRequest {
    pub target: Entity,
    pub effect: EffectKind,
    pub amplifier: u8,
    pub base_ticks: i32,
    pub random_bound: i32,
}

pub fn affliction_ticks(base: i32, bound: i32, roll: u64) -> i32 {
    if bound <= 0 { base } else { base + (roll % bound as u64) as i32 }
}

const AFFLICTION_SEED: u64 = 0x6a09e667f3bcc908;

pub fn apply_afflictions(mut reader: MessageReader<AfflictionRequest>, mut rng: Local<Option<AiRng>>, mut targets: Query<&mut Effects, Without<Dead>>) {
    for message in reader.read() {
        let Ok(mut effects) = targets.get_mut(message.target) else { continue };
        let rng = rng.get_or_insert_with(|| AiRng::new(AFFLICTION_SEED));
        let ticks = affliction_ticks(message.base_ticks, message.random_bound, rng.next_u64());
        effects.apply(message.effect, ActiveEffect::new(message.amplifier, ticks));
    }
}

pub fn distance_to_box(point: Vec3, min: Vec3, max: Vec3) -> f32 {
    point.clamp(min, max).distance(point)
}

pub fn attack_gated(spin_attack: bool, cooldown_ready: bool, distance: f32, reach: f32) -> bool {
    !spin_attack && (!cooldown_ready || distance > reach)
}

pub fn reach_limit(gamemode: Gamemode) -> f32 {
    match gamemode {
        Gamemode::Creative => CREATIVE_REACH,
        _ => SURVIVAL_REACH + REACH_TOLERANCE,
    }
}

pub fn knockback(velocity: Vec3, toward_attacker: Vec2, resistance: f32, parameters: KnockbackParameters) -> Vec3 {
    if resistance >= 1.0 {
        return velocity;
    }
    let scale = (1.0 - resistance).max(0.0);
    let away = -toward_attacker;
    let direction = if away.length() < KNOCKBACK_MIN_DIRECTION { Vec2::ZERO } else { away.normalize() };
    let retention = parameters.retention.clamp(0.0, 1.0);
    let power = parameters.power * scale;
    Vec3::new(
        (velocity.x * retention + direction.x * power).clamp(-KNOCKBACK_MAX_HORIZONTAL, KNOCKBACK_MAX_HORIZONTAL),
        (velocity.y * retention + parameters.height * scale * KNOCKBACK_LIFT_SCALE).min(parameters.height_cap),
        (velocity.z * retention + direction.y * power).clamp(-KNOCKBACK_MAX_HORIZONTAL, KNOCKBACK_MAX_HORIZONTAL),
    )
}

pub fn hit_knockback(velocity: Vec3, attacker: Vec3, victim: Vec3, resistance: f32, extra_power: f32) -> Vec3 {
    let toward_attacker = Vec2::new(attacker.x - victim.x, attacker.z - victim.z);
    let velocity = knockback(velocity, toward_attacker, resistance, KNOCKBACK);
    if extra_power > 0.0 {
        knockback(velocity, toward_attacker, resistance, KnockbackParameters::extra(extra_power))
    } else {
        velocity
    }
}

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlayerAttacked>().add_message::<AttackRejected>();
        app.register_required_components::<Player, AttackCooldown>();
        app.register_required_components::<Player, ArmorKnockbackResistance>();
        app.insert_resource(crate::player::health::sync::magic_enchantments())
            .insert_resource(vanilla::vanilla_melee_enchantments())
            .init_resource::<MeleeModifiers>()
            .add_message::<Attacked>()
            .add_message::<AfflictionRequest>()
            .add_systems(crate::schedule::Actors, apply_afflictions.in_set(DamageStage::Resolve))
            .add_systems(crate::schedule::Actors, crate::player::health::sync::send_attack_effects.in_set(DamageStage::Resolve))
            .add_systems(
                crate::schedule::Actors,
                update_armor_knockback_resistance.in_set(crate::schedule::ActorStage::Tick).before(DamageStage::Request),
            )
            .add_systems(crate::schedule::Actors, resolve_attacks.in_set(DamageStage::Request))
            .add_systems(crate::schedule::Actors, apply_knockback.in_set(DamageStage::Done))
            .add_systems(bevy_app::Startup, vanilla::attach_melee_damage_components);
    }
}

type Attacker = (
    ActorView,
    &'static DimensionId,
    &'static Gamemode,
    &'static PlayerInventory,
    &'static FallTracker,
    &'static mut AttackCooldown,
    &'static Effects,
    &'static Locomotion,
    Has<Riding>,
);
type Target = (ActorView, &'static DimensionId);

pub fn armor_knockback_resistance(inventory: &PlayerInventory, items: &ItemRegistry) -> f32 {
    inventory
        .armor()
        .slots()
        .iter()
        .enumerate()
        .filter(|(slot, stack)| armor_slot(items, stack) == Some(*slot))
        .filter_map(|(_, stack)| items.armor(stack.id))
        .map(|armor| armor.knockback_resistance)
        .sum()
}

pub fn update_armor_knockback_resistance(mut players: Query<(&PlayerInventory, &mut ArmorKnockbackResistance), Changed<PlayerInventory>>, items: Res<ItemRegistry>) {
    for (inventory, mut resistance) in &mut players {
        resistance.set_if_neq(ArmorKnockbackResistance(armor_knockback_resistance(inventory, &items)));
    }
}

#[derive(SystemParam)]
pub struct ResolveAttacksParams<'w, 's> {
    attacks: MessageReader<'w, 's, PlayerAttacked>,
    rejections: MessageWriter<'w, AttackRejected>,
    state: Res<'w, ServerState>,
    states: LevelStates<'w, 's>,
    items: Res<'w, ItemRegistry>,
    blocks: Res<'w, BlockRegistry>,
    level: Dimensions<'w, 's>,
    magic: Res<'w, MagicCriticalEnchantments>,
    projectiles: Option<Res<'w, Projectiles>>,
    melee: Res<'w, MeleeEnchantments>,
    modifiers: Res<'w, MeleeModifiers>,
    kinds: Res<'w, ActorRegistry>,
    identifiers: Query<'w, 's, &'static ActorIdentifier>,
    afflictions: MessageWriter<'w, AfflictionRequest>,
    ignitions: MessageWriter<'w, SetOnFireRequest>,
    ids: ResMut<'w, DamageIds>,
    requests: MessageWriter<'w, DamageRequest>,
    attacked: MessageWriter<'w, Attacked>,
    wear_writer: MessageWriter<'w, ItemWearRequest>,
    attackers: Query<'w, 's, Attacker, (With<Player>, Without<Dead>)>,
    targets: Query<'w, 's, Target, (With<Health>, Without<Dead>)>,
}

pub fn resolve_attacks(params: ResolveAttacksParams) {
    let ResolveAttacksParams {
        mut attacks,
        mut rejections,
        state,
        states,
        items,
        blocks,
        level,
        magic,
        projectiles,
        melee,
        modifiers,
        kinds,
        identifiers,
        mut afflictions,
        mut ignitions,
        mut ids,
        mut requests,
        mut attacked,
        mut wear_writer,
        mut attackers,
        targets,
    } = params;
    let tick = state.tick();
    for attack in attacks.read() {
        let Ok((attacker, dimension, gamemode, inventory, tracker, mut cooldown, effects, locomotion, riding)) = attackers.get_mut(attack.attacker) else {
            continue;
        };
        let (transform, own_movement) = (attacker.transform, attacker.movement);
        if *gamemode == Gamemode::Spectator {
            debug!("attack ignored: attacker={:?} is a spectator", attack.attacker);
            continue;
        }
        let target = attack.target;
        if target == attack.attacker {
            continue;
        }
        let Ok((victim, target_dimension)) = targets.get(target) else {
            debug!("attack ignored: attacker={:?} target={:?} cannot be damaged (dead or no health)", attack.attacker, target);
            continue;
        };
        let is_player = victim.is_player();
        let pvp = states.state_or_default(*dimension).rules.pvp;
        if target_dimension.0 != dimension.0 || (is_player && !pvp) {
            debug!(
                "attack ignored: attacker={:?} target={:?} dimensions {}/{} pvp={} target_is_player={}",
                attack.attacker, target, dimension.0, target_dimension.0, pvp, is_player
            );
            continue;
        }

        let bounds = attack.aim.map(|aim| aim.target_bounds).or_else(|| victim.aabb()).unwrap_or_else(|| {
            let standing = ActorSize::default();
            Aabb::from_feet(victim.position(), standing.half_width, standing.height)
        });
        let distance = distance_to_box(transform.position, bounds.min, bounds.max);
        if attack_gated(attack.spin_attack, cooldown.ready(tick), distance, reach_limit(*gamemode)) {
            debug!(
                "attack ignored: attacker={:?} target={:?} ticks since last attack {:?} distance {:.2} reach {:.2} ({:?}) tick {} aim {:?}",
                attack.attacker,
                target,
                cooldown.elapsed(tick),
                distance,
                reach_limit(*gamemode),
                gamemode,
                tick,
                attack.aim
            );
            let reason = if distance > reach_limit(*gamemode) {
                AttackRejectReason::OutOfReach
            } else {
                AttackRejectReason::Cooldown
            };
            rejections.write(AttackRejected {
                attacker: attack.attacker,
                target: Some(target),
                reason,
                aim: attack.aim,
            });
            continue;
        }

        if !attack.spin_attack {
            cooldown.start(tick);
        }
        let held_stack = inventory.held_item();
        let fall_distance = own_movement.map_or(tracker.distance(), |movement| movement.state.fall_distance.max(tracker.distance()));
        let bonus = modifiers.apply(&MeleeAttack {
            attacker: attack.attacker,
            held: held_stack,
            items: &items,
            fall_distance,
        });
        let base = (attack_damage(&items, held_stack) + effects.attack_bonus()).max(0.0);
        let sharpness = if inventory.held_item().is_empty() {
            0.0
        } else {
            sharpness_bonus(inventory.held_item().enchantment_level(enchantment::SHARPNESS))
        };
        let context = CriticalContext {
            fall_distance,
            on_ground: own_movement.map_or(locomotion.grounded, |movement| movement.state.on_ground),
            on_climbable: on_climbable(&level, &blocks, *dimension, attacker.feet()),
            in_water: own_movement.is_some_and(|movement| movement.state.was_in_water),
            blind: effects.level(EffectKind::Blindness) > 0,
            riding,
            target_is_mob: true,
        };
        let damage = base + sharpness + bonus.damage + melee.fall_damage_bonus(held_stack, fall_distance);
        let critical = !attack.spin_attack && damage > 0.0 && context.allows();
        let outcome = match (damage > 0.0, critical) {
            (false, _) => AttackOutcome::Miss,
            (true, false) => AttackOutcome::Hit,
            (true, true) => AttackOutcome::Critical,
        };
        let magic_critical = !inventory.held_item().is_empty() && magic.0.iter().any(|&enchantment| inventory.held_item().enchantment_level(enchantment) > 0);
        let sound_position = attacker.centre();
        attacked.write(Attacked {
            attacker: attack.attacker,
            target,
            dimension: *dimension,
            position: sound_position,
            outcome,
            magic_critical,
        });
        let damage = critical_damage(damage, critical);
        if *gamemode == Gamemode::Survival {
            let wear = held_wear(attack.attacker, inventory, &items, attack_wear).or_else(|| {
                let amount = projectiles.as_ref().map_or(0, |projectiles| projectiles.melee_wear(&items, held_stack.id));
                (damage > 0.0 && amount > 0 && !held_stack.is_empty()).then_some(ItemWearRequest {
                    entity: attack.attacker,
                    target: WearTarget::Main(inventory.held_slot() as usize),
                    amount,
                })
            });
            if let Some(message) = wear {
                wear_writer.write(message);
            }
        }
        let ignite_ticks = melee.ignite_ticks(held_stack);
        if ignite_ticks > 0 {
            ignitions.write(SetOnFireRequest { entity: target, ticks: ignite_ticks });
        }
        let target_kind = identifiers.get(target).ok().and_then(|identifier| kinds.get(identifier.0));
        for (affliction, level) in melee.afflictions_for(held_stack) {
            if target_kind.is_some_and(|kind| kind.has_family(&affliction.family)) {
                afflictions.write(AfflictionRequest {
                    target,
                    effect: affliction.effect,
                    amplifier: affliction.amplifier,
                    base_ticks: affliction.base_ticks,
                    random_bound: affliction.random_per_level * i32::from(level),
                });
            }
        }
        let source = bonus.source.unwrap_or(DamageSource::Player(attack.attacker));
        requests.write(
            DamageRequest::new(ids.allocate(), target, damage, source)
                .critical(critical)
                .breaching_armor(melee.armor_breach(held_stack)),
        );
    }
}

pub fn apply_knockback(mut reader: MessageReader<DamageDealt>, sprinters: Query<&Hunger, With<Player>>, dead: Query<(), With<Dead>>, mut bodies: Query<Actor>) {
    for dealt in reader.read() {
        if dead.contains(dealt.entity) {
            continue;
        }
        let Ok(victim) = bodies.get(dealt.entity).map(|body| body.view().position()) else { continue };
        let (origin, extra_power) = match (dealt.push, dealt.source) {
            (Some(push), _) => (victim - push, 0.0),
            (None, DamageSource::Player(attacker) | DamageSource::MaceSmash(attacker)) => {
                let Ok(hunger) = sprinters.get(attacker) else { continue };
                let Ok(position) = bodies.get(attacker).map(|body| body.view().position()) else { continue };
                (position, if hunger.is_sprinting() { SPRINT_EXTRA_KNOCKBACK } else { 0.0 })
            }
            (None, DamageSource::Mob(attacker)) => {
                if dead.contains(attacker) {
                    continue;
                }
                let Ok(position) = bodies.get(attacker).map(|body| body.view().position()) else { continue };
                (position, 0.0)
            }
            _ => continue,
        };

        let Ok(mut victim) = bodies.get_mut(dealt.entity) else { continue };
        let mut motion = hit_knockback(victim.view().velocity(), origin, victim.view().position(), victim.view().resistance(), extra_power);
        if dealt.punch > 0.0 {
            let toward_attacker = Vec2::new(origin.x - victim.view().position().x, origin.z - victim.view().position().z);
            motion = knockback(motion, toward_attacker, victim.view().resistance(), KnockbackParameters::punch(dealt.punch));
        }
        victim.knockback(motion);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharpness_adds_half_a_heart_per_level_plus_half() {
        assert_eq!(sharpness_bonus(0), 0.0);
        assert_eq!(sharpness_bonus(1), 1.25);
        assert_eq!(sharpness_bonus(3), 3.75);
        assert_eq!(sharpness_bonus(5), 6.25);
    }

    #[test]
    fn a_push_direction_knocks_the_victim_along_it() {
        let victim = Vec3::new(5.0, 64.0, 5.0);
        let velocity = hit_knockback(Vec3::ZERO, victim - Vec3::new(1.0, 0.0, 0.0), victim, 0.0, 0.0);
        assert!(velocity.x > 0.0);
        assert_eq!(velocity.z, 0.0);
    }

    #[test]
    fn punch_pushes_further_along_the_arrow_than_a_plain_hit() {
        let toward_attacker = Vec2::new(-1.0, 0.0);
        let plain = knockback(Vec3::ZERO, toward_attacker, 0.0, KNOCKBACK);
        let punched = knockback(Vec3::ZERO, toward_attacker, 0.0, KnockbackParameters::punch(3.2));
        assert!(punched.x > plain.x);
    }

    #[test]
    fn criticals_need_every_condition_and_ignore_sprinting() {
        let airborne = CriticalContext {
            fall_distance: 0.5,
            target_is_mob: true,
            ..CriticalContext::default()
        };
        assert!(airborne.allows());
        assert_eq!(critical_damage(6.0, true), 9.0);
        assert_eq!(critical_damage(6.0, false), 6.0);
        let blocked = [
            CriticalContext { fall_distance: 0.0, ..airborne },
            CriticalContext { on_ground: true, ..airborne },
            CriticalContext { on_climbable: true, ..airborne },
            CriticalContext { in_water: true, ..airborne },
            CriticalContext { blind: true, ..airborne },
            CriticalContext { riding: true, ..airborne },
            CriticalContext { target_is_mob: false, ..airborne },
        ];
        assert!(blocked.iter().all(|context| !context.allows()));
    }

    fn registry() -> ItemRegistry {
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.remove_resource::<ItemRegistry>().expect("item registry inserted")
    }

    fn piece(items: &ItemRegistry, identifier: &str) -> ItemStack {
        ItemStack {
            id: items.get(identifier).unwrap_or(0),
            count: 1,
            ..ItemStack::default()
        }
    }

    #[test]
    fn armor_pieces_add_up_to_vanilla_points() {
        let items = registry();
        let stats = |identifier: &str| armor_stats(&items, &piece(&items, identifier));
        let set = |prefix: &str| {
            ["helmet", "chestplate", "leggings", "boots"]
                .iter()
                .map(|name| stats(&format!("minecraft:{prefix}_{name}")))
                .fold((0, 0.0), |(points, toughness), (p, t)| (points + p, toughness + t))
        };
        assert_eq!(set("leather"), (7, 0.0));
        assert_eq!(set("golden"), (11, 0.0));
        assert_eq!(set("chainmail"), (12, 0.0));
        assert_eq!(set("iron"), (15, 0.0));
        assert_eq!(set("diamond"), (20, 8.0));
        assert_eq!(set("netherite"), (20, 12.0));
        assert_eq!(stats("minecraft:turtle_helmet"), (2, 0.0));
        assert_eq!(stats("minecraft:iron_sword"), (0, 0.0));
        assert_eq!(stats("minecraft:elytra"), (0, 0.0));
    }

    #[test]
    fn worn_netherite_adds_a_tenth_of_knockback_resistance_per_piece() {
        let items = registry();
        let mut inventory = PlayerInventory::new();
        assert_eq!(armor_knockback_resistance(&inventory, &items), 0.0);
        for (slot, name) in ["helmet", "chestplate", "leggings", "boots"].iter().enumerate() {
            inventory.armor_mut().set(slot, piece(&items, &format!("minecraft:netherite_{name}")));
        }
        assert!((armor_knockback_resistance(&inventory, &items) - 0.4).abs() < 1e-6);
        inventory.armor_mut().set(0, piece(&items, "minecraft:diamond_helmet"));
        assert!((armor_knockback_resistance(&inventory, &items) - 0.3).abs() < 1e-6);
        inventory.armor_mut().set(1, piece(&items, "minecraft:netherite_helmet"));
        assert!((armor_knockback_resistance(&inventory, &items) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn armor_reduces_damage_like_vanilla() {
        assert_eq!(reduce_for_armor(10.0, 0.0, 0.0, 0.0), 10.0);
        assert!((reduce_for_armor(10.0, 15.0, 0.0, 0.0) - 6.0).abs() < 1e-5);
        assert!((reduce_for_armor(10.0, 20.0, 8.0, 0.0) - 3.0).abs() < 1e-5);
        assert!((reduce_for_armor(1.0, 20.0, 0.0, 0.0) - 0.22).abs() < 1e-5);
        assert!((reduce_for_armor(100.0, 20.0, 12.0, 0.0) - 84.0).abs() < 1e-3);
    }

    #[test]
    fn protection_enchantments_reduce_by_four_percent_per_point_up_to_twenty() {
        let enchanted = |enchantments: &[(u16, u16)]| {
            let mut stack = ItemStack::default();
            stack.edit_data(|data| enchantments.iter().for_each(|&(id, level)| data.enchant(id, level)));
            stack
        };
        let armor = [enchanted(&[(enchantment::PROTECTION, 4)]), enchanted(&[(enchantment::FEATHER_FALLING, 4)]), ItemStack::default()];

        assert!((reduce_for_enchantments(10.0, &armor, DamageSource::Generic) - 8.4).abs() < 1e-5);
        assert!((reduce_for_enchantments(10.0, &armor, DamageSource::Fall) - 3.6).abs() < 1e-5);
        assert_eq!(reduce_for_enchantments(10.0, &armor, DamageSource::Void), 10.0);
        assert_eq!(reduce_for_enchantments(10.0, &armor, DamageSource::Starvation), 10.0);

        let capped = [
            enchanted(&[(enchantment::PROTECTION, 4), (enchantment::FEATHER_FALLING, 4)]),
            enchanted(&[(enchantment::PROTECTION, 4)]),
        ];
        assert!((reduce_for_enchantments(10.0, &capped, DamageSource::Fall) - 2.0).abs() < 1e-5);
    }

    #[test]
    fn explosions_are_reduced_by_armor_and_blast_protection() {
        let mut blast = ItemStack::default();
        blast.edit_data(|data| data.enchant(enchantment::BLAST_PROTECTION, 4));
        let armor = [blast];
        for source in [DamageSource::Explosion(None), DamageSource::Explosion(Some(Entity::PLACEHOLDER))] {
            assert!(source.reduced_by_armor());
            assert!((reduce_for_enchantments(10.0, &armor, source) - 6.8).abs() < 1e-5);
        }
        assert_eq!(reduce_for_enchantments(10.0, &armor, DamageSource::Generic), 10.0);
        assert!(!DamageSource::Generic.reduced_by_armor());
    }

    #[test]
    fn reach_measures_to_the_nearest_point_of_the_box() {
        let (min, max) = (Vec3::new(-0.3, 0.0, 2.0), Vec3::new(0.3, 1.8, 2.6));
        assert!((distance_to_box(Vec3::new(0.0, 1.62, 0.0), min, max) - 2.0).abs() < 1e-5);
        assert_eq!(distance_to_box(Vec3::new(0.0, 1.0, 2.3), min, max), 0.0);
        assert!(reach_limit(Gamemode::Creative) > reach_limit(Gamemode::Survival));
    }

    #[test]
    fn knockback_halves_the_velocity_and_pushes_away() {
        let velocity = hit_knockback(Vec3::ZERO, Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0), 0.0, 0.0);
        assert!(velocity.x.abs() < 1e-6 && (velocity.z - 0.4).abs() < 1e-6 && (velocity.y - 0.4).abs() < 1e-6);
        let moving = hit_knockback(Vec3::new(0.2, -0.3, 0.0), Vec3::ZERO, Vec3::X, 0.0, 0.0);
        assert!((moving.x - 0.5).abs() < 1e-6 && (moving.y - 0.33).abs() < 1e-6);
    }

    #[test]
    fn a_sprint_hit_adds_a_second_weaker_knockback() {
        let velocity = hit_knockback(Vec3::ZERO, Vec3::ZERO, Vec3::new(-3.0, 0.0, 0.0), 0.0, 1.0);
        assert!((velocity.x + 0.6).abs() < 1e-6, "{velocity}");
        assert!((velocity.y - 0.32).abs() < 1e-6, "{velocity}");
    }

    #[test]
    fn knockback_resistance_scales_and_full_resistance_ignores_it() {
        let half = hit_knockback(Vec3::ZERO, Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0), 0.5, 0.0);
        assert!((half.z - 0.2).abs() < 1e-6 && (half.y - 0.24).abs() < 1e-6);
        let still = Vec3::new(0.1, 0.0, 0.0);
        assert_eq!(hit_knockback(still, Vec3::ZERO, Vec3::Z, 1.0, 0.0), still);
    }

    #[test]
    fn spin_attacks_skip_the_cooldown_and_reach_gates_that_normal_attacks_obey() {
        assert!(attack_gated(false, false, 1.0, 3.0));
        assert!(attack_gated(false, true, 4.0, 3.0));
        assert!(!attack_gated(false, true, 2.0, 3.0));
        assert!(!attack_gated(true, false, 9.0, 3.0));
    }

    #[test]
    fn the_cooldown_spaces_attacks() {
        let mut cooldown = AttackCooldown::default();
        assert!(cooldown.ready(0));
        cooldown.start(5);
        assert!(!cooldown.ready(14));
        assert!(cooldown.ready(15));
    }

    #[test]
    fn armor_pieces_only_count_in_their_own_slot() {
        let items = registry();
        let slot = |identifier: &str| armor_slot(&items, &piece(&items, identifier));
        assert_eq!(slot("minecraft:iron_helmet"), Some(0));
        assert_eq!(slot("minecraft:netherite_chestplate"), Some(1));
        assert_eq!(slot("minecraft:diamond_leggings"), Some(2));
        assert_eq!(slot("minecraft:leather_boots"), Some(3));
        assert_eq!(slot("minecraft:turtle_helmet"), Some(0));
        assert_eq!(slot("minecraft:carved_pumpkin"), Some(0));
        assert_eq!(slot("minecraft:elytra"), Some(1));
        assert_eq!(slot("minecraft:stone"), None);
    }

    #[test]
    fn breach_subtracts_from_the_armor_fraction_and_never_below_zero() {
        let plain = reduce_for_armor(10.0, 20.0, 0.0, 0.0);
        let breached = reduce_for_armor(10.0, 20.0, 0.0, 0.3);
        assert!((plain - 4.0).abs() < 1e-5);
        assert!((breached - 7.0).abs() < 1e-5);
        assert_eq!(reduce_for_armor(10.0, 20.0, 0.0, 5.0), 10.0);
        assert_eq!(reduce_for_armor(10.0, 0.0, 0.0, 0.6), 10.0);
    }

    #[test]
    fn affliction_ticks_add_a_bounded_roll_to_the_base() {
        assert_eq!(affliction_ticks(20, 0, 99), 20);
        assert_eq!(affliction_ticks(20, 10, 7), 27);
        assert_eq!(affliction_ticks(20, 10, 17), 27);
    }

    #[test]
    fn afflictions_apply_the_slowness_effect_to_players_only_when_present() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<Messages<AfflictionRequest>>();
        let target = world.spawn(Effects::default()).id();
        let bare = world.spawn_empty().id();
        for entity in [target, bare] {
            world.write_message(AfflictionRequest {
                target: entity,
                effect: EffectKind::Slowness,
                amplifier: 0,
                base_ticks: 20,
                random_bound: 10,
            });
        }
        world.run_system_once(apply_afflictions).unwrap();
        let effect = *world.get::<Effects>(target).unwrap().get(EffectKind::Slowness).unwrap();
        assert!((20..30).contains(&effect.remaining) && effect.amplifier == 0);
    }

    #[test]
    fn only_a_listed_family_is_afflicted() {
        let enchantments = MeleeEnchantments {
            afflictions: vec![Affliction {
                enchantment: 11,
                family: "arthropod".to_string(),
                effect: EffectKind::Slowness,
                amplifier: 0,
                base_ticks: 20,
                random_per_level: 10,
            }],
            ..MeleeEnchantments::default()
        };
        let mut stack = ItemStack {
            id: 3,
            count: 1,
            ..ItemStack::default()
        };
        assert_eq!(enchantments.afflictions_for(&stack).count(), 0);
        stack.edit_data(|data| data.enchant(11, 2));
        let (affliction, level) = enchantments.afflictions_for(&stack).next().unwrap();
        assert_eq!((affliction.family.as_str(), level), ("arthropod", 2));
    }
}
