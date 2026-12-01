use crate::Tick;
use crate::actor::physics::Physics;
use crate::entity::components::transform::Transform;
use crate::interaction::Aabb;
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::world_state::WorldState;
use crate::movement::Dimensions;
use crate::player::effect::{EffectKind, Effects};
use crate::player::fall::FallTracker;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealtMessage, DamageIds, DamageRequest, DamageSet, DamageSource, Dead, Health};
use crate::player::hunger::Hunger;
use crate::player::tool::{Tool, ToolKind, ToolTier};
use crate::player::wear::{ItemWearMessage, attack_wear, held_wear};
use crate::player::{Player, PlayerImpulseMessage};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::interaction::{PlayerAttackMessage, body_bounds};
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::AuthoritativeMovement;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Component, Has, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::{Vec2, Vec3};
use tracing::debug;

pub const FIST_DAMAGE: f32 = 1.0;
pub const CRITICAL_MULTIPLIER: f32 = 1.5;
pub const ATTACK_COOLDOWN_TICKS: i64 = 10;
pub const CREATIVE_REACH: f32 = 6.0;
pub const SURVIVAL_REACH: f32 = 3.0;
pub const REACH_TOLERANCE: f32 = 1.0;
pub const KNOCKBACK_STRENGTH: f32 = 0.4;
pub const SPRINT_KNOCKBACK_BONUS: f32 = 0.5;
pub const KNOCKBACK_MAX_LIFT: f32 = 0.4;

const MAX_ARMOR_POINTS: f32 = 20.0;
const MAX_ENCHANT_PROTECTION: i32 = 20;
const REDUCTION_PER_ENCHANT_PROTECTION: f32 = 0.04;
const TRIDENT_BONUS: f32 = 8.0;
const SHARPNESS_PER_LEVEL: f32 = 1.25;

struct ArmorSet {
    prefix: &'static str,
    points: [u32; 4],
    toughness: f32,
}

const ARMOR_PIECES: [&str; 4] = ["helmet", "chestplate", "leggings", "boots"];

const ARMOR_SETS: [ArmorSet; 6] = [
    ArmorSet {
        prefix: "leather_",
        points: [1, 3, 2, 1],
        toughness: 0.0,
    },
    ArmorSet {
        prefix: "golden_",
        points: [2, 5, 3, 1],
        toughness: 0.0,
    },
    ArmorSet {
        prefix: "chainmail_",
        points: [2, 5, 4, 1],
        toughness: 0.0,
    },
    ArmorSet {
        prefix: "iron_",
        points: [2, 6, 5, 2],
        toughness: 0.0,
    },
    ArmorSet {
        prefix: "diamond_",
        points: [3, 8, 6, 3],
        toughness: 2.0,
    },
    ArmorSet {
        prefix: "netherite_",
        points: [3, 8, 6, 3],
        toughness: 3.0,
    },
];

const TURTLE_HELMET_POINTS: u32 = 2;

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct AttackCooldown(Option<i64>);

impl AttackCooldown {
    pub fn ready(&self, tick: i64) -> bool {
        self.0.is_none_or(|last| tick - last >= ATTACK_COOLDOWN_TICKS)
    }

    pub fn start(&mut self, tick: i64) {
        self.0 = Some(tick);
    }
}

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

pub fn attack_damage(identifier: Option<&str>) -> f32 {
    let Some(identifier) = identifier else { return FIST_DAMAGE };
    if identifier == "minecraft:trident" {
        return FIST_DAMAGE + TRIDENT_BONUS;
    }
    let Some(Tool { kind, tier: Some(tier) }) = Tool::from_item(identifier) else {
        return FIST_DAMAGE;
    };
    kind_damage(kind).map_or(FIST_DAMAGE, |bonus| FIST_DAMAGE + bonus + tier_damage(tier))
}

pub fn sharpness_bonus(level: u16) -> f32 {
    f32::from(level) * SHARPNESS_PER_LEVEL
}

pub fn critical_damage(damage: f32, falling: bool) -> f32 {
    if falling { damage * CRITICAL_MULTIPLIER } else { damage }
}

pub fn armor_stats(identifier: &str) -> (u32, f32) {
    let Some(name) = identifier.strip_prefix("minecraft:") else {
        return (0, 0.0);
    };
    if name == "turtle_helmet" {
        return (TURTLE_HELMET_POINTS, 0.0);
    }
    for set in &ARMOR_SETS {
        let Some(piece) = name.strip_prefix(set.prefix) else { continue };
        if let Some(index) = ARMOR_PIECES.iter().position(|candidate| *candidate == piece) {
            return (set.points[index], set.toughness);
        }
    }
    (0, 0.0)
}

pub fn reduce_for_armor(damage: f32, points: f32, toughness: f32) -> f32 {
    let absorbed = (points / 5.0).max(points - damage / (2.0 + toughness / 4.0)).min(MAX_ARMOR_POINTS);
    damage * (1.0 - absorbed / 25.0)
}

pub fn distance_to_box(point: Vec3, min: Vec3, max: Vec3) -> f32 {
    point.clamp(min, max).distance(point)
}

pub fn reach_limit(gamemode: Gamemode) -> f32 {
    match gamemode {
        Gamemode::Creative => CREATIVE_REACH,
        _ => SURVIVAL_REACH + REACH_TOLERANCE,
    }
}

pub fn knockback_velocity(attacker: Vec3, victim: Vec3, current: Vec3, sprinting: bool) -> Vec3 {
    let away = Vec2::new(victim.x - attacker.x, victim.z - attacker.z).try_normalize().unwrap_or(Vec2::Y);
    let strength = KNOCKBACK_STRENGTH + if sprinting { SPRINT_KNOCKBACK_BONUS } else { 0.0 };
    Vec3::new(
        current.x / 2.0 + away.x * strength,
        (current.y / 2.0 + KNOCKBACK_STRENGTH).min(KNOCKBACK_MAX_LIFT),
        current.z / 2.0 + away.y * strength,
    )
}

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Tick, resolve_attacks.in_set(DamageSet::Request))
            .add_systems(Tick, apply_knockback.in_set(DamageSet::Done));
    }
}

type Attacker = (
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static PlayerInventory,
    &'static FallTracker,
    &'static mut AttackCooldown,
    &'static Effects,
);
type Knocked = (&'static Transform, Option<&'static mut AuthoritativeMovement>);
type Target = (&'static Transform, &'static DimensionId, Option<&'static Physics>, Option<&'static AuthoritativeMovement>, Has<Player>);

pub fn armor_slot(identifier: &str) -> Option<usize> {
    let name = identifier.strip_prefix("minecraft:")?;
    if name == "turtle_helmet" {
        return Some(0);
    }
    if name == "elytra" {
        return Some(1);
    }
    ARMOR_SETS
        .iter()
        .filter_map(|set| name.strip_prefix(set.prefix))
        .find_map(|piece| ARMOR_PIECES.iter().position(|candidate| *candidate == piece))
}

pub fn armor_of(inventory: &PlayerInventory, items: &ItemRegistry) -> (f32, f32) {
    inventory
        .armor()
        .slots()
        .iter()
        .enumerate()
        .filter(|(_, stack)| !stack.is_empty())
        .filter_map(|(slot, stack)| items.identifier(stack.id).filter(|identifier| armor_slot(identifier) == Some(slot)))
        .map(armor_stats)
        .fold((0.0, 0.0), |(points, toughness), (piece_points, piece_toughness)| {
            (points + piece_points as f32, toughness + piece_toughness)
        })
}

fn protection_per_level(enchantment: u16, source: DamageSource) -> f32 {
    match (enchantment, source) {
        (enchantment::PROTECTION, _) => 1.0,
        (enchantment::FIRE_PROTECTION, DamageSource::Fire) => 2.0,
        (enchantment::FEATHER_FALLING, DamageSource::Fall) => 3.0,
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

#[derive(SystemParam)]
pub struct ResolveAttacksParams<'w, 's> {
    attacks: MessageReader<'w, 's, PlayerAttackMessage>,
    state: Res<'w, ServerState>,
    world_state: Res<'w, WorldState>,
    items: Res<'w, ItemRegistry>,
    ids: ResMut<'w, DamageIds>,
    requests: MessageWriter<'w, DamageRequest>,
    wear_writer: MessageWriter<'w, ItemWearMessage>,
    attackers: Query<'w, 's, Attacker, (With<Player>, Without<Dead>)>,
    targets: Query<'w, 's, Target, (With<Health>, Without<Dead>)>,
}

pub fn resolve_attacks(params: ResolveAttacksParams) {
    let ResolveAttacksParams {
        mut attacks,
        state,
        world_state,
        items,
        mut ids,
        mut requests,
        mut wear_writer,
        mut attackers,
        targets,
    } = params;
    let tick = state.tick();
    for attack in attacks.read() {
        let Ok((transform, dimension, gamemode, inventory, tracker, mut cooldown, effects)) = attackers.get_mut(attack.attacker) else {
            continue;
        };
        if *gamemode == Gamemode::Spectator {
            debug!("attack ignored: attacker={:?} is a spectator", attack.attacker);
            continue;
        }
        if !cooldown.ready(tick) {
            debug!("attack ignored: attacker={:?} target={:?} still on cooldown (tick {})", attack.attacker, attack.target, tick);
            continue;
        }
        let target = attack.target;
        if target == attack.attacker {
            continue;
        }
        let Ok((target_transform, target_dimension, physics, movement, is_player)) = targets.get(target) else {
            debug!("attack ignored: attacker={:?} target={:?} cannot be damaged (dead or no health)", attack.attacker, target);
            continue;
        };
        if target_dimension.0 != dimension.0 || (is_player && !world_state.rules.pvp) {
            debug!(
                "attack ignored: attacker={:?} target={:?} dimensions {}/{} pvp={} target_is_player={}",
                attack.attacker, target, dimension.0, target_dimension.0, world_state.rules.pvp, is_player
            );
            continue;
        }

        let bounds = body_bounds(target_transform, movement, physics, is_player).unwrap_or_else(|| {
            let standing = Dimensions::default();
            Aabb::from_feet(target_transform.position, standing.half_width, standing.height)
        });
        let distance = distance_to_box(transform.position, bounds.min, bounds.max);
        if distance > reach_limit(*gamemode) {
            debug!(
                "attack ignored: attacker={:?} target={:?} distance {:.2} beyond reach {:.2} ({:?})",
                attack.attacker,
                target,
                distance,
                reach_limit(*gamemode),
                gamemode
            );
            continue;
        }

        cooldown.start(tick);
        let held = items.identifier(inventory.held_item().id).filter(|_| !inventory.held_item().is_empty());
        let base = (attack_damage(held) + effects.attack_bonus()).max(0.0);
        let sharpness = if inventory.held_item().is_empty() {
            0.0
        } else {
            sharpness_bonus(inventory.held_item().enchantment_level(enchantment::SHARPNESS))
        };
        let damage = critical_damage(base + sharpness, tracker.distance() > 0.0 && effects.level(EffectKind::Blindness) == 0);
        if *gamemode == Gamemode::Survival
            && let Some(message) = held_wear(attack.attacker, inventory, &items, attack_wear)
        {
            wear_writer.write(message);
        }
        requests.write(DamageRequest {
            id: ids.allocate(),
            entity: target,
            amount: damage,
            source: DamageSource::Player(attack.attacker),
        });
    }
}

pub fn apply_knockback(
    mut reader: MessageReader<DamageDealtMessage>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    attackers: Query<(&Transform, &Hunger), With<Player>>,
    mut players: Query<Knocked, (With<Player>, Without<Dead>)>,
    mut mobs: Query<&mut Transform, (Without<Player>, Without<Dead>)>,
) {
    for dealt in reader.read() {
        let (origin, sprinting) = match dealt.source {
            DamageSource::Player(attacker) => {
                let Ok((attacker_transform, hunger)) = attackers.get(attacker) else { continue };
                (attacker_transform.position, hunger.is_sprinting())
            }
            DamageSource::Mob(attacker) => {
                let Ok(position) = mobs.get(attacker).map(|transform| transform.position) else { continue };
                (position, false)
            }
            _ => continue,
        };

        if let Ok((transform, movement)) = players.get_mut(dealt.entity) {
            if let Some(mut movement) = movement {
                let current = movement.state.velocity;
                movement.set_knockback(knockback_velocity(origin, transform.position, current, sprinting));
                continue;
            }
            let motion = knockback_velocity(origin, transform.position, Vec3::ZERO, sprinting);
            impulses.write(PlayerImpulseMessage {
                entity: dealt.entity,
                velocity: motion,
            });
        } else if let Ok(mut transform) = mobs.get_mut(dealt.entity) {
            transform.velocity = knockback_velocity(origin, transform.position, transform.velocity, sprinting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_items_set_the_base_damage() {
        assert_eq!(attack_damage(None), 1.0);
        assert_eq!(attack_damage(Some("minecraft:stick")), 1.0);
        assert_eq!(attack_damage(Some("minecraft:wooden_sword")), 5.0);
        assert_eq!(attack_damage(Some("minecraft:golden_sword")), 5.0);
        assert_eq!(attack_damage(Some("minecraft:stone_sword")), 6.0);
        assert_eq!(attack_damage(Some("minecraft:iron_sword")), 7.0);
        assert_eq!(attack_damage(Some("minecraft:diamond_sword")), 8.0);
        assert_eq!(attack_damage(Some("minecraft:netherite_sword")), 9.0);
        assert_eq!(attack_damage(Some("minecraft:wooden_axe")), 4.0);
        assert_eq!(attack_damage(Some("minecraft:diamond_axe")), 7.0);
        assert_eq!(attack_damage(Some("minecraft:stone_pickaxe")), 4.0);
        assert_eq!(attack_damage(Some("minecraft:netherite_shovel")), 6.0);
        assert_eq!(attack_damage(Some("minecraft:iron_hoe")), 5.0);
        assert_eq!(attack_damage(Some("minecraft:trident")), 9.0);
    }

    #[test]
    fn sharpness_adds_half_a_heart_per_level_plus_half() {
        assert_eq!(sharpness_bonus(0), 0.0);
        assert_eq!(sharpness_bonus(1), 1.25);
        assert_eq!(sharpness_bonus(3), 3.75);
        assert_eq!(sharpness_bonus(5), 6.25);
    }

    #[test]
    fn criticals_need_a_fall_and_no_sprint() {
        assert_eq!(critical_damage(6.0, true), 9.0);
        assert_eq!(critical_damage(6.0, false), 6.0);
    }

    #[test]
    fn armor_pieces_add_up_to_vanilla_points() {
        let set = |prefix: &str| {
            ARMOR_PIECES
                .iter()
                .map(|piece| armor_stats(&format!("minecraft:{prefix}_{piece}")))
                .fold((0, 0.0), |(points, toughness), (p, t)| (points + p, toughness + t))
        };
        assert_eq!(set("leather"), (7, 0.0));
        assert_eq!(set("golden"), (11, 0.0));
        assert_eq!(set("chainmail"), (12, 0.0));
        assert_eq!(set("iron"), (15, 0.0));
        assert_eq!(set("diamond"), (20, 8.0));
        assert_eq!(set("netherite"), (20, 12.0));
        assert_eq!(armor_stats("minecraft:turtle_helmet"), (2, 0.0));
        assert_eq!(armor_stats("minecraft:iron_sword"), (0, 0.0));
        assert_eq!(armor_stats("minecraft:elytra"), (0, 0.0));
    }

    #[test]
    fn armor_reduces_damage_like_vanilla() {
        assert_eq!(reduce_for_armor(10.0, 0.0, 0.0), 10.0);
        assert!((reduce_for_armor(10.0, 15.0, 0.0) - 6.0).abs() < 1e-5);
        assert!((reduce_for_armor(10.0, 20.0, 8.0) - 3.0).abs() < 1e-5);
        assert!((reduce_for_armor(1.0, 20.0, 0.0) - 0.22).abs() < 1e-5);
        assert!((reduce_for_armor(100.0, 20.0, 12.0) - 84.0).abs() < 1e-3);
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
    fn reach_measures_to_the_nearest_point_of_the_box() {
        let (min, max) = (Vec3::new(-0.3, 0.0, 2.0), Vec3::new(0.3, 1.8, 2.6));
        assert!((distance_to_box(Vec3::new(0.0, 1.62, 0.0), min, max) - 2.0).abs() < 1e-5);
        assert_eq!(distance_to_box(Vec3::new(0.0, 1.0, 2.3), min, max), 0.0);
        assert!(reach_limit(Gamemode::Creative) > reach_limit(Gamemode::Survival));
    }

    #[test]
    fn knockback_pushes_away_and_lifts() {
        let velocity = knockback_velocity(Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO, false);
        assert!(velocity.x.abs() < 1e-6 && (velocity.z - 0.4).abs() < 1e-6 && (velocity.y - 0.4).abs() < 1e-6);
        let sprint = knockback_velocity(Vec3::ZERO, Vec3::new(-3.0, 0.0, 0.0), Vec3::ZERO, true);
        assert!((sprint.x + 0.9).abs() < 1e-6);
        let airborne = knockback_velocity(Vec3::ZERO, Vec3::X, Vec3::new(0.2, 0.5, 0.0), false);
        assert!((airborne.x - 0.5).abs() < 1e-6 && airborne.y == 0.4);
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
        assert_eq!(armor_slot("minecraft:iron_helmet"), Some(0));
        assert_eq!(armor_slot("minecraft:netherite_chestplate"), Some(1));
        assert_eq!(armor_slot("minecraft:diamond_leggings"), Some(2));
        assert_eq!(armor_slot("minecraft:leather_boots"), Some(3));
        assert_eq!(armor_slot("minecraft:turtle_helmet"), Some(0));
        assert_eq!(armor_slot("minecraft:stone"), None);
    }
}
