use crate::Tick;
use crate::actor::ai::AiRng;
use crate::actor::item::spawn_item_at;
use crate::actor::kind::ActorRegistry;
use crate::actor::orb::spawn_orbs;
use crate::actor::physics::{BlockCollision, Physics};
use crate::actor::projectile::{
    Launcher, Projectile, ProjectileDefinition, ProjectileHitMessage, ProjectileLaunchedMessage, ProjectileTarget, Projectiles, SoundName, body_box, look_direction, raycast_blocks, rotated_offset,
    rotation_for_velocity, segment_aabb,
};
use crate::actor::storage::ActorIdentifier;
use crate::actor::viewers::{ActorSet, ActorSwingMessage, Despawn, Viewers, update_viewers};
use crate::block::component::liquid_detection_component::LiquidType;
use crate::block::tick::liquid_of;
use crate::block::tick::vanilla::liquid;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::level::world_state::WorldState;
use crate::level::{DimensionId, Level, LevelSoundMessage};
use crate::loot::enchanting::ThreadRandom;
use crate::loot::{LootDrop, LootTables};
use crate::player::fall::FallTracker;
use crate::player::gamemode::Gamemode;
use crate::player::health::{Dead, Health};
use crate::player::item_use::ItemUseMessage;
use crate::player::wear::{ItemWearMessage, WearTarget};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH, Player, PlayerImpulseMessage};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::AuthoritativeMovement;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{IVec3, Vec3};
use serde::Deserialize;

pub trait HookRandom {
    fn unit(&mut self) -> f32;
    fn below(&mut self, bound: u32) -> u32;
    fn gaussian(&mut self) -> f32;
}

impl HookRandom for AiRng {
    fn unit(&mut self) -> f32 {
        AiRng::unit(self)
    }

    fn below(&mut self, bound: u32) -> u32 {
        AiRng::below(self, bound)
    }

    fn gaussian(&mut self) -> f32 {
        AiRng::gaussian(self)
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TeaseStep {
    pub below: i32,
    pub per_tick: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BiteDefinition {
    pub lure_base: i32,
    pub lure_per_level: i32,
    pub lure_spread: u32,
    pub animal_divisor: i32,
    pub animal_radius: f32,
    pub animal_family: String,
    pub tick_scale: i32,
    pub approach_base: i32,
    pub approach_spread: u32,
    pub window_base: i32,
    pub window_spread: u32,
    pub tease_floor: f32,
    pub tease_steps: Vec<TeaseStep>,
    pub tease_distance_base: f32,
    pub tease_distance_spread: f32,
    pub distance_scale: f32,
    pub angle_noise: f32,
    pub angle_degrees: f32,
    pub dip: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpeedDefinition {
    pub base: i32,
    pub boosted: i32,
    pub boost_chance: f32,
    pub dark_chance: f32,
    pub dark_penalty: i32,
    pub fast_biome_tag: String,
    pub sky_light: u8,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PullDefinition {
    pub factor: f32,
    pub head_offset: f32,
    pub lift: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BiomeLoot {
    pub biome_tag: String,
    pub table: String,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LootSource {
    pub table: String,
    #[serde(default)]
    pub alternatives: Vec<BiomeLoot>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ExperienceDefinition {
    pub min: u32,
    pub spread: u32,
    pub body_center: f32,
    pub look_offset: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RetrieveWear {
    pub nothing: i32,
    pub fish: i32,
    pub in_ground: i32,
    pub entity: i32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BobberDefinition {
    pub width: f32,
    pub height: f32,
    pub contact_inertia: f32,
    pub water_steps: u32,
    pub submerged_level: f32,
    pub bob_step: f32,
    pub bob_amplitude: f32,
    pub buoyancy: f32,
    pub buoyancy_cap: [f32; 2],
    pub buoyant_drag: f32,
    pub max_distance: f32,
    pub hit_margin: f32,
    pub hook_height: f32,
    pub lure_enchantment: u16,
    pub luck_enchantment: u16,
    pub pull: PullDefinition,
    pub bite: BiteDefinition,
    pub speed: SpeedDefinition,
    pub loot: LootSource,
    pub experience: ExperienceDefinition,
    pub wear: RetrieveWear,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Around {
    pub water_percentage: f32,
    pub in_water: bool,
    pub water_above: bool,
    pub depth: f32,
    pub collided: bool,
}

pub fn float(definition: &ProjectileDefinition, bobber: &BobberDefinition, velocity: Vec3, bob_timer: &mut f32, around: &Around) -> Vec3 {
    let mut drag = if around.collided { bobber.contact_inertia } else { definition.inertia };
    *bob_timer += bobber.bob_step;
    let (level, bob) = match (around.in_water, around.water_above) {
        (true, true) => (bobber.submerged_level, 0.0),
        (true, false) => (1.0 - around.depth, (bob_timer.sin() + 1.0) * bobber.bob_amplitude),
        (false, _) => (0.0, 0.0),
    };
    let mut vertical = velocity.y + (2.0 * around.water_percentage - 1.0) * definition.gravity;
    if level != 0.0 {
        vertical = ((level - bob) * bobber.buoyancy).min(vertical * bobber.buoyancy_cap[0] + bobber.buoyancy_cap[1]);
        drag *= bobber.buoyant_drag;
    }
    Vec3::new(velocity.x * drag, vertical * drag, velocity.z * drag)
}

pub fn cast_velocity(launcher: &Launcher, base_speed: f32, aim: Vec3, owner_velocity: Vec3, gaussian: impl FnMut() -> f32) -> Vec3 {
    launcher.spread(aim * base_speed + owner_velocity, gaussian) * launcher.power
}

impl PullDefinition {
    pub fn velocity(&self, owner_head: Vec3, target: Vec3) -> Vec3 {
        let pull = (owner_head + Vec3::Y * self.head_offset - target) * self.factor;
        Vec3::new(pull.x, pull.y + pull.length().sqrt() * self.lift, pull.z)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BiteState {
    pub lured: i32,
    pub hooked: i32,
    pub nibble: i32,
    pub fish_angle: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BiteEvent {
    Tease { x: f32, z: f32 },
    Approach { x: f32, z: f32, angle: f32, in_water: bool },
    Nibble,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiteContext {
    pub lure_level: i32,
    pub animals_near: bool,
    pub position: Vec3,
    pub speed: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BiteStep {
    pub events: Vec<BiteEvent>,
    pub dip: f32,
}

impl SpeedDefinition {
    pub fn roll(&self, random: &mut impl HookRandom, fast_biome: bool, raining: bool, sky: bool) -> i32 {
        let mut speed = self.base;
        if random.unit() < self.boost_chance && fast_biome {
            speed = self.boosted;
        }
        if random.unit() < self.boost_chance && raining {
            speed = self.boosted;
        }
        if random.unit() < self.dark_chance && !sky {
            speed -= self.dark_penalty;
        }
        speed
    }
}

impl BiteDefinition {
    pub fn step(&self, state: &mut BiteState, context: &BiteContext, random: &mut impl HookRandom, water_at: impl Fn(f32, f32) -> bool) -> BiteStep {
        let mut step = BiteStep::default();
        if state.nibble > 0 {
            state.nibble -= 1;
            if state.nibble == 0 {
                state.hooked = 0;
                state.lured = 0;
            }
            step.dip = random.unit() * random.unit() * random.unit() * self.dip;
            return step;
        }
        if !self.approach(state, context, random, &water_at, &mut step) {
            self.lure(state, context, random, &mut step);
        }
        step
    }

    fn approach(&self, state: &mut BiteState, context: &BiteContext, random: &mut impl HookRandom, water_at: &impl Fn(f32, f32) -> bool, step: &mut BiteStep) -> bool {
        let before = state.hooked;
        if before <= 0 {
            return false;
        }
        state.hooked = before - context.speed;
        if state.hooked <= 0 {
            state.nibble = random.below(self.window_spread) as i32 + self.window_base;
            step.events.push(BiteEvent::Nibble);
            return true;
        }
        state.fish_angle += random.gaussian() * self.angle_noise;
        let degrees = state.fish_angle * self.angle_degrees;
        let reach = state.hooked as f32 * self.distance_scale;
        let (x, z) = (degrees.sin() * reach, degrees.cos() * reach);
        step.events.push(BiteEvent::Approach {
            x,
            z,
            angle: degrees,
            in_water: water_at(context.position.x + x, context.position.z + z),
        });
        true
    }

    fn lure(&self, state: &mut BiteState, context: &BiteContext, random: &mut impl HookRandom, step: &mut BiteStep) {
        if state.lured < 1 {
            let base = self.lure_base - self.lure_per_level * context.lure_level;
            let mut wait = base + random.below(self.lure_spread) as i32;
            if context.animals_near {
                wait = (wait as f32 / self.animal_divisor as f32).floor() as i32;
            }
            state.lured = wait.max(1) * self.tick_scale;
            return;
        }
        state.lured -= context.speed;
        if random.unit() < self.tease_chance(state.lured) {
            let angle = random.unit() * 360.0 * self.angle_degrees;
            let distance = random.unit() * self.tease_distance_spread + self.tease_distance_base;
            step.events.push(BiteEvent::Tease {
                x: context.position.x + angle.sin() * distance * self.distance_scale,
                z: context.position.z + angle.cos() * distance * self.distance_scale,
            });
        }
        if state.lured < 1 {
            state.fish_angle = random.unit() * 360.0;
            state.hooked = random.below(self.approach_spread) as i32 + self.approach_base;
        }
    }

    pub fn tease_chance(&self, remaining: i32) -> f32 {
        self.tease_steps
            .iter()
            .find(|step| remaining < step.below)
            .map_or(self.tease_floor, |step| (step.below - remaining) as f32 * step.per_tick + self.tease_floor)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Fish,
    InGround,
    Entity,
}

impl Outcome {
    pub fn decide(target_alive: bool, nibble: i32, owner_exists: bool, in_ground: bool) -> Self {
        if in_ground {
            Self::InGround
        } else if target_alive {
            Self::Entity
        } else if nibble >= 1 && owner_exists {
            Self::Fish
        } else {
            Self::Nothing
        }
    }

    pub fn wear(self, wear: &RetrieveWear) -> i32 {
        match self {
            Self::Nothing => wear.nothing,
            Self::Fish => wear.fish,
            Self::InGround => wear.in_ground,
            Self::Entity => wear.entity,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnerView {
    pub alive: bool,
    pub holds_rod: bool,
    pub same_dimension: bool,
    pub distance_squared: f32,
}

impl BobberDefinition {
    pub fn lost(&self, owner: Option<OwnerView>) -> bool {
        match owner {
            None => true,
            Some(owner) => !owner.alive || !owner.holds_rod || !owner.same_dimension || owner.distance_squared > self.max_distance * self.max_distance,
        }
    }

    pub fn loot_table(&self, mut biome_has_tag: impl FnMut(&str) -> bool) -> &str {
        self.loot
            .alternatives
            .iter()
            .find(|alternative| biome_has_tag(&alternative.biome_tag))
            .map_or(self.loot.table.as_str(), |alternative| alternative.table.as_str())
    }
}

impl ExperienceDefinition {
    pub fn roll(&self, random: &mut impl HookRandom) -> i32 {
        (random.below(self.spread) + self.min) as i32
    }
}

#[derive(Component, Clone, Debug, Default)]
pub struct FishingHook {
    pub in_ground: bool,
    pub collided: bool,
    pub target: Option<Entity>,
    pub bob_timer: f32,
    pub bite: BiteState,
    pub fish_x: f32,
    pub fish_z: f32,
    pub fish_angle: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct ActiveHook(pub Entity);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Luck(pub f32);

#[derive(Message, Clone, Copy, Debug)]
pub struct HookRetrieval {
    pub hook: Entity,
    pub by_use: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookEvent {
    FishPosition,
    BiteTime,
    Tease,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct HookEventMessage {
    pub hook: Entity,
    pub event: HookEvent,
}

fn slice_cells(min: Vec3, max: Vec3) -> (IVec3, IVec3) {
    (min.floor().as_ivec3(), max.floor().as_ivec3())
}

const LIQUID_LAYER: usize = 1;
const SOLID_LAYER: usize = 0;

struct Sea<'a> {
    level: &'a Level,
    blocks: &'a BlockRegistry,
    dimension: i32,
}

impl Sea<'_> {
    fn liquid_is(&self, cell: IVec3, kind: LiquidType) -> bool {
        [LIQUID_LAYER, SOLID_LAYER]
            .into_iter()
            .find_map(|layer| self.level.get_block(self.dimension, cell.x, cell.y, cell.z, layer).and_then(|block| liquid_of(self.blocks, block)))
            .is_some_and(|found| found.flow.liquid == kind)
    }

    fn contains_water(&self, min: Vec3, max: Vec3) -> bool {
        let (low, high) = slice_cells(min, max);
        (low.x..=high.x).any(|x| (low.y..=high.y).any(|y| (low.z..=high.z).any(|z| self.liquid_is(IVec3::new(x, y, z), liquid::WATER))))
    }

    fn water_percentage(&self, bobber: &BobberDefinition, position: Vec3) -> f32 {
        let half = bobber.width / 2.0;
        let steps = bobber.water_steps.max(1);
        let submerged = (0..steps)
            .filter(|index| {
                let low = position.y + bobber.height * *index as f32 / steps as f32;
                let high = position.y + bobber.height * (*index + 1) as f32 / steps as f32;
                self.contains_water(Vec3::new(position.x - half, low, position.z - half), Vec3::new(position.x + half, high, position.z + half))
            })
            .count();
        submerged as f32 / steps as f32
    }

    fn around(&self, bobber: &BobberDefinition, position: Vec3, collided: bool) -> Around {
        let cell = position.floor().as_ivec3();
        Around {
            water_percentage: self.water_percentage(bobber, position),
            in_water: self.liquid_is(cell, liquid::WATER),
            water_above: self.liquid_is(cell + IVec3::Y, liquid::WATER),
            depth: position.y - cell.y as f32,
            collided,
        }
    }

    fn biome_has_tag(&self, position: Vec3, tag: &str) -> bool {
        let cell = position.floor().as_ivec3();
        let Some(chunk) = self.level.dimension(self.dimension).and_then(|dimension| dimension.get_chunk(cell.x >> 4, cell.z >> 4)) else {
            return false;
        };
        let Some(id) = chunk.get_biome((cell.x & 15) as u8, cell.y, (cell.z & 15) as u8) else {
            return false;
        };
        crate::worldgen::shared::biome::BiomeRegistry::vanilla()
            .pack_name(id)
            .is_some_and(|name| crate::level::biome::definitions::has_tag(&format!("minecraft:{name}"), tag))
    }

    fn sees_sky(&self, cell: IVec3, sky_light: u8) -> bool {
        self.level.light(self.dimension, cell).is_some_and(|light| light.sky >= sky_light)
    }
}

type Victim = (
    Entity,
    &'static Transform,
    &'static DimensionId,
    Option<&'static Physics>,
    Has<Player>,
    Option<&'static Gamemode>,
    Has<Dead>,
);
type VictimFilter = (With<Health>, Without<Projectile>);
type OwnerState = (&'static Transform, &'static DimensionId, &'static PlayerInventory, Has<Dead>);
type PlayerCast = (
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static PlayerInventory,
    Option<&'static ActiveHook>,
    Option<&'static AuthoritativeMovement>,
    Has<Dead>,
);

fn victim_box(transform: &Transform, physics: Option<&Physics>, is_player: bool) -> Option<(Vec3, f32, f32)> {
    match (is_player, physics) {
        (true, _) => Some((transform.position - Vec3::Y * PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PLAYER_HEIGHT)),
        (false, Some(physics)) => Some((transform.position, physics.width, physics.height)),
        (false, None) => None,
    }
}

pub fn drop_attach_point(launcher: &Launcher, previous_feet: Vec3, eye_height: f32, yaw: f32) -> Vec3 {
    previous_feet + Vec3::Y * eye_height + rotated_offset(Vec3::from_array(launcher.spawn_offset), -yaw)
}

fn holds_rod(definitions: &Projectiles, items: &ItemRegistry, inventory: &PlayerInventory, hook_identifier: &str) -> bool {
    let held = inventory.held_item();
    !held.is_empty()
        && items
            .identifier(held.id)
            .and_then(|identifier| definitions.launchers.get(identifier))
            .is_some_and(|launcher| launcher.toggle.is_some() && launcher.projectile == hook_identifier)
}

#[allow(clippy::too_many_arguments)]
pub fn use_rod(
    mut uses: MessageReader<ItemUseMessage>,
    items: Res<ItemRegistry>,
    projectiles: Res<Projectiles>,
    players: Query<PlayerCast, With<Player>>,
    live: Query<(), (With<FishingHook>, Without<Despawn>)>,
    mut server_state: ResMut<ServerState>,
    mut rng: ResMut<AiRng>,
    mut retrievals: MessageWriter<HookRetrieval>,
    mut launched: MessageWriter<ProjectileLaunchedMessage>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut swings: MessageWriter<ActorSwingMessage>,
    mut commands: Commands,
    mut acted: bevy_ecs::prelude::Local<Vec<Entity>>,
) {
    acted.clear();
    for message in uses.read() {
        let Some(launcher) = projectiles.launcher(&items, message.item) else { continue };
        let Some(toggle) = launcher.toggle.as_ref() else { continue };
        if !launcher.fires_on(message.kind) || acted.contains(&message.entity) {
            continue;
        }
        let Ok((transform, dimension, gamemode, inventory, active, movement, dead)) = players.get(message.entity) else {
            continue;
        };
        if dead || !gamemode.allows_interaction() {
            continue;
        }
        acted.push(message.entity);
        swings.write(ActorSwingMessage { actor: message.entity });
        if let Some(active) = active {
            if live.contains(active.0) {
                retrievals.write(HookRetrieval { hook: active.0, by_use: true });
            } else {
                commands.entity(message.entity).remove::<ActiveHook>();
            }
            continue;
        }
        let owner_velocity = movement.map_or(Vec3::ZERO, |movement| movement.state.velocity);
        let velocity = cast_velocity(&launcher, toggle.base_speed, look_direction(transform.rotation), owner_velocity, || rng.gaussian());
        let (previous_feet, eye_height) = match movement {
            Some(movement) => (movement.state.position - owner_velocity, movement.state.dimensions.eye_height),
            None => (transform.position - Vec3::Y * PLAYER_EYE_HEIGHT - owner_velocity, PLAYER_EYE_HEIGHT),
        };
        let drop_point = drop_attach_point(&launcher, previous_feet, eye_height, transform.rotation.y);
        let position = drop_point + owner_velocity;
        let hook = commands
            .spawn((
                Projectile {
                    identifier: launcher.projectile.clone(),
                    owner: Some(message.entity),
                    item: ItemStack {
                        count: 1,
                        ..inventory.held_item().clone()
                    },
                    age: 0,
                    stuck: None,
                },
                FishingHook::default(),
                ActorId {
                    unique_id: server_state.get_unique_id(),
                    runtime_id: server_state.get_runtime_id(),
                },
                Transform {
                    position,
                    velocity,
                    rotation: rotation_for_velocity(velocity, transform.rotation.y),
                },
                DimensionId(dimension.0),
                Viewers::default(),
            ))
            .id();
        commands.entity(message.entity).insert(ActiveHook(hook));
        launched.write(ProjectileLaunchedMessage {
            projectile: hook,
            identifier: launcher.projectile.clone(),
            owner: message.entity,
        });
        if let Some(SoundName(sound)) = toggle.sound {
            sounds.write(LevelSoundMessage {
                dimension_id: dimension.0,
                name: sound,
                position: drop_point,
                data: -1,
            });
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn tick_hooks(
    mut hooks: Query<(Entity, &mut FishingHook, &mut Projectile, &mut Transform, &DimensionId), Without<Despawn>>,
    victims: Query<Victim, VictimFilter>,
    owners: Query<OwnerState, (With<Player>, Without<Projectile>)>,
    animals: Query<(&ActorIdentifier, &Transform, &DimensionId), Without<Projectile>>,
    registry: Res<ActorRegistry>,
    definitions: Res<Projectiles>,
    items: Res<ItemRegistry>,
    world_state: Res<WorldState>,
    level: Option<Res<Level>>,
    blocks: Res<BlockRegistry>,
    mut rng: ResMut<AiRng>,
    mut hits: MessageWriter<ProjectileHitMessage>,
    mut retrievals: MessageWriter<HookRetrieval>,
    mut events: MessageWriter<HookEventMessage>,
    mut commands: Commands,
) {
    let Some(level) = level else { return };
    for (entity, mut hook, mut projectile, mut transform, dimension) in &mut hooks {
        let Some((definition, bobber)) = definitions
            .definitions
            .get(&projectile.identifier)
            .and_then(|definition| definition.bobber.as_ref().map(|bobber| (definition, bobber)))
        else {
            continue;
        };
        let sea = Sea {
            level: &level,
            blocks: &blocks,
            dimension: dimension.0,
        };
        let around = sea.around(bobber, transform.position, hook.collided);
        if !around.in_water && sea.liquid_is(transform.position.floor().as_ivec3(), liquid::LAVA) {
            retrievals.write(HookRetrieval { hook: entity, by_use: false });
            continue;
        }
        let hook = &mut *hook;
        transform.velocity = float(definition, bobber, transform.velocity, &mut hook.bob_timer, &around);

        let mut targeted = hook.target.and_then(|target| victims.get(target).ok());
        if hook.target.is_some() && targeted.is_none() {
            hook.target = None;
        }
        if let Some((_, target, _, physics, is_player, gamemode, dead)) = targeted.take() {
            let Some((feet, _, height)) = victim_box(target, physics, is_player) else {
                commands.entity(entity).insert(Despawn);
                continue;
            };
            if dead || gamemode.is_some_and(|mode| !mode.visible()) {
                commands.entity(entity).insert(Despawn);
                continue;
            }
            transform.position = Vec3::new(target.position.x, feet.y + height * bobber.hook_height, target.position.z);
            transform.velocity = target.velocity;
        } else {
            let (from, velocity) = (transform.position, transform.velocity);
            let to = from + velocity;
            let hit = if hook.in_ground {
                None
            } else {
                let collision = BlockCollision {
                    level: &level,
                    blocks: &blocks,
                    dimension: dimension.0,
                    air: blocks.get_block_id("minecraft:air"),
                    moving: None,
                };
                let block = raycast_blocks(&collision, from, to);
                let actor = victims
                    .iter()
                    .filter(|(candidate, _, target_dimension, _, _, gamemode, dead)| {
                        Some(*candidate) != projectile.owner && target_dimension.0 == dimension.0 && !dead && gamemode.is_none_or(|mode| mode.visible())
                    })
                    .filter_map(|(candidate, target, _, physics, is_player, _, _)| {
                        let (feet, width, height) = victim_box(target, physics, is_player)?;
                        let (min, max) = body_box(feet, width, height);
                        segment_aabb(from, to, min - Vec3::splat(bobber.hit_margin), max + Vec3::splat(bobber.hit_margin)).map(|t| (t, candidate))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                match (block, actor) {
                    (Some((block_t, position, id)), Some((actor_t, _))) if block_t <= actor_t => Some(ProjectileTarget::Block { position, block: id }),
                    (_, Some((_, target))) => Some(ProjectileTarget::Actor(target)),
                    (Some((_, position, id)), None) => Some(ProjectileTarget::Block { position, block: id }),
                    (None, None) => None,
                }
            };
            if let Some(target) = hit {
                match target {
                    ProjectileTarget::Actor(victim) => hook.target = Some(victim),
                    _ => hook.in_ground = true,
                }
                hits.write(ProjectileHitMessage {
                    projectile: entity,
                    identifier: projectile.identifier.clone(),
                    owner: projectile.owner,
                    item: projectile.item.clone(),
                    dimension: dimension.0,
                    position: from,
                    velocity,
                    age: projectile.age,
                    target,
                });
            } else {
                let collision = BlockCollision {
                    level: &level,
                    blocks: &blocks,
                    dimension: dimension.0,
                    air: blocks.get_block_id("minecraft:air"),
                    moving: None,
                };
                let (moved, blocked) = collision.shift(&Physics::new(bobber.width, bobber.height, 0.0, 0.0), from, velocity);
                transform.position = moved;
                hook.collided = blocked[0] || blocked[2] || (blocked[1] && velocity.y < 0.0);
                for (axis, stopped) in blocked.into_iter().enumerate() {
                    if stopped {
                        transform.velocity[axis] = 0.0;
                    }
                }
                projectile.age += 1;
                if sea.water_percentage(bobber, moved) > 0.0 {
                    let owner_inventory = projectile.owner.and_then(|owner| owners.get(owner).ok()).map(|(_, _, inventory, _)| inventory);
                    let cell = moved.floor().as_ivec3();
                    let above = cell + IVec3::Y;
                    let speed = if hook.bite.nibble > 0 {
                        0
                    } else {
                        bobber.speed.roll(
                            &mut *rng,
                            sea.biome_has_tag(moved, &bobber.speed.fast_biome_tag),
                            world_state.weather.is_raining() && sea.sees_sky(above, bobber.speed.sky_light),
                            sea.sees_sky(above, bobber.speed.sky_light),
                        )
                    };
                    let animals_near = animals.iter().any(|(identifier, animal, animal_dimension)| {
                        animal_dimension.0 == dimension.0
                            && (animal.position - moved).abs().max_element() <= bobber.bite.animal_radius
                            && registry.get(identifier.0).is_some_and(|kind| kind.has_family(&bobber.bite.animal_family))
                    });
                    let context = BiteContext {
                        lure_level: owner_inventory.map_or(0, |inventory| i32::from(inventory.held_item().enchantment_level(bobber.lure_enchantment))),
                        animals_near,
                        position: moved,
                        speed,
                    };
                    let step = bobber.bite.step(&mut hook.bite, &context, &mut *rng, |x, z| {
                        sea.liquid_is(IVec3::new(x.floor() as i32, moved.y.floor() as i32, z.floor() as i32), liquid::WATER)
                    });
                    transform.velocity.y -= step.dip;
                    for event in step.events {
                        match event {
                            BiteEvent::Tease { x, z } => {
                                (hook.fish_x, hook.fish_z) = (x, z);
                                events.write(HookEventMessage {
                                    hook: entity,
                                    event: HookEvent::Tease,
                                });
                            }
                            BiteEvent::Approach { x, z, angle, in_water } => {
                                (hook.fish_x, hook.fish_z, hook.fish_angle) = (x, z, angle);
                                if in_water {
                                    events.write(HookEventMessage {
                                        hook: entity,
                                        event: HookEvent::FishPosition,
                                    });
                                }
                            }
                            BiteEvent::Nibble => {
                                events.write(HookEventMessage {
                                    hook: entity,
                                    event: HookEvent::BiteTime,
                                });
                            }
                        }
                    }
                }
            }
        }

        let view = projectile.owner.and_then(|owner| owners.get(owner).ok()).map(|(owner, owner_dimension, inventory, dead)| OwnerView {
            alive: !dead,
            holds_rod: holds_rod(&definitions, &items, inventory, &projectile.identifier),
            same_dimension: owner_dimension.0 == dimension.0,
            distance_squared: transform.position.distance_squared(Vec3::new(owner.position.x, owner.position.y - PLAYER_EYE_HEIGHT, owner.position.z)),
        });
        if bobber.lost(view) {
            commands.entity(entity).insert(Despawn);
        }
    }
}

type ActorState = (
    &'static mut Transform,
    Option<&'static PlayerInventory>,
    Option<&'static mut AuthoritativeMovement>,
    Option<&'static mut FallTracker>,
    Option<&'static Luck>,
    Has<Player>,
    Has<Dead>,
);

fn loot_stack(tables: &LootTables, items: &ItemRegistry, drop: &LootDrop) -> Option<ItemStack> {
    let identifier = tables.identifier_of(drop);
    let enchanted = tables.enchant(drop, &mut ThreadRandom);
    let id = match enchanted.as_ref().and_then(|enchanted| enchanted.item.as_deref()) {
        Some(replacement) => items.get(replacement)?,
        None => items.get(&identifier)?,
    };
    let mapped = identifier != drop.item;
    let mut stack = ItemStack {
        id,
        count: drop.count.max(1) as u16,
        meta: if mapped { 0 } else { drop.data.unwrap_or(0).max(0) as u32 },
        block_runtime_id: items.block_runtime_id(id).unwrap_or(0),
        data: None,
    };
    if let (Some(fraction), Some(max)) = (drop.damage_fraction, items.max_durability(id)) {
        stack.edit_data(|data| data.damage = (max as f32 * fraction) as i32);
    }
    if let Some(enchanted) = enchanted {
        stack.edit_data(|data| {
            for (id, level) in enchanted.enchantments {
                data.enchant(id, level);
            }
        });
    }
    Some(stack)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn retrieve_hooks(
    mut requests: MessageReader<HookRetrieval>,
    hooks: Query<(&FishingHook, &Projectile, &Transform, &DimensionId), Without<Despawn>>,
    mut actors: Query<ActorState, Without<Projectile>>,
    definitions: Res<Projectiles>,
    items: Res<ItemRegistry>,
    tables: Res<LootTables>,
    level: Option<Res<Level>>,
    blocks: Res<BlockRegistry>,
    world_state: Res<WorldState>,
    mut rng: ResMut<AiRng>,
    mut server_state: ResMut<ServerState>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    mut wear: MessageWriter<ItemWearMessage>,
    mut commands: Commands,
    mut done: bevy_ecs::prelude::Local<Vec<Entity>>,
) {
    done.clear();
    for request in requests.read() {
        if done.contains(&request.hook) {
            continue;
        }
        let Ok((hook, projectile, transform, dimension)) = hooks.get(request.hook) else { continue };
        let Some(bobber) = definitions.definitions.get(&projectile.identifier).and_then(|definition| definition.bobber.as_ref()) else {
            continue;
        };
        done.push(request.hook);
        commands.entity(request.hook).insert(Despawn);

        let owner = projectile.owner.and_then(|owner| {
            actors.get(owner).ok().map(|(transform, inventory, movement, _, luck, _, _)| {
                let (feet, height) = movement.map_or((transform.position - Vec3::Y * PLAYER_EYE_HEIGHT, PLAYER_HEIGHT), |movement| {
                    (movement.state.position, movement.state.dimensions.height)
                });
                (
                    owner,
                    transform.position,
                    transform.rotation,
                    inventory.map(|inventory| (inventory.held_slot(), inventory.held_item().clone())),
                    luck.map_or(0.0, |luck| luck.0),
                    feet + Vec3::Y * height * bobber.experience.body_center,
                )
            })
        });
        let target_alive = hook.target.is_some_and(|target| actors.get(target).is_ok_and(|(.., dead)| !dead));
        let outcome = Outcome::decide(target_alive, hook.bite.nibble, owner.is_some(), hook.in_ground);

        if let (true, Some(target), Some((_, head, ..))) = (target_alive, hook.target, owner.as_ref())
            && let Ok((mut target_transform, _, movement, fall, _, is_player, _)) = actors.get_mut(target)
        {
            let velocity = bobber.pull.velocity(*head, target_transform.position);
            if let Some(mut fall) = fall {
                fall.reset();
            }
            if is_player {
                if let Some(mut movement) = movement {
                    movement.set_knockback(velocity);
                }
                impulses.write(PlayerImpulseMessage { entity: target, velocity });
            } else {
                target_transform.velocity = velocity;
            }
        }

        if let (Some((_, head, rotation, held, luck, body_center)), Some(level)) = (owner.as_ref(), level.as_deref()) {
            let mob_loot = world_state.rules.do_mob_loot;
            let caught = hook.bite.nibble >= 1 && !target_alive;
            if caught {
                let sea = Sea {
                    level,
                    blocks: &blocks,
                    dimension: dimension.0,
                };
                let enchantment_luck = held.as_ref().map_or(0.0, |(_, stack)| f32::from(stack.enchantment_level(bobber.luck_enchantment)));
                let table = bobber.loot_table(|tag| sea.biome_has_tag(transform.position, tag)).to_owned();
                let center = *body_center + look_direction(*rotation) * bobber.experience.look_offset;
                for drop in tables.roll(&table, enchantment_luck + luck, &mut *rng) {
                    let Some(stack) = loot_stack(&tables, &items, &drop) else { continue };
                    let velocity = bobber.pull.velocity(*head, transform.position);
                    spawn_item_at(&mut commands, &mut server_state, ItemEntity::fished(stack), transform.position, velocity, dimension.0);
                    if mob_loot {
                        spawn_orbs(&mut commands, &mut server_state, bobber.experience.roll(&mut *rng), center, dimension.0);
                    }
                }
            }
        }

        if request.by_use
            && let Some((owner_entity, _, _, Some((slot, _)), _, _)) = owner
        {
            let amount = outcome.wear(&bobber.wear);
            if amount > 0 {
                wear.write(ItemWearMessage {
                    entity: owner_entity,
                    target: WearTarget::Main(slot as usize),
                    amount,
                });
            }
        }
    }
}

pub fn clear_owner_links(owners: Query<(Entity, &ActiveHook)>, live: Query<(), (With<FishingHook>, Without<Despawn>)>, mut commands: Commands) {
    for (entity, active) in &owners {
        if !live.contains(active.0) {
            commands.entity(entity).remove::<ActiveHook>();
        }
    }
}

pub struct FishingPlugin;

impl Plugin for FishingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LootTables>()
            .add_message::<HookRetrieval>()
            .add_message::<HookEventMessage>()
            .add_message::<ProjectileLaunchedMessage>()
            .add_message::<ItemWearMessage>()
            .add_message::<LevelSoundMessage>()
            .add_message::<ActorSwingMessage>()
            .add_message::<PlayerImpulseMessage>()
            .add_systems(
                Tick,
                (use_rod, tick_hooks, retrieve_hooks, clear_owner_links)
                    .chain()
                    .after(crate::actor::projectile::tick_projectiles)
                    .in_set(ActorSet::Simulate)
                    .before(update_viewers),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla::projectile::vanilla_projectiles;

    struct Script {
        units: Vec<f32>,
        belows: Vec<u32>,
    }

    impl Script {
        fn new(units: &[f32], belows: &[u32]) -> Self {
            Self {
                units: units.to_vec(),
                belows: belows.to_vec(),
            }
        }
    }

    impl HookRandom for Script {
        fn unit(&mut self) -> f32 {
            if self.units.is_empty() { 0.5 } else { self.units.remove(0) }
        }

        fn below(&mut self, _: u32) -> u32 {
            if self.belows.is_empty() { 0 } else { self.belows.remove(0) }
        }

        fn gaussian(&mut self) -> f32 {
            0.0
        }
    }

    fn vanilla() -> (ProjectileDefinition, BobberDefinition, Launcher) {
        let projectiles = vanilla_projectiles();
        let definition = projectiles.definitions["minecraft:fishing_hook"].clone();
        let bobber = definition.bobber.clone().expect("the hook is a bobber");
        (definition, bobber, projectiles.launchers["minecraft:fishing_rod"].clone())
    }

    fn context(lure_level: i32, animals_near: bool, speed: i32) -> BiteContext {
        BiteContext {
            lure_level,
            animals_near,
            position: Vec3::ZERO,
            speed,
        }
    }

    #[test]
    fn the_cast_travels_at_one_and_a_half_blocks_per_tick_along_the_look_direction() {
        let (_, _, launcher) = vanilla();
        let toggle = launcher.toggle.clone().unwrap();
        let straight = cast_velocity(&launcher, toggle.base_speed, Vec3::Z, Vec3::ZERO, || 0.0);
        assert!(straight.abs_diff_eq(Vec3::new(0.0, 0.0, 1.5), 1e-6));
        let noisy = cast_velocity(&launcher, toggle.base_speed, Vec3::Z, Vec3::ZERO, || 1.0);
        assert!(noisy.abs_diff_eq(Vec3::new(0.01125, 0.01125, 1.51125), 1e-5));
        let moving = cast_velocity(&launcher, toggle.base_speed, Vec3::Z, Vec3::new(0.4, 0.0, 0.0), || 0.0);
        assert!(moving.abs_diff_eq(Vec3::new(1.0, 0.0, 1.0) * 1.5 / 2.0f32.sqrt(), 1e-5));
        assert_eq!(launcher.power, 1.5);
        assert!(launcher.origin(Vec3::new(0.0, 1.62, 0.0)).abs_diff_eq(Vec3::new(0.0, 1.32, 0.15), 1e-6));
        assert_eq!(toggle.sound, Some(SoundName("throw")));
    }

    #[test]
    fn in_the_air_the_hook_falls_and_slows_and_touching_something_slows_it_harder() {
        let (definition, bobber, _) = vanilla();
        let mut timer = 0.0;
        let air = float(&definition, &bobber, Vec3::new(1.0, 0.0, 0.0), &mut timer, &Around::default());
        assert!(air.abs_diff_eq(Vec3::new(0.92, -0.04 * 0.92, 0.0), 1e-6));
        let touching = float(&definition, &bobber, Vec3::new(1.0, 0.0, 0.0), &mut timer, &Around { collided: true, ..Around::default() });
        assert!((touching.x - 0.5).abs() < 1e-6);
        assert!((timer - 0.2).abs() < 1e-6);
    }

    #[test]
    fn in_water_the_hook_floats_up_to_the_surface_and_bobs() {
        let (definition, bobber, _) = vanilla();
        let around = |depth: f32, water_above: bool| Around {
            water_percentage: 1.0,
            in_water: true,
            water_above,
            depth,
            collided: false,
        };
        let mut timer = 0.0;
        let rising = float(&definition, &bobber, Vec3::ZERO, &mut timer, &around(0.2, false));
        assert!((rising.y - 0.082 * 0.92 * 0.9).abs() < 1e-6);
        assert!((timer - 0.1).abs() < 1e-6);
        let sinking = float(&definition, &bobber, Vec3::ZERO, &mut 0.0, &around(0.99, false));
        assert!(sinking.y < 0.0);
        let submerged = float(&definition, &bobber, Vec3::ZERO, &mut 0.0, &around(0.5, true));
        assert!((submerged.y - 0.082 * 0.92 * 0.9).abs() < 1e-6);
        let mut timer = 0.0;
        let mut y = 0.0f32;
        let mut velocity = Vec3::ZERO;
        for _ in 0..200 {
            velocity = float(&definition, &bobber, velocity, &mut timer, &around(0.5 + y, false));
            y += velocity.y;
        }
        assert!(y > 0.0 && y < 0.5, "the hook settles just below the surface: {y}");
        assert!(velocity.y.abs() < 0.02);
    }

    #[test]
    fn the_lure_enchantment_shortens_the_wait_and_water_animals_quarter_it() {
        let (_, bobber, _) = vanilla();
        let bite = &bobber.bite;
        let wait = |lure: i32, animals: bool, spread: u32| {
            let mut state = BiteState::default();
            bite.step(&mut state, &context(lure, animals, 1), &mut Script::new(&[], &[spread]), |_, _| true);
            state.lured
        };
        assert_eq!(wait(0, false, 12), (5 + 12) * 20);
        assert_eq!(wait(3, false, 0), 20);
        assert_eq!(wait(3, false, 12), 40);
        assert_eq!(wait(3, false, 24), 14 * 20);
        assert_eq!(wait(0, true, 12), (17 / 4) * 20);
        assert_eq!(wait(3, true, 3), 20);
    }

    #[test]
    fn the_wait_runs_down_by_the_speed_then_a_fish_approaches_and_bites() {
        let (_, bobber, _) = vanilla();
        let bite = &bobber.bite;
        let mut state = BiteState { lured: 21, ..BiteState::default() };
        let step = bite.step(&mut state, &context(0, false, 2), &mut Script::new(&[0.99], &[]), |_, _| true);
        assert_eq!(state.lured, 19);
        assert!(step.events.is_empty());
        assert!((bite.tease_chance(19) - 0.2).abs() < 1e-6);
        assert!((bite.tease_chance(30) - 0.35).abs() < 1e-6);
        assert!((bite.tease_chance(50) - 0.25).abs() < 1e-6);
        assert_eq!(bite.tease_chance(70), 0.15);

        let mut state = BiteState { lured: 1, ..BiteState::default() };
        let step = bite.step(&mut state, &context(0, false, 1), &mut Script::new(&[0.0, 0.25, 0.5, 0.5], &[40]), |_, _| true);
        assert!(matches!(step.events.as_slice(), [BiteEvent::Tease { .. }]));
        assert_eq!((state.lured, state.hooked), (0, 60));

        let mut state = BiteState { hooked: 60, ..BiteState::default() };
        let step = bite.step(&mut state, &context(0, false, 1), &mut Script::new(&[], &[]), |_, _| true);
        assert_eq!(state.hooked, 59);
        assert!(matches!(step.events.as_slice(), [BiteEvent::Approach { in_water: true, .. }]));
        let step = bite.step(&mut state, &context(0, false, 1), &mut Script::new(&[], &[]), |_, _| false);
        assert!(matches!(step.events.as_slice(), [BiteEvent::Approach { in_water: false, .. }]));

        let mut state = BiteState { hooked: 1, ..BiteState::default() };
        let step = bite.step(&mut state, &context(0, false, 1), &mut Script::new(&[], &[7]), |_, _| true);
        assert_eq!(step.events, vec![BiteEvent::Nibble]);
        assert_eq!((state.hooked, state.nibble), (0, 17));

        let step = bite.step(&mut state, &context(0, false, 1), &mut Script::new(&[1.0, 1.0, 1.0], &[]), |_, _| true);
        assert_eq!(state.nibble, 16);
        assert!((step.dip - 0.5).abs() < 1e-6);
        state.nibble = 1;
        bite.step(&mut state, &context(0, false, 1), &mut Script::new(&[], &[]), |_, _| true);
        assert_eq!(state, BiteState::default());
    }

    #[test]
    fn rain_open_sky_and_fast_biomes_change_the_fishing_speed_without_stacking() {
        let (_, bobber, _) = vanilla();
        let speed = &bobber.speed;
        assert_eq!(speed.roll(&mut Script::new(&[0.9, 0.9, 0.9], &[]), true, true, true), 1);
        assert_eq!(speed.roll(&mut Script::new(&[0.1, 0.9, 0.9], &[]), true, false, true), 2);
        assert_eq!(speed.roll(&mut Script::new(&[0.1, 0.1, 0.9], &[]), true, true, true), 2);
        assert_eq!(speed.roll(&mut Script::new(&[0.9, 0.9, 0.1], &[]), false, false, false), 0);
        assert_eq!(speed.roll(&mut Script::new(&[0.1, 0.9, 0.1], &[]), true, false, false), 1);
        assert_eq!(speed.roll(&mut Script::new(&[0.9, 0.9, 0.9], &[]), false, false, false), 1);
    }

    #[test]
    fn the_pull_aims_one_block_above_the_owner_head_and_lifts_by_the_root_of_the_distance() {
        let (_, bobber, _) = vanilla();
        let pull = bobber.pull.velocity(Vec3::new(0.0, 1.62, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let direct = Vec3::new(-1.0, 0.262, 0.0);
        let lift = direct.length().sqrt() * 0.08;
        assert!(pull.abs_diff_eq(Vec3::new(-1.0, 0.262 + lift, 0.0), 1e-5));
        assert!(bobber.pull.velocity(Vec3::new(0.0, -1.0, 0.0), Vec3::ZERO).abs_diff_eq(Vec3::ZERO, 1e-6));
    }

    #[test]
    fn the_rod_wears_by_what_the_retrieve_did() {
        let (_, bobber, _) = vanilla();
        let wear = |target_alive, nibble, owner, ground| Outcome::decide(target_alive, nibble, owner, ground).wear(&bobber.wear);
        assert_eq!(wear(false, 0, true, false), 0);
        assert_eq!(wear(false, 5, true, false), 1);
        assert_eq!(wear(false, 5, false, false), 0);
        assert_eq!(wear(false, 0, true, true), 2);
        assert_eq!(wear(true, 0, true, false), 3);
        assert_eq!(wear(true, 5, true, true), 2);
        assert_eq!(wear(true, 5, true, false), 3);
    }

    #[test]
    fn the_hook_is_lost_when_the_owner_is_gone_dead_not_holding_the_rod_or_too_far() {
        let (_, bobber, _) = vanilla();
        let owner = OwnerView {
            alive: true,
            holds_rod: true,
            same_dimension: true,
            distance_squared: 1024.0,
        };
        assert!(!bobber.lost(Some(owner)));
        assert!(bobber.lost(None));
        assert!(bobber.lost(Some(OwnerView { alive: false, ..owner })));
        assert!(bobber.lost(Some(OwnerView { holds_rod: false, ..owner })));
        assert!(bobber.lost(Some(OwnerView { same_dimension: false, ..owner })));
        assert!(bobber.lost(Some(OwnerView { distance_squared: 1024.5, ..owner })));
    }

    #[test]
    fn a_slice_ending_exactly_on_a_block_boundary_includes_that_block() {
        let (low, high) = slice_cells(Vec3::new(0.25, 63.0, 0.25), Vec3::new(0.75, 64.0, 0.75));
        assert_eq!((low, high), (IVec3::new(0, 63, 0), IVec3::new(0, 64, 0)));
    }

    #[test]
    fn the_cast_starts_at_the_previous_camera_lowered_and_pushed_forward_along_the_yaw() {
        let launcher = Launcher {
            spawn_offset: [0.0, -0.3, 0.15],
            ..vanilla().2
        };
        let standing = drop_attach_point(&launcher, Vec3::new(10.0, 64.0, 5.0), 1.62001, 0.0);
        assert!(standing.abs_diff_eq(Vec3::new(10.0, 65.32001, 5.15), 1e-4));
        let east = drop_attach_point(&launcher, Vec3::ZERO, 1.62001, -90.0);
        assert!(east.abs_diff_eq(Vec3::new(0.15, 1.32001, 0.0), 1e-4));
        let sneaking = drop_attach_point(&launcher, Vec3::ZERO, 1.27001, 0.0);
        assert!((sneaking.y - 0.97001).abs() < 1e-4);
    }

    #[test]
    fn jungle_biomes_switch_the_loot_table() {
        let (_, bobber, _) = vanilla();
        assert_eq!(bobber.loot_table(|tag| tag == "jungle"), "loot_tables/gameplay/jungle_fishing.json");
        assert_eq!(bobber.loot_table(|_| false), "loot_tables/gameplay/fishing.json");
    }

    #[test]
    fn each_caught_item_rolls_one_to_five_experience() {
        let (_, bobber, _) = vanilla();
        assert_eq!(bobber.experience.roll(&mut Script::new(&[], &[0])), 1);
        assert_eq!(bobber.experience.roll(&mut Script::new(&[], &[4])), 5);
    }
}
