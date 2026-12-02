use crate::Tick;
use crate::actor::item::{block_drop, spawn_item};
use crate::actor::kind::{ActorFlag, ActorKind, SpawnContext, base_tag, read_spawn_context};
use crate::actor::locomotion::MobMovement;
use crate::actor::orb::ExperienceOrb;
use crate::actor::physics::Physics;
use crate::actor::viewers::Despawn;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block::component::interactable_component::InteractableComponent;
use crate::block::component::mineable_component::MineableComponent;
use crate::block::component::solid_component::SolidComponent;
use crate::block::tick::liquid_of;
use crate::block::tick::vanilla::liquid;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::level::level::Level;
use crate::level::{BlockUpdatedMessage, DimensionId, LevelSoundMessage};
use crate::player::PlayerImpulseMessage;
use crate::player::gamemode::Gamemode;
use crate::player::health::DamageSet;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, Health};
use crate::player::wear::{ItemWearMessage, WearTarget};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH, Player};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::server_auth::block::consume_held_item;
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::AuthoritativeMovement;
use crate::world::behavior::BlockUpdates;
use crate::world::block_entity::BlockEntitySystems;
use crate::world::interaction::BlockUseMessage;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component as EcsComponent, Entity, Has, Query, Res, ResMut, World};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet;

const RAY_GRID: i32 = 16;
const RAY_STEP: f32 = 0.3;
const AIR_DECAY: f32 = 0.225;
const RESISTANCE_PER_HARDNESS: f32 = 5.0;
const LIQUID_RESISTANCE: f32 = 100.0;
const HEIGHT_OFFSET: f32 = 0.5;
const DAMAGE_SCALING_EPSILON: f32 = 1.0e-5;
const SOUND_EXPLODE: &str = "explode";

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Ignition {
    pub dimension: i32,
    pub position: IVec3,
    pub explosive: ExplosiveComponent,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TntSystems;

pub struct TntPlugin;

impl Plugin for TntPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Ignition>()
            .add_message::<ExplosionMessage>()
            .add_message::<BlockUseMessage>()
            .add_message::<BlockUpdatedMessage>()
            .add_message::<LevelSoundMessage>()
            .add_message::<ItemWearMessage>()
            .add_systems(
                Tick,
                (light_with_items, light_ignitions, burn_fuses)
                    .chain()
                    .in_set(TntSystems)
                    .in_set(GameSet::Actors)
                    .after(BlockEntitySystems),
            )
            .add_systems(Tick, explode.in_set(DamageSet::Request).after(burn_fuses));
    }
}

fn explosive(blocks: &BlockRegistry, block: i32) -> Option<ExplosiveComponent> {
    blocks.component::<ExplosiveComponent>(block).copied()
}

fn ignites(blocks: &BlockRegistry, block: i32, item: &str) -> bool {
    blocks.component::<InteractableComponent>(block).is_some_and(|interactable| interactable.items.contains(&item))
}

#[derive(EcsComponent, Clone, Copy, Debug)]
pub struct PrimedTnt {
    pub fuse: u32,
    pub radius: f32,
}

const DEFAULT_FUSE: u32 = 80;
const DEFAULT_RADIUS: f32 = 4.0;
const PRIMED_IDENTIFIER: &str = "minecraft:tnt";
const PRIMED_SIZE: f32 = 0.98;
const PRIMED_GRAVITY: f32 = 0.04;
const PRIMED_DRAG: f32 = 0.98;
const HOP: f32 = 0.2;

fn spawn_primed_kind(commands: &mut Commands, context: SpawnContext) -> Entity {
    PRIMED_TNT
        .spawn_base(commands, &context)
        .insert(PrimedTnt {
            fuse: DEFAULT_FUSE,
            radius: DEFAULT_RADIUS,
        })
        .id()
}

fn save_primed(world: &World, entity: Entity) -> Option<nbtx::Value> {
    let entity = world.get_entity(entity).ok()?;
    let (tnt, actor, transform) = (entity.get::<PrimedTnt>()?, entity.get::<ActorId>()?, entity.get::<Transform>()?);
    let on_ground = entity.get::<Physics>().is_some_and(|physics| physics.on_ground);
    let mut tag = base_tag(PRIMED_IDENTIFIER, actor, transform, on_ground, 0.0);
    tag.insert("Fuse".into(), nbtx::Value::Byte(tnt.fuse.min(i8::MAX as u32) as i8));
    tag.insert("Radius".into(), nbtx::Value::Float(tnt.radius));
    Some(nbtx::Value::Compound(tag))
}

fn load_primed(world: &mut World, nbt: &nbtx::Value, dimension: i32) -> Option<Entity> {
    let nbtx::Value::Compound(tag) = nbt else { return None };
    let fuse = match tag.get("Fuse".as_bytes()) {
        Some(nbtx::Value::Byte(fuse)) => (*fuse).max(0) as u32,
        _ => DEFAULT_FUSE,
    };
    let radius = match tag.get("Radius".as_bytes()) {
        Some(nbtx::Value::Float(radius)) => *radius,
        _ => DEFAULT_RADIUS,
    };
    let context = read_spawn_context(world, tag, dimension, 0.0)?;
    let entity = PRIMED_TNT.spawn_in_world(world, context);
    world.entity_mut(entity).insert(PrimedTnt { fuse, radius });
    Some(entity)
}

pub const PRIMED_TNT: ActorKind = ActorKind::new(PRIMED_IDENTIFIER, PRIMED_SIZE, PRIMED_SIZE, spawn_primed_kind)
    .physics(PRIMED_GRAVITY, PRIMED_DRAG)
    .hidden()
    .flags(&[ActorFlag::Ignited, ActorFlag::Gravity])
    .storage(save_primed, load_primed);

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ExplosionMessage {
    pub dimension: i32,
    pub center: Vec3,
    pub radius: f32,
    pub damage_scaling: f32,
    pub knockback_scaling: f32,
    pub breaks_blocks: bool,
}

impl ExplosionMessage {
    pub fn new(dimension: i32, center: Vec3, radius: f32) -> Self {
        Self {
            dimension,
            center,
            radius,
            damage_scaling: 1.0,
            knockback_scaling: 1.0,
            breaks_blocks: true,
        }
    }

    pub fn burst(dimension: i32, center: Vec3, radius: f32, knockback_scaling: f32) -> Self {
        Self {
            damage_scaling: 0.0,
            knockback_scaling,
            breaks_blocks: false,
            ..Self::new(dimension, center, radius)
        }
    }
}

fn resistance(blocks: &BlockRegistry, block: i32, liquid: bool) -> f32 {
    if liquid {
        return LIQUID_RESISTANCE;
    }
    match blocks.component::<MineableComponent>(block) {
        Some(mineable) if mineable.hardness < 0.0 => f32::INFINITY,
        Some(mineable) => mineable.hardness * RESISTANCE_PER_HARDNESS,
        None => 0.0,
    }
}

fn is_liquid(blocks: &BlockRegistry, block: i32) -> bool {
    liquid_of(blocks, block).is_some()
}

pub fn ignite(commands: &mut Commands, server_state: &mut ServerState, dimension: i32, position: IVec3, explosive: ExplosiveComponent, fuse: u32) {
    let hop = Vec3::new(rand::random::<f32>() * 0.04 - 0.02, HOP, rand::random::<f32>() * 0.04 - 0.02);
    let mut context = SpawnContext::new(server_state, position.as_vec3() + Vec3::new(0.5, 0.0, 0.5), dimension);
    context.velocity = hop;
    let entity = spawn_primed_kind(commands, context);
    commands.entity(entity).insert(PrimedTnt { fuse, radius: explosive.radius });
}

fn chain_fuse(explosive: ExplosiveComponent) -> u32 {
    explosive.fuse / 8 + rand::random_range(0..(explosive.fuse / 4).max(1))
}

pub fn light_ignitions(mut ignitions: MessageReader<Ignition>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for ignition in ignitions.read() {
        ignite(&mut commands, &mut server_state, ignition.dimension, ignition.position, ignition.explosive, ignition.explosive.fuse);
    }
}

pub fn burn_fuses(mut primed: Query<(Entity, &mut PrimedTnt, &Transform, &DimensionId)>, mut explosions: MessageWriter<ExplosionMessage>, mut commands: Commands) {
    for (entity, mut tnt, transform, dimension) in &mut primed {
        if tnt.fuse > 0 {
            tnt.fuse -= 1;
            continue;
        }
        commands.entity(entity).despawn();
        explosions.write(ExplosionMessage::new(dimension.0, transform.position + Vec3::Y * HEIGHT_OFFSET, tnt.radius));
    }
}

pub(crate) fn reached_blocks(level: &Level, blocks: &BlockRegistry, air: i32, dimension: i32, center: Vec3, radius: f32) -> Vec<IVec3> {
    let mut reached: FxHashSet<IVec3> = FxHashSet::default();
    let last = RAY_GRID - 1;
    for x in 0..RAY_GRID {
        for y in 0..RAY_GRID {
            for z in 0..RAY_GRID {
                if x != 0 && x != last && y != 0 && y != last && z != 0 && z != last {
                    continue;
                }
                let direction = (Vec3::new(x as f32, y as f32, z as f32) / last as f32 * 2.0 - Vec3::ONE).normalize();
                let mut intensity = radius * (0.7 + rand::random::<f32>() * 0.6);
                let mut point = center;
                while intensity > 0.0 {
                    let cell = point.floor().as_ivec3();
                    let Some(block) = level.get_block(dimension, cell.x, cell.y, cell.z, 0) else {
                        break;
                    };
                    let liquid = is_liquid(blocks, block);
                    let strength = resistance(blocks, block, liquid);
                    if block != air {
                        intensity -= (strength + RAY_STEP) * RAY_STEP;
                        if intensity > 0.0 && !liquid {
                            reached.insert(cell);
                        }
                    }
                    intensity -= AIR_DECAY;
                    point += direction * RAY_STEP;
                }
            }
        }
    }
    reached.into_iter().collect()
}

type Victim<'a> = (
    Entity,
    &'a mut Transform,
    &'a DimensionId,
    Option<&'a Physics>,
    Option<&'a Gamemode>,
    Has<Player>,
    Has<Health>,
    Has<ItemEntity>,
    Has<ExperienceOrb>,
    Has<PrimedTnt>,
    Option<&'a MobMovement>,
    Option<&'a mut AuthoritativeMovement>,
);

fn blocks_sight(level: &Level, blocks: &BlockRegistry, dimension: i32, cell: IVec3) -> bool {
    level
        .get_block(dimension, cell.x, cell.y, cell.z, 0)
        .is_some_and(|block| blocks.component::<SolidComponent>(block).is_some_and(|solid| solid.solid) && !is_liquid(blocks, block))
}

pub(crate) fn seen_fraction(level: &Level, blocks: &BlockRegistry, dimension: i32, center: Vec3, feet: Vec3, width: f32, height: f32) -> f32 {
    let steps = |extent: f32| (1.0 / (extent * 2.0 + 1.0)).max(0.05);
    let (step_x, step_y) = (steps(width), steps(height));
    let (mut open, mut total) = (0u32, 0u32);
    let mut x = 0.0;
    while x <= 1.0 {
        let mut y = 0.0;
        while y <= 1.0 {
            let mut z = 0.0;
            while z <= 1.0 {
                let point = feet + Vec3::new((x - 0.5) * width, y * height, (z - 0.5) * width);
                total += 1;
                if !ray_blocked(level, blocks, dimension, point, center) {
                    open += 1;
                }
                z += step_x;
            }
            y += step_y;
        }
        x += step_x;
    }
    if total == 0 { 0.0 } else { open as f32 / total as f32 }
}

fn ray_blocked(level: &Level, blocks: &BlockRegistry, dimension: i32, from: Vec3, to: Vec3) -> bool {
    let delta = to - from;
    let length = delta.length();
    let steps = (length / RAY_STEP).ceil() as i32;
    (1..steps).any(|step| blocks_sight(level, blocks, dimension, (from + delta * (step as f32 / steps as f32)).floor().as_ivec3()))
}

fn centre_in_water(level: &Level, blocks: &BlockRegistry, dimension: i32, center: Vec3) -> bool {
    let cell = center.floor().as_ivec3();
    level
        .get_block(dimension, cell.x, cell.y, cell.z, 0)
        .and_then(|block| liquid_of(blocks, block))
        .is_some_and(|found| found.flow.liquid == liquid::WATER)
}

pub fn explode(
    mut explosions: MessageReader<ExplosionMessage>,
    mut level: ResMut<Level>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut updates: ResMut<BlockUpdates>,
    mut changes: MessageWriter<BlockUpdatedMessage>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut server_state: ResMut<ServerState>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    mut victims: Query<Victim>,
    mut commands: Commands,
) {
    for explosion in explosions.read() {
        let ExplosionMessage {
            dimension,
            center,
            radius,
            damage_scaling,
            knockback_scaling,
            breaks_blocks,
        } = *explosion;
        sounds.write(LevelSoundMessage {
            dimension_id: dimension,
            name: SOUND_EXPLODE,
            position: center,
            data: 0,
        });
        let underwater = centre_in_water(&level, &blocks, dimension, center);
        let cells = if underwater || !breaks_blocks {
            Vec::new()
        } else {
            reached_blocks(&level, &blocks, blocks.air(), dimension, center, radius)
        };
        for cell in cells {
            let Some(block) = level.get_block(dimension, cell.x, cell.y, cell.z, 0) else {
                continue;
            };
            let air = blocks.air();
            if !level.set_block(dimension, cell.x, cell.y, cell.z, 0, air, &mut changes) {
                continue;
            }
            level.remove_block_entity(dimension, cell.x, cell.y, cell.z);
            updates.notify(dimension, cell);
            if let Some(explosive) = explosive(&blocks, block) {
                ignite(&mut commands, &mut server_state, dimension, cell, explosive, chain_fuse(explosive));
            } else if rand::random::<f32>() < 1.0 / radius
                && let Some(stack) = block_drop(&blocks, &items, block)
            {
                spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack), cell.as_vec3() + Vec3::splat(0.5), dimension);
            }
        }
        for (entity, mut transform, victim_dimension, physics, gamemode, is_player, living, is_item, is_orb, is_tnt, mob, movement) in &mut victims {
            if victim_dimension.0 != dimension || gamemode.is_some_and(|mode| *mode == Gamemode::Spectator) {
                continue;
            }
            let (width, height) = physics.map_or((PLAYER_WIDTH, PLAYER_HEIGHT), |physics| (physics.width, physics.height));
            let feet = if is_player { transform.position - Vec3::Y * PLAYER_EYE_HEIGHT } else { transform.position };
            let reach = Vec3::new(transform.position.x, feet.y, transform.position.z).distance(center);
            let distance = if is_player { reach } else { (reach - width * 0.5).max(0.0) };
            let ratio = distance / (radius * 2.0);
            if ratio > 1.0 {
                continue;
            }
            let exposure = seen_fraction(&level, &blocks, dimension, center, feet, width, height);
            let impact = (1.0 - ratio) * exposure * knockback_scaling;
            if is_item || is_orb {
                if impact > 0.0 {
                    commands.entity(entity).insert(Despawn);
                }
                continue;
            }
            if living && damage_scaling.abs() > DAMAGE_SCALING_EPSILON {
                requests.write(
                    DamageRequest::new(
                        ids.allocate(),
                        entity,
                        (((impact * impact + impact) / 2.0 * 7.0 * radius * 2.0 + 1.0) * damage_scaling).floor(),
                        DamageSource::Generic,
                    )
                    .explosion(true),
                );
            }
            let resistance = mob.map_or(0.0, |mob| mob.knockback_resistance);
            if resistance >= 1.0 {
                continue;
            }
            let aim_y = match (is_player, mob) {
                (true, _) => transform.position.y,
                (false, Some(mob)) if !is_tnt => feet.y + mob.state.dimensions.eye_height,
                _ => feet.y,
            };
            let motion = (Vec3::new(transform.position.x, aim_y, transform.position.z) - center).normalize_or_zero() * impact * (1.0 - resistance);
            if motion == Vec3::ZERO {
                continue;
            }
            if !is_player {
                transform.velocity += motion;
                continue;
            }
            let velocity = match movement {
                Some(mut movement) => {
                    let velocity = movement.state.velocity + motion;
                    movement.set_knockback(velocity);
                    velocity
                }
                None => motion,
            };
            impulses.write(PlayerImpulseMessage { entity, velocity });
        }
    }
}

#[derive(SystemParam)]
pub struct LightWithItemsParams<'w, 's> {
    uses: MessageReader<'w, 's, BlockUseMessage>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    level: ResMut<'w, Level>,
    players: Query<'w, 's, (&'static mut PlayerInventory, &'static Gamemode)>,
    changes: MessageWriter<'w, BlockUpdatedMessage>,
    wear: MessageWriter<'w, ItemWearMessage>,
    server_state: ResMut<'w, ServerState>,
    commands: Commands<'w, 's>,
}

pub fn light_with_items(params: LightWithItemsParams) {
    let LightWithItemsParams {
        mut uses,
        blocks,
        items,
        mut level,
        mut players,
        mut changes,
        mut wear,
        mut server_state,
        mut commands,
    } = params;
    for message in uses.read() {
        let (dimension, position) = (message.dimension, message.position);
        let Ok((mut inventory, gamemode)) = players.get_mut(message.entity) else {
            continue;
        };
        let held = inventory.held_item().clone();
        let Some(block) = level.get_block(dimension, position.x, position.y, position.z, 0) else {
            continue;
        };
        let lights = items.identifier(held.id).is_some_and(|name| ignites(&blocks, block, name));
        let Some(explosive) = explosive(&blocks, block).filter(|_| lights) else {
            continue;
        };
        level.set_block(dimension, position.x, position.y, position.z, 0, blocks.air(), &mut changes);
        ignite(&mut commands, &mut server_state, dimension, position, explosive, explosive.fuse);
        if *gamemode != Gamemode::Survival {
            continue;
        }
        if items.max_durability(held.id).is_some() {
            wear.write(ItemWearMessage {
                entity: message.entity,
                target: WearTarget::Main(inventory.held_slot() as usize),
                amount: 1,
            });
        } else {
            consume_held_item(&mut inventory);
        }
    }
}
