pub mod sync;

use crate::actor::query::ActorView;
use crate::actor::viewers::Presence;
use crate::block_edit::{BlockEditStage, BlockPlaced, placement_free, resync_block};
use crate::chat::PlayerTranslatedRequest;
use crate::entity::components::transform::Transform;
use crate::level::world_state::WeatherKind;
use crate::level::{BlockUpdated, DimensionId};
use crate::level::{DimensionAccess, DimensionAccessMut, DimensionsMut, LevelStates, LevelStatesMut};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealt, Dead};
use crate::player::spawn::{SpawnPoint, SpawnPointChanged};
use crate::player::{Player, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{PlayerStage, Players};
use crate::world::behavior::{BlockUpdates, NeighborContext, NeighborReactions};
use crate::world::tnt::ExplosionRequest;
use crate::world::weather::WeatherRng;

use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::collections::{BTreeMap, HashSet};

pub use chorus_game::world::bed::*;

pub const NIGHT_START: i64 = 12542;
pub const NIGHT_END: i64 = 23460;
pub const SLEEP_REACH_HORIZONTAL: f32 = 3.0;
pub const SLEEP_REACH_VERTICAL: f32 = 2.0;
pub const SLEEP_TICKS_TO_SKIP_NIGHT: u32 = 100;
const THUNDER_SLEEP_LEVEL: f32 = 0.9;
const BED_EXPLOSION_POWER: f32 = 5.0;

const NO_SLEEP: &str = "tile.bed.noSleep";
const TOO_FAR: &str = "tile.bed.tooFar";
const OCCUPIED: &str = "tile.bed.occupied";
const OBSTRUCTED: &str = "tile.bed.obstructed";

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

fn break_without_partner(context: &mut NeighborContext) {
    let registry = context.registry;
    let Some(state) = BedState::read(registry, context.block) else {
        return;
    };
    let (foot, head) = state.halves(context.position);
    let partner = if state.head { foot } else { head };
    let intact = context
        .block_at(partner)
        .and_then(|block| BedState::read(registry, block))
        .is_some_and(|other| other.head != state.head && other.direction == state.direction);
    if !intact {
        context.break_block();
    }
}

pub fn install(reactions: &mut NeighborReactions) {
    reactions.register(chorus_vanilla_data::neighbor::BREAK_WITHOUT_PARTNER, break_without_partner);
}

pub fn complete_bed_placement(
    mut reader: MessageReader<BlockPlaced>,
    players: Query<(&Transform, &DimensionId)>,
    mut level: DimensionsMut,
    registry: Res<BlockRegistry>,
    mut updates: ResMut<BlockUpdates>,
    mut block_writer: MessageWriter<BlockUpdated>,
) {
    for message in reader.read() {
        if !is_bed(&registry, message.block_id) {
            continue;
        }
        let Ok((transform, dimension)) = players.get(message.entity) else { continue };
        let dimension = *dimension;
        let foot = message.position;
        let (direction, head) = placed_halves(foot, transform.rotation.y);
        let state = BedState {
            direction,
            head: false,
            occupied: false,
        };
        let head_state = BedState { head: true, ..state };
        let (Some(foot_id), Some(head_id), air) = (state.block_id(&registry, message.block_id), head_state.block_id(&registry, message.block_id), registry.air()) else {
            continue;
        };

        if !placement_free(&level, &registry, dimension, head) {
            level.set_block(dimension, foot.into(), 0, air, &mut block_writer);
            updates.notify(dimension, foot);
            resync_block(&level, dimension, head, &mut block_writer);
            continue;
        }
        level.set_block(dimension, foot.into(), 0, foot_id, &mut block_writer);
        level.set_block(dimension, head.into(), 0, head_id, &mut block_writer);
        updates.notify(dimension, foot);
        updates.notify(dimension, head);
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sleeper {
    pub dimension: DimensionId,
    pub foot: IVec3,
    pub head: IVec3,
    pub ticks: u32,
}

fn set_occupied(level: &mut dyn DimensionAccessMut, registry: &BlockRegistry, sleeper: &Sleeper, occupied: bool, block_writer: &mut MessageWriter<BlockUpdated>) {
    for position in [sleeper.foot, sleeper.head] {
        let Some(block) = level.get_block(sleeper.dimension, position.into(), 0) else {
            continue;
        };
        let Some(state) = BedState::read(registry, block) else { continue };
        if let Some(id) = (BedState { occupied, ..state }).block_id(registry, block) {
            level.set_block(sleeper.dimension, position.into(), 0, id, block_writer);
        }
    }
}

fn bed_intact(level: &dyn DimensionAccess, registry: &BlockRegistry, sleeper: &Sleeper) -> bool {
    let half = |position: IVec3, head: bool| {
        level
            .get_block(sleeper.dimension, position.into(), 0)
            .and_then(|block| BedState::read(registry, block))
            .is_some_and(|state| state.head == head)
    };
    half(sleeper.foot, false) && half(sleeper.head, true)
}

type Sleepable = (&'static Session, ActorView, &'static DimensionId, &'static Gamemode, &'static mut PlayerFlags, Has<Dead>, Has<Sleeper>);

#[derive(SystemParam)]
pub struct StartSleepingParams<'w, 's> {
    requests: MessageReader<'w, 's, SleepRequest>,
    players: Query<'w, 's, Sleepable, With<Player>>,
    sleepers: Query<'w, 's, &'static Sleeper>,
    level: DimensionsMut<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    states: LevelStates<'w, 's>,
    block_writer: MessageWriter<'w, BlockUpdated>,
    rejections: MessageWriter<'w, PlayerTranslatedRequest>,
    spawn_changes: MessageWriter<'w, SpawnPointChanged>,
    sleep_changes: MessageWriter<'w, SleepStateChanged>,
    explosions: MessageWriter<'w, ExplosionRequest>,
    commands: Commands<'w, 's>,
}

pub fn start_sleeping(params: StartSleepingParams) {
    let StartSleepingParams {
        mut requests,
        mut players,
        sleepers,
        mut level,
        registry,
        states,
        mut block_writer,
        mut rejections,
        mut spawn_changes,
        mut sleep_changes,
        mut explosions,
        mut commands,
    } = params;
    for request in requests.read() {
        let Ok((session, actor, dimension, gamemode, mut flags, dead, sleeping)) = players.get_mut(request.entity) else {
            continue;
        };
        if dead || sleeping || session.get_state() != SessionState::Play || *dimension != request.dimension || !gamemode.allows_interaction() {
            continue;
        }
        let position = request.position;
        let Some(state) = level.get_block(request.dimension, position.into(), 0).and_then(|block| BedState::read(&registry, block)) else {
            continue;
        };
        let (foot, head) = state.halves(position);
        if !level.dimension(request.dimension).is_some_and(|dimension| dimension.definition().bed_respawn) {
            explosions.write(explode_bed(&mut level, &registry, request.dimension, foot, head, &mut block_writer));
            continue;
        }
        let occupied = sleepers.iter().any(|other| other.dimension == request.dimension && other.head == head);
        let obstructed = [foot, head].into_iter().any(|half| !is_passable(&level, &registry, request.dimension, half + IVec3::Y));
        if let Err(error) = bed_check(actor.feet(), position, occupied, obstructed) {
            rejections.write(rejection(request.entity, error));
            continue;
        }

        commands.entity(request.entity).insert(SpawnPoint {
            dimension: request.dimension,
            position: head,
            forced: false,
        });
        spawn_changes.write(SpawnPointChanged {
            entity: request.entity,
            position: head,
            dimension: request.dimension,
        });
        let world_state = states.state_or_default(request.dimension);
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
        sleep_changes.write(SleepStateChanged { entity: request.entity });
    }
}

fn rejection(entity: Entity, error: SleepError) -> PlayerTranslatedRequest {
    PlayerTranslatedRequest {
        entity,
        key: error.message_key().to_owned(),
        parameters: Vec::new(),
    }
}

fn explode_bed(level: &mut dyn DimensionAccessMut, registry: &BlockRegistry, dimension: DimensionId, foot: IVec3, head: IVec3, block_writer: &mut MessageWriter<BlockUpdated>) -> ExplosionRequest {
    let air = registry.air();
    for half in [foot, head] {
        level.set_block(dimension, half.into(), 0, air, block_writer);
    }
    ExplosionRequest::new(dimension, (foot + head).as_vec3() / 2.0 + Vec3::splat(0.5), BED_EXPLOSION_POWER).with_fire(true)
}

type Resting = (
    Entity,
    &'static Session,
    &'static DimensionId,
    Presence,
    &'static mut PlayerFlags,
    Option<&'static mut Sleeper>,
    Has<Dead>,
);

pub fn update_sleepers(
    mut damage: MessageReader<DamageDealt>,
    mut players: Query<Resting, With<Player>>,
    mut level: DimensionsMut,
    registry: Res<BlockRegistry>,
    mut states: LevelStatesMut,
    mut weather_rng: ResMut<WeatherRng>,
    mut block_writer: MessageWriter<BlockUpdated>,
    mut sleep_changes: MessageWriter<SleepStateChanged>,
    mut commands: Commands,
) {
    let hurt: HashSet<Entity> = damage.read().filter(|message| message.amount > 0.0).map(|message| message.entity).collect();

    let mut wake = |entity: Entity, sleeper: Sleeper, flags: &mut PlayerFlags, level: &mut dyn DimensionAccessMut| {
        commands.entity(entity).remove::<Sleeper>();
        flags.sleeping = None;
        set_occupied(level, &registry, &sleeper, false, &mut block_writer);
        sleep_changes.write(SleepStateChanged { entity });
    };

    for (entity, _, dimension, _, mut flags, sleeper, dead) in &mut players {
        let Some(mut sleeper) = sleeper else { continue };
        sleeper.ticks = sleeper.ticks.saturating_add(1);
        let rested = flags.sleeping.is_none() || flags.sneaking || dead || *dimension != sleeper.dimension || hurt.contains(&entity) || !bed_intact(&level, &registry, &sleeper);
        if rested {
            wake(entity, *sleeper, &mut flags, &mut level);
        }
    }

    let sleeps_here = |dimension: DimensionId| level.dimension(dimension).is_some_and(|dimension| dimension.definition().bed_respawn);
    let mut by_level: BTreeMap<Entity, Vec<Option<u32>>> = BTreeMap::new();
    for (_, session, dimension, presence, _, sleeper, dead) in &players {
        if sleeps_here(*dimension)
            && presence.is_present()
            && !dead
            && session.get_state() == SessionState::Play
            && let Some(level) = states.level_of(*dimension)
        {
            by_level.entry(level).or_default().push(sleeper.map(|sleeper| sleeper.ticks));
        }
    }
    let skipping: Vec<Entity> = by_level.into_iter().filter(|(_, sleepers)| night_skip_ready(sleepers)).map(|(level, _)| level).collect();
    if skipping.is_empty() {
        return;
    }

    for level in &skipping {
        let Some(state) = states.of_level_mut(*level) else { continue };
        if state.daylight_cycle {
            state.set_time(0);
        }
        if state.weather.is_raining() || state.weather.is_thundering() {
            state.weather.set(WeatherKind::Clear, None, &mut weather_rng.0);
        }
    }
    for (entity, _, dimension, _, mut flags, sleeper, _) in &mut players {
        if let Some(sleeper) = sleeper
            && states.level_of(*dimension).is_some_and(|level| skipping.contains(&level))
        {
            wake(entity, *sleeper, &mut flags, &mut level);
        }
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SleepStateChanged {
    pub entity: Entity,
}

/// Starts and updates sleeping, in [`PlayerStage::Act`]. Systems that report sleep state run after it.
#[derive(bevy_ecs::schedule::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SleepSystems;

pub struct BedPlugin;

impl Plugin for BedPlugin {
    fn build(&self, app: &mut App) {
        install(&mut app.world_mut().get_resource_or_init::<NeighborReactions>());
        app.add_message::<SleepRequest>()
            .add_message::<ExplosionRequest>()
            .add_message::<SleepStateChanged>()
            .add_systems(
                Players,
                (
                    complete_bed_placement.in_set(BlockEditStage::Done),
                    (start_sleeping, update_sleepers).chain().in_set(SleepSystems).in_set(PlayerStage::Act),
                ),
            )
            .add_systems(Players, (sync::send_spawn_point_changes, sync::send_sleep_state).after(SleepSystems).in_set(PlayerStage::Act));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::levels;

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
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = crate::tests::flat_dimension(&blocks);
        let stone = blocks.get_block_id("minecraft:stone").unwrap();
        let (foot, head) = (IVec3::new(2, 4, 2), IVec3::new(2, 4, 3));
        for half in [foot, head] {
            assert!(level.set_block(half.into(), 0, stone));
        }
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(blocks);
        crate::tests::spawn_level(&mut world, level);
        world.init_resource::<bevy_ecs::message::Messages<BlockUpdated>>();

        let explosion = world
            .run_system_once(move |mut level: DimensionsMut, blocks: Res<BlockRegistry>, mut writer: MessageWriter<BlockUpdated>| {
                explode_bed(&mut level, &blocks, DimensionId(0), foot, head, &mut writer)
            })
            .unwrap();

        assert_eq!(explosion.center, Vec3::new(2.5, 4.5, 3.0));
        assert_eq!(explosion.radius, BED_EXPLOSION_POWER);
        let air = world.resource::<BlockRegistry>().air();
        for half in [foot, head] {
            assert_eq!(levels::dimension(&world, DimensionId(0)).and_then(|dimension| dimension.get_block(half.into(), 0)), Some(air));
        }
    }
}
