use crate::Tick;
use crate::block::block_id;
use crate::block::component::block_mechanic_component::{BlockMechanic, BlockMechanicComponent};
use crate::block::state::block_state::BlockState;
use crate::chat::PlayerTranslatedMessage;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::level::Level;
use crate::level::world_state::{WeatherKind, WorldState};
use crate::level::{BlockUpdatedMessage, DimensionId};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealtMessage, Dead};
use crate::player::spawn::{SpawnPoint, SpawnPointChangedMessage};
use crate::player::{PLAYER_EYE_HEIGHT, Player, PlayerFlags};
use crate::redstone::tnt::ExplosionMessage;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::GameSet;
use crate::server_auth::block::{BlockPlaceMessage, placement_free, resync_block};
use crate::world::behavior::{BlockBehavior, BlockContext, BlockUpdates};

use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, With};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::collections::HashSet;

pub const NIGHT_START: i64 = 12542;
pub const NIGHT_END: i64 = 23460;
pub const SLEEP_REACH_HORIZONTAL: f32 = 3.0;
pub const SLEEP_REACH_VERTICAL: f32 = 2.0;
pub const SLEEP_TICKS_TO_SKIP_NIGHT: u32 = 100;
const THUNDER_SLEEP_LEVEL: f32 = 0.9;
const BED_EXPLOSION_POWER: f32 = 5.0;
const BED_SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];

const NO_SLEEP: &str = "tile.bed.noSleep";
const TOO_FAR: &str = "tile.bed.tooFar";
const OCCUPIED: &str = "tile.bed.occupied";
const OBSTRUCTED: &str = "tile.bed.obstructed";
pub const NOT_VALID: &str = "tile.bed.notValid";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedState {
    pub direction: i32,
    pub head: bool,
    pub occupied: bool,
}

impl BedState {
    pub fn read(registry: &BlockRegistry, block_id: i32) -> Option<Self> {
        let permutation = registry.get_permutation(block_id)?;
        if !registry.component::<BlockMechanicComponent>(block_id).is_some_and(|component| component.mechanic == BlockMechanic::Bed) {
            return None;
        }
        let BlockState::Int(direction) = permutation.get_state_value("direction")? else {
            return None;
        };
        let flag = |name: &str| matches!(permutation.get_state_value(name), Some(BlockState::Bool(true)));
        Some(Self {
            direction: *direction,
            head: flag("head_piece_bit"),
            occupied: flag("occupied_bit"),
        })
    }

    pub fn block_id(&self, registry: &BlockRegistry) -> Option<i32> {
        registry.get_block_id_with_states(
            block_id::BED,
            &[
                ("direction", BlockState::Int(self.direction)),
                ("head_piece_bit", BlockState::Bool(self.head)),
                ("occupied_bit", BlockState::Bool(self.occupied)),
            ],
        )
    }

    pub fn halves(&self, position: IVec3) -> (IVec3, IVec3) {
        let offset = head_offset(self.direction);
        if self.head { (position - offset, position) } else { (position, position + offset) }
    }
}

pub fn is_bed(registry: &BlockRegistry, block_id: i32) -> bool {
    BedState::read(registry, block_id).is_some()
}

pub fn head_offset(direction: i32) -> IVec3 {
    match direction.rem_euclid(4) {
        0 => IVec3::Z,
        1 => IVec3::NEG_X,
        2 => IVec3::NEG_Z,
        _ => IVec3::X,
    }
}

pub fn direction_from_yaw(yaw: f32) -> i32 {
    ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4)
}

pub fn placed_halves(foot: IVec3, yaw: f32) -> (i32, IVec3) {
    let direction = direction_from_yaw(yaw);
    (direction, foot + head_offset(direction))
}

pub fn placeable_block(stack: &ItemStack, registry: &BlockRegistry, items: &ItemRegistry) -> Option<i32> {
    if stack.block_runtime_id != 0 {
        return Some(stack.block_runtime_id);
    }
    items.identifier(stack.id).and_then(|identifier| registry.block_for_item(identifier))
}

fn is_passable(level: &Level, registry: &BlockRegistry, dimension: i32, position: IVec3) -> bool {
    placement_free(level, registry, dimension, position)
}

fn is_support(level: &Level, registry: &BlockRegistry, dimension: i32, position: IVec3) -> bool {
    level.get_block(dimension, position.x, position.y, position.z, 0).is_some() && !is_passable(level, registry, dimension, position)
}

pub fn bed_placeable(level: &Level, registry: &BlockRegistry, dimension: i32, foot: IVec3, yaw: f32) -> bool {
    let (_, head) = placed_halves(foot, yaw);
    [foot, head]
        .into_iter()
        .all(|half| placement_free(level, registry, dimension, half) && is_support(level, registry, dimension, half - IVec3::Y))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepError {
    NotNight,
    TooFar,
    Occupied,
    Obstructed,
}

impl SleepError {
    pub fn message_key(self) -> &'static str {
        match self {
            Self::NotNight => NO_SLEEP,
            Self::TooFar => TOO_FAR,
            Self::Occupied => OCCUPIED,
            Self::Obstructed => OBSTRUCTED,
        }
    }
}

pub fn is_night(time: i64) -> bool {
    (NIGHT_START..=NIGHT_END).contains(&time)
}

pub fn bed_check(feet: Vec3, bed: IVec3, occupied: bool, obstructed: bool) -> Result<(), SleepError> {
    if occupied {
        return Err(SleepError::Occupied);
    }
    let center = bed.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    let offset = (feet - center).abs();
    if offset.x > SLEEP_REACH_HORIZONTAL || offset.z > SLEEP_REACH_HORIZONTAL || offset.y > SLEEP_REACH_VERTICAL {
        return Err(SleepError::TooFar);
    }
    if obstructed {
        return Err(SleepError::Obstructed);
    }
    Ok(())
}

pub fn night_check(time: i64, thundering: bool) -> Result<(), SleepError> {
    if is_night(time) || thundering { Ok(()) } else { Err(SleepError::NotNight) }
}

pub fn night_skip_ready(sleep_ticks: &[Option<u32>]) -> bool {
    !sleep_ticks.is_empty() && sleep_ticks.iter().all(|ticks| ticks.is_some_and(|ticks| ticks >= SLEEP_TICKS_TO_SKIP_NIGHT))
}

pub fn bed_spawn_feet(level: &Level, registry: &BlockRegistry, dimension: i32, position: IVec3) -> Option<Vec3> {
    let block = level.get_block(dimension, position.x, position.y, position.z, 0)?;
    let (foot, head) = BedState::read(registry, block)?.halves(position);
    let standable = |cell: IVec3| is_passable(level, registry, dimension, cell) && is_passable(level, registry, dimension, cell + IVec3::Y) && is_support(level, registry, dimension, cell - IVec3::Y);
    let beside = [head, foot]
        .into_iter()
        .flat_map(|half| BED_SIDES.map(|side| half + side))
        .find(|cell| *cell != foot && *cell != head && standable(*cell));
    let cell = beside.or_else(|| {
        let top = head + IVec3::Y;
        (is_passable(level, registry, dimension, top) && is_passable(level, registry, dimension, top + IVec3::Y)).then_some(top)
    })?;
    Some(cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5))
}

fn bed_neighbor_change(context: &mut BlockContext) {
    let registry = context.registry();
    let Some(state) = BedState::read(registry, context.block_id) else {
        return;
    };
    let (foot, head) = state.halves(context.position);
    let partner = if state.head { foot } else { head };
    let intact = context
        .block_at(partner)
        .and_then(|block| BedState::read(registry, block))
        .is_some_and(|other| other.head != state.head && other.direction == state.direction);
    if !intact {
        let air = context.air_id();
        context.set_block(context.position, air);
    }
}

pub fn bed_behavior() -> BlockBehavior {
    BlockBehavior::default().on_neighbor_change(bed_neighbor_change)
}

pub fn complete_bed_placement(
    mut reader: MessageReader<BlockPlaceMessage>,
    players: Query<(&Transform, &DimensionId)>,
    mut level: ResMut<Level>,
    registry: Res<BlockRegistry>,
    mut updates: ResMut<BlockUpdates>,
    mut block_writer: MessageWriter<BlockUpdatedMessage>,
) {
    for message in reader.read() {
        if !is_bed(&registry, message.block_id) {
            continue;
        }
        let Ok((transform, dimension)) = players.get(message.entity) else { continue };
        let dimension = dimension.0;
        let foot = message.position;
        let (direction, head) = placed_halves(foot, transform.rotation.y);
        let state = BedState {
            direction,
            head: false,
            occupied: false,
        };
        let head_state = BedState { head: true, ..state };
        let (Some(foot_id), Some(head_id), Some(air)) = (state.block_id(&registry), head_state.block_id(&registry), registry.get_block_id(block_id::AIR)) else {
            continue;
        };

        if !placement_free(&level, &registry, dimension, head) {
            level.set_block(dimension, foot.x, foot.y, foot.z, 0, air, &mut block_writer);
            updates.notify(dimension, foot);
            resync_block(&level, dimension, head, &mut block_writer);
            continue;
        }
        level.set_block(dimension, foot.x, foot.y, foot.z, 0, foot_id, &mut block_writer);
        level.set_block(dimension, head.x, head.y, head.z, 0, head_id, &mut block_writer);
        updates.notify(dimension, foot);
        updates.notify(dimension, head);
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SleepRequest {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sleeper {
    pub dimension: i32,
    pub foot: IVec3,
    pub head: IVec3,
    pub ticks: u32,
}

fn set_occupied(level: &mut Level, registry: &BlockRegistry, sleeper: &Sleeper, occupied: bool, block_writer: &mut MessageWriter<BlockUpdatedMessage>) {
    for position in [sleeper.foot, sleeper.head] {
        let Some(block) = level.get_block(sleeper.dimension, position.x, position.y, position.z, 0) else {
            continue;
        };
        let Some(state) = BedState::read(registry, block) else { continue };
        if let Some(id) = (BedState { occupied, ..state }).block_id(registry) {
            level.set_block(sleeper.dimension, position.x, position.y, position.z, 0, id, block_writer);
        }
    }
}

fn bed_intact(level: &Level, registry: &BlockRegistry, sleeper: &Sleeper) -> bool {
    let half = |position: IVec3, head: bool| {
        level
            .get_block(sleeper.dimension, position.x, position.y, position.z, 0)
            .and_then(|block| BedState::read(registry, block))
            .is_some_and(|state| state.head == head)
    };
    half(sleeper.foot, false) && half(sleeper.head, true)
}

type Sleepable = (
    &'static Session,
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static mut PlayerFlags,
    Has<Dead>,
    Has<Sleeper>,
);

#[derive(SystemParam)]
pub struct StartSleepingParams<'w, 's> {
    requests: MessageReader<'w, 's, SleepRequest>,
    players: Query<'w, 's, Sleepable, With<Player>>,
    sleepers: Query<'w, 's, &'static Sleeper>,
    level: ResMut<'w, Level>,
    registry: Res<'w, BlockRegistry>,
    world_state: Res<'w, WorldState>,
    block_writer: MessageWriter<'w, BlockUpdatedMessage>,
    rejections: MessageWriter<'w, PlayerTranslatedMessage>,
    spawn_changes: MessageWriter<'w, SpawnPointChangedMessage>,
    sleep_changes: MessageWriter<'w, SleepStateChangedMessage>,
    explosions: MessageWriter<'w, ExplosionMessage>,
    commands: Commands<'w, 's>,
}

pub fn start_sleeping(params: StartSleepingParams) {
    let StartSleepingParams {
        mut requests,
        mut players,
        sleepers,
        mut level,
        registry,
        world_state,
        mut block_writer,
        mut rejections,
        mut spawn_changes,
        mut sleep_changes,
        mut explosions,
        mut commands,
    } = params;
    for request in requests.read() {
        let Ok((session, transform, dimension, gamemode, mut flags, dead, sleeping)) = players.get_mut(request.entity) else {
            continue;
        };
        if dead || sleeping || session.get_state() != SessionState::Play || dimension.0 != request.dimension || !gamemode.allows_interaction() {
            continue;
        }
        let position = request.position;
        let Some(state) = level
            .get_block(request.dimension, position.x, position.y, position.z, 0)
            .and_then(|block| BedState::read(&registry, block))
        else {
            continue;
        };
        let (foot, head) = state.halves(position);
        if !level.dimension(request.dimension).is_some_and(|dimension| dimension.definition().bed_respawn) {
            explosions.write(explode_bed(&mut level, &registry, request.dimension, foot, head, &mut block_writer));
            continue;
        }
        let occupied = sleepers.iter().any(|other| other.dimension == request.dimension && other.head == head);
        let obstructed = [foot, head].into_iter().any(|half| !is_passable(&level, &registry, request.dimension, half + IVec3::Y));
        let feet = transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
        if let Err(error) = bed_check(feet, position, occupied, obstructed) {
            rejections.write(rejection(request.entity, error));
            continue;
        }

        commands.entity(request.entity).insert(SpawnPoint {
            dimension: request.dimension,
            position: head,
            forced: false,
        });
        spawn_changes.write(SpawnPointChangedMessage {
            entity: request.entity,
            position: head,
            dimension: request.dimension,
        });
        let thundering = world_state.weather.lightning_level > THUNDER_SLEEP_LEVEL;
        if let Err(error) = night_check(world_state.time, thundering) {
            rejections.write(rejection(request.entity, error));
            continue;
        }

        let sleeper = Sleeper {
            dimension: request.dimension,
            foot,
            head,
            ticks: 0,
        };
        set_occupied(&mut level, &registry, &sleeper, true, &mut block_writer);
        flags.sleeping = Some(head);
        commands.entity(request.entity).insert(sleeper);
        sleep_changes.write(SleepStateChangedMessage { entity: request.entity });
    }
}

fn rejection(entity: Entity, error: SleepError) -> PlayerTranslatedMessage {
    PlayerTranslatedMessage {
        entity,
        key: error.message_key().to_owned(),
        parameters: Vec::new(),
    }
}

fn explode_bed(level: &mut Level, registry: &BlockRegistry, dimension: i32, foot: IVec3, head: IVec3, block_writer: &mut MessageWriter<BlockUpdatedMessage>) -> ExplosionMessage {
    let air = registry.get_block_id(block_id::AIR).unwrap_or_default();
    for half in [foot, head] {
        level.set_block(dimension, half.x, half.y, half.z, 0, air, block_writer);
    }
    ExplosionMessage {
        dimension,
        center: (foot + head).as_vec3() / 2.0 + Vec3::splat(0.5),
        radius: BED_EXPLOSION_POWER,
    }
}

type Resting = (
    Entity,
    &'static Session,
    &'static DimensionId,
    &'static Gamemode,
    &'static mut PlayerFlags,
    Option<&'static mut Sleeper>,
    Has<Dead>,
);

pub fn update_sleepers(
    mut damage: MessageReader<DamageDealtMessage>,
    mut players: Query<Resting, With<Player>>,
    mut level: ResMut<Level>,
    registry: Res<BlockRegistry>,
    mut world_state: ResMut<WorldState>,
    mut block_writer: MessageWriter<BlockUpdatedMessage>,
    mut sleep_changes: MessageWriter<SleepStateChangedMessage>,
    mut commands: Commands,
) {
    let hurt: HashSet<Entity> = damage.read().filter(|message| message.amount > 0.0).map(|message| message.entity).collect();

    let mut wake = |entity: Entity, sleeper: Sleeper, flags: &mut PlayerFlags, level: &mut Level| {
        commands.entity(entity).remove::<Sleeper>();
        flags.sleeping = None;
        set_occupied(level, &registry, &sleeper, false, &mut block_writer);
        sleep_changes.write(SleepStateChangedMessage { entity });
    };

    for (entity, _, dimension, _, mut flags, sleeper, dead) in &mut players {
        let Some(mut sleeper) = sleeper else { continue };
        sleeper.ticks = sleeper.ticks.saturating_add(1);
        let rested = flags.sleeping.is_none() || flags.sneaking || dead || dimension.0 != sleeper.dimension || hurt.contains(&entity) || !bed_intact(&level, &registry, &sleeper);
        if rested {
            wake(entity, *sleeper, &mut flags, &mut level);
        }
    }

    let sleeps_here = |dimension: i32| level.dimension(dimension).is_some_and(|dimension| dimension.definition().bed_respawn);
    let overworld: Vec<Option<u32>> = players
        .iter()
        .filter(|(_, session, dimension, gamemode, _, _, dead)| sleeps_here(dimension.0) && **gamemode != Gamemode::Spectator && !dead && session.get_state() == SessionState::Play)
        .map(|(.., sleeper, _)| sleeper.map(|sleeper| sleeper.ticks))
        .collect();
    if !night_skip_ready(&overworld) {
        return;
    }

    if world_state.daylight_cycle {
        world_state.set_time(0);
    }
    if world_state.weather.is_raining() || world_state.weather.is_thundering() {
        world_state.weather.set(WeatherKind::Clear, None, &mut rand::rng());
    }
    for (entity, _, _, _, mut flags, sleeper, _) in &mut players {
        if let Some(sleeper) = sleeper {
            wake(entity, *sleeper, &mut flags, &mut level);
        }
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SleepStateChangedMessage {
    pub entity: Entity,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BedSet {
    Update,
    Notify,
}

pub struct BedPlugin;

impl Plugin for BedPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SleepRequest>()
            .add_message::<SleepStateChangedMessage>()
            .add_message::<ExplosionMessage>()
            .configure_sets(Tick, (BedSet::Update, BedSet::Notify).chain().in_set(GameSet::Actors))
            .add_systems(
                Tick,
                (
                    complete_bed_placement.in_set(GameSet::World).after(crate::server_auth::block::handle_block_actions),
                    (start_sleeping, update_sleepers).chain().in_set(BedSet::Update),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_goes_where_the_player_faces() {
        let foot = IVec3::new(10, 64, -3);
        assert_eq!(placed_halves(foot, 0.0), (0, foot + IVec3::Z));
        assert_eq!(placed_halves(foot, 90.0), (1, foot + IVec3::NEG_X));
        assert_eq!(placed_halves(foot, 180.0), (2, foot + IVec3::NEG_Z));
        assert_eq!(placed_halves(foot, 270.0), (3, foot + IVec3::X));
        assert_eq!(placed_halves(foot, -90.0), (3, foot + IVec3::X));
        assert_eq!(placed_halves(foot, 44.0).0, 0);
        assert_eq!(placed_halves(foot, 46.0).0, 1);
        assert_eq!(placed_halves(foot, 720.0).0, 0);
    }

    #[test]
    fn halves_resolve_from_either_block() {
        for direction in 0..4 {
            let foot = IVec3::new(1, 2, 3);
            let head = foot + head_offset(direction);
            let state = BedState {
                direction,
                head: false,
                occupied: false,
            };
            assert_eq!(state.halves(foot), (foot, head));
            assert_eq!(BedState { head: true, ..state }.halves(head), (foot, head));
        }
    }

    #[test]
    fn sleeping_needs_a_free_reachable_unobstructed_bed_then_night_or_thunder() {
        let bed = IVec3::new(0, 4, 0);
        let near = Vec3::new(0.5, 4.0, 2.5);
        assert_eq!(night_check(0, false), Err(SleepError::NotNight));
        assert_eq!(night_check(NIGHT_START - 1, false), Err(SleepError::NotNight));
        assert_eq!(night_check(NIGHT_START, false), Ok(()));
        assert_eq!(night_check(NIGHT_END, false), Ok(()));
        assert_eq!(night_check(NIGHT_END + 1, false), Err(SleepError::NotNight));
        assert_eq!(night_check(1000, true), Ok(()));
        assert_eq!(bed_check(near, bed, false, false), Ok(()));
        assert_eq!(bed_check(Vec3::new(4.0, 4.0, 0.5), bed, false, false), Err(SleepError::TooFar));
        assert_eq!(bed_check(Vec3::new(3.4, 4.0, 0.5), bed, false, false), Ok(()));
        assert_eq!(bed_check(Vec3::new(0.5, 6.5, 0.5), bed, false, false), Err(SleepError::TooFar));
        assert_eq!(bed_check(Vec3::new(0.5, 6.0, 0.5), bed, false, false), Ok(()));
        assert_eq!(bed_check(Vec3::new(4.0, 4.0, 0.5), bed, true, false), Err(SleepError::Occupied));
        assert_eq!(bed_check(near, bed, false, true), Err(SleepError::Obstructed));
    }

    #[test]
    fn the_night_only_skips_when_everyone_has_slept_long_enough() {
        assert!(!night_skip_ready(&[]));
        assert!(night_skip_ready(&[Some(SLEEP_TICKS_TO_SKIP_NIGHT), Some(500)]));
        assert!(!night_skip_ready(&[Some(SLEEP_TICKS_TO_SKIP_NIGHT), None]));
        assert!(!night_skip_ready(&[Some(SLEEP_TICKS_TO_SKIP_NIGHT - 1)]));
    }

    #[test]
    fn an_exploding_bed_clears_both_halves_and_blasts_from_their_middle() {
        use bevy_ecs::system::RunSystemOnce;
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let mut level = crate::server_auth::block::tests::flat_level(&blocks);
        let stone = blocks.get_block_id("minecraft:stone").unwrap();
        let (foot, head) = (IVec3::new(2, 4, 2), IVec3::new(2, 4, 3));
        for half in [foot, head] {
            assert!(level.dimension_mut(0).unwrap().set_block(half.x, half.y, half.z, 0, stone));
        }
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(blocks);
        world.insert_resource(level);
        world.init_resource::<bevy_ecs::message::Messages<BlockUpdatedMessage>>();

        let explosion = world
            .run_system_once(move |mut level: ResMut<Level>, blocks: Res<BlockRegistry>, mut writer: MessageWriter<BlockUpdatedMessage>| explode_bed(&mut level, &blocks, 0, foot, head, &mut writer))
            .unwrap();

        assert_eq!(explosion.center, Vec3::new(2.5, 4.5, 3.0));
        assert_eq!(explosion.radius, BED_EXPLOSION_POWER);
        let air = world.resource::<BlockRegistry>().get_block_id(block_id::AIR).unwrap();
        for half in [foot, head] {
            assert_eq!(world.resource::<Level>().get_block(0, half.x, half.y, half.z, 0), Some(air));
        }
    }
}
