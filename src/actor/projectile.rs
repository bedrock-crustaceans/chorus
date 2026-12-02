use crate::Tick;
use crate::actor::physics::{BlockCollision, Physics};
use crate::actor::viewers::{ActorSet, Despawn, Viewers, update_viewers};
use crate::block::tick::liquid_of;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::LevelEventMessage;
use crate::level::{DimensionId, Level};
use crate::player::fall::FallTracker;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSet, DamageSource, Dead, Health};
use crate::player::item_use::{ItemUseKind, ItemUseMessage};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH, Player, PlayerImpulseMessage};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::{InventoryChangedMessage, PlayerInventory};
use crate::server_auth::movement::AuthoritativeMovement;
use crate::world::presentation::{Audience, PlaySoundMessage};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{IVec3, Vec2, Vec3};
use serde::Deserialize;
use std::collections::HashMap;

const TICKS_PER_SECOND: f32 = 20.0;
const SPAWN_AHEAD: f32 = 0.4;
const LEVEL_VERTICAL_SPEED: f32 = 0.05;

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileDamage {
    pub per_speed: f32,
    pub min: f32,
    pub max: f32,
}

impl ProjectileDamage {
    pub fn amount(&self, velocity: Vec3) -> f32 {
        (velocity.length() * self.per_speed).clamp(self.min, self.max)
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileDefinition {
    pub gravity: f32,
    pub inertia: f32,
    pub liquid_inertia: f32,
    pub lifetime: u32,
    #[serde(default)]
    pub stick_ticks: Option<u32>,
    #[serde(default)]
    pub damage: Option<ProjectileDamage>,
    #[serde(default)]
    pub burst: Option<ProjectileBurst>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectileBurst {
    pub radius: f32,
    pub knockback: f32,
    pub lift: f32,
    #[serde(default)]
    pub level_event: Option<i32>,
    #[serde(default)]
    pub sound: Option<String>,
    #[serde(default)]
    pub sound_range: f32,
}

impl ProjectileBurst {
    pub fn push(&self, center: Vec3, feet: Vec3) -> Vec3 {
        Vec3::new((feet.x - center.x) * self.knockback, self.lift, (feet.z - center.z) * self.knockback)
    }
}

impl ProjectileDefinition {
    pub fn next_velocity(&self, velocity: Vec3, in_liquid: bool) -> Vec3 {
        let inertia = if in_liquid { self.liquid_inertia } else { self.inertia };
        Vec3::new(velocity.x * inertia, (velocity.y - self.gravity) * inertia, velocity.z * inertia)
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Draw {
    pub min_ticks: u32,
    pub full_ticks: u32,
}

impl Draw {
    pub fn charge(&self, held_ticks: u32) -> Option<f32> {
        if held_ticks < self.min_ticks {
            return None;
        }
        let progress = (held_ticks as f32 / self.full_ticks.max(1) as f32).min(1.0);
        Some((progress * progress + 2.0 * progress) / 3.0)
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
    pub offset: Option<[f32; 3]>,
}

impl Launcher {
    pub fn from_components(items: &ItemRegistry, id: i16) -> Option<Self> {
        let (throwable, projectile) = (items.throwable(id)?, items.projectile(id)?);
        let cooldown = items.cooldown(id);
        let draw = throwable.scale_power_by_draw_duration.then_some(Draw {
            min_ticks: (throwable.min_draw_duration * TICKS_PER_SECOND) as u32,
            full_ticks: (throwable.max_draw_duration * TICKS_PER_SECOND) as u32,
        });
        Some(Self {
            projectile: projectile.entity,
            power: throwable.launch_power_scale.min(throwable.max_launch_power),
            draw,
            ammunition: None,
            cooldown: cooldown.as_ref().map_or(0, |cooldown| (cooldown.duration * TICKS_PER_SECOND).round() as u32),
            cooldown_category: cooldown.map(|cooldown| cooldown.category).filter(|category| !category.is_empty()),
            pitch_offset: 0.0,
            offset: None,
        })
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

    pub fn origin(&self, eye: Vec3, direction: Vec3) -> Vec3 {
        match self.offset {
            Some(offset) => eye + Vec3::from_array(offset),
            None => eye + direction * SPAWN_AHEAD,
        }
    }
}

pub type ProjectileMotion = fn(Vec3, bool) -> Vec3;

#[derive(Resource, Default, Clone, Debug)]
pub struct Projectiles {
    pub definitions: HashMap<String, ProjectileDefinition>,
    pub launchers: HashMap<String, Launcher>,
    pub motions: HashMap<String, ProjectileMotion>,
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
}

#[derive(Component, Clone, Debug)]
pub struct Projectile {
    pub identifier: String,
    pub owner: Option<Entity>,
    pub item: ItemStack,
    pub age: u32,
    pub stuck: Option<u32>,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProjectileTarget {
    Block { position: IVec3, block: i32 },
    Actor(Entity),
    Expired,
}

#[derive(Message, Clone, Debug)]
pub struct ProjectileHitMessage {
    pub projectile: Entity,
    pub identifier: String,
    pub owner: Option<Entity>,
    pub item: ItemStack,
    pub dimension: i32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub target: ProjectileTarget,
}

#[derive(Message, Clone, Debug)]
pub struct ProjectileLaunchedMessage {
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

pub fn raycast_blocks(collision: &BlockCollision, from: Vec3, to: Vec3) -> Option<(f32, IVec3, i32)> {
    let min = from.min(to).floor().as_ivec3() - IVec3::ONE;
    let max = from.max(to).ceil().as_ivec3() + IVec3::ONE;
    let mut best: Option<(f32, IVec3, i32)> = None;
    for x in min.x..=max.x {
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                let position = IVec3::new(x, y, z);
                let Some((low, high)) = collision.collision_box(position) else { continue };
                let Some(t) = segment_aabb(from, to, low, high) else { continue };
                if best.is_some_and(|(closest, ..)| closest <= t) {
                    continue;
                }
                if let Some(block) = collision.level.get_block(collision.dimension, x, y, z, 0) {
                    best = Some((t, position, block));
                }
            }
        }
    }
    best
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

fn find_ammunition(inventory: &PlayerInventory, id: i16) -> Option<ItemStack> {
    inventory
        .main()
        .slots()
        .iter()
        .find(|stack| stack.id == id && stack.count > 0)
        .map(|stack| ItemStack { count: 1, ..stack.clone() })
}

#[allow(clippy::too_many_arguments)]
pub fn launch_projectiles(
    mut uses: MessageReader<ItemUseMessage>,
    mut shooters: Query<Shooter, With<Player>>,
    projectiles: Res<Projectiles>,
    items: Res<ItemRegistry>,
    mut server_state: ResMut<ServerState>,
    mut changed: MessageWriter<InventoryChangedMessage>,
    mut launched: MessageWriter<ProjectileLaunchedMessage>,
    mut commands: Commands,
) {
    let now = server_state.tick();
    for message in uses.read() {
        let Some(launcher) = projectiles.launcher(&items, message.item) else { continue };
        if !launcher.fires_on(message.kind) || !projectiles.definitions.contains_key(&launcher.projectile) {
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
        let consumes = *gamemode != Gamemode::Creative;
        let ammunition = launcher.ammunition.as_deref().map(|identifier| items.get(identifier));
        let item = match ammunition {
            Some(None) => continue,
            Some(Some(id)) if consumes => take_ammunition(&mut inventory, id, message.slot as usize),
            Some(Some(id)) => find_ammunition(&inventory, id).or(Some(ItemStack { id, count: 1, ..ItemStack::default() })),
            None if consumes => take_ammunition(&mut inventory, message.item, message.slot as usize),
            None => Some(ItemStack {
                count: 1,
                ..inventory.held_item().clone()
            }),
        };
        let Some(item) = item else { continue };
        if consumes {
            changed.write(InventoryChangedMessage { entity: message.entity });
        }
        cooldowns.start(&category, launcher.cooldown, now);

        let aim = Vec2::new(transform.rotation.x + launcher.pitch_offset, transform.rotation.y);
        let direction = look_direction(aim);
        let velocity = direction * speed;
        let actor = ActorId {
            unique_id: server_state.get_unique_id(),
            runtime_id: server_state.get_runtime_id(),
        };
        let projectile = commands
            .spawn((
                Projectile {
                    identifier: launcher.projectile.clone(),
                    owner: Some(message.entity),
                    item,
                    age: 0,
                    stuck: None,
                },
                actor,
                Transform {
                    position: launcher.origin(transform.position, direction),
                    velocity,
                    rotation: rotation_for_velocity(velocity, transform.rotation.y),
                },
                DimensionId(dimension.0),
                Viewers::default(),
            ))
            .id();
        launched.write(ProjectileLaunchedMessage {
            projectile,
            identifier: launcher.projectile,
            owner: message.entity,
        });
    }
}

type Target = (Entity, &'static Transform, &'static DimensionId, Option<&'static Physics>, Has<Player>, Option<&'static Gamemode>);
type TargetFilter = (With<Health>, Without<Dead>, Without<Projectile>);

fn actor_hit(targets: &Query<Target, TargetFilter>, owner: Option<Entity>, dimension: i32, from: Vec3, to: Vec3) -> Option<(f32, Entity)> {
    targets
        .iter()
        .filter(|(entity, _, target_dimension, _, _, gamemode)| Some(*entity) != owner && target_dimension.0 == dimension && gamemode.is_none_or(|mode| mode.visible()))
        .filter_map(|(entity, transform, _, physics, is_player, _)| {
            let (feet, width, height) = match (is_player, physics) {
                (true, _) => (transform.position - Vec3::Y * PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PLAYER_HEIGHT),
                (false, Some(physics)) => (transform.position, physics.width, physics.height),
                (false, None) => return None,
            };
            let (min, max) = body_box(feet, width, height);
            segment_aabb(from, to, min, max).map(|t| (t, entity))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

#[allow(clippy::type_complexity)]
pub fn tick_projectiles(
    mut projectiles: Query<(Entity, &mut Projectile, &mut Transform, &DimensionId), Without<Despawn>>,
    targets: Query<Target, TargetFilter>,
    definitions: Res<Projectiles>,
    level: Option<Res<Level>>,
    blocks: Res<BlockRegistry>,
    mut hits: MessageWriter<ProjectileHitMessage>,
    mut commands: Commands,
) {
    let Some(level) = level else { return };
    for (entity, mut projectile, mut transform, dimension) in &mut projectiles {
        let Some(definition) = definitions.definitions.get(&projectile.identifier) else {
            commands.entity(entity).insert(Despawn);
            continue;
        };
        if let Some(stuck) = projectile.stuck.as_mut() {
            *stuck = stuck.saturating_sub(1);
            if *stuck == 0 {
                commands.entity(entity).insert(Despawn);
            }
            continue;
        }
        projectile.age += 1;
        let from = transform.position;
        let cell = from.floor().as_ivec3();
        let in_liquid = level.get_block(dimension.0, cell.x, cell.y, cell.z, 0).is_some_and(|block| liquid_of(&blocks, block).is_some());
        let velocity = definitions.next_velocity(&projectile.identifier, definition, transform.velocity, in_liquid);
        let to = from + velocity;
        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: dimension.0,
            air: blocks.get_block_id("minecraft:air"),
            moving: None,
        };
        let block = raycast_blocks(&collision, from, to);
        let actor = actor_hit(&targets, projectile.owner, dimension.0, from, to);
        let hit = match (block, actor) {
            (Some((block_t, position, id)), Some((actor_t, _))) if block_t <= actor_t => Some((block_t, ProjectileTarget::Block { position, block: id })),
            (_, Some((t, target))) => Some((t, ProjectileTarget::Actor(target))),
            (Some((t, position, id)), None) => Some((t, ProjectileTarget::Block { position, block: id })),
            (None, None) => None,
        };
        let expired = hit.is_none() && projectile.age >= definition.lifetime;
        let target = match hit {
            Some((t, target)) => {
                transform.position = from.lerp(to, t);
                transform.velocity = Vec3::ZERO;
                match (target, definition.stick_ticks) {
                    (ProjectileTarget::Block { .. }, Some(ticks)) => projectile.stuck = Some(ticks.max(1)),
                    _ => {
                        commands.entity(entity).insert(Despawn);
                    }
                }
                target
            }
            None if expired => {
                transform.position = to;
                commands.entity(entity).insert(Despawn);
                ProjectileTarget::Expired
            }
            None => {
                transform.position = to;
                transform.velocity = velocity;
                transform.rotation = rotation_for_velocity(velocity, transform.rotation.y);
                continue;
            }
        };
        hits.write(ProjectileHitMessage {
            projectile: entity,
            identifier: projectile.identifier.clone(),
            owner: projectile.owner,
            item: projectile.item.clone(),
            dimension: dimension.0,
            position: transform.position,
            velocity,
            target,
        });
    }
}

pub fn damage_on_hit(mut hits: MessageReader<ProjectileHitMessage>, definitions: Res<Projectiles>, mut ids: ResMut<DamageIds>, mut requests: MessageWriter<DamageRequest>) {
    for hit in hits.read() {
        let ProjectileTarget::Actor(target) = hit.target else { continue };
        let Some(damage) = definitions.definitions.get(&hit.identifier).and_then(|definition| definition.damage.as_ref()) else {
            continue;
        };
        requests.write(DamageRequest::new(ids.allocate(), target, damage.amount(hit.velocity), DamageSource::Projectile(hit.owner)).pushed_along(hit.velocity));
    }
}

type Pushed = (
    Entity,
    &'static mut Transform,
    &'static DimensionId,
    Option<&'static Physics>,
    Has<Player>,
    Option<&'static Gamemode>,
    Option<&'static mut AuthoritativeMovement>,
    Option<&'static mut FallTracker>,
);

#[allow(clippy::too_many_arguments)]
pub fn burst_on_hit(
    mut hits: MessageReader<ProjectileHitMessage>,
    definitions: Res<Projectiles>,
    mut pushed: Query<Pushed, (Without<Dead>, Without<Projectile>)>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    mut events: MessageWriter<LevelEventMessage>,
    mut sounds: MessageWriter<PlaySoundMessage>,
) {
    for hit in hits.read() {
        if hit.target == ProjectileTarget::Expired {
            continue;
        }
        let Some(burst) = definitions.definitions.get(&hit.identifier).and_then(|definition| definition.burst.as_ref()) else {
            continue;
        };
        if let Some(event_id) = burst.level_event {
            events.write(LevelEventMessage {
                dimension_id: hit.dimension,
                event_id,
                position: hit.position,
                data: 0,
            });
        }
        if let Some(sound) = &burst.sound {
            sounds.write(PlaySoundMessage::new(
                Audience::Nearby {
                    dimension: hit.dimension,
                    radius: burst.sound_range,
                },
                sound.clone(),
                hit.position,
            ));
        }
        let direct = match hit.target {
            ProjectileTarget::Actor(entity) => Some(entity),
            _ => None,
        };
        for (entity, mut transform, dimension, physics, is_player, gamemode, movement, fall) in &mut pushed {
            if dimension.0 != hit.dimension || gamemode.is_some_and(|mode| !mode.visible()) {
                continue;
            }
            let (feet, width, height) = match (is_player, physics) {
                (true, _) => (transform.position - Vec3::Y * PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PLAYER_HEIGHT),
                (false, Some(physics)) => (transform.position, physics.width, physics.height),
                (false, None) => continue,
            };
            let (min, max) = body_box(feet, width, height);
            let reached = match direct {
                Some(target) => target == entity,
                None => hit.position.distance(hit.position.clamp(min, max)) < burst.radius,
            };
            if !reached {
                continue;
            }
            let velocity = burst.push(hit.position, feet);
            if let Some(mut fall) = fall {
                fall.reset();
            }
            if !is_player {
                transform.velocity = velocity;
                continue;
            }
            if let Some(mut movement) = movement {
                movement.set_knockback(velocity);
            }
            impulses.write(PlayerImpulseMessage { entity, velocity });
        }
    }
}

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Projectiles>()
            .add_message::<ItemUseMessage>()
            .add_message::<ProjectileHitMessage>()
            .add_message::<ProjectileLaunchedMessage>()
            .add_message::<InventoryChangedMessage>()
            .add_systems(Tick, (launch_projectiles, tick_projectiles).chain().in_set(ActorSet::Simulate).before(update_viewers))
            .add_systems(Tick, damage_on_hit.run_if(crate::GameFeatures::combat).in_set(DamageSet::Request).after(tick_projectiles))
            .add_systems(Tick, burst_on_hit.after(tick_projectiles).in_set(ActorSet::Simulate).before(update_viewers));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrow() -> ProjectileDefinition {
        ProjectileDefinition {
            gravity: 0.05,
            inertia: 0.99,
            liquid_inertia: 0.6,
            lifetime: 1200,
            stick_ticks: Some(20),
            damage: Some(ProjectileDamage { per_speed: 2.0, min: 1.0, max: 10.0 }),
            burst: None,
        }
    }

    #[test]
    fn flight_pulls_down_and_slows_harder_in_liquid() {
        let air = arrow().next_velocity(Vec3::new(1.0, 0.0, 0.0), false);
        let water = arrow().next_velocity(Vec3::new(1.0, 0.0, 0.0), true);
        assert!(air.y < 0.0 && air.x > water.x);
    }

    #[test]
    fn a_draw_must_be_long_enough_and_peaks_at_full() {
        let draw = Draw { min_ticks: 3, full_ticks: 20 };
        assert_eq!(draw.charge(2), None);
        assert_eq!(draw.charge(20), Some(1.0));
        assert_eq!(draw.charge(60), Some(1.0));
        assert!(draw.charge(10).unwrap() < 1.0);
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
            offset: None,
        };
        let drawn = Launcher {
            draw: Some(Draw { min_ticks: 3, full_ticks: 20 }),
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
    fn a_burst_pushes_away_and_always_lifts() {
        let burst = ProjectileBurst {
            radius: 2.0,
            knockback: 0.2,
            lift: 0.6,
            level_event: None,
            sound: None,
            sound_range: 0.0,
        };
        assert_eq!(burst.push(Vec3::new(5.0, 64.0, 5.0), Vec3::new(5.0, 65.0, 5.0)), Vec3::new(0.0, 0.6, 0.0));
        let away = burst.push(Vec3::ZERO, Vec3::new(2.0, 0.0, -1.0));
        assert!(away.x > 0.0 && away.z < 0.0);
    }

    #[test]
    fn arrow_damage_grows_with_speed_within_its_bounds() {
        let damage = arrow().damage.unwrap();
        assert_eq!(damage.amount(Vec3::ZERO), 1.0);
        assert_eq!(damage.amount(Vec3::new(3.0, 0.0, 0.0)), 6.0);
        assert_eq!(damage.amount(Vec3::new(30.0, 0.0, 0.0)), 10.0);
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
}
