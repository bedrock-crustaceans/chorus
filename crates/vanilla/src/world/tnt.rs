use crate::actor::kind::{ActorFlag, ActorKind, ActorRegistry, SpawnContext, base_tag, read_spawn_context};
use crate::actor::orb::ExperienceOrb;
use crate::actor::physics::{BlockCollision, MovingShapes, OwnMotion, Physics};
use crate::actor::ticking::Ticking;
use crate::actor::viewers::{Despawn, NetworkOffset};
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::consume_held_item;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::level::{BlockUpdated, DimensionId, LevelEventRequest};
use crate::level::{DimensionAccess, DimensionAccessMut, Dimensions, DimensionsMut};
use crate::math::Aabb;
use crate::player::gamemode::Gamemode;
use crate::player::health::DamageStage;
use crate::player::shield::Shield;
use crate::player::wear::{ItemWearRequest, WearTarget};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{ActorStage, Actors, PlayerStage, Players};
use crate::server::ServerState;
use bedrock::protocol::v766::enums::LevelEvent;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query, Res, ResMut, With, World};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};

pub use chorus_game::world::explosion::*;
pub use chorus_game::world::tnt::*;

const HEIGHT_OFFSET: f32 = PRIMED_SIZE / 2.0;
const EXPLOSION_OFFSET: f32 = PRIMED_SIZE / 16.0;
const BOUNCE: f32 = -0.5;
const GROUND_FRICTION: f32 = 0.7;
const SPREAD: f32 = 0.02;
const FIRE: &str = "minecraft:fire";
const BLAST_HEALTH: f32 = 5.0;

pub struct TntPlugin;

impl Plugin for TntPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut().get_resource_or_init::<ActorRegistry>().register(PRIMED_TNT);
        app.add_message::<Ignition>()
            .insert_resource(ExplosionRules { fire: Some(FIRE) })
            .register_required_components_with::<ItemEntity, BlastHealth>(|| BlastHealth(BLAST_HEALTH))
            .register_required_components_with::<ExperienceOrb, BlastHealth>(|| BlastHealth(BLAST_HEALTH))
            .add_observer(halve_blocked_knockback)
            .add_systems(Players, (light_with_items, light_ignitions).chain().in_set(PlayerStage::Act))
            .add_systems(Actors, (move_primed_tnt, burn_fuses).chain().in_set(ActorStage::Tick).before(DamageStage::Request))
            .add_systems(Actors, chain_exploded.after(DamageStage::Request).before(DamageStage::Resolve));
    }
}

const DEFAULT_FUSE: u32 = 80;
const CHAIN_FUSE_SECONDS: (f32, f32) = (0.5, 2.0);
const TICKS_PER_SECOND: f32 = 20.0;
const DEFAULT_RADIUS: f32 = 4.0;
const PRIMED_IDENTIFIER: &str = "minecraft:tnt";
const PRIMED_SIZE: f32 = 0.98;
const PRIMED_GRAVITY: f32 = 0.04;
const PRIMED_DRAG: f32 = 0.98;
const HOP: f32 = 0.2;

fn save_primed(world: &World, entity: Entity) -> Option<nbtx::Value> {
    let entity = world.get_entity(entity).ok()?;
    let (tnt, actor, transform) = (entity.get::<PrimedTnt>()?, entity.get::<ActorId>()?, entity.get::<Transform>()?);
    let on_ground = entity.get::<Physics>().is_some_and(|physics| physics.on_ground);
    let mut tag = base_tag(PRIMED_IDENTIFIER, actor, transform, on_ground, 0.0);
    tag.insert("Fuse".into(), nbtx::Value::Byte(tnt.fuse.min(i8::MAX as u32) as i8));
    tag.insert("Radius".into(), nbtx::Value::Float(tnt.radius));
    Some(nbtx::Value::Compound(tag))
}

fn load_primed(world: &mut World, nbt: &nbtx::Value, dimension: DimensionId) -> Option<Entity> {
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

pub const PRIMED_TNT: ActorKind = ActorKind::new(PRIMED_IDENTIFIER, PRIMED_SIZE, PRIMED_SIZE)
    .physics(PRIMED_GRAVITY, PRIMED_DRAG)
    .components(&[
        &PrimedTnt {
            fuse: DEFAULT_FUSE,
            radius: DEFAULT_RADIUS,
        },
        &OwnMotion,
        &NetworkOffset(HEIGHT_OFFSET),
    ])
    .hidden()
    .flags(&[ActorFlag::Ignited, ActorFlag::Gravity])
    .storage(save_primed, load_primed);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TntOwner(pub Entity);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrimedTntSpawn {
    pub dimension: DimensionId,
    pub feet: Vec3,
    pub fuse: u32,
    pub radius: f32,
    pub owner: Option<Entity>,
}

impl PrimedTntSpawn {
    pub fn new(dimension: DimensionId, feet: Vec3) -> Self {
        Self {
            dimension,
            feet,
            fuse: DEFAULT_FUSE,
            radius: DEFAULT_RADIUS,
            owner: None,
        }
    }

    pub fn at_block(dimension: DimensionId, position: IVec3, explosive: ExplosiveComponent) -> Self {
        Self {
            fuse: explosive.fuse,
            radius: explosive.radius,
            ..Self::new(dimension, position.as_vec3() + Vec3::new(0.5, 0.0, 0.5))
        }
    }

    pub fn fuse(mut self, fuse: u32) -> Self {
        self.fuse = fuse;
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn owner(mut self, owner: Option<Entity>) -> Self {
        self.owner = owner;
        self
    }
}

pub fn spawn_motion(angle: f32) -> Vec3 {
    Vec3::new(-SPREAD * angle.sin(), HOP, -SPREAD * angle.cos())
}

pub fn spawn_primed_tnt(commands: &mut Commands, server_state: &mut ServerState, spawn: PrimedTntSpawn) -> Entity {
    let mut context = SpawnContext::new(server_state, spawn.feet, spawn.dimension);
    context.velocity = spawn_motion(rand::random::<f32>() * std::f32::consts::TAU);
    let entity = PRIMED_TNT.spawn_with(commands, context);
    let mut spawned = commands.entity(entity);
    spawned.insert(PrimedTnt {
        fuse: spawn.fuse,
        radius: spawn.radius,
    });
    if let Some(owner) = spawn.owner {
        spawned.insert(TntOwner(owner));
    }
    entity
}

pub fn ignite(commands: &mut Commands, server_state: &mut ServerState, dimension: DimensionId, position: IVec3, explosive: ExplosiveComponent, fuse: u32) {
    spawn_primed_tnt(commands, server_state, PrimedTntSpawn::at_block(dimension, position, explosive).fuse(fuse));
}

fn fuse_sound(dimension: DimensionId, position: IVec3) -> LevelEventRequest {
    LevelEventRequest {
        dimension,
        event_id: LevelEvent::SoundFuse as i32,
        position: position.as_vec3() + Vec3::new(0.5, HEIGHT_OFFSET, 0.5),
        data: 0,
    }
}

pub fn tnt_step(collision: &BlockCollision, physics: &mut Physics, position: &mut Vec3, velocity: &mut Vec3) {
    velocity.y -= physics.gravity;
    let (moved, blocked) = collision.shift(physics, *position, *velocity);
    let landed = blocked[1] && velocity.y < 0.0;
    for axis in 0..3 {
        if blocked[axis] {
            velocity[axis] = 0.0;
        }
    }
    *position = moved;
    *velocity *= physics.drag;
    physics.on_ground = landed;
    if landed || (blocked[1] && velocity.y <= 0.0) {
        velocity.y *= BOUNCE;
        velocity.x *= GROUND_FRICTION;
        velocity.z *= GROUND_FRICTION;
    }
}

pub fn move_primed_tnt(
    mut primed: Query<(&mut Transform, &mut Physics, &DimensionId), (With<PrimedTnt>, With<Ticking>)>,
    level: Option<Dimensions>,
    blocks: Res<BlockRegistry>,
    moving: Option<Res<MovingShapes>>,
) {
    let Some(level) = level else { return };
    for (mut transform, mut physics, dimension) in &mut primed {
        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: *dimension,
            air: Some(blocks.air()),
            moving: moving.as_deref(),
        };
        let (mut position, mut velocity) = (transform.position, transform.velocity);
        tnt_step(&collision, &mut physics, &mut position, &mut velocity);
        if position != transform.position || velocity != transform.velocity {
            transform.position = position;
            transform.velocity = velocity;
        }
    }
}

fn chain_fuse() -> u32 {
    ((CHAIN_FUSE_SECONDS.0 + rand::random::<f32>() * (CHAIN_FUSE_SECONDS.1 - CHAIN_FUSE_SECONDS.0)) * TICKS_PER_SECOND) as u32
}

pub fn light_ignitions(mut ignitions: MessageReader<Ignition>, mut server_state: ResMut<ServerState>, mut sounds: MessageWriter<LevelEventRequest>, mut commands: Commands) {
    for ignition in ignitions.read() {
        spawn_primed_tnt(&mut commands, &mut server_state, PrimedTntSpawn::at_block(ignition.dimension, ignition.position, ignition.explosive));
        sounds.write(fuse_sound(ignition.dimension, ignition.position));
    }
}

type Fused<'a> = (Entity, &'a mut PrimedTnt, &'a Transform, &'a DimensionId, Option<&'a TntOwner>);

pub fn burn_fuses(mut primed: Query<Fused, With<Ticking>>, mut explosions: MessageWriter<ExplosionRequest>, mut commands: Commands) {
    for (entity, mut tnt, transform, dimension, owner) in &mut primed {
        if tnt.fuse > 0 {
            tnt.fuse -= 1;
            continue;
        }
        commands.entity(entity).insert(Despawn);
        let source = ExplosionSource {
            entity,
            owner: owner.map(|owner| owner.0),
            eye: transform.position + Vec3::Y * HEIGHT_OFFSET,
            velocity: transform.velocity,
            attributed: true,
        };
        explosions.write(
            ExplosionRequest::new(*dimension, transform.position + Vec3::Y * EXPLOSION_OFFSET, tnt.radius)
                .with_source(source)
                .with_drop_decay(false),
        );
    }
}

pub(crate) fn seen_fraction(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, center: Vec3, feet: Vec3, width: f32, height: f32) -> f32 {
    seen_percent(level, blocks, dimension, center, Aabb::from_feet(feet, width * 0.5, height))
}

pub fn chain_exploded(mut exploded: MessageReader<Exploded>, blocks: Res<BlockRegistry>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for explosion in exploded.read() {
        for &(cell, block) in &explosion.blocks {
            if let Some(explosive) = explosive(&blocks, block) {
                let owner = explosion.request.source.and_then(|source| source.owner);
                let spawn = PrimedTntSpawn::at_block(explosion.request.dimension, cell, explosive).fuse(chain_fuse()).owner(owner);
                spawn_primed_tnt(&mut commands, &mut server_state, spawn);
            }
        }
    }
}

pub fn halve_blocked_knockback(mut explosion: On<Explosion>, shields: Query<&Shield>) {
    for victim in &mut explosion.victims {
        if shields.get(victim.entity).is_ok_and(Shield::active) {
            victim.knockback *= 0.5;
        }
    }
}

#[derive(SystemParam)]
pub struct LightWithItemsParams<'w, 's> {
    uses: MessageReader<'w, 's, BlockUsed>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    level: DimensionsMut<'w, 's>,
    players: Query<'w, 's, (&'static mut PlayerInventory, &'static Gamemode)>,
    changes: MessageWriter<'w, BlockUpdated>,
    wear: MessageWriter<'w, ItemWearRequest>,
    server_state: ResMut<'w, ServerState>,
    sounds: MessageWriter<'w, LevelEventRequest>,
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
        mut sounds,
        mut commands,
    } = params;
    for message in uses.read() {
        let (dimension, position) = (message.dimension, message.position);
        let Ok((mut inventory, gamemode)) = players.get_mut(message.entity) else {
            continue;
        };
        let held = inventory.held_item().clone();
        let Some(block) = level.get_block(dimension, position.into(), 0) else {
            continue;
        };
        let lights = items.identifier(held.id).is_some_and(|name| ignites(&blocks, block, name));
        let Some(explosive) = explosive(&blocks, block).filter(|_| lights) else {
            continue;
        };
        level.set_block(dimension, position.into(), 0, blocks.air(), &mut changes);
        spawn_primed_tnt(&mut commands, &mut server_state, PrimedTntSpawn::at_block(dimension, position, explosive).owner(Some(message.entity)));
        sounds.write(fuse_sound(dimension, position));
        if *gamemode != Gamemode::Survival {
            continue;
        }
        if items.max_durability(held.id).is_some() {
            wear.write(ItemWearRequest {
                entity: message.entity,
                target: WearTarget::Main(inventory.held_slot() as usize),
                amount: 1,
            });
        } else {
            consume_held_item(&mut inventory);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::flat_dimension;

    #[test]
    fn primed_tnt_hops_straight_up_with_a_small_sideways_drift() {
        for angle in [0.0, 1.0, 3.0, 5.5] {
            let motion = spawn_motion(angle);
            assert_eq!(motion.y, HOP);
            assert!((motion.with_y(0.0).length() - SPREAD).abs() < 1e-6);
        }
        assert!((spawn_motion(0.0) - Vec3::new(0.0, HOP, -SPREAD)).length() < 1e-6);
    }

    #[test]
    fn a_chained_fuse_lasts_half_a_second_to_two_seconds() {
        for _ in 0..1000 {
            assert!((10..40).contains(&chain_fuse()));
        }
    }

    #[test]
    fn primed_tnt_falls_lands_and_slows_on_the_ground() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let level = flat_dimension(&blocks);
        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: DimensionId(0),
            air: Some(blocks.air()),
            moving: None,
        };
        let mut physics = Physics {
            width: PRIMED_SIZE,
            height: PRIMED_SIZE,
            gravity: PRIMED_GRAVITY,
            drag: PRIMED_DRAG,
            on_ground: false,
        };
        let (mut position, mut velocity) = (Vec3::new(8.5, 4.0, 8.5), Vec3::new(0.1, 0.2, 0.0));
        tnt_step(&collision, &mut physics, &mut position, &mut velocity);
        assert!((velocity.y - 0.16 * PRIMED_DRAG).abs() < 1e-6);
        assert!((velocity.x - 0.1 * PRIMED_DRAG).abs() < 1e-6);
        assert!(!physics.on_ground);
        for _ in 0..40 {
            tnt_step(&collision, &mut physics, &mut position, &mut velocity);
        }
        assert!(physics.on_ground);
        assert!((position.y - 4.0).abs() < 1e-4, "rests on the floor, got {position}");
        assert!(velocity.x.abs() < 1e-3);
        let before = velocity.x;
        velocity.x = 0.5;
        tnt_step(&collision, &mut physics, &mut position, &mut velocity);
        assert!((velocity.x - 0.5 * PRIMED_DRAG * GROUND_FRICTION).abs() < 1e-6, "{before} then {}", velocity.x);
        assert_eq!(velocity.y, 0.0);
    }
}
