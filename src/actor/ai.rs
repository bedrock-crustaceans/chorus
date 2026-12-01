use crate::actor::hostile::{AttackDamage, MobAttackMessage, Target, TargetCandidate};
use crate::actor::physics::{BlockCollision, Physics};
use crate::block::component::fluid_component::FluidComponent;
use crate::block::tick::splitmix64;
use crate::entity::components::transform::Transform;
use crate::level::world_state::{Difficulty, WorldState};
use crate::level::{DimensionId, Level};
use crate::network::session::Session;
use crate::player::PLAYER_EYE_HEIGHT;
use crate::player::Player;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::registry::block_registry::BlockRegistry;
use crate::server::ServerState;
use crate::world::tick_area::SimulatedChunks;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Component, Entity, Has, Local, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::TAU;

pub const MAX_GOALS: usize = 5;
pub const MAX_BRAIN_UPDATES_PER_TICK: usize = 512;
pub const WALK_SPEED: f32 = 0.25;
pub const WANDER_RANGE: f32 = 6.0;
pub const WANDER_MIN_DISTANCE: f32 = 2.0;
pub const WANDER_ARRIVAL_DISTANCE: f32 = 0.3;
pub const WANDER_BLOCKED_TICKS: u32 = 20;
pub const WANDER_COOLDOWN: (i64, i64) = (100, 200);
pub const LOOK_RANGE: f32 = 6.0;
pub const LOOK_CHANCE: f32 = 0.02;
pub const LOOK_DURATION: (i64, i64) = (40, 100);
pub const KNOCKBACK_THRESHOLD: f32 = 0.02;
pub const MAX_TURN_PER_TICK: f32 = 30.0;
pub const MAX_STEP_DOWN: i32 = 3;
const WANDER_ATTEMPTS: usize = 4;
const EYE_HEIGHT: f32 = 1.62;

#[derive(Resource, Clone, Debug)]
pub struct AiRng {
    state: u64,
}

impl AiRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        splitmix64(&mut self.state)
    }

    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    pub fn between_ticks(&mut self, (low, high): (i64, i64)) -> i64 {
        if high <= low {
            return low;
        }
        low + (self.next_u64() % (high - low + 1) as u64) as i64
    }

    pub fn chance(&mut self, probability: f32) -> bool {
        self.unit() < probability
    }
}

impl Default for AiRng {
    fn default() -> Self {
        Self::new(rand::random())
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct BrainBudget(pub usize);

impl Default for BrainBudget {
    fn default() -> Self {
        Self(MAX_BRAIN_UPDATES_PER_TICK)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GoalStatus {
    #[default]
    Running,
    Finished,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Steer {
    pub walk_to: Option<Vec3>,
    pub look_at: Option<Vec3>,
    pub walk_speed: Option<f32>,
    pub attack: bool,
    pub set_target: Option<Option<Entity>>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GoalState {
    pub target: Option<Vec3>,
    pub remaining: i64,
    pub blocked_ticks: u32,
    pub age: u32,
}

pub struct GoalContext<'a> {
    pub position: Vec3,
    pub rotation: Vec2,
    pub tick: i64,
    pub moved: f32,
    pub nearest_player: Option<Vec3>,
    pub candidates: &'a [TargetCandidate],
    pub target: Option<Entity>,
    pub difficulty: Difficulty,
    pub rng: &'a mut AiRng,
    pub solid: &'a dyn Fn(IVec3) -> bool,
    pub state: &'a mut GoalState,
    pub steer: &'a mut Steer,
}

pub type CanStart = fn(&mut GoalContext) -> bool;
pub type Start = fn(&mut GoalContext);
pub type TickGoal = fn(&mut GoalContext) -> GoalStatus;
pub type Stop = fn(&mut GoalContext);

#[derive(Clone, Copy)]
pub struct GoalDef {
    pub name: &'static str,
    pub priority: u8,
    pub cooldown: (i64, i64),
    pub can_start: CanStart,
    pub start: Start,
    pub tick: TickGoal,
    pub stop: Stop,
}

pub(crate) fn no_start(_: &mut GoalContext) {}

pub(crate) fn clear_state(context: &mut GoalContext) {
    *context.state = GoalState::default();
}

fn wander_can_start(context: &mut GoalContext) -> bool {
    for _ in 0..WANDER_ATTEMPTS {
        let angle = context.rng.between(0.0, TAU);
        let distance = context.rng.between(WANDER_MIN_DISTANCE, WANDER_RANGE);
        let target = context.position + Vec3::new(angle.cos() * distance, 0.0, angle.sin() * distance);
        let feet = target.floor().as_ivec3();
        if !(context.solid)(feet) && !(context.solid)(feet + IVec3::Y) {
            context.state.target = Some(target);
            return true;
        }
    }
    false
}

fn wander_tick(context: &mut GoalContext) -> GoalStatus {
    let Some(target) = context.state.target else { return GoalStatus::Finished };
    if (target - context.position).with_y(0.0).length() < WANDER_ARRIVAL_DISTANCE {
        return GoalStatus::Finished;
    }
    if context.state.age > 0 && context.moved < WALK_SPEED * 0.25 {
        context.state.blocked_ticks += 1;
    } else {
        context.state.blocked_ticks = 0;
    }
    if context.state.blocked_ticks > WANDER_BLOCKED_TICKS {
        return GoalStatus::Finished;
    }
    context.steer.walk_to = Some(target);
    GoalStatus::Running
}

fn player_in_range(context: &GoalContext) -> Option<Vec3> {
    context.nearest_player.filter(|player| (*player - context.position).length() <= LOOK_RANGE)
}

fn look_can_start(context: &mut GoalContext) -> bool {
    player_in_range(context).is_some() && context.rng.chance(LOOK_CHANCE)
}

fn look_start(context: &mut GoalContext) {
    context.state.remaining = context.rng.between_ticks(LOOK_DURATION);
}

fn look_tick(context: &mut GoalContext) -> GoalStatus {
    context.state.remaining -= 1;
    let Some(player) = player_in_range(context) else { return GoalStatus::Finished };
    if context.state.remaining <= 0 {
        return GoalStatus::Finished;
    }
    context.steer.look_at = Some(player);
    GoalStatus::Running
}

fn idle_can_start(_: &mut GoalContext) -> bool {
    true
}

fn idle_tick(_: &mut GoalContext) -> GoalStatus {
    GoalStatus::Running
}

pub const WANDER: GoalDef = GoalDef {
    name: "wander",
    priority: 3,
    cooldown: WANDER_COOLDOWN,
    can_start: wander_can_start,
    start: no_start,
    tick: wander_tick,
    stop: clear_state,
};

pub const LOOK_AT_PLAYER: GoalDef = GoalDef {
    name: "look_at_player",
    priority: 4,
    cooldown: (0, 0),
    can_start: look_can_start,
    start: look_start,
    tick: look_tick,
    stop: clear_state,
};

pub const IDLE: GoalDef = GoalDef {
    name: "idle",
    priority: u8::MAX,
    cooldown: (0, 0),
    can_start: idle_can_start,
    start: no_start,
    tick: idle_tick,
    stop: clear_state,
};

#[derive(Component, Clone, Copy)]
pub struct Goals(pub &'static [GoalDef]);

#[derive(Component, Clone, Debug, Default)]
pub struct Brain {
    pub active: Option<usize>,
    pub ready_at: [i64; MAX_GOALS],
    pub states: [GoalState; MAX_GOALS],
    pub moved: f32,
    pub updates: u64,
}

pub struct BrainInput<'a> {
    pub position: Vec3,
    pub rotation: Vec2,
    pub tick: i64,
    pub nearest_player: Option<Vec3>,
    pub candidates: &'a [TargetCandidate],
    pub target: Option<Entity>,
    pub difficulty: Difficulty,
    pub solid: &'a dyn Fn(IVec3) -> bool,
}

fn context<'a>(input: &BrainInput<'a>, moved: f32, state: &'a mut GoalState, steer: &'a mut Steer, rng: &'a mut AiRng) -> GoalContext<'a> {
    GoalContext {
        position: input.position,
        rotation: input.rotation,
        tick: input.tick,
        moved,
        nearest_player: input.nearest_player,
        candidates: input.candidates,
        target: input.target,
        difficulty: input.difficulty,
        rng,
        solid: input.solid,
        state,
        steer,
    }
}

impl Brain {
    fn stop(&mut self, goals: &[GoalDef], index: usize, input: &BrainInput, rng: &mut AiRng) {
        let mut steer = Steer::default();
        (goals[index].stop)(&mut context(input, self.moved, &mut self.states[index], &mut steer, rng));
        self.ready_at[index] = input.tick + rng.between_ticks(goals[index].cooldown);
        if self.active == Some(index) {
            self.active = None;
        }
    }

    pub fn update(&mut self, goals: &[GoalDef], input: &BrainInput, rng: &mut AiRng) -> Steer {
        self.updates += 1;
        let goals = &goals[..goals.len().min(MAX_GOALS)];
        let mut order = [0usize; MAX_GOALS];
        for (index, slot) in order.iter_mut().enumerate() {
            *slot = index;
        }
        let order = &mut order[..goals.len()];
        order.sort_by_key(|&index| goals[index].priority);

        for &index in order.iter() {
            if self.active.is_some_and(|active| goals[index].priority >= goals[active].priority) {
                break;
            }
            if self.ready_at[index] > input.tick {
                continue;
            }
            let mut steer = Steer::default();
            if !(goals[index].can_start)(&mut context(input, self.moved, &mut self.states[index], &mut steer, rng)) {
                continue;
            }
            if let Some(active) = self.active {
                self.stop(goals, active, input, rng);
            }
            let state = &mut self.states[index];
            state.age = 0;
            (goals[index].start)(&mut context(input, self.moved, state, &mut steer, rng));
            self.active = Some(index);
            break;
        }

        let Some(active) = self.active else { return Steer::default() };
        let mut steer = Steer::default();
        let status = (goals[active].tick)(&mut context(input, self.moved, &mut self.states[active], &mut steer, rng));
        self.states[active].age += 1;
        if status == GoalStatus::Finished {
            self.stop(goals, active, input, rng);
            return Steer {
                set_target: steer.set_target,
                ..Steer::default()
            };
        }
        steer
    }
}

pub fn nearest_position(origin: Vec3, candidates: impl IntoIterator<Item = Vec3>) -> Option<Vec3> {
    candidates.into_iter().min_by(|a, b| a.distance_squared(origin).total_cmp(&b.distance_squared(origin)))
}

fn angle_difference(from: f32, to: f32) -> f32 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

fn turn_toward(current: f32, target: f32) -> f32 {
    current + angle_difference(current, target).clamp(-MAX_TURN_PER_TICK, MAX_TURN_PER_TICK)
}

pub fn yaw_toward(direction: Vec3) -> f32 {
    (-direction.x).atan2(direction.z).to_degrees()
}

fn pitch_toward(direction: Vec3) -> f32 {
    (-direction.y).atan2(direction.with_y(0.0).length()).to_degrees()
}

type Mob = (
    Entity,
    &'static mut Brain,
    &'static Goals,
    &'static mut Transform,
    &'static Physics,
    &'static DimensionId,
    Option<&'static mut Target>,
    Option<&'static AttackDamage>,
);
type Observer = (&'static ChunkView, &'static Transform, &'static DimensionId, &'static Gamemode, Entity, Has<Dead>);
type ObserverFilter = (With<Player>, With<Session>, Without<Brain>);

#[derive(SystemParam)]
pub struct BrainEnvironment<'w> {
    simulated: Res<'w, SimulatedChunks>,
    budget: Res<'w, BrainBudget>,
    level: Option<Res<'w, Level>>,
    blocks: Res<'w, BlockRegistry>,
    server: Res<'w, ServerState>,
    world_state: Res<'w, WorldState>,
    rng: ResMut<'w, AiRng>,
    attacks: MessageWriter<'w, MobAttackMessage>,
}

pub fn run_brains(environment: BrainEnvironment, views: Query<Observer, ObserverFilter>, mut mobs: Query<Mob, Without<Dead>>, mut cursor: Local<usize>) {
    let BrainEnvironment {
        simulated,
        budget,
        level,
        blocks,
        server,
        world_state,
        mut rng,
        mut attacks,
    } = environment;
    let Some(level) = level else { return };
    if simulated.is_empty() {
        return;
    }
    let eligible: Vec<Entity> = mobs
        .iter()
        .filter(|(_, _, _, transform, _, dimension, ..)| {
            let block = transform.position.floor().as_ivec3();
            level.get_block(dimension.0, block.x, block.y, block.z, 0).is_some()
                && simulated.contains(dimension.0, (block.x >> 4, block.z >> 4))
                && transform.velocity.with_y(0.0).length() <= KNOCKBACK_THRESHOLD
        })
        .map(|(entity, ..)| entity)
        .collect();
    let total = eligible.len();
    if total == 0 {
        return;
    }
    let players: Vec<(i32, Vec3)> = views
        .iter()
        .filter(|(_, _, _, gamemode, ..)| gamemode.visible())
        .map(|(_, transform, dimension, ..)| (dimension.0, transform.position))
        .collect();
    let mut candidates: HashMap<i32, Vec<TargetCandidate>> = HashMap::new();
    for (_, transform, dimension, gamemode, entity, dead) in &views {
        if !dead && !gamemode.invulnerable() {
            candidates.entry(dimension.0).or_default().push(TargetCandidate {
                entity,
                position: transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0),
            });
        }
    }
    let air = Some(blocks.air());
    let tick = server.tick();
    let start = *cursor % total;
    *cursor = cursor.wrapping_add(budget.0);

    for index in 0..budget.0.min(total) {
        let Ok((entity, mut brain, goals, mut transform, physics, dimension, mut target, damage)) = mobs.get_mut(eligible[(start + index) % total]) else {
            continue;
        };
        let position = transform.position;

        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: dimension.0,
            air,
        };
        let solid = |block: IVec3| collision.collision_box(block).is_some();
        let nearby = players.iter().filter(|(player_dimension, _)| *player_dimension == dimension.0).map(|(_, position)| *position);
        let input = BrainInput {
            position,
            rotation: transform.rotation,
            tick,
            nearest_player: nearest_position(position, nearby),
            candidates: candidates.get(&dimension.0).map_or(&[], Vec::as_slice),
            target: target.as_ref().and_then(|target| target.0),
            difficulty: world_state.difficulty,
            solid: &solid,
        };
        let steer = brain.update(goals.0, &input, &mut rng);
        if let (Some(change), Some(target)) = (steer.set_target, target.as_mut()) {
            target.0 = change;
        }
        if let (true, Some(victim), Some(damage)) = (steer.attack, input.target, damage) {
            attacks.write(MobAttackMessage {
                attacker: entity,
                target: victim,
                damage: damage.for_difficulty(world_state.difficulty),
            });
        }

        let mut new_position = position;
        let mut new_rotation = transform.rotation;
        brain.moved = 0.0;
        if let Some(target) = steer.walk_to {
            let offset = (target - position).with_y(0.0);
            let length = offset.length();
            if length > 1e-4 {
                let direction = offset / length;
                let stepped = collision.walk(physics, position, direction * length.min(steer.walk_speed.unwrap_or(WALK_SPEED)));
                if safe_step(&collision, position, stepped) {
                    new_position = stepped;
                }
                brain.moved = (new_position - position).with_y(0.0).length();
                new_rotation.y = turn_toward(new_rotation.y, yaw_toward(direction));
            }
        } else if let Some(target) = steer.look_at {
            let eyes = position + Vec3::new(0.0, physics.height * 0.8, 0.0);
            let direction = target + Vec3::new(0.0, EYE_HEIGHT, 0.0) - eyes;
            new_rotation.y = turn_toward(new_rotation.y, yaw_toward(direction));
            new_rotation.x = turn_toward(new_rotation.x, pitch_toward(direction));
        }
        if new_position != position {
            transform.position = new_position;
        }
        if new_rotation != transform.rotation {
            transform.rotation = new_rotation;
        }
    }
}

fn safe_step(collision: &BlockCollision, from: Vec3, to: Vec3) -> bool {
    let (current, next) = (from.floor().as_ivec3(), to.floor().as_ivec3());
    if current.x == next.x && current.z == next.z {
        return true;
    }
    let fluid = |cell: IVec3| {
        collision
            .level
            .get_block(collision.dimension, cell.x, cell.y, cell.z, 0)
            .is_some_and(|id| collision.blocks.component::<FluidComponent>(id).is_some())
    };
    if fluid(next) && !fluid(current) {
        return false;
    }
    (1..=MAX_STEP_DOWN + 1).any(|depth| {
        let below = next - IVec3::Y * depth;
        collision.collision_box(below).is_some() || fluid(below)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(_: IVec3) -> bool {
        false
    }

    fn walled(_: IVec3) -> bool {
        true
    }

    fn input<'a>(position: Vec3, nearest: Option<Vec3>, tick: i64, solid: &'a dyn Fn(IVec3) -> bool) -> BrainInput<'a> {
        BrainInput {
            position,
            rotation: Vec2::ZERO,
            tick,
            nearest_player: nearest,
            candidates: &[],
            target: None,
            difficulty: Difficulty::Normal,
            solid,
        }
    }

    #[test]
    fn wander_picks_a_target_within_range() {
        let mut rng = AiRng::new(7);
        let mut brain = Brain::default();
        let origin = Vec3::new(10.5, 4.0, -3.5);
        let steer = brain.update(&[WANDER], &input(origin, None, 0, &open), &mut rng);
        let target = brain.states[0].target.expect("wander picked a target");
        let offset = (target - origin).with_y(0.0).length();
        assert!((WANDER_MIN_DISTANCE..=WANDER_RANGE).contains(&offset), "offset {offset}");
        assert_eq!(steer.walk_to, Some(target));
    }

    #[test]
    fn wander_never_starts_inside_walls_and_rests_after_arriving() {
        let mut rng = AiRng::new(7);
        let mut brain = Brain::default();
        brain.update(&[WANDER], &input(Vec3::ZERO, None, 0, &walled), &mut rng);
        assert!(brain.active.is_none());

        brain.update(&[WANDER], &input(Vec3::ZERO, None, 0, &open), &mut rng);
        let target = brain.states[0].target.unwrap();
        brain.update(&[WANDER], &input(target, None, 1, &open), &mut rng);
        assert!(brain.active.is_none());
        assert!((1 + WANDER_COOLDOWN.0..=1 + WANDER_COOLDOWN.1).contains(&brain.ready_at[0]));
        brain.update(&[WANDER], &input(target, None, 2, &open), &mut rng);
        assert!(brain.active.is_none());
    }

    #[test]
    fn wander_gives_up_after_being_blocked_too_long() {
        let mut rng = AiRng::new(3);
        let mut brain = Brain::default();
        let mut ticks = 0;
        while ticks == 0 || brain.active.is_some() {
            brain.moved = 0.0;
            brain.update(&[WANDER], &input(Vec3::ZERO, None, 0, &open), &mut rng);
            ticks += 1;
            assert!(ticks < 100, "never gave up");
        }
        assert!(ticks as u32 <= WANDER_BLOCKED_TICKS + 3, "blocked for {ticks} ticks");
    }

    #[test]
    fn look_at_player_only_starts_near_a_player_and_holds_for_a_while() {
        let mut rng = AiRng::new(11);
        let mut brain = Brain::default();
        let far = Some(Vec3::new(20.0, 0.0, 0.0));
        for tick in 0..500 {
            brain.update(&[LOOK_AT_PLAYER], &input(Vec3::ZERO, far, tick, &open), &mut rng);
        }
        assert!(brain.active.is_none());

        let near = Some(Vec3::new(3.0, 0.0, 0.0));
        let mut tick = 0;
        while brain.update(&[LOOK_AT_PLAYER], &input(Vec3::ZERO, near, tick, &open), &mut rng).look_at.is_none() {
            tick += 1;
            assert!(tick < 5000, "never started");
        }
        let mut held = 1;
        while brain.update(&[LOOK_AT_PLAYER], &input(Vec3::ZERO, near, tick + held, &open), &mut rng).look_at.is_some() {
            held += 1;
        }
        assert!((LOOK_DURATION.0 - 1..=LOOK_DURATION.1).contains(&held), "held {held}");
    }

    #[test]
    fn nearest_position_picks_the_closest_candidate() {
        let candidates = [Vec3::new(5.0, 0.0, 0.0), Vec3::new(-2.0, 0.0, 1.0), Vec3::new(0.0, 9.0, 0.0)];
        assert_eq!(nearest_position(Vec3::ZERO, candidates), Some(Vec3::new(-2.0, 0.0, 1.0)));
        assert_eq!(nearest_position(Vec3::ZERO, []), None);
    }

    #[test]
    fn higher_priority_goals_win_regardless_of_list_order() {
        let mut rng = AiRng::new(5);
        let mut brain = Brain::default();
        let goals = [IDLE, WANDER];
        brain.update(&goals, &input(Vec3::ZERO, None, 0, &open), &mut rng);
        assert_eq!(brain.active, Some(1));

        let mut brain = Brain::default();
        brain.update(&[IDLE], &input(Vec3::ZERO, None, 0, &open), &mut rng);
        assert_eq!(brain.active, Some(0));
        brain.update(&[IDLE, WANDER], &input(Vec3::ZERO, None, 1, &open), &mut rng);
        assert_eq!(brain.active, Some(1));
    }

    #[test]
    fn yaw_points_the_way_bedrock_faces() {
        assert!(yaw_toward(Vec3::Z).abs() < 1e-4);
        assert!((yaw_toward(Vec3::NEG_X) - 90.0).abs() < 1e-4);
        assert!((angle_difference(350.0, 10.0) - 20.0).abs() < 1e-4);
    }

    #[test]
    fn mobs_do_not_step_off_deep_drops_or_into_liquids() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let mut level = crate::server_auth::block::tests::flat_level(&blocks);
        let air = blocks.air();
        let water = blocks.get_block_id("minecraft:water").unwrap();
        let dimension = level.dimension_mut(0).unwrap();
        for y in 0..=3 {
            dimension.set_block(9, y, 8, 0, air);
        }
        dimension.set_block(8, 4, 9, 0, water);
        let collision = BlockCollision {
            level: &level,
            blocks: &blocks,
            dimension: 0,
            air: Some(air),
        };
        let feet = Vec3::new(8.5, 4.0, 8.5);
        assert!(safe_step(&collision, feet, Vec3::new(7.5, 4.0, 8.5)));
        assert!(safe_step(&collision, feet, Vec3::new(8.9, 4.0, 8.5)));
        assert!(!safe_step(&collision, feet, Vec3::new(9.5, 4.0, 8.5)));
        assert!(!safe_step(&collision, feet, Vec3::new(8.5, 4.0, 9.5)));
    }

    #[test]
    fn mobs_outside_simulated_chunks_do_not_use_the_brain_budget() {
        use crate::core::config::NetworkLimitsConfig;
        use crate::network::session::login::LoginConfig;
        use crate::network::transport::SessionId;
        use bedrock::network::login::{LoginOptions, NetworkSettings};
        use bevy_ecs::message::Messages;
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;
        use std::sync::Arc;

        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let level = crate::server_auth::block::tests::flat_level(&blocks);
        let mut world = World::new();
        world.insert_resource(blocks);
        world.insert_resource(level);
        world.insert_resource(crate::core::config::LevelConfig::default());
        world.insert_resource(BrainBudget(1));
        world.init_resource::<SimulatedChunks>();
        world.insert_resource(ServerState::new());
        world.insert_resource(WorldState::default());
        world.insert_resource(AiRng::new(1));
        world.init_resource::<Messages<MobAttackMessage>>();
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from("player"),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        world.spawn((
            session,
            Player,
            ChunkView {
                center: Some((0, 0)),
                ..ChunkView::default()
            },
            Transform::at(Vec3::new(8.5, 6.0, 8.5)),
            DimensionId(0),
            Gamemode::Survival,
        ));
        let mob = |world: &mut World, position: Vec3| {
            world
                .spawn((Brain::default(), Goals(&[]), Transform::at(position), Physics::new(0.9, 0.9, 0.08, 0.98), DimensionId(0)))
                .id()
        };
        world.run_system_once(crate::world::tick_area::update_simulated_chunks).expect("simulated chunks update");
        mob(&mut world, Vec3::new(4000.5, 4.0, 4.5));
        let near = mob(&mut world, Vec3::new(4.5, 4.0, 4.5));
        for _ in 0..4 {
            world.run_system_once(run_brains).expect("brains run");
        }
        assert_eq!(world.get::<Brain>(near).expect("near mob").updates, 4);
    }
}
