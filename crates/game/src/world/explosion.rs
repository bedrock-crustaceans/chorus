use crate::actor::ai::AiRng;
use crate::actor::item::{block_drop, spawn_item};
use crate::actor::query::{Actor, ActorView};
use crate::actor::targeting::{Means, Reach, Reaches, Targeting};
use crate::actor::viewers::{Despawn, Presence};
use crate::block::BlockId;
use crate::block::component::collision_box_component::CollisionBoxComponent;
use crate::block::component::explosion_resistance_component::ExplosionResistanceComponent;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block::component::liquid_component::liquid_of;
use crate::block::component::liquid_detection_component::LiquidType;
use crate::block::component::transparent_component::TransparentComponent;
use crate::entity::components::actor_id::ActorId;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::level::{BlockUpdated, DimensionAccess, DimensionAccessMut, DimensionId, Dimensions, DimensionsMut, LevelEventRequest, LevelSoundRequest};
use crate::math::Aabb;
use crate::player::health::{DamageId, DamageIds, DamageRequest, DamageSource, Health};
use crate::registry::block_registry::BlockRegistry;
use crate::server::ServerState;
use crate::world::behavior::BlockUpdates;
use crate::world::presentation::LevelEventDataRequest;
use bedrock::protocol::v766::enums::LevelEvent;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Event, Has, Query, Res, ResMut, Resource, With, World};
use bevy_ecs::system::{SystemParam, SystemState};
use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};

pub const RAY_STEP: f32 = 0.3;
const RAY_GRID: i32 = 16;
const AIR_DECAY: f32 = 0.225;
const DAMAGE_SCALING_EPSILON: f32 = 1.0e-5;
const MAX_STEP_BACK: f32 = 5.0;
const PARTICLE_CHANCE: u32 = 8;
const FIRE_CHANCE: u32 = 3;
const SOUND_EXPLODE: &str = "explode";
const PARTICLE_EXPLOSION: i32 = 2025;
const SEEN_Y_OFFSET: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionSource {
    pub entity: Entity,
    pub owner: Option<Entity>,
    pub eye: Vec3,
    pub velocity: Vec3,
    pub attributed: bool,
}

impl ExplosionSource {
    pub fn attacker(&self) -> Option<Entity> {
        self.owner.or(self.attributed.then_some(self.entity))
    }

    pub fn damage_source(self) -> DamageSource {
        DamageSource::Explosion(self.attacker())
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ExplosionRequest {
    pub dimension: DimensionId,
    pub center: Vec3,
    pub radius: f32,
    pub damage_scaling: f32,
    pub knockback_scaling: f32,
    pub breaks_blocks: bool,
    pub fire: bool,
    pub allow_underwater: bool,
    pub drop_decay: bool,
    pub max_resistance: f32,
    pub source: Option<ExplosionSource>,
    pub sound: Option<&'static str>,
    pub particle: Option<i32>,
}

impl ExplosionRequest {
    pub fn new(dimension: DimensionId, center: Vec3, radius: f32) -> Self {
        Self {
            dimension,
            center,
            radius,
            damage_scaling: 1.0,
            knockback_scaling: 1.0,
            breaks_blocks: true,
            fire: false,
            allow_underwater: false,
            drop_decay: true,
            max_resistance: f32::MAX,
            source: None,
            sound: Some(SOUND_EXPLODE),
            particle: Some(PARTICLE_EXPLOSION),
        }
    }

    pub fn burst(dimension: DimensionId, center: Vec3, radius: f32, knockback_scaling: f32) -> Self {
        Self {
            damage_scaling: 0.0,
            knockback_scaling,
            breaks_blocks: false,
            ..Self::new(dimension, center, radius)
        }
    }

    pub fn with_source(mut self, source: ExplosionSource) -> Self {
        self.source = Some(source);
        self
    }

    pub fn with_fire(mut self, fire: bool) -> Self {
        self.fire = fire;
        self
    }

    pub fn with_breaking(mut self, breaks_blocks: bool) -> Self {
        self.breaks_blocks = breaks_blocks;
        self
    }

    pub fn with_drop_decay(mut self, drop_decay: bool) -> Self {
        self.drop_decay = drop_decay;
        self
    }

    pub fn with_underwater(mut self, allow_underwater: bool) -> Self {
        self.allow_underwater = allow_underwater;
        self
    }

    pub fn with_max_resistance(mut self, max_resistance: f32) -> Self {
        self.max_resistance = max_resistance;
        self
    }

    pub fn drop_power(&self) -> f32 {
        if self.drop_decay { self.radius } else { 1.0 }
    }

    pub fn damage(&self, id: DamageId, victim: Entity, amount: f32) -> DamageRequest {
        let hurt = DamageRequest::new(id, victim, amount, self.source.map_or(DamageSource::Explosion(None), ExplosionSource::damage_source)).explosion(true);
        match self.source {
            Some(source) => hurt.damaged_by(source.entity),
            None => hurt,
        }
    }

    pub fn resistance_cap(&self) -> f32 {
        if self.source.is_some() { self.max_resistance } else { f32::MAX }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionVictim {
    pub entity: Entity,
    pub damage: Option<f32>,
    pub knockback: Vec3,
}

#[derive(Event, Clone, Debug)]
pub struct Explosion {
    pub request: ExplosionRequest,
    pub center: Vec3,
    pub in_water: bool,
    pub blocks: Vec<IVec3>,
    pub victims: Vec<ExplosionVictim>,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(Explosion);

#[derive(Event, Clone, Debug)]
pub struct ExplosionResistances {
    pub request: ExplosionRequest,
    overrides: FxHashMap<BlockId, f32>,
}

impl ExplosionResistances {
    pub fn new(request: ExplosionRequest) -> Self {
        Self {
            request,
            overrides: FxHashMap::default(),
        }
    }

    pub fn set(&mut self, block: BlockId, resistance: f32) {
        self.overrides.insert(block, resistance);
    }

    pub fn get(&self, block: BlockId) -> Option<f32> {
        self.overrides.get(&block).copied()
    }
}

#[derive(Message, Clone, Debug)]
pub struct Exploded {
    pub request: ExplosionRequest,
    pub center: Vec3,
    pub blocks: Vec<(IVec3, BlockId)>,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct BlastHealth(pub f32);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ExplosionRules {
    pub fire: Option<&'static str>,
}

#[derive(Resource, Default)]
pub struct ExplosionQueue {
    requested: Vec<ExplosionResistances>,
    planned: Vec<Explosion>,
    approved: Vec<Explosion>,
}

pub fn ray_directions() -> impl Iterator<Item = Vec3> {
    let last = RAY_GRID - 1;
    (0..RAY_GRID).flat_map(move |x| {
        (0..RAY_GRID).flat_map(move |y| {
            (0..RAY_GRID).filter_map(move |z| {
                let shell = x == 0 || x == last || y == 0 || y == last || z == 0 || z == last;
                shell.then(|| (Vec3::new(x as f32, y as f32, z as f32) / last as f32 * 2.0 - Vec3::ONE).normalize())
            })
        })
    })
}

pub fn ray_intensity(radius: f32, roll: f32) -> f32 {
    radius * (roll * 0.6 + 0.7)
}

pub fn block_cost(resistance: f32) -> f32 {
    (resistance + RAY_STEP) * RAY_STEP
}

pub fn impact(distance: f32, radius: f32, seen: f32) -> Option<f32> {
    let ratio = distance / (radius * 2.0);
    (ratio <= 1.0).then_some((1.0 - ratio) * seen)
}

pub fn explosion_damage(impact: f32, radius: f32, damage_scaling: f32) -> f32 {
    ((impact * impact + impact) / 2.0 * 7.0 * radius * 2.0 + 1.0) * damage_scaling
}

pub fn knockback(center: Vec3, target: Vec3, impact: f32, resistance: f32) -> Vec3 {
    if resistance >= 1.0 {
        return Vec3::ZERO;
    }
    let delta = target - center;
    let direction = if delta.length() < 1.0e-4 { Vec3::ZERO } else { delta.normalize() };
    direction * impact * (1.0 - resistance).max(0.0)
}

pub fn explosion_resistance(blocks: &BlockRegistry, block: BlockId) -> f32 {
    blocks.component::<ExplosionResistanceComponent>(block).map_or(0.0, |component| component.resistance)
}

pub fn is_water(blocks: &BlockRegistry, block: BlockId) -> bool {
    liquid_of(blocks, block).is_some_and(|found| found.component.liquid_type == LiquidType::WATER)
}

pub fn water_at(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, cell: IVec3) -> bool {
    (0..2).any(|layer| level.get_block(dimension, cell.into(), layer).is_some_and(|block| is_water(blocks, block)))
}

fn solid_at(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, cell: IVec3) -> bool {
    level
        .get_block(dimension, cell.into(), 0)
        .is_some_and(|block| block != blocks.air() && blocks.component::<TransparentComponent>(block).is_none_or(|component| !component.transparent))
}

fn blocked_at(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, cell: IVec3) -> bool {
    level.get_block(dimension, cell.into(), 0).is_some_and(|block| {
        block != blocks.air() && blocks.component::<CollisionBoxComponent>(block).is_none_or(|collision| collision.shape(cell, None).is_some()) && liquid_of(blocks, block).is_none()
    })
}

pub fn step_back(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, center: Vec3, velocity: Vec3) -> Vec3 {
    if !solid_at(level, blocks, dimension, center.floor().as_ivec3()) {
        return center;
    }
    let speed = velocity.length();
    if speed <= 0.0 {
        return center;
    }
    let direction = velocity / speed;
    let steps = speed.ceil().min(MAX_STEP_BACK) as i32;
    let mut point = center;
    for _ in 0..steps {
        point -= direction;
        if !solid_at(level, blocks, dimension, point.floor().as_ivec3()) {
            return point;
        }
    }
    center
}

pub struct RayCast<'a> {
    pub level: &'a dyn DimensionAccess,
    pub blocks: &'a BlockRegistry,
    pub dimension: DimensionId,
    pub fire: bool,
    pub allow_underwater: bool,
    pub max_resistance: f32,
    pub resistances: Option<&'a ExplosionResistances>,
}

impl RayCast<'_> {
    pub fn reached(&self, center: Vec3, radius: f32, mut roll: impl FnMut() -> f32) -> Vec<IVec3> {
        let air = self.blocks.air();
        let mut seen = FxHashSet::default();
        let mut reached = Vec::new();
        for direction in ray_directions() {
            let mut intensity = ray_intensity(radius, roll());
            let mut point = center;
            while intensity > 0.0 {
                let cell = point.floor().as_ivec3();
                let Some(block) = self.level.get_block(self.dimension, cell.into(), 0) else {
                    break;
                };
                if !self.allow_underwater && water_at(self.level, self.blocks, self.dimension, cell) {
                    intensity = 0.0;
                }
                if block != air {
                    let resistance = self
                        .resistances
                        .and_then(|resistances| resistances.get(block))
                        .unwrap_or_else(|| explosion_resistance(self.blocks, block))
                        .min(self.max_resistance / 5.0);
                    intensity -= block_cost(resistance);
                    if intensity > 0.0 && seen.insert(cell) {
                        reached.push(cell);
                    }
                } else if self.fire && seen.insert(cell) {
                    reached.push(cell);
                }
                point += direction * RAY_STEP;
                intensity -= AIR_DECAY;
            }
        }
        reached
    }
}

pub fn reached_blocks(level: &dyn DimensionAccess, blocks: &BlockRegistry, _air: BlockId, dimension: DimensionId, center: Vec3, radius: f32) -> Vec<IVec3> {
    let cast = RayCast {
        level,
        blocks,
        dimension,
        fire: false,
        allow_underwater: false,
        max_resistance: f32::MAX,
        resistances: None,
    };
    cast.reached(center, radius, rand::random::<f32>)
}

pub fn segment_blocked(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, from: Vec3, to: Vec3) -> bool {
    let delta = to - from;
    let mut cell = from.floor().as_ivec3();
    let end = to.floor().as_ivec3();
    let step = IVec3::new(delta.x.signum() as i32, delta.y.signum() as i32, delta.z.signum() as i32);
    let boundary = |axis: usize| {
        if delta[axis] == 0.0 {
            return f32::INFINITY;
        }
        let next = if delta[axis] > 0.0 { cell[axis] as f32 + 1.0 } else { cell[axis] as f32 };
        (next - from[axis]) / delta[axis]
    };
    let mut t_max = Vec3::new(boundary(0), boundary(1), boundary(2));
    let t_delta = Vec3::new(1.0 / delta.x.abs(), 1.0 / delta.y.abs(), 1.0 / delta.z.abs());
    let limit = (end - cell).abs().element_sum() + 1;
    for _ in 0..=limit {
        if blocked_at(level, blocks, dimension, cell) {
            return true;
        }
        if cell == end {
            return false;
        }
        let axis = if t_max.x <= t_max.y && t_max.x <= t_max.z {
            0
        } else if t_max.y <= t_max.z {
            1
        } else {
            2
        };
        if t_max[axis] > 1.0 {
            return false;
        }
        cell[axis] += step[axis];
        t_max[axis] += t_delta[axis];
    }
    false
}

pub fn seen_percent(level: &dyn DimensionAccess, blocks: &BlockRegistry, dimension: DimensionId, center: Vec3, area: Aabb) -> f32 {
    if center.cmpge(area.min).all() && center.cmple(area.max).all() {
        return 1.0;
    }
    let extent = area.max - area.min;
    let step = Vec3::ONE / (extent * 2.0 + Vec3::ONE);
    let offset = |step: f32| (1.0 - (1.0 / step).floor() * step) / 2.0;
    let (offset_x, offset_z) = (offset(step.x), offset(step.z));
    let (mut seen, mut total) = (0u32, 0u32);
    let mut x = 0.0;
    while x <= 1.0 {
        let mut y = 0.0;
        while y <= 1.0 {
            let mut z = 0.0;
            while z <= 1.0 {
                let sample = Vec3::new(area.min.x + extent.x * x + offset_x, area.min.y + extent.y * y + SEEN_Y_OFFSET, area.min.z + extent.z * z + offset_z);
                if !segment_blocked(level, blocks, dimension, sample, center) {
                    seen += 1;
                }
                total += 1;
                z += step.z;
            }
            y += step.y;
        }
        x += step.x;
    }
    if total == 0 { 0.0 } else { seen as f32 / total as f32 }
}

type Target<'a> = (ActorView, &'a DimensionId, Presence, Has<crate::world::tnt::PrimedTnt>);

pub fn gather_explosion_resistances(world: &mut World, requests: &mut SystemState<MessageReader<ExplosionRequest>>) {
    let Ok(mut reader) = requests.get_mut(world) else {
        return;
    };
    let pending: Vec<ExplosionRequest> = reader.read().copied().collect();
    for request in pending {
        let mut resistances = ExplosionResistances::new(request);
        world.trigger_ref(&mut resistances);
        world.resource_mut::<ExplosionQueue>().requested.push(resistances);
    }
}

pub fn reach_of_explosions(queue: Res<ExplosionQueue>) -> Reaches {
    let reaches = queue.requested.iter().map(|resistances| {
        let request = &resistances.request;
        let moved = request.source.map_or(0.0, |source| source.velocity.length());
        Reach {
            by: request.source.map(|source| source.entity),
            owner: request.source.and_then(|source| source.owner),
            dimension: request.dimension,
            area: Aabb::new(request.center, request.center).grow(request.radius.max(0.0) * 2.0 + moved + 2.0),
        }
    });
    Reaches::new(Means::Explosion, reaches)
}

pub fn plan_explosions(level: Option<Dimensions>, blocks: Res<BlockRegistry>, mut rng: ResMut<AiRng>, targets: Query<Target, With<ActorId>>, targeting: Targeting, mut queue: ResMut<ExplosionQueue>) {
    let requested = std::mem::take(&mut queue.requested);
    let Some(level) = level else {
        return;
    };
    for resistances in &requested {
        let request = &resistances.request;
        if request.radius <= 0.0 {
            continue;
        }
        let dimension = request.dimension;
        let mut center = request.center;
        let mut in_water = match request.source {
            Some(source) => water_at(&level, &blocks, dimension, source.eye.floor().as_ivec3()),
            None => water_at(&level, &blocks, dimension, center.floor().as_ivec3()),
        };
        if let Some(source) = request.source {
            let stepped = step_back(&level, &blocks, dimension, center, source.velocity);
            if stepped != center {
                center = stepped;
                in_water = water_at(&level, &blocks, dimension, center.floor().as_ivec3());
            }
        }
        let cells = if request.breaks_blocks && !(in_water && !request.allow_underwater) {
            RayCast {
                level: &level,
                blocks: &blocks,
                dimension,
                fire: request.fire,
                allow_underwater: request.allow_underwater,
                max_resistance: request.resistance_cap(),
                resistances: Some(resistances),
            }
            .reached(center, request.radius, || rng.unit())
        } else {
            Vec::new()
        };
        let reach = request.radius * 2.0 + 1.0;
        let bounds = Aabb::new((center - Vec3::splat(reach)).floor(), (center + Vec3::splat(reach)).floor());
        let origin = request.source.map_or(center, |source| source.eye);
        let mut victims = Vec::new();
        for (view, target_dimension, presence, is_tnt) in &targets {
            if *target_dimension != dimension || request.source.is_some_and(|source| source.entity == view.entity) || !presence.is_present() {
                continue;
            }
            if !targeting.allows(Means::Explosion, request.source.map(|source| source.entity), view.entity) {
                continue;
            }
            let feet = view.feet();
            let area = view.aabb().unwrap_or(Aabb::new(feet, feet));
            if !area.intersects_inclusive(&bounds) {
                continue;
            }
            let position = view.position();
            let mut distance = Vec3::new(position.x - origin.x, area.min.y - origin.y, position.z - origin.z).length();
            if !view.is_player() {
                distance = (distance - (area.max.x - area.min.x) / 2.0).max(0.0);
            }
            let seen = seen_percent(&level, &blocks, dimension, center, area);
            let Some(impact) = impact(distance, request.radius, seen) else {
                continue;
            };
            let damage = (request.damage_scaling.abs() > DAMAGE_SCALING_EPSILON).then(|| {
                if request.source.is_some() && in_water && !request.allow_underwater {
                    0.0
                } else {
                    explosion_damage(impact, request.radius, request.damage_scaling)
                }
            });
            let aim = if is_tnt { view.centre().y } else { view.eye().y };
            let push = knockback(center, Vec3::new(position.x, aim, position.z), impact * request.knockback_scaling, view.resistance());
            victims.push(ExplosionVictim {
                entity: view.entity,
                damage,
                knockback: push,
            });
        }
        queue.planned.push(Explosion {
            request: *request,
            center,
            in_water,
            blocks: cells,
            victims,
            cancelled: None,
        });
    }
}

pub fn review_explosions(world: &mut World) {
    let planned = std::mem::take(&mut world.resource_mut::<ExplosionQueue>().planned);
    for mut explosion in planned {
        world.trigger_ref(&mut explosion);
        if !explosion.is_cancelled() {
            world.resource_mut::<ExplosionQueue>().approved.push(explosion);
        }
    }
}

#[derive(SystemParam)]
pub struct ExplosionOutput<'w> {
    sounds: MessageWriter<'w, LevelSoundRequest>,
    events: MessageWriter<'w, LevelEventRequest>,
    data_events: MessageWriter<'w, LevelEventDataRequest>,
    exploded: MessageWriter<'w, Exploded>,
    damage: MessageWriter<'w, DamageRequest>,
    changes: MessageWriter<'w, BlockUpdated>,
}

#[derive(SystemParam)]
pub struct ExplosionWorld<'w, 's> {
    level: DimensionsMut<'w, 's>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    rules: Res<'w, ExplosionRules>,
    rng: ResMut<'w, AiRng>,
    updates: ResMut<'w, BlockUpdates>,
    server_state: ResMut<'w, ServerState>,
    ids: ResMut<'w, DamageIds>,
}

type Struck<'a> = (Actor, Option<&'a mut BlastHealth>, Has<Health>);

pub fn apply_explosions(mut queue: ResMut<ExplosionQueue>, mut world: ExplosionWorld, mut output: ExplosionOutput, mut struck: Query<Struck>, mut commands: Commands) {
    for explosion in std::mem::take(&mut queue.approved) {
        let request = explosion.request;
        let (dimension, center, radius) = (request.dimension, explosion.center, request.radius);
        for victim in &explosion.victims {
            let Ok((mut body, health, living)) = struck.get_mut(victim.entity) else {
                continue;
            };
            if let Some(amount) = victim.damage {
                if living {
                    output.damage.write(request.damage(world.ids.allocate(), victim.entity, amount.floor()));
                } else if let Some(mut health) = health {
                    health.0 -= amount.floor();
                    if health.0 <= 0.0 {
                        commands.entity(victim.entity).insert(Despawn);
                    }
                }
            }
            if victim.knockback != Vec3::ZERO {
                body.push(victim.knockback);
            }
        }
        if let Some(sound) = request.sound {
            output.sounds.write(LevelSoundRequest {
                dimension,
                name: sound.into(),
                position: center,
                data: -1,
                source: None,
            });
        }
        if let Some(particle) = request.particle {
            output.events.write(LevelEventRequest {
                dimension,
                event_id: particle,
                position: center,
                data: radius as i32,
            });
        }
        let air = world.blocks.air();
        let power = request.drop_power();
        let mut particles = Vec::new();
        let mut destroyed = Vec::new();
        for &cell in &explosion.blocks {
            let Some(block) = world.level.get_block(dimension, cell.into(), 0) else {
                continue;
            };
            if request.breaks_blocks && world.rng.below(PARTICLE_CHANCE) == 0 {
                particles.push(cell);
            }
            if block == air {
                continue;
            }
            let explosive = world.blocks.component::<ExplosiveComponent>(block).is_some();
            if !explosive
                && power > 0.0
                && world.rng.unit() < 1.0 / power
                && let Some(stack) = block_drop(&world.blocks, &world.items, block)
            {
                spawn_item(&mut commands, &mut world.server_state, ItemEntity::new(stack), cell.as_vec3() + Vec3::splat(0.5), dimension);
            }
            if world.level.get_block(dimension, cell.into(), 1).is_some_and(|extra| extra != air) {
                world.level.set_block(dimension, cell.into(), 1, air, &mut output.changes);
            }
            if !world.level.set_block(dimension, cell.into(), 0, air, &mut output.changes) {
                continue;
            }
            world.updates.notify(dimension, cell);
            destroyed.push((cell, block));
        }
        output.data_events.write(LevelEventDataRequest {
            dimension,
            event: LevelEvent::ParticlesBlockExplosion,
            data: block_particles(center, radius, &particles),
        });
        let fire = request.fire.then_some(world.rules.fire).flatten().and_then(|name| world.blocks.get_block_id(name));
        if let Some(fire) = fire {
            for &cell in &explosion.blocks {
                if world.level.get_block(dimension, cell.into(), 0) == Some(air) && world.rng.below(FIRE_CHANCE) == 0 {
                    world.level.set_block(dimension, cell.into(), 0, fire, &mut output.changes);
                    world.updates.notify(dimension, cell);
                }
            }
        }
        output.exploded.write(Exploded { request, center, blocks: destroyed });
    }
}

pub fn block_particles(center: Vec3, radius: f32, cells: &[IVec3]) -> nbtx::Value {
    let mut tag = nbtx::Compound::new();
    tag.insert("radius".into(), nbtx::Value::Float(radius));
    tag.insert("originX".into(), nbtx::Value::Float(center.x));
    tag.insert("originY".into(), nbtx::Value::Float(center.y));
    tag.insert("originZ".into(), nbtx::Value::Float(center.z));
    tag.insert("size".into(), nbtx::Value::Int(cells.len() as i32));
    for (index, cell) in cells.iter().enumerate() {
        tag.insert(format!("pos{index}x").into(), nbtx::Value::Float(cell.x as f32));
        tag.insert(format!("pos{index}y").into(), nbtx::Value::Float(cell.y as f32));
        tag.insert(format!("pos{index}z").into(), nbtx::Value::Float(cell.z as f32));
    }
    nbtx::Value::Compound(tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::physics::tests::flat_dimension;
    use crate::math::BlockPos;
    use crate::player::health::cause;

    fn registry() -> BlockRegistry {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        blocks
    }

    fn cast<'a>(level: &'a dyn DimensionAccess, blocks: &'a BlockRegistry) -> RayCast<'a> {
        RayCast {
            level,
            blocks,
            dimension: DimensionId(0),
            fire: false,
            allow_underwater: false,
            max_resistance: f32::MAX,
            resistances: None,
        }
    }

    #[test]
    fn rays_cover_the_shell_of_a_sixteen_cube() {
        let directions: Vec<Vec3> = ray_directions().collect();
        assert_eq!(directions.len(), 16 * 16 * 16 - 14 * 14 * 14);
        assert!(directions.iter().all(|direction| (direction.length() - 1.0).abs() < 1e-5));
    }

    #[test]
    fn ray_intensity_spans_seventy_to_one_hundred_thirty_percent() {
        assert!((ray_intensity(4.0, 0.0) - 2.8).abs() < 1e-5);
        assert!((ray_intensity(4.0, 1.0) - 5.2).abs() < 1e-5);
        assert!((block_cost(6.0) - 1.89).abs() < 1e-5);
    }

    #[test]
    fn damage_and_impact_follow_the_falloff() {
        assert_eq!(impact(9.0, 4.0, 1.0), None);
        assert_eq!(impact(0.0, 4.0, 1.0), Some(1.0));
        assert!((impact(4.0, 4.0, 0.5).unwrap() - 0.25).abs() < 1e-6);
        assert!((explosion_damage(1.0, 4.0, 1.0) - 57.0).abs() < 1e-4);
        assert!((explosion_damage(0.0, 4.0, 1.0) - 1.0).abs() < 1e-6);
        assert_eq!(explosion_damage(1.0, 4.0, 0.0), 0.0);
    }

    #[test]
    fn knockback_points_away_and_respects_resistance() {
        let push = knockback(Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), 0.5, 0.0);
        assert!((push - Vec3::new(0.5, 0.0, 0.0)).length() < 1e-6);
        assert!((knockback(Vec3::ZERO, Vec3::X, 1.0, 0.25) - Vec3::new(0.75, 0.0, 0.0)).length() < 1e-6);
        assert_eq!(knockback(Vec3::ZERO, Vec3::X, 1.0, 1.0), Vec3::ZERO);
        assert_eq!(knockback(Vec3::ZERO, Vec3::ZERO, 1.0, 0.0), Vec3::ZERO);
    }

    #[test]
    fn drops_decay_with_radius_unless_disabled() {
        let request = ExplosionRequest::new(DimensionId(0), Vec3::ZERO, 4.0);
        assert_eq!(request.drop_power(), 4.0);
        assert_eq!(request.with_drop_decay(false).drop_power(), 1.0);
    }

    fn blast(source: Option<ExplosionSource>) -> DamageRequest {
        let request = ExplosionRequest::new(DimensionId(0), Vec3::ZERO, 4.0);
        let request = match source {
            Some(source) => request.with_source(source),
            None => request,
        };
        request.damage(DamageId(1), Entity::from_raw_u32(9).unwrap(), 5.0)
    }

    fn source(entity: Entity, owner: Option<Entity>, attributed: bool) -> ExplosionSource {
        ExplosionSource {
            entity,
            owner,
            eye: Vec3::ZERO,
            velocity: Vec3::ZERO,
            attributed,
        }
    }

    #[test]
    fn an_owned_explosive_credits_its_owner_as_a_child_actor() {
        let (fireball, shooter) = (Entity::from_raw_u32(1).unwrap(), Entity::from_raw_u32(2).unwrap());
        let hurt = blast(Some(source(fireball, Some(shooter), false)));
        assert_eq!(hurt.source, DamageSource::Explosion(Some(shooter)));
        assert_eq!(hurt.source.attacker(), Some(shooter));
        assert_eq!(hurt.damager, Some(fireball));
        assert_eq!(hurt.origin(), Some(fireball));
        assert_eq!(hurt.cause_id(), cause::ENTITY_EXPLOSION);
        assert_eq!(hurt.source.death_message_key(), "death.attack.explosion.player");
    }

    #[test]
    fn unowned_tnt_or_mobs_credit_themselves() {
        let tnt = Entity::from_raw_u32(1).unwrap();
        let hurt = blast(Some(source(tnt, None, true)));
        assert_eq!(hurt.source, DamageSource::Explosion(Some(tnt)));
        assert_eq!(hurt.cause_id(), cause::ENTITY_EXPLOSION);
    }

    #[test]
    fn unattributed_or_sourceless_blasts_are_block_explosions() {
        let fireball = Entity::from_raw_u32(1).unwrap();
        let hurt = blast(Some(source(fireball, None, false)));
        assert_eq!((hurt.source, hurt.damager, hurt.cause_id()), (DamageSource::Explosion(None), Some(fireball), cause::BLOCK_EXPLOSION));
        let hurt = blast(None);
        assert_eq!((hurt.source, hurt.damager, hurt.cause_id()), (DamageSource::Explosion(None), None, cause::BLOCK_EXPLOSION));
        assert_eq!(hurt.source.attacker(), None);
        assert_eq!(hurt.source.death_message_key(), "death.attack.explosion");
    }

    #[test]
    fn the_resistance_cap_needs_a_source() {
        let capped = ExplosionRequest::new(DimensionId(0), Vec3::ZERO, 4.0).with_max_resistance(2.0);
        assert_eq!(capped.resistance_cap(), f32::MAX);
        let source = ExplosionSource {
            entity: Entity::PLACEHOLDER,
            owner: None,
            eye: Vec3::ZERO,
            velocity: Vec3::ZERO,
            attributed: false,
        };
        assert_eq!(capped.with_source(source).resistance_cap(), 2.0);
    }

    #[test]
    fn a_full_strength_blast_carves_stone_but_not_obsidian_or_bedrock() {
        let blocks = registry();
        let mut level = flat_dimension(&blocks, "minecraft:stone");
        let obsidian = blocks.get_block_id("minecraft:obsidian").unwrap();
        level.set_block(BlockPos::new(8, 3, 9), 0, obsidian);
        let reached = cast(&level, &blocks).reached(Vec3::new(8.5, 4.5, 8.5), 4.0, || 1.0);
        assert!(reached.contains(&IVec3::new(8, 3, 8)));
        assert!(!reached.contains(&IVec3::new(8, 3, 9)));
        assert!(reached.iter().all(|cell| level.get_block((*cell).into(), 0) != Some(blocks.air())));
    }

    fn walled_blast(glass_resistance: Option<f32>) -> (Vec<IVec3>, Vec<IVec3>) {
        use bevy_ecs::system::RunSystemOnce;
        let blocks = registry();
        let mut level = flat_dimension(&blocks, "minecraft:stone");
        let glass = blocks.get_block_id("minecraft:glass").unwrap();
        let wool = blocks.get_block_id("minecraft:white_wool").unwrap();
        for y in 4..9 {
            for z in 4..14 {
                level.set_block(BlockPos::new(6, y, z), 0, glass);
            }
        }
        let behind: Vec<IVec3> = (4..6).flat_map(|y| (7..11).map(move |z| IVec3::new(7, y, z))).collect();
        for cell in &behind {
            level.set_block((*cell).into(), 0, wool);
        }
        let mut world = World::new();
        world.insert_resource(blocks);
        crate::block_edit::tests::spawn_level(&mut world, level);
        world.insert_resource(AiRng::new(7));
        world.init_resource::<ExplosionQueue>();
        world.init_resource::<bevy_ecs::message::Messages<ExplosionRequest>>();
        if let Some(resistance) = glass_resistance {
            world.add_observer(move |mut resistances: bevy_ecs::observer::On<ExplosionResistances>| resistances.set(glass, resistance));
        }
        world.write_message(ExplosionRequest::new(DimensionId(0), Vec3::new(4.5, 4.5, 8.5), 4.0));
        world.run_system_once(gather_explosion_resistances).unwrap();
        world.run_system_once(plan_explosions).unwrap();
        let planned = std::mem::take(&mut world.resource_mut::<ExplosionQueue>().planned);
        assert_eq!(planned.len(), 1);
        (planned[0].blocks.clone(), behind)
    }

    #[test]
    fn a_resistance_override_stops_rays_and_shields_what_is_behind() {
        let (reached, behind) = walled_blast(None);
        assert!(behind.iter().any(|cell| reached.contains(cell)));
        let (reached, behind) = walled_blast(Some(300.0));
        assert!(behind.iter().all(|cell| !reached.contains(cell)));
        assert!(reached.iter().all(|cell| cell.x != 6 || cell.y < 4));
        assert!(reached.contains(&IVec3::new(4, 3, 8)));
    }

    #[test]
    fn fire_explosions_also_collect_the_air_they_cross() {
        let blocks = registry();
        let level = flat_dimension(&blocks, "minecraft:stone");
        let mut fiery = cast(&level, &blocks);
        fiery.fire = true;
        let reached = fiery.reached(Vec3::new(8.5, 6.5, 8.5), 1.0, || 0.5);
        assert!(reached.contains(&IVec3::new(8, 6, 8)));
    }

    #[test]
    fn water_stops_rays_unless_underwater_blasts_are_allowed() {
        let blocks = registry();
        let level = flat_dimension(&blocks, "minecraft:water");
        let center = Vec3::new(8.5, 3.5, 8.5);
        assert!(cast(&level, &blocks).reached(center, 4.0, || 1.0).is_empty());
        let mut underwater = cast(&level, &blocks);
        underwater.allow_underwater = true;
        underwater.max_resistance = 0.0;
        assert!(underwater.reached(center, 4.0, || 1.0).contains(&IVec3::new(8, 2, 8)));
    }

    #[test]
    fn seen_percent_is_full_in_the_open_and_zero_behind_a_wall() {
        let blocks = registry();
        let mut level = flat_dimension(&blocks, "minecraft:stone");
        let center = Vec3::new(4.5, 4.5, 8.5);
        let area = Aabb::from_feet(Vec3::new(8.5, 4.0, 8.5), 0.3, 1.8);
        assert_eq!(seen_percent(&level, &blocks, DimensionId(0), center, area), 1.0);
        let stone = blocks.get_block_id("minecraft:stone").unwrap();
        for y in 4..8 {
            for z in 6..12 {
                level.set_block(BlockPos::new(6, y, z), 0, stone);
            }
        }
        assert_eq!(seen_percent(&level, &blocks, DimensionId(0), center, area), 0.0);
        assert_eq!(seen_percent(&level, &blocks, DimensionId(0), Vec3::new(8.5, 5.0, 8.5), area), 1.0);
    }

    #[test]
    fn a_centre_inside_a_block_steps_back_along_the_source_velocity() {
        let blocks = registry();
        let level = flat_dimension(&blocks, "minecraft:stone");
        let inside = Vec3::new(8.5, 3.5, 8.5);
        let stepped = step_back(&level, &blocks, DimensionId(0), inside, Vec3::new(0.0, -1.5, 0.0));
        assert!((stepped - Vec3::new(8.5, 4.5, 8.5)).length() < 1e-5);
        assert_eq!(step_back(&level, &blocks, DimensionId(0), inside, Vec3::ZERO), inside);
        assert_eq!(
            step_back(&level, &blocks, DimensionId(0), Vec3::new(8.5, 1.5, 8.5), Vec3::new(0.0, -1.0, 0.0)),
            Vec3::new(8.5, 1.5, 8.5)
        );
    }

    #[test]
    fn block_particles_list_every_cell() {
        let nbtx::Value::Compound(tag) = block_particles(Vec3::new(1.0, 2.0, 3.0), 4.0, &[IVec3::new(5, 6, 7)]) else {
            panic!("not a compound");
        };
        assert_eq!(tag.get("size".as_bytes()), Some(&nbtx::Value::Int(1)));
        assert_eq!(tag.get("pos0y".as_bytes()), Some(&nbtx::Value::Float(6.0)));
        assert_eq!(tag.get("originZ".as_bytes()), Some(&nbtx::Value::Float(3.0)));
    }
}
