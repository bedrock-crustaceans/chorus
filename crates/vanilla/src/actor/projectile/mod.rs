pub mod sync;

use crate::actor::ai::AiRng;
use crate::actor::fire::SetOnFireRequest;
use crate::actor::firework::RocketDefinition;
use crate::actor::fishing::BobberDefinition;
use crate::actor::orb::spawn_orbs;
use crate::actor::physics::{BlockCollision, OwnMotion, Physics};
use crate::actor::query::{Actor, ActorView};
use crate::actor::retrieval::Retrievable;
use crate::actor::targeting::{Means, Reach, Reaches, Targeting, ask_targets};
use crate::actor::ticking::{Active, Persistent};
use crate::actor::viewers::Presence;
use crate::actor::viewers::{ActorSwung, Despawn, Viewers};
use crate::actor::wetness::{Wetness, WetnessRules};
use crate::block::BlockId;
use crate::block::component::liquid_component::liquid_of;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::durability::{Wear, wear};
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionAccess, DimensionId, Dimensions};
use crate::level::{LevelEventRequest, LevelSoundRequest, SoundSource};
use crate::math::{Aabb, BlockPos};
use crate::player::fall::FallTracker;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, DamageStage, Dead, Health};
use crate::player::interaction::PlayerAttacked;
use crate::player::item_use::{ItemUseKind, ItemUsed};
use crate::player::riptide::Riptide;
use crate::player::shield::{Shield, ShieldRules};
use crate::player::wear::review_wear;
use crate::player::{Player, TeleportOptions};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::world::explosion::{ExplosionRequest, ExplosionSource};
use crate::world::presentation::{Audience, PlaySoundRequest};
use crate::world::strike::BlockStruck;
use crate::world::tnt::seen_fraction;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoSystem, Query, Res, ResMut, Resource, With, Without, World};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::system::{Command, SystemParam};
use chorus_vanilla_data::tick::liquid;
use glam::{IVec3, Vec2, Vec3};
use serde::Deserialize;
use std::collections::HashMap;

const TICKS_PER_SECOND: f32 = 20.0;
const SPREAD_SCALE: f32 = 0.0075;
const LEVEL_VERTICAL_SPEED: f32 = 0.05;
const NO_SOUND_DATA: i32 = -1;
const POWER_BASE_SCALE: f32 = 1.25;
const POWER_SCALE_PER_LEVEL: f32 = 0.25;
const PUNCH_FORCE_PER_LEVEL: f32 = 1.6;
const FLAME_IGNITE_TICKS: u32 = 100;

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileDamage {
    #[serde(default)]
    pub base: f32,
    #[serde(default)]
    pub per_speed: f32,
    #[serde(default)]
    pub ceil: bool,
    #[serde(default)]
    pub bonuses: Vec<DamageBonus>,
    #[serde(default = "pushes")]
    pub knockback: bool,
    #[serde(default)]
    pub critical: Option<CriticalDamage>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CriticalDamage {
    pub max: f32,
    pub min: f32,
}

impl CriticalDamage {
    pub fn apply(&self, amount: f32, roll: f32) -> f32 {
        let boosted = amount + roll * (amount / 2.0 + 2.0);
        if boosted > self.max {
            self.max
        } else if boosted <= self.min {
            self.min
        } else {
            boosted
        }
    }
}

fn pushes() -> bool {
    true
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DamageBonus {
    pub enchantment: u16,
    pub per_level: f32,
    #[serde(default)]
    pub wet: bool,
}

impl ProjectileDamage {
    pub fn bonus(&self, item: &ItemStack, target_wet: bool) -> f32 {
        self.bonuses
            .iter()
            .filter(|bonus| !bonus.wet || target_wet)
            .map(|bonus| bonus.per_level * f32::from(item.enchantment_level(bonus.enchantment)))
            .sum()
    }

    pub fn amount(&self, velocity: Vec3, power: u16) -> f32 {
        let mut amount = self.base + velocity.length() * self.per_speed;
        if power > 0 {
            amount *= POWER_BASE_SCALE + POWER_SCALE_PER_LEVEL * f32::from(power);
        }
        if self.ceil { amount.ceil() } else { amount }
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileDefinition {
    pub gravity: f32,
    pub inertia: f32,
    pub liquid_inertia: f32,
    #[serde(default)]
    pub stick_ticks: Option<u32>,
    #[serde(default)]
    pub damage: Option<ProjectileDamage>,
    #[serde(default)]
    pub burst: Option<ProjectileBurst>,
    #[serde(default)]
    pub bobber: Option<BobberDefinition>,
    #[serde(default)]
    pub bounce: Option<[f32; 3]>,
    #[serde(default)]
    pub retrieval: Option<Retrieval>,
    #[serde(default)]
    pub size: Option<[f32; 2]>,
    #[serde(default)]
    pub explode: Option<ProjectileExplosion>,
    #[serde(default)]
    pub reflect_on_hurt: Option<Reflection>,
    #[serde(default)]
    pub teleport: Option<ProjectileTeleport>,
    #[serde(default)]
    pub experience: Option<ProjectileExperience>,
    #[serde(default)]
    pub hit_sound: Option<SoundName>,
    #[serde(default)]
    pub hit_ground_sound: Option<SoundName>,
    #[serde(default)]
    pub hit_sound_from_projectile: bool,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileExperience {
    pub min: u32,
    pub spread: u32,
    pub level_event: i32,
    pub colour: u32,
    pub sound: String,
    pub sound_range: f32,
}

impl ProjectileExperience {
    pub fn roll(&self, below: impl FnOnce(u32) -> u32) -> i32 {
        let extra = if self.spread == 0 { 0 } else { below(self.spread) };
        (self.min + extra) as i32
    }

    pub fn event_data(&self) -> i32 {
        const OPAQUE: u32 = 0xFF00_0000;
        (OPAQUE | self.colour) as i32
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileTeleport {
    #[serde(default)]
    pub owner_damage: f32,
    pub particle_event: i32,
    pub sound_event: i32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileExplosion {
    pub power: f32,
    #[serde(default)]
    pub causes_fire: bool,
    #[serde(default)]
    pub breaks_blocks: bool,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reflection {
    #[serde(default)]
    pub immunity_ticks: u32,
}

pub const FIREBALL: &str = "minecraft:fireball";

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Retrieval {
    pub size: [f32; 2],
    pub return_enchantment: u16,
    pub ground_ticks: u32,
    pub height_pull: f32,
    pub pull: f32,
    pub drag: f32,
    pub return_sound: SoundName,
    pub creative_event: i32,
}

impl Retrieval {
    pub fn return_step(&self, position: Vec3, velocity: Vec3, target: Vec3, level: u16) -> (Vec3, Vec3) {
        let level = f32::from(level);
        let offset = target - position;
        let moved = Vec3::new(position.x, position.y + offset.y * self.height_pull * level, position.z);
        let unit = if offset.length() < MIN_PULL_LENGTH { Vec3::ZERO } else { offset.normalize() };
        (moved, velocity + unit * (self.pull * level) - velocity * self.drag)
    }
}

const MIN_PULL_LENGTH: f32 = 1e-4;

#[derive(Component, Clone, Copy, Debug)]
pub struct Spent;

#[derive(Component, Clone, Copy, Debug)]
pub struct Critical;

#[derive(Component, Clone, Copy, Debug)]
pub struct Flaming;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Enchanted {
    pub power: u16,
    pub punch: u16,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LauncherEnchantments {
    pub power: u16,
    pub punch: u16,
    pub flame: u16,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileTraits {
    #[serde(default)]
    pub offset: Option<[f32; 3]>,
    #[serde(default)]
    pub persists_for_player_owner: bool,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileBurst {
    pub power: f32,
    pub knockback_scaling: f32,
    #[serde(default)]
    pub level_event: Option<i32>,
    #[serde(default)]
    pub sound: Option<String>,
    #[serde(default)]
    pub sound_range: f32,
}

impl ProjectileBurst {
    pub fn impact(&self, distance: f32, exposure: f32) -> Option<f32> {
        let ratio = distance / (self.power * 2.0);
        (ratio <= 1.0).then_some((1.0 - ratio) * exposure * self.knockback_scaling)
    }
}

impl ProjectileDefinition {
    pub fn next_velocity(&self, velocity: Vec3, in_liquid: bool) -> Vec3 {
        let inertia = if in_liquid { self.liquid_inertia } else { self.inertia };
        Vec3::new(velocity.x * inertia, velocity.y * inertia - self.gravity, velocity.z * inertia)
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Draw {
    pub min_ticks: u32,
    pub full_ticks: u32,
    #[serde(default = "scales_power")]
    pub scales_power: bool,
}

fn scales_power() -> bool {
    true
}

impl Draw {
    pub fn charge(&self, held_ticks: u32) -> Option<f32> {
        if held_ticks < self.min_ticks {
            return None;
        }
        if !self.scales_power {
            return Some(1.0);
        }
        let progress = (held_ticks as f32 / self.full_ticks.max(1) as f32).min(1.0);
        Some((progress * progress + 2.0 * progress) / 3.0)
    }

    pub fn is_full(&self, held_ticks: u32) -> bool {
        self.scales_power && held_ticks >= self.full_ticks
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Launcher {
    pub projectile: String,
    pub power: f32,
    #[serde(default)]
    pub draw: Option<Draw>,
    #[serde(default)]
    pub ammunition: Option<String>,
    #[serde(default)]
    pub cooldown: u32,
    #[serde(default)]
    pub cooldown_category: Option<String>,
    #[serde(default)]
    pub pitch_offset: f32,
    #[serde(default)]
    pub spawn_offset: [f32; 3],
    #[serde(default = "full_uncertainty")]
    pub uncertainty: f32,
    #[serde(default)]
    pub toggle: Option<Toggle>,
    #[serde(default)]
    pub durability: i32,
    #[serde(default)]
    pub melee_wear: i32,
    #[serde(default)]
    pub release_sound: Option<SoundName>,
    #[serde(default)]
    pub release_sound_from_projectile: bool,
    #[serde(default)]
    pub riptide: Option<Riptide>,
    #[serde(default)]
    pub enchantments: Option<LauncherEnchantments>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Toggle {
    pub base_speed: f32,
    #[serde(default)]
    pub sound: Option<SoundName>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundName(pub &'static str);

impl<'de> Deserialize<'de> for SoundName {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(Box::leak(String::deserialize(deserializer)?.into_boxed_str())))
    }
}

fn full_uncertainty() -> f32 {
    1.0
}

const DATA_DRIVEN_RELEASE_SOUND: SoundName = SoundName("throw");

impl Launcher {
    pub fn from_components(items: &ItemRegistry, id: i16) -> Option<Self> {
        let (throwable, projectile) = (items.throwable(id)?, items.projectile(id)?);
        let cooldown = items.cooldown(id);
        let draw = throwable.scale_power_by_draw_duration.then_some(Draw {
            min_ticks: (throwable.min_draw_duration * TICKS_PER_SECOND) as u32,
            full_ticks: (throwable.max_draw_duration * TICKS_PER_SECOND) as u32,
            scales_power: true,
        });
        Some(Self {
            projectile: projectile.entity,
            power: throwable.launch_power_scale.min(throwable.max_launch_power),
            draw,
            ammunition: None,
            cooldown: cooldown.as_ref().map_or(0, |cooldown| (cooldown.duration * TICKS_PER_SECOND).round() as u32),
            cooldown_category: cooldown.map(|cooldown| cooldown.category).filter(|category| !category.is_empty()),
            pitch_offset: 0.0,
            spawn_offset: [0.0; 3],
            uncertainty: 1.0,
            toggle: None,
            durability: 0,
            melee_wear: 0,
            release_sound: Some(DATA_DRIVEN_RELEASE_SOUND),
            release_sound_from_projectile: true,
            riptide: None,
            enchantments: None,
        })
    }

    pub fn projectile_retrieval<'a>(&self, projectiles: &'a Projectiles) -> Option<&'a Retrieval> {
        projectiles.definitions.get(&self.projectile)?.retrieval.as_ref()
    }

    pub fn fires_on(&self, kind: ItemUseKind) -> bool {
        match kind {
            ItemUseKind::Start => self.draw.is_none(),
            ItemUseKind::Release => self.draw.is_some(),
        }
    }

    pub fn speed(&self, held_ticks: Option<u32>) -> Option<f32> {
        match &self.draw {
            None => Some(self.power),
            Some(draw) => Some(draw.charge(held_ticks?)? * self.power),
        }
    }

    pub fn origin(&self, eye: Vec3) -> Vec3 {
        eye + Vec3::from_array(self.spawn_offset)
    }

    pub fn aim(&self, rotation: Vec2) -> Vec3 {
        look_direction(Vec2::new(rotation.x + self.pitch_offset * rotation.x.to_radians().cos(), rotation.y))
    }

    pub fn spread(&self, direction: Vec3, mut gaussian: impl FnMut() -> f32) -> Vec3 {
        let direction = if direction.length() >= MIN_DIRECTION_LENGTH { direction.normalize() } else { direction };
        let scale = SPREAD_SCALE * self.uncertainty;
        direction + Vec3::new(gaussian() * scale, gaussian() * scale, gaussian() * scale)
    }
}

const MIN_DIRECTION_LENGTH: f32 = 0.001;

pub fn rotated_offset(offset: Vec3, yaw_degrees: f32) -> Vec3 {
    let (sin, cos) = yaw_degrees.to_radians().sin_cos();
    Vec3::new(offset.x * cos + offset.z * sin, offset.y, offset.z * cos - offset.x * sin)
}

pub fn offset_move(collision: &BlockCollision, from: Vec3, offset: Vec3) -> Vec3 {
    match raycast_blocks(collision, from, from + offset) {
        Some((fraction, ..)) => from.lerp(from + offset, fraction),
        None => from + offset,
    }
}

pub type ProjectileMotion = fn(Vec3, bool) -> Vec3;

#[derive(Resource, Default, Clone, Debug)]
pub struct Projectiles {
    pub definitions: HashMap<String, ProjectileDefinition>,
    pub launchers: HashMap<String, Launcher>,
    pub traits: HashMap<String, ProjectileTraits>,
    pub motions: HashMap<String, ProjectileMotion>,
    pub wetness: WetnessRules,
    pub rockets: HashMap<String, RocketDefinition>,
}

impl Projectiles {
    pub fn next_velocity(&self, identifier: &str, definition: &ProjectileDefinition, velocity: Vec3, in_liquid: bool) -> Vec3 {
        match self.motions.get(identifier) {
            Some(motion) => motion(velocity, in_liquid),
            None => definition.next_velocity(velocity, in_liquid),
        }
    }

    pub fn launcher(&self, items: &ItemRegistry, id: i16) -> Option<Launcher> {
        let identifier = items.identifier(id)?;
        self.launchers.get(identifier).cloned().or_else(|| Launcher::from_components(items, id))
    }

    pub fn melee_wear(&self, items: &ItemRegistry, id: i16) -> i32 {
        items.identifier(id).and_then(|identifier| self.launchers.get(identifier)).map_or(0, |launcher| launcher.melee_wear)
    }
}

/// How close a block has to be to hold a projectile, in blocks.
const STUCK_REACH: f32 = 0.05;

#[derive(Component, Clone, Debug)]
pub struct Projectile {
    pub identifier: String,
    pub owner: Option<Entity>,
    pub item: ItemStack,
    pub age: u32,
    pub stuck: Option<u32>,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ProjectileBlast {
    pub power: f32,
    pub damage_scaling: f32,
    pub knockback_scaling: f32,
}

#[derive(Component, Default, Clone, Debug)]
pub struct LaunchCooldowns {
    until: HashMap<String, i64>,
    last_launch: Option<i64>,
}

impl LaunchCooldowns {
    pub fn ready(&self, category: &str, now: i64) -> bool {
        self.last_launch != Some(now) && self.until.get(category).is_none_or(|until| now >= *until)
    }

    pub fn start(&mut self, category: &str, ticks: u32, now: i64) {
        self.last_launch = Some(now);
        if ticks > 0 {
            self.until.insert(category.to_owned(), now + i64::from(ticks));
        }
    }
}

const HIT_CLEARANCE: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProjectileTarget {
    Block { position: IVec3, block: BlockId },
    Actor(Entity),
}

#[derive(Message, Clone, Debug)]
pub struct ProjectileHit {
    pub projectile: Entity,
    pub identifier: String,
    pub owner: Option<Entity>,
    pub item: ItemStack,
    pub dimension: DimensionId,
    pub position: Vec3,
    pub velocity: Vec3,
    pub age: u32,
    pub target: ProjectileTarget,
}

impl ProjectileHit {
    /// Rounding can put the position of a hit just inside the block.
    fn seen_from(&self) -> Vec3 {
        match self.target {
            ProjectileTarget::Block { .. } => self.position - self.velocity.normalize_or_zero() * HIT_CLEARANCE,
            ProjectileTarget::Actor(_) => self.position,
        }
    }
}

#[derive(Message, Clone, Debug)]
pub struct ProjectileLaunched {
    pub projectile: Entity,
    pub identifier: String,
    pub owner: Entity,
}

pub fn look_direction(rotation: Vec2) -> Vec3 {
    let (pitch, yaw) = (rotation.x.to_radians(), rotation.y.to_radians());
    Vec3::new(-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos())
}

pub fn rotation_for_velocity(velocity: Vec3, previous_yaw: f32) -> Vec2 {
    let horizontal = Vec2::new(velocity.x, velocity.z).length();
    let pitch = velocity.y.atan2(horizontal).to_degrees();
    let yaw = if horizontal > LEVEL_VERTICAL_SPEED {
        velocity.x.atan2(velocity.z).to_degrees()
    } else {
        previous_yaw
    };
    Vec2::new(pitch, yaw)
}

pub fn segment_aabb(from: Vec3, to: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let delta = to - from;
    let (mut near, mut far) = (0.0f32, 1.0f32);
    for axis in 0..3 {
        if delta[axis].abs() < f32::EPSILON {
            if from[axis] < min[axis] || from[axis] > max[axis] {
                return None;
            }
            continue;
        }
        let inverse = 1.0 / delta[axis];
        let (first, second) = ((min[axis] - from[axis]) * inverse, (max[axis] - from[axis]) * inverse);
        near = near.max(first.min(second));
        far = far.min(first.max(second));
        if near > far {
            return None;
        }
    }
    Some(near)
}

pub fn raycast_blocks(collision: &BlockCollision, from: Vec3, to: Vec3) -> Option<(f32, IVec3, BlockId)> {
    let min = from.min(to).floor().as_ivec3() - IVec3::ONE;
    let max = from.max(to).ceil().as_ivec3() + IVec3::ONE;
    let mut best: Option<(f32, IVec3, BlockId)> = None;
    for x in min.x..=max.x {
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                let position = IVec3::new(x, y, z);
                collision.collision_boxes(position, &mut |low, high| {
                    let Some(t) = segment_aabb(from, to, low, high) else { return };
                    if best.is_some_and(|(closest, ..)| closest <= t) {
                        return;
                    }
                    if let Some(block) = collision.level.get_block(collision.dimension, BlockPos::new(x, y, z), 0) {
                        best = Some((t, position, block));
                    }
                });
            }
        }
    }
    best
}

/// Whether something solid still touches a projectile that is stuck there.
fn is_held(collision: &BlockCollision, position: Vec3) -> bool {
    let (low, high) = (position - Vec3::splat(STUCK_REACH), position + Vec3::splat(STUCK_REACH));
    let (min, max) = (low.floor().as_ivec3() - IVec3::Y, high.floor().as_ivec3());
    let mut held = false;
    for x in min.x..=max.x {
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                collision.collision_boxes(IVec3::new(x, y, z), &mut |from, to| held |= low.cmple(to).all() && high.cmpge(from).all());
            }
        }
    }
    held
}

pub fn body_box(feet: Vec3, width: f32, height: f32) -> (Vec3, Vec3) {
    let half = width / 2.0;
    (feet - Vec3::new(half, 0.0, half), feet + Vec3::new(half, height, half))
}

type Shooter = (
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static mut PlayerInventory,
    &'static mut LaunchCooldowns,
    Has<Dead>,
);

fn take_ammunition(inventory: &mut PlayerInventory, id: i16, preferred: usize) -> Option<ItemStack> {
    let main = inventory.main_mut();
    let slot = std::iter::once(preferred)
        .chain(0..main.size())
        .find(|slot| main.get(*slot).is_some_and(|stack| stack.id == id && stack.count > 0))?;
    let stack = main.get(slot)?.clone();
    let remaining = ItemStack {
        count: stack.count - 1,
        ..stack.clone()
    };
    main.set(slot, if remaining.count == 0 { ItemStack::air() } else { remaining });
    Some(ItemStack { count: 1, ..stack })
}

fn wear_thrown(holder: Entity, projectile: Entity, amount: i32) -> impl Command {
    move |world: &mut World| {
        let Some(item) = world.get::<Projectile>(projectile).map(|projectile| projectile.item.clone()) else {
            return;
        };
        let Some(max) = world.resource::<ItemRegistry>().max_durability(item.id) else { return };
        let Some(amount) = review_wear(world, holder, None, item.clone(), amount) else { return };
        let mut worn = item;
        if wear(&mut worn, max, amount, &mut |bound| rand::random_range(0..bound)) == Wear::Broken {
            worn.edit_data(|data| data.damage = max);
        }
        if let Some(mut projectile) = world.get_mut::<Projectile>(projectile) {
            projectile.item = worn;
        }
    }
}

fn find_ammunition(inventory: &PlayerInventory, id: i16) -> Option<ItemStack> {
    inventory
        .offhand()
        .slots()
        .iter()
        .chain(inventory.main().slots())
        .find(|stack| stack.id == id && stack.count > 0)
        .map(|stack| ItemStack { count: 1, ..stack.clone() })
}

const PLAIN_ARROW_META: u32 = 0;

fn infinity_spares(held: &ItemStack, ammunition: &ItemStack) -> bool {
    held.enchantment_level(enchantment::INFINITY) > 0 && ammunition.meta == PLAIN_ARROW_META
}

fn take_launcher_ammunition(inventory: &mut PlayerInventory, id: i16) -> Option<ItemStack> {
    let offhand = inventory.offhand_mut();
    if let Some(stack) = offhand.get(0).filter(|stack| stack.id == id && stack.count > 0).cloned() {
        let remaining = ItemStack {
            count: stack.count - 1,
            ..stack.clone()
        };
        offhand.set(0, if remaining.count == 0 { ItemStack::air() } else { remaining });
        return Some(ItemStack { count: 1, ..stack });
    }
    take_ammunition(inventory, id, 0)
}

#[derive(SystemParam)]
pub struct Launching<'w, 's> {
    pub projectiles: Res<'w, Projectiles>,
    level: Option<Dimensions<'w, 's>>,
    blocks: Res<'w, BlockRegistry>,
    rng: ResMut<'w, AiRng>,
    pub server_state: ResMut<'w, ServerState>,
    launched: MessageWriter<'w, ProjectileLaunched>,
    commands: Commands<'w, 's>,
}

impl Launching<'_, '_> {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_rocket(&mut self, item_id: i16, items: &ItemRegistry, item: ItemStack, position: Vec3, direction: Vec3, dimension: DimensionId) -> bool {
        let Some((identifier, definition)) = self
            .projectiles
            .rocket_for_item(items, item_id)
            .map(|(identifier, definition)| (identifier.clone(), definition.clone()))
        else {
            return false;
        };
        crate::actor::firework::spawn_rocket(
            &mut self.commands,
            &mut self.server_state,
            &mut self.rng,
            &identifier,
            &definition,
            item,
            position,
            direction,
            None,
            dimension,
        );
        true
    }

    pub fn spawn(&mut self, launcher: &Launcher, owner: Entity, shooter: &Transform, dimension: DimensionId, aim: Vec3, speed: f32, item: ItemStack) -> (Entity, ActorId) {
        let direction = launcher.spread(aim, || self.rng.gaussian());
        let velocity = direction * speed;
        let mut position = launcher.origin(shooter.position);
        if let (Some(level), Some(offset)) = (self.level.as_ref(), self.projectiles.traits.get(&launcher.projectile).and_then(|traits| traits.offset)) {
            let collision = BlockCollision {
                level,
                blocks: &self.blocks,
                dimension,
                air: self.blocks.get_block_id("minecraft:air"),
                moving: None,
            };
            position = offset_move(&collision, position, rotated_offset(Vec3::from_array(offset), -shooter.rotation.y));
        }
        let actor = ActorId {
            unique_id: self.server_state.get_unique_id(),
            runtime_id: self.server_state.get_runtime_id(),
        };
        let projectile = self
            .commands
            .spawn((
                Projectile {
                    identifier: launcher.projectile.clone(),
                    owner: Some(owner),
                    item,
                    age: 0,
                    stuck: None,
                },
                actor,
                Transform {
                    position,
                    velocity,
                    rotation: rotation_for_velocity(velocity, shooter.rotation.y),
                },
                dimension,
                Viewers::default(),
            ))
            .id();
        self.launched.write(ProjectileLaunched {
            projectile,
            identifier: launcher.projectile.clone(),
            owner,
        });
        (projectile, actor)
    }

    pub fn mark_critical(&mut self, projectile: Entity) {
        self.commands.entity(projectile).insert(Critical);
    }

    pub fn enchant(&mut self, projectile: Entity, held: &ItemStack, enchantments: &LauncherEnchantments) {
        let mut entity = self.commands.entity(projectile);
        entity.insert(Enchanted {
            power: held.enchantment_level(enchantments.power),
            punch: held.enchantment_level(enchantments.punch),
        });
        if held.enchantment_level(enchantments.flame) > 0 {
            entity.insert(Flaming);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_projectile(
    commands: &mut Commands,
    server_state: &mut ServerState,
    projectiles: &Projectiles,
    identifier: &str,
    owner: Option<Entity>,
    position: Vec3,
    velocity: Vec3,
    dimension: DimensionId,
) -> Entity {
    let actor = ActorId {
        unique_id: server_state.get_unique_id(),
        runtime_id: server_state.get_runtime_id(),
    };
    let mut spawned = commands.spawn((
        Projectile {
            identifier: identifier.to_owned(),
            owner,
            item: ItemStack::default(),
            age: 0,
            stuck: None,
        },
        actor,
        Transform {
            position,
            velocity,
            rotation: rotation_for_velocity(velocity, 0.0),
        },
        dimension,
        Viewers::default(),
    ));
    if let Some([width, height]) = projectiles.definitions.get(identifier).and_then(|definition| definition.size) {
        spawned.insert((
            Physics {
                width,
                height,
                gravity: 0.0,
                drag: 1.0,
                on_ground: false,
            },
            OwnMotion,
        ));
    }
    spawned.id()
}

pub fn launch_fireball(
    commands: &mut Commands,
    server_state: &mut ServerState,
    projectiles: &Projectiles,
    (owner, eye, dimension): (Entity, Vec3, DimensionId),
    direction: Vec3,
    speed: f32,
    blast: ProjectileBlast,
) -> Entity {
    let fireball = spawn_projectile(commands, server_state, projectiles, FIREBALL, Some(owner), eye, direction.normalize_or_zero() * speed, dimension);
    commands.entity(fireball).insert(blast);
    fireball
}

pub fn strike_blocks(mut hits: MessageReader<ProjectileHit>, definitions: Res<Projectiles>, mut struck: MessageWriter<BlockStruck>) {
    for hit in hits.read() {
        let ProjectileTarget::Block { position, .. } = hit.target else {
            continue;
        };
        struck.write(BlockStruck {
            dimension: hit.dimension,
            position,
            point: hit.position,
            lingers: definitions.definitions.get(&hit.identifier).is_some_and(|definition| definition.stick_ticks.is_some()),
        });
    }
}

pub fn explode_on_hit(mut hits: MessageReader<ProjectileHit>, definitions: Res<Projectiles>, blasts: Query<&ProjectileBlast>, mut explosions: MessageWriter<ExplosionRequest>, mut commands: Commands) {
    for hit in hits.read() {
        let Some(explode) = definitions.definitions.get(&hit.identifier).and_then(|definition| definition.explode) else {
            continue;
        };
        let source = ExplosionSource {
            entity: hit.projectile,
            owner: hit.owner,
            eye: hit.position,
            velocity: hit.velocity,
            attributed: false,
        };
        let mut request = ExplosionRequest::new(hit.dimension, hit.position, explode.power)
            .with_source(source)
            .with_fire(explode.causes_fire)
            .with_breaking(explode.breaks_blocks);
        if let Ok(blast) = blasts.get(hit.projectile) {
            request.radius = blast.power;
            request.damage_scaling = blast.damage_scaling;
            request.knockback_scaling = blast.knockback_scaling;
        }
        explosions.write(request);
        commands.entity(hit.projectile).insert(Despawn);
    }
}

pub fn reflect(look: Vec3) -> Vec3 {
    look.normalize_or_zero()
}

pub fn reflect_on_hurt(
    mut attacks: MessageReader<PlayerAttacked>,
    attackers: Query<&Transform, Without<Projectile>>,
    mut projectiles: Query<(&mut Projectile, &mut Transform)>,
    definitions: Res<Projectiles>,
) {
    for attack in attacks.read() {
        let Ok((mut projectile, mut transform)) = projectiles.get_mut(attack.target) else {
            continue;
        };
        let Some(reflection) = definitions.definitions.get(&projectile.identifier).and_then(|definition| definition.reflect_on_hurt) else {
            continue;
        };
        if projectile.age < reflection.immunity_ticks {
            continue;
        }
        let look = attackers.get(attack.attacker).map_or(Vec3::ZERO, |attacker| look_direction(attacker.rotation));
        transform.velocity = reflect(look);
        transform.rotation = rotation_for_velocity(transform.velocity, transform.rotation.y);
        projectile.owner = Some(attack.attacker);
    }
}

pub fn launch_projectiles(
    mut uses: MessageReader<ItemUsed>,
    mut shooters: Query<Shooter, With<Player>>,
    items: Res<ItemRegistry>,
    shield_rules: Res<ShieldRules>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut swings: MessageWriter<ActorSwung>,
    mut launching: Launching,
) {
    let now = launching.server_state.tick();
    for message in uses.read() {
        let Some(launcher) = launching.projectiles.launcher(&items, message.item) else { continue };
        if launcher.toggle.is_some() || !launcher.fires_on(message.kind) || !launching.projectiles.definitions.contains_key(&launcher.projectile) {
            continue;
        }
        let Ok((transform, dimension, gamemode, mut inventory, mut cooldowns, dead)) = shooters.get_mut(message.entity) else {
            continue;
        };
        let category = launcher.cooldown_category.clone().unwrap_or_else(|| items.identifier(message.item).unwrap_or_default().to_owned());
        if dead || !gamemode.allows_interaction() || !cooldowns.ready(&category, now) {
            continue;
        }
        let Some(speed) = launcher.speed(message.held_ticks) else { continue };
        if launcher.riptide.as_ref().is_some_and(|riptide| inventory.held_item().enchantment_level(riptide.enchantment) > 0) {
            continue;
        }
        let consumes = *gamemode != Gamemode::Creative;
        let ammunition = launcher.ammunition.as_deref().map(|identifier| items.get(identifier));
        let mut spared = false;
        let item = match ammunition {
            Some(None) => continue,
            Some(Some(id)) if consumes => match find_ammunition(&inventory, id) {
                Some(found) if infinity_spares(inventory.held_item(), &found) => {
                    spared = true;
                    Some(found)
                }
                _ => take_launcher_ammunition(&mut inventory, id),
            },
            Some(Some(id)) => find_ammunition(&inventory, id).or(Some(ItemStack { id, count: 1, ..ItemStack::default() })),
            None if consumes => take_ammunition(&mut inventory, message.item, message.slot as usize),
            None => Some(ItemStack {
                count: 1,
                ..inventory.held_item().clone()
            }),
        };
        let Some(mut item) = item else { continue };
        if let Some(piercing) = shield_rules.piercing_enchantment {
            let level = inventory.held_item().enchantment_level(piercing);
            if level > 0 && item.enchantment_level(piercing) == 0 {
                item.edit_data(|data| data.enchant(piercing, level));
            }
        }
        cooldowns.start(&category, launcher.cooldown, now);

        let aim = launcher.aim(transform.rotation);
        let favored = launcher
            .projectile_retrieval(&launching.projectiles)
            .is_some_and(|retrieval| item.enchantment_level(retrieval.return_enchantment) > 0)
            .then_some(message.slot);
        let (projectile, projectile_id) = launching.spawn(&launcher, message.entity, transform, *dimension, aim, speed, item);
        if consumes && launcher.durability > 0 {
            launching.commands.queue(wear_thrown(message.entity, projectile, launcher.durability));
        }
        if launcher.draw.as_ref().zip(message.held_ticks).is_some_and(|(draw, held)| draw.is_full(held)) {
            launching.mark_critical(projectile);
        }
        if let Some(enchantments) = &launcher.enchantments {
            launching.enchant(projectile, inventory.held_item(), enchantments);
        }
        if launching.projectiles.definitions.get(&launcher.projectile).is_some_and(|definition| definition.retrieval.is_some()) {
            launching.commands.entity(projectile).insert(Retrievable {
                player_owned: true,
                creative: !consumes || spared,
                slot: favored,
                ..Retrievable::default()
            });
        }
        if let Some(sound) = launcher.release_sound {
            sounds.write(LevelSoundRequest {
                dimension: *dimension,
                name: sound.0.into(),
                position: transform.position,
                data: NO_SOUND_DATA,
                source: launcher.release_sound_from_projectile.then(|| SoundSource {
                    identifier: launcher.projectile.clone(),
                    unique_id: projectile_id.unique_id,
                }),
            });
        }
        if launcher.draw.is_none() {
            swings.write(ActorSwung { actor: message.entity });
        }
    }
}

const REACH_MARGIN: f32 = 0.5;

type Target = (Entity, ActorView, &'static DimensionId, Presence);
type TargetFilter = (With<Health>, Without<Dead>, Without<Projectile>);

fn actor_hit(targets: &Query<Target, TargetFilter>, reachable: impl Fn(Entity) -> bool, owner: Option<Entity>, dimension: DimensionId, from: Vec3, to: Vec3) -> Option<(f32, Entity)> {
    targets
        .iter()
        .filter(|(entity, _, target_dimension, presence)| Some(*entity) != owner && **target_dimension == dimension && presence.is_present())
        .filter_map(|(entity, actor, _, _)| {
            let area = actor.aabb()?;
            segment_aabb(from, to, area.min, area.max).map(|t| (t, entity))
        })
        .filter(|(_, entity)| reachable(*entity))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

#[allow(clippy::type_complexity)]
pub fn reach_of_projectiles(projectiles: Query<(Entity, &Projectile, &Transform, &DimensionId), (Without<Despawn>, Without<Spent>, With<Active>)>) -> Reaches {
    let reaches = projectiles.iter().map(|(entity, projectile, transform, dimension)| Reach {
        by: Some(entity),
        owner: projectile.owner,
        dimension: *dimension,
        area: Aabb::new(transform.position, transform.position).expand_towards(transform.velocity).grow(REACH_MARGIN),
    });
    Reaches::new(Means::Projectile, reaches)
}

#[allow(clippy::type_complexity)]
pub fn tick_projectiles(
    mut projectiles: Query<(Entity, &mut Projectile, &mut Transform, &DimensionId, Option<&Retrievable>, Has<Spent>, Has<Persistent>, Has<Flaming>), (Without<Despawn>, With<Active>)>,
    targets: Query<Target, TargetFilter>,
    players: Query<(), With<Player>>,
    shields: Query<&Shield>,
    shield_rules: Res<ShieldRules>,
    definitions: Res<Projectiles>,
    level: Option<Dimensions>,
    blocks: Res<BlockRegistry>,
    targeting: Targeting,
    mut hits: MessageWriter<ProjectileHit>,
    mut commands: Commands,
) {
    let Some(level) = level else { return };
    for (entity, mut projectile, mut transform, dimension, retrievable, spent, persistent, flaming) in &mut projectiles {
        let Some(definition) = definitions.definitions.get(&projectile.identifier) else {
            commands.entity(entity).insert(Despawn);
            continue;
        };
        if definition.bobber.is_some() {
            continue;
        }
        if retrievable.is_some_and(|retrievable| retrievable.returning) {
            continue;
        }
        let persists = definitions.traits.get(&projectile.identifier).is_some_and(|traits| traits.persists_for_player_owner);
        let owned_by_player = retrievable.is_some_and(|retrievable| retrievable.player_owned) || projectile.owner.is_some_and(|owner| players.contains(owner));
        let kept = persistent || (persists && owned_by_player);
        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: *dimension,
            air: blocks.get_block_id("minecraft:air"),
            moving: None,
        };
        if let Some(stuck) = projectile.stuck.as_mut() {
            if stick_expired(stuck, kept) {
                commands.entity(entity).insert(Despawn);
                continue;
            }
            if is_held(&collision, transform.position) {
                continue;
            }
            projectile.stuck = None;
        }
        projectile.age += 1;
        let from = transform.position;
        let origin_cell = from.floor().as_ivec3();
        if level.get_block(*dimension, origin_cell.into(), 0).is_none() {
            commands.entity(entity).insert(Despawn);
            continue;
        }
        let velocity = transform.velocity;
        let to = from + velocity;
        let block = raycast_blocks(&collision, from, to);
        let actor = if spent {
            None
        } else {
            let reachable = |target| targeting.allows(Means::Projectile, entity, target);
            actor_hit(&targets, reachable, projectile.owner, *dimension, from, to)
        };
        let hit = match (block, actor) {
            (Some((block_t, position, id)), Some((actor_t, _))) if block_t <= actor_t => Some((block_t, ProjectileTarget::Block { position, block: id })),
            (_, Some((t, target))) => Some((t, ProjectileTarget::Actor(target))),
            (Some((t, position, id)), None) => Some((t, ProjectileTarget::Block { position, block: id })),
            (None, None) => None,
        };
        let target = match hit {
            Some((t, target)) => {
                transform.position = from.lerp(to, t);
                let deflector = match target {
                    ProjectileTarget::Actor(actor) if shields.get(actor).is_ok_and(Shield::active) => Some(actor),
                    _ => None,
                };
                if let Some(blocker) = deflector {
                    if !shield_rules.keeps_owner(&projectile.item) {
                        projectile.owner = Some(blocker);
                    }
                } else {
                    match (target, definition.stick_ticks, definition.bounce) {
                        (ProjectileTarget::Actor(_), _, Some(bounce)) => {
                            transform.velocity = velocity * Vec3::from_array(bounce);
                            commands.entity(entity).insert(Spent);
                        }
                        (ProjectileTarget::Block { .. }, Some(ticks), _) => {
                            transform.velocity = Vec3::ZERO;
                            projectile.stuck = Some(ticks.max(1));
                        }
                        _ => {
                            transform.velocity = Vec3::ZERO;
                            commands.entity(entity).insert(Despawn);
                        }
                    }
                }
                target
            }
            None => {
                let cell = from.floor().as_ivec3();
                let in_water = level
                    .get_block(*dimension, cell.into(), 0)
                    .and_then(|block| liquid_of(&blocks, block))
                    .is_some_and(|found| found.component.liquid_type == liquid::WATER);
                if flaming && in_water {
                    commands.entity(entity).remove::<Flaming>();
                }
                let next = definitions.next_velocity(&projectile.identifier, definition, velocity, in_water);
                transform.position = to;
                transform.velocity = next;
                transform.rotation = rotation_for_velocity(next, transform.rotation.y);
                continue;
            }
        };
        hits.write(ProjectileHit {
            projectile: entity,
            identifier: projectile.identifier.clone(),
            owner: projectile.owner,
            item: projectile.item.clone(),
            dimension: *dimension,
            position: transform.position,
            velocity,
            age: projectile.age,
            target,
        });
    }
}

pub fn stick_expired(stuck: &mut u32, kept: bool) -> bool {
    *stuck = stuck.saturating_sub(1);
    *stuck == 0 && !kept
}

pub fn damage_on_hit(
    mut hits: MessageReader<ProjectileHit>,
    definitions: Res<Projectiles>,
    shield_rules: Res<ShieldRules>,
    wetness: Wetness,
    criticals: Query<(), With<Critical>>,
    flaming: Query<(), With<Flaming>>,
    enchanted: Query<&Enchanted>,
    mut rng: ResMut<AiRng>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    mut ignitions: MessageWriter<SetOnFireRequest>,
) {
    for hit in hits.read() {
        let ProjectileTarget::Actor(target) = hit.target else { continue };
        let Some(damage) = definitions.definitions.get(&hit.identifier).and_then(|definition| definition.damage.as_ref()) else {
            continue;
        };
        let enchantments = enchanted.get(hit.projectile).copied().unwrap_or_default();
        let mut amount = damage.amount(hit.velocity, enchantments.power) + damage.bonus(&hit.item, wetness.wet(target));
        if let Some(critical) = damage.critical.filter(|_| criticals.contains(hit.projectile)) {
            amount = critical.apply(amount, rng.unit());
        }
        let request = DamageRequest::new(ids.allocate(), target, amount, DamageSource::Projectile(hit.owner))
            .damaged_by(hit.projectile)
            .piercing(shield_rules.pierces(&hit.item))
            .punched(f32::from(enchantments.punch) * PUNCH_FORCE_PER_LEVEL);
        requests.write(if damage.knockback { request.pushed_along(hit.velocity) } else { request });
        if flaming.contains(hit.projectile) {
            ignitions.write(SetOnFireRequest {
                entity: target,
                ticks: FLAME_IGNITE_TICKS,
            });
        }
    }
}

type Pushed = (Actor, &'static DimensionId, Presence, Option<&'static mut FallTracker>);

pub fn reach_of_bursts(mut hits: MessageReader<ProjectileHit>, definitions: Res<Projectiles>) -> Reaches {
    let reaches = hits.read().filter_map(|hit| {
        let burst = definitions.definitions.get(&hit.identifier)?.burst.as_ref()?;
        Some(Reach {
            by: Some(hit.projectile),
            owner: hit.owner,
            dimension: hit.dimension,
            area: Aabb::new(hit.position, hit.position).grow(burst.power * 2.0 + REACH_MARGIN),
        })
    });
    Reaches::new(Means::WindBurst, reaches)
}

#[allow(clippy::too_many_arguments)]
pub fn burst_on_hit(
    mut hits: MessageReader<ProjectileHit>,
    definitions: Res<Projectiles>,
    level: Option<Dimensions>,
    blocks: Res<BlockRegistry>,
    mut pushed: Query<Pushed, (Without<Dead>, Without<Projectile>)>,
    targeting: Targeting,
    mut events: MessageWriter<LevelEventRequest>,
    mut sounds: MessageWriter<PlaySoundRequest>,
) {
    for hit in hits.read() {
        let Some(burst) = definitions.definitions.get(&hit.identifier).and_then(|definition| definition.burst.as_ref()) else {
            continue;
        };
        if let Some(event_id) = burst.level_event {
            events.write(LevelEventRequest {
                dimension: hit.dimension,
                event_id,
                position: hit.position,
                data: 0,
            });
        }
        if let Some(sound) = &burst.sound {
            sounds.write(PlaySoundRequest::new(
                Audience::Nearby {
                    dimension: hit.dimension,
                    radius: burst.sound_range,
                },
                sound.clone(),
                hit.position,
            ));
        }
        let center = hit.position;
        for (mut body, dimension, presence, fall) in &mut pushed {
            if *dimension != hit.dimension || !presence.is_present() || !targeting.allows(Means::WindBurst, hit.projectile, body.entity) {
                continue;
            }
            let position = body.view().position();
            let Some(dimensions) = body.view().dimensions() else { continue };
            let feet = body.view().feet();
            let (width, height) = (dimensions.width(), dimensions.height);
            let reach = Vec3::new(position.x, feet.y, position.z).distance(center);
            let distance = if body.view().is_player() { reach } else { (reach - width * 0.5).max(0.0) };
            let exposure = level.as_ref().map_or(1.0, |level| seen_fraction(level, &blocks, hit.dimension, hit.seen_from(), feet, width, height));
            let Some(impact) = burst.impact(distance, exposure) else { continue };
            let resistance = body.view().resistance();
            if resistance >= 1.0 {
                continue;
            }
            let aim_y = body.view().eye().y;
            let motion = (Vec3::new(position.x, aim_y, position.z) - center).normalize_or_zero() * impact * (1.0 - resistance);
            if motion == Vec3::ZERO {
                continue;
            }
            if let Some(mut fall) = fall {
                fall.reset();
            }
            body.push(motion);
        }
    }
}

pub fn grant_experience_on_hit(
    mut hits: MessageReader<ProjectileHit>,
    definitions: Res<Projectiles>,
    mut rng: ResMut<AiRng>,
    mut server_state: ResMut<ServerState>,
    mut events: MessageWriter<LevelEventRequest>,
    mut sounds: MessageWriter<PlaySoundRequest>,
    mut commands: Commands,
) {
    for hit in hits.read() {
        let Some(experience) = definitions.definitions.get(&hit.identifier).and_then(|definition| definition.experience.as_ref()) else {
            continue;
        };
        events.write(LevelEventRequest {
            dimension: hit.dimension,
            event_id: experience.level_event,
            position: hit.position,
            data: experience.event_data(),
        });
        sounds.write(PlaySoundRequest::new(
            Audience::Nearby {
                dimension: hit.dimension,
                radius: experience.sound_range,
            },
            experience.sound.clone(),
            hit.position,
        ));
        spawn_orbs(&mut commands, &mut server_state, experience.roll(|bound| rng.below(bound)), hit.position, hit.dimension);
    }
}

pub fn play_hit_sounds(mut hits: MessageReader<ProjectileHit>, definitions: Res<Projectiles>, actors: Query<&ActorId>, mut sounds: MessageWriter<LevelSoundRequest>) {
    for hit in hits.read() {
        let Some(definition) = definitions.definitions.get(&hit.identifier) else { continue };
        let sound = match hit.target {
            ProjectileTarget::Actor(_) => definition.hit_sound,
            ProjectileTarget::Block { .. } => definition.hit_ground_sound.or(definition.hit_sound),
        };
        if let Some(sound) = sound {
            sounds.write(LevelSoundRequest {
                dimension: hit.dimension,
                name: sound.0.into(),
                position: hit.position,
                data: NO_SOUND_DATA,
                source: definition.hit_sound_from_projectile.then(|| actors.get(hit.projectile).ok()).flatten().map(|actor| SoundSource {
                    identifier: hit.identifier.clone(),
                    unique_id: actor.unique_id,
                }),
            });
        }
    }
}

pub fn teleport_on_hit(
    mut hits: MessageReader<ProjectileHit>,
    definitions: Res<Projectiles>,
    mut owners: Query<Pushed, (Without<Dead>, Without<Projectile>)>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    mut events: MessageWriter<LevelEventRequest>,
) {
    for hit in hits.read() {
        let Some(teleport) = definitions.definitions.get(&hit.identifier).and_then(|definition| definition.teleport) else {
            continue;
        };
        let Some(owner) = hit.owner else { continue };
        let Ok((mut body, dimension, _, fall)) = owners.get_mut(owner) else {
            continue;
        };
        if *dimension != hit.dimension {
            continue;
        }
        let departure = body.view().position();
        events.write(LevelEventRequest {
            dimension: hit.dimension,
            event_id: teleport.particle_event,
            position: hit.position,
            data: 0,
        });
        body.teleport(hit.position, TeleportOptions::default());
        for position in [departure, body.view().position()] {
            events.write(LevelEventRequest {
                dimension: hit.dimension,
                event_id: teleport.sound_event,
                position,
                data: 0,
            });
        }
        if let Some(mut fall) = fall {
            fall.reset();
        }
        requests.write(DamageRequest::new(ids.allocate(), owner, teleport.owner_damage, DamageSource::Fall));
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProjectileSystems;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, LaunchCooldowns>();
        let projectiles = sync::vanilla_projectiles();
        app.insert_resource(projectiles.wetness)
            .insert_resource(projectiles)
            .init_resource::<crate::player::shield::ShieldRules>()
            .add_message::<ProjectileHit>()
            .add_message::<ProjectileLaunched>()
            .configure_sets(crate::schedule::Actors, ProjectileSystems.in_set(crate::schedule::ActorStage::Tick).before(DamageStage::Request))
            .add_systems(
                crate::schedule::Actors,
                (launch_projectiles, reach_of_projectiles.pipe(ask_targets), tick_projectiles).chain().in_set(ProjectileSystems),
            )
            .add_systems(crate::schedule::Actors, damage_on_hit.in_set(DamageStage::Request))
            .add_systems(crate::schedule::Actors, explode_on_hit.after(ProjectileSystems).before(DamageStage::Request))
            .add_systems(crate::schedule::Actors, strike_blocks.after(ProjectileSystems).before(DamageStage::Request))
            .add_systems(crate::schedule::Actors, teleport_on_hit.after(ProjectileSystems).before(DamageStage::Request))
            .add_systems(crate::schedule::Actors, play_hit_sounds.after(ProjectileSystems).in_set(crate::schedule::ActorStage::Tick))
            .add_systems(crate::schedule::Actors, grant_experience_on_hit.after(ProjectileSystems).in_set(crate::schedule::ActorStage::Tick))
            .add_systems(crate::schedule::Players, reflect_on_hurt.after(crate::player::interaction::InteractionStage::Validate))
            .add_systems(
                crate::schedule::Actors,
                (reach_of_bursts.pipe(ask_targets), burst_on_hit)
                    .chain()
                    .after(ProjectileSystems)
                    .in_set(crate::schedule::ActorStage::Tick),
            )
            .add_systems(
                crate::schedule::Dimensions,
                sync::send_projectile_spawns.in_set(crate::schedule::ReplicateStage::Spawn).after(crate::actor::SpawnSystems::Actors),
            )
            .add_systems(crate::schedule::Actors, (sync::send_return_flags, sync::send_extinguished).in_set(crate::schedule::SyncStage::State));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::wear::ItemWearAttempt;
    use bevy_ecs::prelude::On;
    use bevy_ecs::system::RunSystemOnce;

    fn thrown_trident_world(cancel: bool) -> (World, Entity) {
        let mut registry_world = World::new();
        registry_world.run_system_once(ItemRegistry::init).unwrap();
        let items = registry_world.remove_resource::<ItemRegistry>().unwrap();
        let trident = items.get("minecraft:trident").unwrap();
        let mut world = World::new();
        world.insert_resource(items);
        if cancel {
            world.add_observer(|mut attempt: On<ItemWearAttempt>| attempt.cancel());
        }
        let holder = world.spawn_empty().id();
        let projectile = world
            .spawn(Projectile {
                identifier: "minecraft:thrown_trident".to_owned(),
                owner: Some(holder),
                item: ItemStack {
                    id: trident,
                    count: 1,
                    ..ItemStack::default()
                },
                age: 0,
                stuck: None,
            })
            .id();
        (world, projectile)
    }

    #[test]
    fn a_thrown_trident_wears_when_nothing_objects() {
        let (mut world, projectile) = thrown_trident_world(false);
        let holder = world.get::<Projectile>(projectile).unwrap().owner.unwrap();
        wear_thrown(holder, projectile, 1).apply(&mut world);
        assert_eq!(world.get::<Projectile>(projectile).unwrap().item.damage(), 1);
    }

    #[test]
    fn a_cancelled_thrown_wear_leaves_the_trident_undamaged() {
        let (mut world, projectile) = thrown_trident_world(true);
        let holder = world.get::<Projectile>(projectile).unwrap().owner.unwrap();
        wear_thrown(holder, projectile, 1).apply(&mut world);
        assert_eq!(world.get::<Projectile>(projectile).unwrap().item.damage(), 0);
    }

    #[test]
    fn infinity_spares_plain_arrows_but_not_tipped_ones() {
        let mut bow = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        let arrow = ItemStack {
            id: 2,
            count: 1,
            ..ItemStack::default()
        };
        let tipped = ItemStack { meta: 6, ..arrow.clone() };
        assert!(!infinity_spares(&bow, &arrow));
        bow.edit_data(|data| data.enchant(enchantment::INFINITY, 1));
        assert!(infinity_spares(&bow, &arrow));
        assert!(!infinity_spares(&bow, &tipped));
    }

    fn tick_at(level: &mut World, times: usize) {
        for _ in 0..times {
            level.run_system_once(reach_of_projectiles.pipe(ask_targets)).unwrap();
            level.run_system_once(tick_projectiles).unwrap();
        }
    }

    fn arrow_range() -> (World, Entity, BlockPos) {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut dimension = crate::tests::flat_dimension(&blocks);
        dimension.request_chunk(0, 0);
        while dimension.loaded_chunks().count() < 1 {
            dimension.tick();
            std::thread::yield_now();
        }
        let stone = blocks.get_block_id("minecraft:stone").unwrap();
        let wall = BlockPos::new(8, 20, 8);
        assert!(dimension.set_block(wall, 0, stone));
        let mut world = World::new();
        world.insert_resource(blocks);
        world.insert_resource(Projectiles {
            definitions: HashMap::from([("minecraft:arrow".to_owned(), arrow())]),
            ..Projectiles::default()
        });
        world.init_resource::<ShieldRules>();
        world.init_resource::<bevy_ecs::message::Messages<ProjectileHit>>();
        let owner = world.spawn(crate::level::Level::in_memory("test", 0)).id();
        let level = world.spawn((dimension, crate::level::InLevel(owner))).id();
        (world, level, wall)
    }

    fn shoot(world: &mut World, level: Entity) -> Entity {
        let id = world.get::<crate::level::generator::dimension::Dimension>(level).unwrap().id();
        let shot = Projectile {
            identifier: "minecraft:arrow".to_owned(),
            owner: None,
            item: ItemStack::default(),
            age: 0,
            stuck: None,
        };
        let start = Transform {
            position: Vec3::new(6.5, 20.5, 8.5),
            velocity: Vec3::X,
            ..Transform::default()
        };
        world.spawn((shot, start, id, Active)).id()
    }

    #[test]
    fn an_arrow_passes_through_who_refuses_it_and_hits_who_is_behind() {
        let (mut world, level, _) = arrow_range();
        let mut stand = |x: f32| {
            world
                .spawn((
                    Transform::at(Vec3::new(x, 20.0, 8.5)),
                    DimensionId(0),
                    Health::default(),
                    crate::actor::physics::Physics::new(0.2, 1.8, 0.0, 0.0),
                ))
                .id()
        };
        let (refusing, behind) = (stand(7.0), stand(7.7));
        world.add_observer(move |mut attempt: bevy_ecs::prelude::On<crate::actor::targeting::TargetAttempt>| {
            if attempt.entity == refusing {
                attempt.cancel();
            }
        });
        shoot(&mut world, level);
        tick_at(&mut world, 3);
        let hits: Vec<ProjectileHit> = world.resource_mut::<bevy_ecs::message::Messages<ProjectileHit>>().drain().collect();
        assert_eq!(hits.len(), 1);
        assert!(matches!(hits[0].target, ProjectileTarget::Actor(hit) if hit == behind));
    }

    #[test]
    fn a_burst_on_the_floor_pushes_even_when_the_hit_is_rounded_into_the_block() {
        let (mut world, _, wall) = arrow_range();
        let charge = "minecraft:wind_charge_projectile";
        let burst = ProjectileBurst {
            power: 1.2,
            knockback_scaling: 1.22,
            level_event: None,
            sound: None,
            sound_range: 0.0,
        };
        let definition = ProjectileDefinition { burst: Some(burst), ..arrow() };
        world.resource_mut::<Projectiles>().definitions.insert(charge.to_owned(), definition);
        world.init_resource::<bevy_ecs::message::Messages<LevelEventRequest>>();
        world.init_resource::<bevy_ecs::message::Messages<PlaySoundRequest>>();
        let block = world.resource::<BlockRegistry>().get_block_id("minecraft:stone").unwrap();
        let stander = world
            .spawn((
                Transform::at(Vec3::new(8.5, 21.0, 8.5)),
                DimensionId(0),
                Health::default(),
                crate::actor::physics::Physics::new(0.6, 1.8, 0.0, 0.0),
            ))
            .id();
        let projectile = world.spawn_empty().id();
        world.write_message(ProjectileHit {
            projectile,
            identifier: charge.to_owned(),
            owner: None,
            item: ItemStack::default(),
            dimension: DimensionId(0),
            position: Vec3::new(8.5, 20.99999, 8.5),
            velocity: Vec3::NEG_Y,
            age: 1,
            target: ProjectileTarget::Block {
                position: IVec3::new(wall.x, wall.y, wall.z),
                block,
            },
        });
        world.run_system_once(reach_of_bursts.pipe(ask_targets)).unwrap();
        world.run_system_once(burst_on_hit).unwrap();
        assert!(world.get::<Transform>(stander).unwrap().velocity.y > 0.5);
    }

    #[test]
    fn a_stuck_arrow_falls_once_its_block_is_gone() {
        let (mut world, level, wall) = arrow_range();
        let air = world.resource::<BlockRegistry>().get_block_id("minecraft:air").unwrap();
        let projectile = shoot(&mut world, level);
        tick_at(&mut world, 5);
        let stuck_at = world.get::<Transform>(projectile).unwrap().position;
        assert!(world.get::<Projectile>(projectile).unwrap().stuck.is_some());
        assert!((stuck_at.x - 8.0).abs() < 0.001, "{stuck_at}");

        assert!(world.get_mut::<crate::level::generator::dimension::Dimension>(level).unwrap().set_block(wall, 0, air));
        tick_at(&mut world, 5);
        assert!(world.get::<Projectile>(projectile).unwrap().stuck.is_none());
        let now = world.get::<Transform>(projectile).unwrap().position;
        assert!(now.y < stuck_at.y - 0.2 && now.x == stuck_at.x, "{now}");

        tick_at(&mut world, 60);
        let landed = world.get::<Transform>(projectile).unwrap().position;
        assert!(world.get::<Projectile>(projectile).unwrap().stuck.is_some(), "{landed}");
        assert_eq!(landed.y.fract(), 0.0);
    }

    fn arrow() -> ProjectileDefinition {
        ProjectileDefinition {
            gravity: 0.05,
            inertia: 0.99,
            liquid_inertia: 0.6,
            stick_ticks: Some(20),
            damage: Some(ProjectileDamage {
                base: 0.0,
                per_speed: 2.0,
                ceil: true,
                bonuses: Vec::new(),
                knockback: true,
                critical: None,
            }),
            burst: None,
            bobber: None,
            bounce: None,
            retrieval: None,
            size: None,
            explode: None,
            reflect_on_hurt: None,
            teleport: None,
            experience: None,
            hit_sound: None,
            hit_ground_sound: None,
            hit_sound_from_projectile: false,
        }
    }

    #[test]
    fn the_fireball_flies_without_drag_and_explodes_with_fire() {
        let projectiles = sync::vanilla_projectiles();
        let fireball = &projectiles.definitions[FIREBALL];
        let velocity = Vec3::new(0.3, -0.2, 0.1);
        assert_eq!(fireball.next_velocity(velocity, false), velocity);
        assert_eq!(fireball.next_velocity(velocity, true), velocity);
        assert_eq!(
            fireball.explode,
            Some(ProjectileExplosion {
                power: 1.0,
                causes_fire: true,
                breaks_blocks: true,
            })
        );
        assert_eq!(fireball.reflect_on_hurt, Some(Reflection { immunity_ticks: 0 }));
        let impact = fireball.damage.as_ref().unwrap();
        assert_eq!(impact.amount(velocity, 0), 6.0);
        assert!(!impact.knockback);
        assert_eq!(fireball.size, Some([1.0, 1.0]));
    }

    #[test]
    fn a_fireball_explodes_with_the_blast_it_was_launched_with() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(sync::vanilla_projectiles());
        world.init_resource::<Messages<ProjectileHit>>();
        world.init_resource::<Messages<ExplosionRequest>>();
        let launched = world
            .spawn(ProjectileBlast {
                power: 3.0,
                damage_scaling: 0.5,
                knockback_scaling: 2.0,
            })
            .id();
        let plain = world.spawn_empty().id();
        for projectile in [launched, plain] {
            world.write_message(ProjectileHit {
                projectile,
                identifier: FIREBALL.to_owned(),
                owner: None,
                item: ItemStack::default(),
                dimension: DimensionId(0),
                position: Vec3::ZERO,
                velocity: Vec3::ZERO,
                age: 0,
                target: ProjectileTarget::Actor(projectile),
            });
        }
        world.run_system_once(explode_on_hit).unwrap();
        let blasts: Vec<(f32, f32, f32)> = world
            .resource_mut::<Messages<ExplosionRequest>>()
            .drain()
            .map(|request| (request.radius, request.damage_scaling, request.knockback_scaling))
            .collect();
        assert_eq!(blasts, vec![(3.0, 0.5, 2.0), (1.0, 1.0, 1.0)]);
    }

    #[test]
    fn the_ender_pearl_is_thrown_with_a_cooldown_and_teleports_its_owner() {
        let projectiles = sync::vanilla_projectiles();
        let pearl = &projectiles.definitions["minecraft:ender_pearl"];
        assert_eq!(
            pearl.teleport,
            Some(ProjectileTeleport {
                owner_damage: 5.0,
                particle_event: 2013,
                sound_event: 1032
            })
        );
        assert_eq!(pearl.gravity, 0.03);
        let launcher = &projectiles.launchers["minecraft:ender_pearl"];
        assert_eq!(launcher.projectile, "minecraft:ender_pearl");
        assert_eq!(launcher.cooldown, 20);
        assert_eq!(launcher.speed(None), Some(1.5));
    }

    #[test]
    fn a_hit_plays_the_entity_or_ground_sound_and_falls_back_to_the_entity_sound() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(sync::vanilla_projectiles());
        world.init_resource::<Messages<ProjectileHit>>();
        world.init_resource::<Messages<LevelSoundRequest>>();
        let target = world.spawn_empty().id();
        let projectile = world.spawn_empty().id();
        let block = ProjectileTarget::Block {
            position: IVec3::ZERO,
            block: BlockId(0),
        };
        for (identifier, target) in [
            ("minecraft:arrow", ProjectileTarget::Actor(target)),
            ("minecraft:arrow", block),
            ("minecraft:thrown_trident", block),
            ("minecraft:snowball", ProjectileTarget::Actor(target)),
        ] {
            world.write_message(ProjectileHit {
                projectile,
                identifier: identifier.to_owned(),
                owner: None,
                item: ItemStack::default(),
                dimension: DimensionId(0),
                position: Vec3::ONE,
                velocity: Vec3::ZERO,
                age: 0,
                target,
            });
        }
        world.run_system_once(play_hit_sounds).unwrap();
        let names: Vec<String> = world.resource_mut::<Messages<LevelSoundRequest>>().drain().map(|sound| sound.name.to_string()).collect();
        assert_eq!(names, vec!["bow.hit", "bow.hit", "item.trident.hit_ground"]);
    }

    #[test]
    fn only_the_abstract_arrows_stick_in_blocks_so_only_they_make_targets_linger() {
        let projectiles = super::sync::vanilla_projectiles();
        let mut sticking: Vec<&str> = projectiles
            .definitions
            .iter()
            .filter(|(_, definition)| definition.stick_ticks.is_some())
            .map(|(name, _)| name.as_str())
            .collect();
        sticking.sort_unstable();
        assert_eq!(sticking, ["minecraft:arrow", "minecraft:thrown_trident"]);
    }

    #[test]
    fn a_block_hit_strikes_the_block_and_sticking_projectiles_linger() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(sync::vanilla_projectiles());
        world.init_resource::<Messages<ProjectileHit>>();
        world.init_resource::<Messages<BlockStruck>>();
        let target = world.spawn_empty().id();
        let projectile = world.spawn_empty().id();
        for (identifier, target) in [
            (
                "minecraft:arrow",
                ProjectileTarget::Block {
                    position: IVec3::new(1, 2, 3),
                    block: BlockId(0),
                },
            ),
            (
                "minecraft:snowball",
                ProjectileTarget::Block {
                    position: IVec3::new(4, 5, 6),
                    block: BlockId(0),
                },
            ),
            ("minecraft:arrow", ProjectileTarget::Actor(target)),
        ] {
            world.write_message(ProjectileHit {
                projectile,
                identifier: identifier.to_owned(),
                owner: None,
                item: ItemStack::default(),
                dimension: DimensionId(0),
                position: Vec3::ONE,
                velocity: Vec3::ZERO,
                age: 0,
                target,
            });
        }
        world.run_system_once(strike_blocks).unwrap();
        let struck: Vec<BlockStruck> = world.resource_mut::<Messages<BlockStruck>>().drain().collect();
        assert_eq!(
            struck.iter().map(|strike| (strike.position, strike.lingers)).collect::<Vec<_>>(),
            vec![(IVec3::new(1, 2, 3), true), (IVec3::new(4, 5, 6), false)]
        );
    }

    #[test]
    fn an_ice_ball_breaks_with_its_own_land_sound() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(sync::vanilla_projectiles());
        world.init_resource::<Messages<ProjectileHit>>();
        world.init_resource::<Messages<LevelSoundRequest>>();
        let projectile = world.spawn(ActorId { runtime_id: 7, unique_id: 7 }).id();
        world.write_message(ProjectileHit {
            projectile,
            identifier: "minecraft:ice_ball".to_owned(),
            owner: None,
            item: ItemStack::default(),
            dimension: DimensionId(0),
            position: Vec3::ONE,
            velocity: Vec3::ZERO,
            age: 0,
            target: ProjectileTarget::Block {
                position: IVec3::ZERO,
                block: BlockId(0),
            },
        });
        world.run_system_once(play_hit_sounds).unwrap();
        let sounds: Vec<LevelSoundRequest> = world.resource_mut::<Messages<LevelSoundRequest>>().drain().collect();
        assert_eq!(sounds.len(), 1);
        assert_eq!(sounds[0].name.as_ref(), "land");
        assert_eq!(
            sounds[0].source,
            Some(SoundSource {
                identifier: "minecraft:ice_ball".into(),
                unique_id: 7
            })
        );
    }

    #[test]
    fn a_hit_teleports_the_owner_to_the_impact_and_hurts_it_once() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(sync::vanilla_projectiles());
        world.init_resource::<DamageIds>();
        world.init_resource::<Messages<ProjectileHit>>();
        world.init_resource::<Messages<DamageRequest>>();
        world.init_resource::<Messages<LevelEventRequest>>();
        let owner = world.spawn((Transform::default(), DimensionId(0))).id();
        let elsewhere = world.spawn((Transform::default(), DimensionId(1))).id();
        let impact = Vec3::new(4.0, 70.0, -3.0);
        for (identifier, owner, dimension) in [
            ("minecraft:ender_pearl", owner, DimensionId(0)),
            ("minecraft:snowball", owner, DimensionId(0)),
            ("minecraft:ender_pearl", elsewhere, DimensionId(0)),
        ] {
            world.write_message(ProjectileHit {
                projectile: owner,
                identifier: identifier.to_owned(),
                owner: Some(owner),
                item: ItemStack::default(),
                dimension,
                position: impact,
                velocity: Vec3::ZERO,
                age: 0,
                target: ProjectileTarget::Actor(owner),
            });
        }
        world.run_system_once(teleport_on_hit).unwrap();
        assert_eq!(world.get::<Transform>(owner).unwrap().position, impact);
        assert_eq!(world.get::<Transform>(elsewhere).unwrap().position, Vec3::ZERO);
        let requests: Vec<(Entity, f32, DamageSource)> = world
            .resource_mut::<Messages<DamageRequest>>()
            .drain()
            .map(|request| (request.entity, request.amount, request.source))
            .collect();
        assert_eq!(requests, vec![(owner, 5.0, DamageSource::Fall)]);
        let events: Vec<(i32, Vec3)> = world.resource_mut::<Messages<LevelEventRequest>>().drain().map(|event| (event.event_id, event.position)).collect();
        assert_eq!(events, vec![(2013, impact), (1032, Vec3::ZERO), (1032, impact)]);
    }

    #[test]
    fn projectiles_pass_through_absent_actors_and_spectators() {
        use crate::actor::locomotion::MobMovement;
        use crate::actor::viewers::Absent;
        let mut world = bevy_ecs::world::World::new();
        let body = |z: f32| (Transform::at(Vec3::new(0.5, 64.0, z)), MobMovement::new(0.6, 1.8, 0.2, 0.0), Health::default(), DimensionId(0));
        world.spawn((body(2.0), Absent));
        world.spawn((body(4.0), Gamemode::Spectator));
        let target = world.spawn(body(6.0)).id();
        let hit = world
            .run_system_once(|targets: Query<Target, TargetFilter>| actor_hit(&targets, |_| true, None, DimensionId(0), Vec3::new(0.5, 65.0, 0.0), Vec3::new(0.5, 65.0, 10.0)))
            .unwrap();
        assert_eq!(hit.map(|(_, entity)| entity), Some(target));
    }

    #[test]
    fn a_reflection_turns_the_projectile_to_unit_speed_along_the_look() {
        assert!((reflect(Vec3::new(0.0, 0.0, 3.0)) - Vec3::Z).length() < 1e-6);
        assert_eq!(reflect(Vec3::ZERO), Vec3::ZERO);
    }

    #[test]
    fn flight_slows_then_pulls_down_and_slows_harder_in_water() {
        let air = arrow().next_velocity(Vec3::new(1.0, 1.0, 0.0), false);
        let water = arrow().next_velocity(Vec3::new(1.0, 0.0, 0.0), true);
        assert!((air.y - (0.99 - 0.05)).abs() < 1e-6);
        assert!(air.x > water.x && water.y == -0.05);
    }

    #[test]
    fn a_draw_must_be_long_enough_and_peaks_at_full() {
        let draw = Draw {
            min_ticks: 3,
            full_ticks: 20,
            scales_power: true,
        };
        assert_eq!(draw.charge(2), None);
        assert_eq!(draw.charge(20), Some(1.0));
        assert_eq!(draw.charge(60), Some(1.0));
        assert!(draw.charge(10).unwrap() < 1.0);
        assert!(!draw.is_full(19) && draw.is_full(20) && draw.is_full(60));
        assert!(!Draw { scales_power: false, ..draw }.is_full(60));
    }

    #[test]
    fn launchers_fire_on_press_or_on_release() {
        let thrown = Launcher {
            projectile: "minecraft:snowball".into(),
            power: 1.5,
            draw: None,
            ammunition: None,
            cooldown: 0,
            cooldown_category: None,
            pitch_offset: 0.0,
            spawn_offset: [0.0; 3],
            uncertainty: 1.0,
            toggle: None,
            durability: 0,
            melee_wear: 0,
            release_sound: None,
            release_sound_from_projectile: false,
            riptide: None,
            enchantments: None,
        };
        let drawn = Launcher {
            draw: Some(Draw {
                min_ticks: 3,
                full_ticks: 20,
                scales_power: true,
            }),
            ..thrown.clone()
        };
        assert!(thrown.fires_on(ItemUseKind::Start) && !thrown.fires_on(ItemUseKind::Release));
        assert!(drawn.fires_on(ItemUseKind::Release) && !drawn.fires_on(ItemUseKind::Start));
        assert_eq!(thrown.speed(None), Some(1.5));
        assert_eq!(drawn.speed(None), None);
        assert_eq!(drawn.speed(Some(40)), Some(1.5));
    }

    #[test]
    fn a_launch_is_once_per_tick_and_waits_for_its_cooldown() {
        let mut cooldowns = LaunchCooldowns::default();
        assert!(cooldowns.ready("wind_charge", 10));
        cooldowns.start("wind_charge", 10, 10);
        assert!(!cooldowns.ready("snowball", 10));
        assert!(cooldowns.ready("snowball", 11));
        assert!(!cooldowns.ready("wind_charge", 19));
        assert!(cooldowns.ready("wind_charge", 20));
    }

    #[test]
    fn looking_straight_ahead_faces_positive_z() {
        assert!(look_direction(Vec2::ZERO).abs_diff_eq(Vec3::Z, 1e-6));
        assert!(look_direction(Vec2::new(-90.0, 0.0)).abs_diff_eq(Vec3::Y, 1e-6));
    }

    #[test]
    fn a_segment_finds_the_nearest_face_of_a_box() {
        let t = segment_aabb(Vec3::new(-1.0, 0.5, 0.5), Vec3::new(2.0, 0.5, 0.5), Vec3::ZERO, Vec3::ONE);
        assert_eq!(t, Some(1.0 / 3.0));
        assert_eq!(segment_aabb(Vec3::new(-1.0, 2.0, 0.5), Vec3::new(2.0, 2.0, 0.5), Vec3::ZERO, Vec3::ONE), None);
    }

    #[test]
    fn a_burst_weakens_with_distance_up_to_twice_its_power() {
        let burst = ProjectileBurst {
            power: 1.2,
            knockback_scaling: 1.22,
            level_event: None,
            sound: None,
            sound_range: 0.0,
        };
        assert_eq!(burst.impact(0.0, 1.0), Some(1.22));
        assert!((burst.impact(1.2, 1.0).unwrap() - 0.61).abs() < 1e-6);
        assert_eq!(burst.impact(1.2, 0.0), Some(0.0));
        assert_eq!(burst.impact(2.5, 1.0), None);
    }

    #[test]
    fn arrow_damage_grows_with_speed_and_rounds_up() {
        let damage = arrow().damage.unwrap();
        assert_eq!(damage.amount(Vec3::ZERO, 0), 0.0);
        assert_eq!(damage.amount(Vec3::new(3.0, 0.0, 0.0), 0), 6.0);
        assert_eq!(damage.amount(Vec3::new(2.9, 0.0, 0.0), 0), 6.0);
        assert_eq!(damage.amount(Vec3::new(3.0, 0.0, 0.0), 1), 9.0);
        assert_eq!(damage.amount(Vec3::new(3.0, 0.0, 0.0), 5), 15.0);
        let fixed = ProjectileDamage {
            base: 1.0,
            per_speed: 0.0,
            ceil: false,
            bonuses: Vec::new(),
            knockback: true,
            critical: None,
        };
        assert_eq!(fixed.amount(Vec3::new(1.5, 0.0, 0.0), 0), 1.0);
    }

    #[test]
    fn a_critical_roll_adds_up_to_half_the_damage_plus_two_within_the_bounds() {
        let critical = CriticalDamage { max: 20.0, min: 0.0 };
        assert_eq!(critical.apply(6.0, 0.0), 6.0);
        assert_eq!(critical.apply(6.0, 0.5), 8.5);
        assert_eq!(critical.apply(6.0, 1.0), 11.0);
        let bounded = CriticalDamage { max: 10.0, min: 9.0 };
        assert_eq!(bounded.apply(6.0, 1.0), 10.0);
        assert_eq!(bounded.apply(6.0, 0.2), 9.0);
        assert_eq!(bounded.apply(6.0, 0.7), 9.5);
    }

    #[test]
    fn a_registered_motion_replaces_the_definition_physics() {
        let mut projectiles = Projectiles::default();
        let definition = arrow();
        let velocity = Vec3::new(1.0, 0.0, 0.0);
        assert_eq!(projectiles.next_velocity("minecraft:arrow", &definition, velocity, false), definition.next_velocity(velocity, false));
        projectiles.motions.insert("minecraft:arrow".to_owned(), |velocity, _| velocity * 2.0);
        assert_eq!(projectiles.next_velocity("minecraft:arrow", &definition, velocity, false), Vec3::new(2.0, 0.0, 0.0));
    }

    #[test]
    fn spread_adds_gaussian_noise_scaled_by_uncertainty_to_the_unit_direction() {
        let launcher = Launcher {
            projectile: "minecraft:arrow".into(),
            power: 3.0,
            draw: None,
            ammunition: None,
            cooldown: 0,
            cooldown_category: None,
            pitch_offset: 0.0,
            spawn_offset: [0.0; 3],
            uncertainty: 2.0,
            toggle: None,
            durability: 0,
            melee_wear: 0,
            release_sound: None,
            release_sound_from_projectile: false,
            riptide: None,
            enchantments: None,
        };
        let spread = launcher.spread(Vec3::new(0.0, 0.0, 4.0), || 1.0);
        assert!(spread.abs_diff_eq(Vec3::new(0.015, 0.015, 1.015), 1e-6));
        assert_eq!(launcher.spread(Vec3::ZERO, || 0.0), Vec3::ZERO);
    }

    #[test]
    fn the_pack_offset_rotates_with_the_owner_yaw() {
        let offset = Vec3::new(1.0, -0.1, 0.0);
        assert!(rotated_offset(offset, 0.0).abs_diff_eq(offset, 1e-6));
        assert!(rotated_offset(offset, 90.0).abs_diff_eq(Vec3::new(0.0, -0.1, -1.0), 1e-6));
    }

    #[test]
    fn the_pack_offset_uses_the_negated_yaw() {
        let offset = Vec3::new(1.0, 0.0, 0.0);
        assert!(rotated_offset(offset, -90.0).abs_diff_eq(Vec3::new(0.0, 0.0, 1.0), 1e-6));
    }

    #[test]
    fn the_angle_offset_tilts_the_pitch_scaled_by_its_cosine() {
        let potion = Launcher {
            projectile: "minecraft:splash_potion".into(),
            power: 0.5,
            draw: None,
            ammunition: None,
            cooldown: 0,
            cooldown_category: None,
            pitch_offset: -20.0,
            spawn_offset: [0.0; 3],
            uncertainty: 1.0,
            toggle: None,
            durability: 0,
            melee_wear: 0,
            release_sound: None,
            release_sound_from_projectile: false,
            riptide: None,
            enchantments: None,
        };
        assert!(potion.aim(Vec2::ZERO).abs_diff_eq(look_direction(Vec2::new(-20.0, 0.0)), 1e-6));
        let tilted = potion.aim(Vec2::new(60.0, 30.0));
        let expected = look_direction(Vec2::new(60.0 - 20.0 * 60.0f32.to_radians().cos(), 30.0));
        assert!(tilted.abs_diff_eq(expected, 1e-6));
    }

    #[test]
    fn the_gaussian_source_is_centred_and_unit_spread() {
        let mut rng = AiRng::new(42);
        let samples: Vec<f32> = (0..20000).map(|_| rng.gaussian()).collect();
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        let variance = samples.iter().map(|sample| (sample - mean).powi(2)).sum::<f32>() / samples.len() as f32;
        assert!(mean.abs() < 0.05);
        assert!((variance - 1.0).abs() < 0.08);
    }
}
