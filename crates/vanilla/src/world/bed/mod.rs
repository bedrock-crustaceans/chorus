pub mod sync;

use crate::actor::hostile::Hostile;
use crate::actor::query::{Actor, ActorItem, ActorView};
use crate::actor::viewers::Presence;
use crate::block::component::bed_component::BedComponent;
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::{BlockBroken, BlockEditStage, BlockEffect, BlockEffectRequest, BlockPlaced, placement_free, resync_block};
use crate::chat::PlayerRawTextRequest;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::{BlockEntityAt, BlockEntityPlugin, BlockEntitySyncPlugin, Stored, reconcile_block_entities};
use crate::level::block_tick::{ScheduledTickPlugin, TickCtx};
use crate::level::light::{sky_darken, time_of_day};
use crate::level::world_state::{Difficulty, WorldState};
use crate::level::{BlockUpdated, DimensionId};
use crate::level::{DimensionAccess, DimensionAccessMut, Dimensions, DimensionsMut, LevelStatesMut};
use crate::math::Aabb;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::effect::{EffectKind, Effects};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealt, Dead, Health, HealthChanged};
use crate::player::spawn::{SpawnPoint, SpawnPointChanged};
use crate::player::{PLAYER_EYE_HEIGHT, Player, PlayerFlags, TeleportOptions};
use crate::protocol::{BedrockProtocol, PacketReceived};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{PlayerStage, Players};
use crate::world::behavior::BlockUpdates;
use crate::world::explosion::water_at;
use crate::world::presentation::LevelEventDataRequest;
use crate::world::tnt::ExplosionRequest;
use crate::world::weather::WeatherRng;

use bedrock::protocol::v766::enums::LevelEvent;
use bedrock::protocol::v2259::enums::PlayerActionType;
use bedrock::protocol::v2259::packets::PlayerActionPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::system::{Local, SystemParam};
use glam::{IVec3, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};

pub use chorus_game::world::bed::*;

pub const SLEEP_REACH: Vec3 = Vec3::new(3.0, 4.0, 3.0);
pub const MONSTER_RANGE: Vec3 = Vec3::new(8.0, 5.0, 8.0);
pub const SLEEP_TICKS_TO_SKIP_NIGHT: u32 = 100;
pub const SLEEP_HEIGHT: f32 = 0.90625;
pub const WAKE_HEIGHT: f32 = 0.1;
const BRIGHT_SKY_DARKEN: u8 = 4;
const NOON: i64 = 6000;
const BED_EXPLOSION_POWER: f32 = 5.0;
const COLOR: &str = "color";
const UNSET_COLOR: i8 = 14;

const NO_SLEEP: &str = "tile.bed.noSleep";
const TOO_FAR: &str = "tile.bed.tooFar";
const OCCUPIED: &str = "tile.bed.occupied";
const OBSTRUCTED: &str = "tile.bed.obstructed";
const NOT_SAFE: &str = "tile.bed.notSafe";
const RESPAWN_SET: &str = "tile.bed.respawnSet";
const GRAY: &str = "§7";

const SLEEPING_COUNT: &str = "sleepingPlayerCount";
const NEEDED_COUNT: &str = "overworldPlayerCount";
const ABLE_TO_SLEEP: &str = "ableToSleep";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepError {
    Occupied,
    TooFar,
    Obstructed,
    NotNight,
    NotSafe,
}

impl SleepError {
    pub fn message_key(self) -> &'static str {
        match self {
            Self::Occupied => OCCUPIED,
            Self::TooFar => TOO_FAR,
            Self::Obstructed => OBSTRUCTED,
            Self::NotNight => NO_SLEEP,
            Self::NotSafe => NOT_SAFE,
        }
    }
}

fn breathes_underwater(effects: Option<&Effects>, inventory: &PlayerInventory) -> bool {
    effects.is_some_and(|effects| effects.get(EffectKind::WaterBreathing).is_some() || effects.get(EffectKind::ConduitPower).is_some())
        || inventory.armor().slots().iter().any(|stack| stack.enchantment_level(enchantment::RESPIRATION) > 0)
}

pub fn within_reach(eye: Vec3, bed: IVec3) -> bool {
    (eye - bed.as_vec3()).abs().cmple(SLEEP_REACH).all()
}

pub fn is_bright_outside(sky: bool, state: &WorldState) -> bool {
    let time = if state.daylight_cycle { state.time } else { NOON };
    sky && sky_darken(time_of_day(time), state.weather.rain_level, state.weather.lightning_level) < BRIGHT_SKY_DARKEN
}

pub fn sleepers_needed(eligible: usize, percentage: i32) -> usize {
    ((eligible as f64 * f64::from(percentage) / 100.0).ceil() as usize).max(1)
}

pub fn sleep_yaw(direction: i32) -> f32 {
    match direction.rem_euclid(4) {
        0 => 0.0,
        1 => 90.0,
        2 => 180.0,
        _ => -90.0,
    }
}

pub fn break_without_partner(tick: &mut TickCtx, _: &BedComponent) {
    let (pos, registry) = (tick.pos(), tick.registry());
    let Some(state) = BedState::read(registry, tick.id()) else {
        return;
    };
    let (foot, head) = state.halves(pos);
    let partner = if state.head { foot } else { head };
    if tick.changed_neighbour() != Some(partner) || tick.at(partner, 0).is_some_and(|block| is_bed(registry, block)) {
        return;
    }
    let (bed, air) = (tick.id(), tick.air());
    tick.set(pos, 0, air);
    tick.write(BlockEffectRequest {
        dimension_id: DimensionId(tick.dimension().id),
        effect: BlockEffect::DestroyedSilently,
        position: pos.as_vec3(),
        data: bed.raw(),
    });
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
pub struct BedColor(pub i8);

impl Default for BedColor {
    fn default() -> Self {
        Self(UNSET_COLOR)
    }
}

impl BedColor {
    pub fn load(_: &BedComponent, stored: &Stored) -> Option<Self> {
        match stored.get(COLOR) {
            Some(nbtx::Value::Byte(color)) if *color & !0x0f == 0 => Some(Self(*color)),
            _ => Some(Self::default()),
        }
    }

    pub fn save(&self, tag: &mut nbtx::Compound) {
        tag.insert(COLOR.into(), nbtx::Value::Byte(self.0));
    }

    pub fn of_item(item: &ItemStack) -> Self {
        Self(item.meta as i8)
    }
}

pub fn color_placed_beds(mut reader: MessageReader<BlockPlaced>, players: Query<&DimensionId>, level: Dimensions, registry: Res<BlockRegistry>, at: BlockEntityAt, mut commands: Commands) {
    for message in reader.read() {
        let Ok(&dimension) = players.get(message.entity) else { continue };
        let Some(state) = level.get_block(dimension, message.position.into(), 0).and_then(|block| BedState::read(&registry, block)) else {
            continue;
        };
        let (foot, head) = state.halves(message.position);
        for half in [foot, head] {
            if let Some(entity) = at.get(dimension, half) {
                commands.entity(entity).insert(BedColor::of_item(&message.item));
            }
        }
    }
}

pub fn forget_broken_bed_spawns(mut reader: MessageReader<BlockBroken>, registry: Res<BlockRegistry>, spawns: Query<&SpawnPoint>, mut commands: Commands) {
    for broken in reader.read() {
        let Some(state) = BedState::read(&registry, broken.block_id) else { continue };
        let (foot, head) = state.halves(broken.position);
        if spawns
            .get(broken.entity)
            .is_ok_and(|spawn| !spawn.forced && spawn.dimension == broken.dimension && (spawn.position == foot || spawn.position == head))
        {
            commands.entity(broken.entity).remove::<SpawnPoint>();
        }
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SleepRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct WakeRequest {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SleepStateChanged {
    pub entity: Entity,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Sleeper {
    pub dimension: DimensionId,
    pub entered_from: Vec3,
    pub ticks: u32,
}

pub fn use_beds(mut uses: MessageReader<BlockUsed>, level: Dimensions, registry: Res<BlockRegistry>, mut requests: MessageWriter<SleepRequest>) {
    for used in uses.read() {
        if level.get_block(used.dimension, used.position.into(), 0).is_some_and(|block| is_bed(&registry, block)) {
            requests.write(SleepRequest {
                entity: used.entity,
                dimension: used.dimension,
                position: used.position,
            });
        }
    }
}

fn set_occupied(level: &mut dyn DimensionAccessMut, registry: &BlockRegistry, dimension: DimensionId, head: IVec3, occupied: bool, block_writer: &mut MessageWriter<BlockUpdated>) {
    let Some(block) = level.get_block(dimension, head.into(), 0) else { return };
    let Some(state) = BedState::read(registry, block).filter(|state| state.head && state.occupied != occupied) else {
        return;
    };
    if let Some(id) = (BedState { occupied, ..state }).block_id(registry, block) {
        level.set_block(dimension, head.into(), 0, id, block_writer);
    }
}

type Sleepable = (
    &'static Session,
    Actor,
    &'static DimensionId,
    &'static Gamemode,
    &'static mut PlayerFlags,
    Option<&'static SpawnPoint>,
    Has<Dead>,
    Has<Sleeper>,
);

#[derive(SystemParam)]
pub struct StartSleepingParams<'w, 's> {
    requests: MessageReader<'w, 's, SleepRequest>,
    players: Query<'w, 's, Sleepable, With<Player>>,
    breathers: Query<'w, 's, (Option<&'static Effects>, &'static PlayerInventory)>,
    monsters: Query<'w, 's, (ActorView, &'static DimensionId), (With<Hostile>, Without<Dead>, Without<Player>)>,
    level: DimensionsMut<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    states: LevelStatesMut<'w, 's>,
    block_writer: MessageWriter<'w, BlockUpdated>,
    rejections: MessageWriter<'w, PlayerRawTextRequest>,
    spawn_changes: MessageWriter<'w, SpawnPointChanged>,
    sleep_changes: MessageWriter<'w, SleepStateChanged>,
    explosions: MessageWriter<'w, ExplosionRequest>,
    commands: Commands<'w, 's>,
}

pub fn start_sleeping(params: StartSleepingParams) {
    let StartSleepingParams {
        mut requests,
        mut players,
        breathers,
        monsters,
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
    let mut taken: HashSet<(DimensionId, IVec3)> = players
        .iter()
        .filter(|(_, _, _, _, _, _, _, sleeping)| *sleeping)
        .filter_map(|(_, _, dimension, _, flags, _, _, _)| Some((*dimension, flags.sleeping?)))
        .collect();
    for request in requests.read() {
        let Ok((session, mut actor, dimension, gamemode, mut flags, spawn, dead, sleeping)) = players.get_mut(request.entity) else {
            continue;
        };
        if dead || sleeping || session.get_state() != SessionState::Play || *dimension != request.dimension || *gamemode == Gamemode::Spectator {
            continue;
        }
        let dimension = request.dimension;
        let Some(state) = level.get_block(dimension, request.position.into(), 0).and_then(|block| BedState::read(&registry, block)) else {
            continue;
        };
        let (foot, head) = state.halves(request.position);
        if !level.dimension(dimension).is_some_and(|dimension| dimension.definition().bed_respawn) {
            if states.state_or_default(dimension).rules.respawn_blocks_explode {
                explosions.write(explode_bed(&mut level, &registry, dimension, foot, head, &mut block_writer));
            }
            continue;
        }
        let reject = |rejections: &mut MessageWriter<PlayerRawTextRequest>, key: &str| {
            rejections.write(PlayerRawTextRequest {
                entity: request.entity,
                rawtext: serde_json::json!({ "rawtext": [{ "text": GRAY }, { "translate": key }] }),
            });
        };
        if taken.contains(&(dimension, head)) {
            reject(&mut rejections, SleepError::Occupied.message_key());
            continue;
        }
        set_occupied(&mut level, &registry, dimension, head, false, &mut block_writer);
        if water_at(&level, &registry, dimension, head) && !breathers.get(request.entity).is_ok_and(|(effects, inventory)| breathes_underwater(effects, inventory)) {
            continue;
        }
        let eye = actor.view().feet() + Vec3::Y * PLAYER_EYE_HEIGHT;
        if !within_reach(eye, head) {
            reject(&mut rejections, SleepError::TooFar.message_key());
            continue;
        }
        if stand_up_cell(&level, &registry, dimension, head, None).is_none() {
            reject(&mut rejections, SleepError::Obstructed.message_key());
            continue;
        }

        if spawn.is_none_or(|spawn| spawn.dimension != dimension || spawn.position != head) {
            commands.entity(request.entity).insert(SpawnPoint {
                dimension,
                position: head,
                forced: false,
            });
            spawn_changes.write(SpawnPointChanged {
                entity: request.entity,
                position: head,
                dimension,
            });
            reject(&mut rejections, RESPAWN_SET);
        }
        let world = states.state_or_default(dimension);
        let sky = level.dimension(dimension).is_some_and(|dimension| dimension.definition().day_night);
        if is_bright_outside(sky, world) {
            reject(&mut rejections, SleepError::NotNight.message_key());
            continue;
        }
        let watched = *gamemode != Gamemode::Creative && world.difficulty != Difficulty::Peaceful;
        if watched && monsters_nearby(&monsters, dimension, head) {
            reject(&mut rejections, SleepError::NotSafe.message_key());
            continue;
        }

        set_occupied(&mut level, &registry, dimension, head, true, &mut block_writer);
        flags.sleeping = Some(head);
        let rest = head.as_vec3() + Vec3::new(0.5, SLEEP_HEIGHT - PLAYER_EYE_HEIGHT, 0.5);
        actor.teleport(rest, TeleportOptions::face_yaw(sleep_yaw(state.direction)));
        commands.entity(request.entity).insert(Sleeper {
            dimension,
            entered_from: eye,
            ticks: 0,
        });
        taken.insert((dimension, head));
        sleep_changes.write(SleepStateChanged { entity: request.entity });
    }
}

fn monsters_nearby(monsters: &Query<(ActorView, &DimensionId), (With<Hostile>, Without<Dead>, Without<Player>)>, dimension: DimensionId, head: IVec3) -> bool {
    let watched = Aabb::new(head.as_vec3() - MONSTER_RANGE, head.as_vec3() + MONSTER_RANGE);
    monsters.iter().any(|(monster, at)| *at == dimension && monster.aabb().is_some_and(|aabb| aabb.intersects(&watched)))
}

fn explode_bed(level: &mut dyn DimensionAccessMut, registry: &BlockRegistry, dimension: DimensionId, foot: IVec3, head: IVec3, block_writer: &mut MessageWriter<BlockUpdated>) -> ExplosionRequest {
    let air = registry.air();
    for half in [foot, head] {
        level.set_block(dimension, half.into(), 0, air, block_writer);
    }
    ExplosionRequest::new(dimension, (foot + head).as_vec3() / 2.0 + Vec3::splat(0.5), BED_EXPLOSION_POWER).with_fire(true)
}

pub fn wake_on_leave(mut actions: MessageReader<PacketReceived<PlayerActionPacket<BedrockProtocol>>>, mut wakes: MessageWriter<WakeRequest>) {
    for action in actions.read() {
        if matches!(action.packet.action, PlayerActionType::StopSleeping) {
            wakes.write(WakeRequest { entity: action.entity });
        }
    }
}

pub fn wake_on_damage(mut damage: MessageReader<DamageDealt>, sleepers: Query<(), With<Sleeper>>, mut wakes: MessageWriter<WakeRequest>) {
    for dealt in damage.read() {
        if sleepers.contains(dealt.entity) {
            wakes.write(WakeRequest { entity: dealt.entity });
        }
    }
}

type Resting = (
    Entity,
    &'static Session,
    Actor,
    &'static DimensionId,
    &'static Gamemode,
    Presence,
    &'static mut PlayerFlags,
    Option<&'static mut Sleeper>,
    Has<Dead>,
    &'static mut Health,
);

#[derive(SystemParam)]
pub struct UpdateSleepersParams<'w, 's> {
    wakes: MessageReader<'w, 's, WakeRequest>,
    players: Query<'w, 's, Resting, With<Player>>,
    level: DimensionsMut<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    states: LevelStatesMut<'w, 's>,
    weather_rng: ResMut<'w, WeatherRng>,
    block_writer: MessageWriter<'w, BlockUpdated>,
    sleep_changes: MessageWriter<'w, SleepStateChanged>,
    level_events: MessageWriter<'w, LevelEventDataRequest>,
    healed: MessageWriter<'w, HealthChanged>,
    announced: Local<'s, HashMap<Entity, SleepCount>>,
    commands: Commands<'w, 's>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SleepCount {
    pub eligible: usize,
    pub sleeping: usize,
    pub rested: usize,
    pub needed: usize,
}

struct Waking<'a, 'w, 's> {
    registry: &'a BlockRegistry,
    block_writer: &'a mut MessageWriter<'w, BlockUpdated>,
    sleep_changes: &'a mut MessageWriter<'w, SleepStateChanged>,
    commands: &'a mut Commands<'w, 's>,
}

impl Waking<'_, '_, '_> {
    fn wake(&mut self, entity: Entity, actor: &mut ActorItem, flags: &mut PlayerFlags, sleeper: Sleeper, level: &mut DimensionsMut) {
        self.commands.entity(entity).remove::<Sleeper>();
        let Some(head) = flags.sleeping.take() else { return };
        set_occupied(level, self.registry, sleeper.dimension, head, false, self.block_writer);
        let stand = stand_up_cell(level, self.registry, sleeper.dimension, head, Some(sleeper.entered_from)).unwrap_or(head + IVec3::Y);
        actor.teleport(stand.as_vec3() + Vec3::new(0.5, WAKE_HEIGHT, 0.5), TeleportOptions::default());
        self.sleep_changes.write(SleepStateChanged { entity });
    }
}

pub fn update_sleepers(params: UpdateSleepersParams) {
    let UpdateSleepersParams {
        mut wakes,
        mut players,
        mut level,
        registry,
        mut states,
        mut weather_rng,
        mut block_writer,
        mut sleep_changes,
        mut level_events,
        mut healed,
        mut announced,
        mut commands,
    } = params;
    let woken: HashSet<Entity> = wakes.read().map(|wake| wake.entity).collect();
    let mut waking = Waking {
        registry: &registry,
        block_writer: &mut block_writer,
        sleep_changes: &mut sleep_changes,
        commands: &mut commands,
    };

    for (entity, _, mut actor, dimension, _, _, mut flags, sleeper, dead, _) in &mut players {
        let Some(mut sleeper) = sleeper else { continue };
        sleeper.ticks = sleeper.ticks.saturating_add(1);
        let bed_gone = flags.sleeping.is_none_or(|head| {
            level
                .get_block(sleeper.dimension, head.into(), 0)
                .and_then(|block| BedState::read(&registry, block))
                .is_none_or(|state| !state.head)
        });
        let sky = level.dimension(sleeper.dimension).is_some_and(|dimension| dimension.definition().day_night);
        let day = is_bright_outside(sky, states.state_or_default(sleeper.dimension));
        if woken.contains(&entity) || dead || *dimension != sleeper.dimension || bed_gone || day {
            waking.wake(entity, &mut actor, &mut flags, *sleeper, &mut level);
        }
    }

    let mut counts: BTreeMap<Entity, (SleepCount, Vec<DimensionId>)> = BTreeMap::new();
    for (_, session, _, dimension, gamemode, presence, _, sleeper, dead, _) in &players {
        let sleeps_here = level.dimension(*dimension).is_some_and(|dimension| dimension.definition().bed_respawn);
        if !sleeps_here || dead || *gamemode == Gamemode::Spectator || !presence.is_present() || session.get_state() != SessionState::Play {
            continue;
        }
        let Some(owner) = states.level_of(*dimension) else { continue };
        let (count, dimensions) = counts.entry(owner).or_default();
        count.eligible += 1;
        if let Some(sleeper) = sleeper {
            count.sleeping += 1;
            count.rested += usize::from(sleeper.ticks >= SLEEP_TICKS_TO_SKIP_NIGHT);
        }
        if !dimensions.contains(dimension) {
            dimensions.push(*dimension);
        }
    }

    let mut skipping = Vec::new();
    for (owner, (mut count, dimensions)) in counts {
        let percentage = states.of_level_mut(owner).map_or(100, |state| state.rules.players_sleeping_percentage);
        count.needed = sleepers_needed(count.eligible, percentage);
        let shown = SleepCount { rested: 0, ..count };
        if announced.get(&owner) != Some(&shown) {
            announced.insert(owner, shown);
            for dimension in &dimensions {
                level_events.write(LevelEventDataRequest {
                    dimension: *dimension,
                    event: LevelEvent::SleepingPlayers,
                    data: sleeping_players_data(count, percentage),
                });
            }
        }
        if count.sleeping >= count.needed && count.rested >= count.needed {
            skipping.push(owner);
        }
    }
    announced.retain(|owner, _| states.of_level_mut(*owner).is_some());
    if skipping.is_empty() {
        return;
    }

    for owner in &skipping {
        let Some(state) = states.of_level_mut(*owner) else { continue };
        if state.daylight_cycle {
            state.set_time(0);
        }
        if state.rules.do_weather_cycle && state.weather.is_active() {
            state.weather.stop(&mut weather_rng.0);
        }
    }
    for (entity, _, mut actor, dimension, _, _, mut flags, sleeper, _, mut health) in &mut players {
        let Some(sleeper) = sleeper else { continue };
        if !states.level_of(*dimension).is_some_and(|owner| skipping.contains(&owner)) {
            continue;
        }
        waking.wake(entity, &mut actor, &mut flags, *sleeper, &mut level);
        if states.state_or_default(*dimension).difficulty == Difficulty::Peaceful {
            health.restore();
            healed.write(HealthChanged { entity });
        }
    }
}

fn sleeping_players_data(count: SleepCount, percentage: i32) -> nbtx::Value {
    let mut tag = nbtx::Compound::new();
    tag.insert(SLEEPING_COUNT.into(), nbtx::Value::Int(count.sleeping as i32));
    tag.insert(NEEDED_COUNT.into(), nbtx::Value::Int(count.needed as i32));
    tag.insert(ABLE_TO_SLEEP.into(), nbtx::Value::Int(i32::from(percentage <= 100)));
    nbtx::Value::Compound(tag)
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SleepSystems;

pub struct BedPlugin;

impl Plugin for BedPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ScheduledTickPlugin::<BedComponent>::new(break_without_partner),
            BlockEntityPlugin::<BedComponent, BedColor>::new(BedColor::load, BedColor::save),
            BlockEntitySyncPlugin::<BedColor>::default(),
        ))
        .add_message::<SleepRequest>()
        .add_message::<WakeRequest>()
        .add_message::<ExplosionRequest>()
        .add_message::<SleepStateChanged>()
        .add_systems(
            Players,
            (
                complete_bed_placement.after(BlockEditStage::Apply).before(reconcile_block_entities),
                (color_placed_beds, forget_broken_bed_spawns).in_set(BlockEditStage::Done),
                (use_beds, start_sleeping, wake_on_leave, wake_on_damage, update_sleepers)
                    .chain()
                    .in_set(SleepSystems)
                    .in_set(PlayerStage::Act),
            ),
        )
        .add_systems(Players, sync::send_sleep_state.after(SleepSystems).in_set(PlayerStage::Act));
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
    fn a_bed_is_reached_from_three_blocks_across_and_four_up() {
        let bed = IVec3::new(0, 64, 0);
        assert!(within_reach(Vec3::new(3.0, 68.0, -3.0), bed));
        assert!(!within_reach(Vec3::new(3.1, 64.0, 0.0), bed));
        assert!(!within_reach(Vec3::new(0.0, 68.1, 0.0), bed));
    }

    #[test]
    fn sleep_needs_night_or_a_thunderstorm_and_the_daylight_cycle_off_means_noon() {
        let bright = |time: i64, rain: f32, lightning: f32, daylight_cycle: bool| {
            let mut state = WorldState {
                time,
                daylight_cycle,
                ..WorldState::default()
            };
            state.weather.rain_level = rain;
            state.weather.lightning_level = lightning;
            is_bright_outside(true, &state)
        };
        assert!(bright(6000, 0.0, 0.0, true));
        assert!(!bright(18000, 0.0, 0.0, true));
        assert!(bright(6000, 1.0, 0.0, true));
        assert!(!bright(6000, 1.0, 1.0, true));
        assert!(bright(18000, 0.0, 0.0, false));
        assert!(!is_bright_outside(false, &WorldState::default()));
    }

    #[test]
    fn the_sleeping_percentage_rounds_up_and_always_needs_someone() {
        assert_eq!(sleepers_needed(3, 100), 3);
        assert_eq!(sleepers_needed(3, 50), 2);
        assert_eq!(sleepers_needed(4, 0), 1);
        assert_eq!(sleepers_needed(0, 100), 1);
        assert_eq!(sleepers_needed(2, 300), 6);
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
