use super::collect::collect_dropped_items;
use super::component::{Comparator, Component, Hook, Hopper, Launcher, Lever, LeverOrientation, Observer, Piston, Repeater};
use super::devices::{Contacts, Environment};
use super::engine::{Cell, Ejection, Engine, Ignition, Inbox, Limits, RedstoneState, Shove};
use super::inventory::{ContainerChangedMessage, sync_active_containers};
use super::jukebox::use_jukebox;
use super::power::Grid;
use super::table::RedstoneBlocks;
use super::tnt::{ExplosionMessage, burn_fuses, explode, light_ignitions, light_with_items};
use crate::Tick;
use crate::actor::item::spawn_item_at;
use crate::actor::physics::Physics;
use crate::core::config::RedstoneConfig;
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::level::level::Level;
use crate::level::world_state::{TICKS_PER_DAY, WorldState};
use crate::level::{BlockUpdatedMessage, DimensionId, LevelSoundMessage};
use crate::player::health::{DamageSet, Health};
use crate::player::persistence::item_stack;
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PendingTeleport, Player, PlayerTeleportMessage, teleport};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::server_auth::block::{BlockActionKind, BlockDestroyedMessage, BlockEdit, BlockPlaceMessage, RejectReason};
use crate::world::behavior::BlockUpdates;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntitySystems};
use crate::world::container::BlockEntityChangedMessage;
use crate::world::interaction::BlockUseMessage;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Entity, Has, IntoScheduleConfigs, ParamSet, Query, Res, ResMut, With, Without};
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

const PLATE_INSET: f32 = 0.125;
const PLATE_REACH: f32 = 0.25;
const STRING_HEIGHT: f32 = 0.15625;

pub struct RedstonePlugin;

impl Plugin for RedstonePlugin {
    fn build(&self, app: &mut App) {
        if app.world().get_resource::<RedstoneConfig>().is_some_and(|config| !config.enabled) {
            return;
        }
        app.init_resource::<RedstoneState>()
            .init_resource::<ActiveBlockEntities>()
            .add_message::<BlockUpdatedMessage>()
            .add_message::<BlockUseMessage>()
            .add_message::<PlayerTeleportMessage>()
            .add_message::<BlockPlaceMessage>()
            .add_message::<BlockDestroyedMessage>()
            .add_message::<BlockEntityChangedMessage>()
            .add_message::<ContainerChangedMessage>()
            .add_message::<Ejection>()
            .add_message::<Shove>()
            .add_message::<Ignition>()
            .add_message::<ExplosionMessage>()
            .add_message::<LevelSoundMessage>()
            .add_observer(veto_unsupported_placement)
            .add_systems(
                bevy_app::Startup,
                (
                    RedstoneBlocks::init.after(BlockRegistry::init),
                    RedstoneBlocks::index_items.after(RedstoneBlocks::init).after(ItemRegistry::init),
                ),
            )
            .add_systems(
                Tick,
                (
                    sense_contacts,
                    run_redstone,
                    collect_dropped_items,
                    spawn_ejections,
                    shove_entities,
                    use_jukebox,
                    light_with_items,
                    light_ignitions,
                    burn_fuses,
                )
                    .chain()
                    .run_if(redstone_enabled)
                    .in_set(GameSet::Actors)
                    .after(BlockEntitySystems),
            )
            .add_systems(Tick, explode.in_set(DamageSet::Request).after(burn_fuses));
    }
}

fn redstone_enabled(config: Res<RedstoneConfig>) -> bool {
    config.enabled
}

fn player_facing(transform: &Transform) -> BlockFace {
    BlockFace::from_yaw(transform.rotation.y)
}

fn oriented(component: Component, face: BlockFace, player: BlockFace, looking: BlockFace) -> Component {
    match component {
        Component::Lever(lever) => Component::Lever(Lever {
            orientation: LeverOrientation::placed_against(face, player),
            ..lever
        }),
        Component::Button(button) => Component::Button(super::component::Button { facing: face, ..button }),
        Component::Torch(torch) if face != BlockFace::Down => Component::Torch(super::component::Torch { mount: face.get_opposite(), ..torch }),
        Component::Repeater(repeater) => Component::Repeater(Repeater {
            input: player.get_opposite(),
            ..repeater
        }),
        Component::Comparator(comparator) => Component::Comparator(Comparator {
            input: player.get_opposite(),
            ..comparator
        }),
        Component::Observer(observer) => Component::Observer(Observer {
            facing: player.get_opposite(),
            ..observer
        }),
        Component::Piston(piston) => Component::Piston(Piston {
            facing: looking.get_opposite(),
            ..piston
        }),
        Component::Hook(hook) if face.is_horizontal() => Component::Hook(Hook { facing: face, ..hook }),
        Component::Hopper(hopper) => Component::Hopper(Hopper {
            facing: if face == BlockFace::Up { BlockFace::Down } else { face.get_opposite() },
            ..hopper
        }),
        Component::Dropper(launcher) => Component::Dropper(Launcher {
            facing: looking.get_opposite(),
            ..launcher
        }),
        Component::Dispenser(launcher) => Component::Dispenser(Launcher {
            facing: looking.get_opposite(),
            ..launcher
        }),
        other => other,
    }
}

pub(crate) fn veto_unsupported_placement(mut edit: On<BlockEdit>, level: Res<Level>, blocks: Res<RedstoneBlocks>, players: Query<&Transform>) {
    if edit.kind != BlockActionKind::Place {
        return;
    }
    let (Some(component), Ok(transform), Ok(face)) = (blocks.component(edit.block_id), players.get(edit.entity), BlockFace::from_index(edit.face as usize)) else {
        return;
    };
    let desired = oriented(component, face, player_facing(transform), BlockFace::from_pitch_and_yaw(transform.rotation.x, transform.rotation.y));
    if !super::devices::is_supported(&Grid::new(&level, &blocks, edit.dimension), edit.position, desired) {
        edit.reject(RejectReason::Unsupported);
    }
}

#[derive(SystemParam)]
pub(crate) struct Inputs<'w, 's> {
    uses: MessageReader<'w, 's, BlockUseMessage>,
    containers: MessageReader<'w, 's, ContainerChangedMessage>,
    placed: MessageReader<'w, 's, BlockPlaceMessage>,
    players: Query<'w, 's, (&'static Transform, &'static DimensionId)>,
}

impl Inputs<'_, '_> {
    fn placements(&mut self, blocks: &RedstoneBlocks) -> Vec<(Cell, Component)> {
        let mut placements = Vec::new();
        for message in self.placed.read() {
            let Some(component) = blocks.component(message.block_id) else {
                continue;
            };
            let (Ok((transform, dimension)), Ok(face)) = (self.players.get(message.entity), BlockFace::from_index(message.face as usize)) else {
                continue;
            };
            let desired = oriented(component, face, player_facing(transform), BlockFace::from_pitch_and_yaw(transform.rotation.x, transform.rotation.y));
            if desired != component {
                placements.push(((dimension.0, message.position), desired));
            }
        }
        placements
    }
}

#[derive(SystemParam)]
pub(crate) struct Outputs<'w> {
    ejections: MessageWriter<'w, Ejection>,
    shoves: MessageWriter<'w, Shove>,
    ignitions: MessageWriter<'w, Ignition>,
    sounds: MessageWriter<'w, LevelSoundMessage>,
    destroyed: MessageWriter<'w, BlockDestroyedMessage>,
    entities: MessageWriter<'w, BlockEntityChangedMessage>,
}

#[derive(SystemParam)]
pub(crate) struct Storage<'w> {
    updates: ResMut<'w, BlockUpdates>,
    active: ResMut<'w, ActiveBlockEntities>,
    items: Res<'w, ItemRegistry>,
}

type Sensed<'a> = (&'a Transform, &'a DimensionId, Option<&'a Physics>, Has<Health>, Has<Player>);

fn width_of(physics: Option<&Physics>) -> f32 {
    physics.map_or(PLAYER_WIDTH, |physics| physics.width)
}

fn overlaps_plate(cell: IVec3, feet: Vec3, half_width: f32) -> bool {
    let low = cell.as_vec3() + Vec3::new(PLATE_INSET, 0.0, PLATE_INSET);
    let high = cell.as_vec3() + Vec3::new(1.0 - PLATE_INSET, PLATE_REACH, 1.0 - PLATE_INSET);
    feet.x + half_width > low.x && feet.x - half_width < high.x && feet.z + half_width > low.z && feet.z - half_width < high.z && feet.y < high.y && feet.y + 0.01 > low.y
}

fn overlaps_string(cell: IVec3, feet: Vec3, half_width: f32) -> bool {
    let low = cell.as_vec3();
    feet.x + half_width > low.x && feet.x - half_width < low.x + 1.0 && feet.z + half_width > low.z && feet.z - half_width < low.z + 1.0 && feet.y < low.y + STRING_HEIGHT && feet.y + 0.01 > low.y
}

fn sense_contacts(mut state: ResMut<RedstoneState>, level: Res<Level>, blocks: Res<RedstoneBlocks>, entities: Query<Sensed>) {
    state.clear_contacts();
    let mut found: FxHashMap<Cell, Contacts> = FxHashMap::default();
    for (transform, dimension, physics, living, is_player) in &entities {
        let grid = Grid::new(&level, &blocks, dimension.0);
        let half = width_of(physics) / 2.0;
        let feet = if is_player {
            transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0)
        } else {
            transform.position
        };
        let cell_y = feet.y.floor() as i32;
        for x in (feet.x - half).floor() as i32..=(feet.x + half).floor() as i32 {
            for z in (feet.z - half).floor() as i32..=(feet.z + half).floor() as i32 {
                let cell = IVec3::new(x, cell_y, z);
                let touched = match grid.component(cell) {
                    Some(Component::Plate(_)) => overlaps_plate(cell, feet, half),
                    Some(Component::Tripwire(_)) => overlaps_string(cell, feet, half),
                    _ => false,
                };
                if touched {
                    let contacts = found.entry((dimension.0, cell)).or_default();
                    if living {
                        contacts.living += 1;
                    } else {
                        contacts.other += 1;
                    }
                }
            }
        }
    }
    state.set_sensed(found);
}

fn due_ticks(level: &Level, blocks: &RedstoneBlocks) -> Vec<Cell> {
    level
        .dimensions()
        .flat_map(|dimension| {
            dimension
                .due_ticks()
                .filter(|tick| dimension.get_block(tick.pos.x, tick.pos.y, tick.pos.z, 0).is_some_and(|block| blocks.component(block).is_some()))
                .map(|tick| (dimension.id(), tick.pos))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn environment(world_state: &WorldState) -> Environment {
    Environment {
        day_progress: world_state.time.rem_euclid(TICKS_PER_DAY) as f32 / TICKS_PER_DAY as f32,
        raining: world_state.weather.is_raining(),
        thundering: world_state.weather.is_thundering(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_redstone(
    config: Res<RedstoneConfig>,
    blocks: Res<RedstoneBlocks>,
    world_state: Res<WorldState>,
    mut level: ResMut<Level>,
    mut state: ResMut<RedstoneState>,
    mut changes: ParamSet<(MessageReader<BlockUpdatedMessage>, MessageWriter<BlockUpdatedMessage>)>,
    mut inputs: Inputs,
    mut outputs: Outputs,
    mut storage: Storage,
) {
    let own = state.take_own_changes();
    let inbox = Inbox {
        changes: changes
            .p0()
            .read()
            .filter(|message| !own.contains(&(message.dimension_id, IVec3::new(message.x, message.y, message.z), message.block_id)))
            .map(|message| (message.dimension_id, IVec3::new(message.x, message.y, message.z)))
            .collect(),
        due: due_ticks(&level, &blocks),
        uses: inputs.uses.read().copied().collect(),
        placements: inputs.placements(&blocks),
        contacts: state.take_sensed(),
        containers: inputs.containers.read().map(|message| (message.dimension_id, message.position)).collect(),
    };
    let limits = Limits {
        updates: config.updates_per_tick,
        wire_network: config.wire_network_limit,
    };
    let mut engine = Engine::new(&mut level, &blocks, &mut state, world_state.world_ticks, environment(&world_state), limits);
    engine.process(inbox);
    engine.run();
    let Engine {
        changes: block_changes,
        structural,
        entity_changes,
        ignitions,
        shoves,
        ejections,
        sounds,
        destroyed,
        ..
    } = engine;
    changes.p1().write_batch(block_changes);
    for (dimension, position) in structural {
        storage.updates.notify(dimension, position);
    }
    sync_active_containers(&level, &blocks, &storage.items, &mut storage.active, &entity_changes);
    outputs
        .entities
        .write_batch(entity_changes.into_iter().map(|(dimension_id, position)| BlockEntityChangedMessage { dimension_id, position }));
    outputs.ignitions.write_batch(ignitions);
    outputs.shoves.write_batch(shoves);
    outputs.ejections.write_batch(ejections);
    outputs.sounds.write_batch(sounds);
    outputs.destroyed.write_batch(destroyed.into_iter().map(|broken| BlockDestroyedMessage {
        dimension: broken.dimension,
        position: broken.position,
        block_id: broken.block_id,
    }));
}

const EJECT_OFFSET: f32 = 0.7;
const EJECT_SPEED: f32 = 0.3;

fn spawn_ejections(mut ejections: MessageReader<Ejection>, items: Res<ItemRegistry>, level: Res<Level>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for ejection in ejections.read() {
        let Some(stack) = item_stack(&ejection.item, &items, &level) else {
            continue;
        };
        let direction = ejection.facing.offset().as_vec3();
        let position = ejection.from.as_vec3() + Vec3::splat(0.5) + direction * EJECT_OFFSET;
        spawn_item_at(&mut commands, &mut server_state, ItemEntity::new(stack), position, direction * EJECT_SPEED, ejection.dimension);
    }
}

const CARRY_TOLERANCE: f32 = 0.1;

fn carried(cells: &[IVec3], feet: Vec3) -> bool {
    let cell = feet.floor().as_ivec3();
    cells.contains(&cell) || (feet.y - feet.y.floor() <= CARRY_TOLERANCE && cells.contains(&(cell - IVec3::Y)))
}

type Shoved = (&'static mut Transform, &'static DimensionId);
type Shoveable = (Entity, &'static mut Transform, &'static DimensionId, &'static mut PendingTeleport);

fn shove_entities(mut shoves: MessageReader<Shove>, mut actors: Query<Shoved, Without<Player>>, mut players: Query<Shoveable, With<Player>>, mut teleports: MessageWriter<PlayerTeleportMessage>) {
    let shoves: Vec<&Shove> = shoves.read().collect();
    if shoves.is_empty() {
        return;
    }
    for (mut transform, dimension) in &mut actors {
        if let Some(shove) = shoves.iter().find(|shove| shove.dimension == dimension.0 && carried(&shove.cells, transform.position)) {
            transform.position += shove.direction.offset().as_vec3();
        }
    }
    for (entity, mut transform, dimension, mut pending) in &mut players {
        let feet = transform.position - Vec3::Y * PLAYER_EYE_HEIGHT;
        if let Some(shove) = shoves.iter().find(|shove| shove.dimension == dimension.0 && carried(&shove.cells, feet)) {
            let (eye, rotation) = teleport(&mut transform, &mut pending, feet + shove.direction.offset().as_vec3(), None);
            teleports.write(PlayerTeleportMessage { entity, eye, rotation });
        }
    }
}
