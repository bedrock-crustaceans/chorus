use super::collect::collect_dropped_items;
use super::component::{Comparator, Component, Hook, Hopper, Launcher, Lever, LeverOrientation, Observer, Piston, Repeater};
use super::devices::{Contacts, Environment};
use super::engine::{Cell, Collection, Ejection, Engine, Ignition, Inbox, Limits, RedstoneState, Shove};
use super::inventory::{ContainerChangedMessage, sync_active_containers};
use super::jukebox::use_jukebox;
use super::pistons;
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
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageSet, Health};
use crate::player::persistence::item_stack;
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PendingTeleport, Player, PlayerTeleportMessage, teleport};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::server_auth::block::{BlockActionKind, BlockBreakMessage, BlockDestroyedMessage, BlockEdit, BlockPlaceMessage, RejectReason};
use crate::world::behavior::BlockUpdates;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityKey, BlockEntitySystems};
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
            .add_message::<Collection>()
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
                    break_piston_base,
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

const PLAYER_HEIGHT: f32 = 1.8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Vertical {
    Level,
    Below,
    Above,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stance {
    player: BlockFace,
    vertical: Vertical,
}

impl Stance {
    fn new(transform: &Transform, position: IVec3) -> Stance {
        let feet = transform.position.y - PLAYER_EYE_HEIGHT;
        let near = (transform.position.x.floor() as i32 - position.x).abs() < 2 && (transform.position.z.floor() as i32 - position.z).abs() < 2;
        let vertical = if !near {
            Vertical::Level
        } else if (position.y as f32) < feet {
            Vertical::Below
        } else if feet + PLAYER_HEIGHT < position.y as f32 {
            Vertical::Above
        } else {
            Vertical::Level
        };
        Stance {
            player: BlockFace::from_yaw(transform.rotation.y),
            vertical,
        }
    }

    fn toward_player(self) -> BlockFace {
        match self.vertical {
            Vertical::Below => BlockFace::Up,
            Vertical::Above => BlockFace::Down,
            Vertical::Level => self.player.get_opposite(),
        }
    }

    fn observer(self) -> BlockFace {
        match self.vertical {
            Vertical::Below => BlockFace::Down,
            Vertical::Above => BlockFace::Up,
            Vertical::Level => self.player.get_opposite(),
        }
    }
}

fn oriented(component: Component, face: BlockFace, stance: Stance) -> Component {
    let player = stance.player;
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
            facing: stance.observer(),
            ..observer
        }),
        Component::Piston(piston) => Component::Piston(Piston {
            facing: stance.toward_player(),
            ..piston
        }),
        Component::Hook(hook) if face.is_horizontal() => Component::Hook(Hook { facing: face, ..hook }),
        Component::Hopper(hopper) => Component::Hopper(Hopper {
            facing: if face.is_horizontal() { face.get_opposite() } else { BlockFace::Down },
            ..hopper
        }),
        Component::Dropper(launcher) => Component::Dropper(Launcher {
            facing: stance.toward_player(),
            ..launcher
        }),
        Component::Dispenser(launcher) => Component::Dispenser(Launcher {
            facing: stance.toward_player(),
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
    let desired = oriented(component, face, Stance::new(transform, edit.position));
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
            let desired = oriented(component, face, Stance::new(transform, message.position));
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
    collections: MessageWriter<'w, Collection>,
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
    registry: Res<'w, BlockRegistry>,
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
        wires: config.wires_per_tick,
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
        collections,
        relocations,
        sounds,
        destroyed,
        ..
    } = engine;
    for (dimension, from, to) in relocations {
        let Some(block) = pistons::moving_block_id(&level, dimension, to) else {
            continue;
        };
        if let Some(nbt) = storage.active.take_as_nbt(&level, &storage.registry, &storage.items, BlockEntityKey::new(dimension, from), block) {
            pistons::carry_entity(&mut level, dimension, to, nbt);
        }
    }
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
    outputs.collections.write_batch(collections);
    outputs.sounds.write_batch(sounds);
    outputs.destroyed.write_batch(destroyed.into_iter().map(|broken| BlockDestroyedMessage {
        dimension: broken.dimension,
        position: broken.position,
        block_id: broken.block_id,
    }));
}

pub(crate) fn break_piston_base(
    mut broken: MessageReader<BlockBreakMessage>,
    players: Query<(&Gamemode, &DimensionId)>,
    blocks: Res<RedstoneBlocks>,
    mut level: ResMut<Level>,
    mut changes: MessageWriter<BlockUpdatedMessage>,
    mut storage: Storage,
) {
    for message in broken.read() {
        let Some(Component::PistonArm(arm)) = blocks.component(message.block_id) else {
            continue;
        };
        let Ok((gamemode, dimension)) = players.get(message.entity) else {
            continue;
        };
        if *gamemode != Gamemode::Creative {
            continue;
        }
        let Some(base) = super::pistons::base_of_arm(&Grid::new(&level, &blocks, dimension.0), message.position, arm) else {
            continue;
        };
        let air = blocks.air();
        if level.set_block(dimension.0, base.x, base.y, base.z, 0, air, &mut changes) {
            level.remove_block_entity(dimension.0, base.x, base.y, base.z);
            storage.updates.notify(dimension.0, base);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    fn player_at(feet: Vec3, yaw: f32) -> Transform {
        Transform {
            position: feet + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0),
            rotation: Vec2::new(0.0, yaw),
            ..Transform::default()
        }
    }

    fn piston() -> Component {
        Component::Piston(Piston {
            facing: BlockFace::Down,
            sticky: false,
        })
    }

    fn dispenser() -> Component {
        Component::Dispenser(Launcher {
            facing: BlockFace::Down,
            triggered: false,
        })
    }

    fn facing_of(component: Component) -> BlockFace {
        match component {
            Component::Piston(piston) => piston.facing,
            Component::Dispenser(launcher) | Component::Dropper(launcher) => launcher.facing,
            Component::Observer(observer) => observer.facing,
            Component::Hopper(hopper) => hopper.facing,
            other => panic!("unexpected {other:?}"),
        }
    }

    fn place(component: Component, face: BlockFace, feet: Vec3, yaw: f32, position: IVec3) -> BlockFace {
        facing_of(oriented(component, face, Stance::new(&player_at(feet, yaw), position)))
    }

    #[test]
    fn piston_head_faces_the_player() {
        let feet = Vec3::new(0.5, 64.0, 0.5);
        let target = IVec3::new(0, 64, 5);
        assert_eq!(place(piston(), BlockFace::Up, feet, 0.0, target), BlockFace::North);
        assert_eq!(place(piston(), BlockFace::Up, feet, 90.0, IVec3::new(-5, 64, 0)), BlockFace::East);
        assert_eq!(place(piston(), BlockFace::Up, feet, 180.0, IVec3::new(0, 64, -5)), BlockFace::South);
        assert_eq!(place(piston(), BlockFace::Up, feet, 270.0, IVec3::new(5, 64, 0)), BlockFace::West);
    }

    #[test]
    fn dispenser_faces_the_player() {
        let feet = Vec3::new(0.5, 64.0, 0.5);
        assert_eq!(place(dispenser(), BlockFace::Up, feet, 0.0, IVec3::new(0, 64, 5)), BlockFace::North);
        assert_eq!(place(dispenser(), BlockFace::Up, feet, 90.0, IVec3::new(-5, 64, 0)), BlockFace::East);
        assert_eq!(place(dispenser(), BlockFace::Up, feet, 180.0, IVec3::new(0, 64, -5)), BlockFace::South);
        assert_eq!(place(dispenser(), BlockFace::Up, feet, 270.0, IVec3::new(5, 64, 0)), BlockFace::West);
    }

    #[test]
    fn blocks_next_to_the_player_face_vertically() {
        let feet = Vec3::new(0.5, 64.0, 0.5);
        let below = IVec3::new(0, 63, 1);
        let above = IVec3::new(0, 66, 1);
        assert_eq!(place(dispenser(), BlockFace::Up, feet, 0.0, below), BlockFace::Up);
        assert_eq!(place(dispenser(), BlockFace::Down, feet, 0.0, above), BlockFace::Down);
        assert_eq!(place(piston(), BlockFace::Up, feet, 0.0, below), BlockFace::Up);
        assert_eq!(place(piston(), BlockFace::Down, feet, 0.0, above), BlockFace::Down);
        assert_eq!(place(dispenser(), BlockFace::Up, feet, 0.0, IVec3::new(0, 63, 4)), BlockFace::North);
    }

    #[test]
    fn hopper_points_away_from_the_clicked_face() {
        let stance = Stance::new(&player_at(Vec3::new(0.5, 64.0, 0.5), 0.0), IVec3::new(0, 64, 3));
        for (face, expected) in [
            (BlockFace::Down, BlockFace::Down),
            (BlockFace::Up, BlockFace::Down),
            (BlockFace::North, BlockFace::South),
            (BlockFace::South, BlockFace::North),
            (BlockFace::West, BlockFace::East),
            (BlockFace::East, BlockFace::West),
        ] {
            let hopper = Component::Hopper(Hopper { facing: BlockFace::Up, locked: false });
            assert_eq!(facing_of(oriented(hopper, face, stance)), expected);
        }
    }
}
