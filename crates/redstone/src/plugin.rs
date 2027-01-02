use super::collect::collect_dropped_items;
use super::devices::{Contacts, Environment};
use super::engine::{Arrival, Cell, Ejection, Engine, Inbox, Limits, RedstoneState, Relocation, Shove};
use super::entities::{CarriedBy, Carries, ComparatorOutput, Emissions, MovingBlock, Note, PistonArm, Staged, apply_staged};
use super::hopper::{Collection, TransferCooldown};
use super::inventory::{BlockEntityData, NoEntities};
use super::power::{Grid, Registries};
use super::reaction::{SignalDispatch, Strike};
use super::table::RedstoneBlocks;
use crate::actor::item::spawn_item_at;
use crate::actor::query::ActorView;
use crate::block::component::comparator_component::ComparatorComponent;
use crate::block::component::hopper_component::HopperComponent;
use crate::block::component::moving_block_component::MovingBlockComponent;
use crate::block::component::note_block_component::NoteBlockComponent;
use crate::block::component::piston_arm_component::PistonArmComponent;
use crate::block::component::signal_component::ContactArea;
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::{BlockBroken, BlockDestroyed};
use crate::config::RedstoneConfig;
use crate::core::config::AppConfigExt;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::recipe_registry::RecipeRegistry;
use crate::level::block_entity::{BlockEntityPlugin, BlockEntitySyncPlugin, BlockEntityTickPlugin};
use crate::level::block_entity::{attach_block_entity, block_entity_at, detach_block_entity, restore_block_entity, stored_nbt_as};
use crate::level::world_state::{TICKS_PER_DAY, WorldState};
use crate::level::{BlockUpdated, DimensionId, LevelSoundRequest};
use crate::level::{Dimension, DimensionAccessMut, Dimensions, DimensionsMut, LevelStates};
use crate::player::gamemode::Gamemode;
use crate::player::health::Health;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{Actors, TickOrder};
use crate::server::ServerState;
use crate::world::behavior::BlockUpdates;
use crate::world::strike::BlockStruck;
use crate::world::tnt::Ignition;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, DetectChanges, Entity, Has, IntoScheduleConfigs, ParamSet, Query, Res, ResMut, Resource, With, World};
use bevy_ecs::schedule::ScheduleLabel;
use bevy_ecs::system::SystemParam;
use chorus_game::inventory::container::BlockContainerChanged;
use chorus_game::inventory::window::ContainerViewed;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;
use rustc_hash::FxHashSet;

#[derive(ScheduleLabel, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Circuits;

pub struct RedstonePlugin;

impl Plugin for RedstonePlugin {
    fn build(&self, app: &mut App) {
        if !app.init_config::<RedstoneConfig>().world().resource::<RedstoneConfig>().enabled {
            return;
        }
        app.init_resource::<SignalDispatch>().add_plugins((
            super::vanilla::VanillaSignalPlugin,
            BlockEntityPlugin::<HopperComponent, TransferCooldown>::new(TransferCooldown::load, TransferCooldown::save),
            BlockEntityTickPlugin::<TransferCooldown>::new(super::hopper::transfer),
            BlockEntityPlugin::<NoteBlockComponent, Note>::new(Note::load, Note::save),
            BlockEntityPlugin::<ComparatorComponent, ComparatorOutput>::new(ComparatorOutput::load, ComparatorOutput::save),
            BlockEntityPlugin::<PistonArmComponent, PistonArm>::new(PistonArm::load, PistonArm::save),
            BlockEntityPlugin::<MovingBlockComponent, MovingBlock>::new(MovingBlock::load, MovingBlock::save),
            BlockEntitySyncPlugin::<PistonArm>::default(),
            BlockEntitySyncPlugin::<MovingBlock>::default(),
        ));
        app.register_required_components::<Dimension, Redstone>()
            .register_required_components::<Dimension, Pistons>()
            .init_resource::<RedstoneState>()
            .init_resource::<Relocations>()
            .init_resource::<Arrivals>()
            .init_resource::<InFlight>()
            .init_resource::<Staged<Note>>()
            .init_resource::<Staged<ComparatorOutput>>()
            .init_resource::<Staged<PistonArm>>()
            .init_resource::<Staged<MovingBlock>>()
            .init_resource::<Emissions>()
            .init_resource::<RedstoneBlocks>()
            .init_resource::<super::push::ActivePistons>()
            .init_resource::<crate::actor::physics::MovingShapes>()
            .add_message::<Ignition>()
            .add_message::<Ejection>()
            .add_message::<Collection>()
            .add_message::<Shove>()
            .add_systems(
                Circuits,
                (
                    RedstoneBlocks::refresh.run_if(signal_inputs_changed),
                    sense_contacts,
                    break_piston_base,
                    run_redstone,
                    carry_moved_block_entities,
                    take_arrivals,
                    crate::level::block_entity::reconcile_block_entities,
                    (apply_staged::<Note>, apply_staged::<ComparatorOutput>, apply_staged::<PistonArm>, apply_staged::<MovingBlock>),
                    link_carried,
                    restore_arrivals,
                    collect_dropped_items,
                    spawn_ejections,
                    super::push::push_entities,
                )
                    .chain()
                    .run_if(redstone_enabled),
            );
        app.init_schedule(Circuits);
        app.world_mut().get_resource_or_init::<TickOrder>().insert_after(Actors, Circuits);
    }
}

#[derive(SystemParam)]
pub(crate) struct Sources<'w> {
    signals: Res<'w, RedstoneBlocks>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    recipes: Res<'w, RecipeRegistry>,
}

impl Sources<'_> {
    fn registries(&self) -> Registries<'_> {
        Registries {
            signals: &self.signals,
            blocks: &self.blocks,
            items: &self.items,
            recipes: &self.recipes,
        }
    }
}

fn signal_inputs_changed(registry: Res<BlockRegistry>, dispatch: Res<SignalDispatch>) -> bool {
    registry.is_changed() || dispatch.is_changed()
}

fn redstone_enabled(config: Res<RedstoneConfig>) -> bool {
    config.enabled
}

#[derive(SystemParam)]
pub(crate) struct Inputs<'w, 's> {
    uses: MessageReader<'w, 's, BlockUsed>,
    containers: MessageReader<'w, 's, BlockContainerChanged>,
    strikes: MessageReader<'w, 's, BlockStruck>,
    views: MessageReader<'w, 's, ContainerViewed>,
}

#[derive(SystemParam)]
pub(crate) struct Outputs<'w> {
    ejections: MessageWriter<'w, Ejection>,
    shoves: MessageWriter<'w, Shove>,
    ignitions: MessageWriter<'w, Ignition>,
    sounds: MessageWriter<'w, LevelSoundRequest>,
    destroyed: MessageWriter<'w, BlockDestroyed>,
}

#[derive(SystemParam)]
pub(crate) struct Storage<'w, 's> {
    updates: ResMut<'w, BlockUpdates>,
    relocations: ResMut<'w, Relocations>,
    arrivals: ResMut<'w, Arrivals>,
    containers: BlockEntityData<'w, 's>,
}

#[derive(Resource, Default)]
pub(crate) struct Relocations(pub(crate) Vec<Relocation>);

pub(crate) fn carry_moved_block_entities(world: &mut World) {
    let moved = std::mem::take(&mut world.resource_mut::<Relocations>().0);
    let mut carried = Vec::new();
    for Relocation { dimension, from, to, block } in moved {
        let Some(entity) = block_entity_at(world, dimension, from) else {
            continue;
        };
        if let Some(nbt) = stored_nbt_as(world, entity, block) {
            carried.push((dimension, to, nbt));
        }
        detach_block_entity(world, entity);
        world.resource_mut::<InFlight>().0.push((dimension, to, entity));
    }
    let mut staged = world.resource_mut::<Staged<MovingBlock>>();
    for (dimension, to, nbt) in carried {
        if let Some(moving) = staged.0.get_mut(&(dimension, to)) {
            moving.carried = Some(nbt);
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct InFlight(pub(crate) Vec<(DimensionId, IVec3, Entity)>);

pub(crate) fn link_carried(world: &mut World) {
    for (dimension, to, entity) in std::mem::take(&mut world.resource_mut::<InFlight>().0) {
        match block_entity_at(world, dimension, to) {
            Some(moving) => {
                world.entity_mut(entity).insert(CarriedBy(moving));
            }
            None => {
                world.despawn(entity);
            }
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct Arrivals(pub(crate) Vec<(Arrival, Option<Entity>)>);

pub(crate) fn take_arrivals(world: &mut World) {
    let arrived = std::mem::take(&mut world.resource_mut::<Arrivals>().0);
    let mut landing = Vec::with_capacity(arrived.len());
    for (arrival, _) in arrived {
        let live = block_entity_at(world, arrival.dimension, arrival.position)
            .and_then(|moving| world.get::<Carries>(moving))
            .and_then(Carries::first);
        if let Some(live) = live {
            world.entity_mut(live).remove::<CarriedBy>();
        }
        landing.push((arrival, live));
    }
    world.resource_mut::<Arrivals>().0 = landing;
}

pub(crate) fn restore_arrivals(world: &mut World) {
    for (Arrival { dimension, position, nbt }, live) in std::mem::take(&mut world.resource_mut::<Arrivals>().0) {
        match live {
            Some(live) => attach_block_entity(world, live, position),
            None => {
                if let Some(entity) = block_entity_at(world, dimension, position) {
                    restore_block_entity(world, entity, &nbt);
                }
            }
        }
    }
}

type Sensed = (ActorView, &'static DimensionId, Has<Health>);

fn overlaps(cell: IVec3, feet: Vec3, half_width: f32, area: ContactArea) -> bool {
    let low = cell.as_vec3() + Vec3::new(area.inset, 0.0, area.inset);
    let high = cell.as_vec3() + Vec3::new(1.0 - area.inset, area.height, 1.0 - area.inset);
    feet.x + half_width > low.x && feet.x - half_width < high.x && feet.z + half_width > low.z && feet.z - half_width < high.z && feet.y < high.y && feet.y + 0.01 > low.y
}

fn sense_contacts(mut state: ResMut<RedstoneState>, level: Dimensions, sources: Sources, entities: Query<Sensed>) {
    state.clear_contacts();
    let mut found: FxHashMap<Cell, Contacts> = FxHashMap::default();
    for (actor, dimension, living) in &entities {
        let grid = Grid::new(&level, &NoEntities, sources.registries(), *dimension);
        let half = actor.dimensions().unwrap_or_default().half_width;
        let feet = actor.feet();
        let cell_y = feet.y.floor() as i32;
        for x in (feet.x - half).floor() as i32..=(feet.x + half).floor() as i32 {
            for z in (feet.z - half).floor() as i32..=(feet.z + half).floor() as i32 {
                let cell = IVec3::new(x, cell_y, z);
                let touched = grid.signal(cell).contact.is_some_and(|area| overlaps(cell, feet, half, area));
                if touched {
                    let contacts = found.entry((*dimension, cell)).or_default();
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

fn due_ticks(level: &DimensionsMut, blocks: &RedstoneBlocks) -> Vec<Cell> {
    let mut dimensions: Vec<_> = level.iter().collect();
    dimensions.sort_by_key(|dimension| dimension.id());
    dimensions
        .into_iter()
        .flat_map(|dimension| {
            dimension
                .due_ticks()
                .filter(|tick| dimension.get_block(tick.pos.into(), 0).is_some_and(|block| blocks.signals().find(block).is_some()))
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

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Redstone;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Pistons;

pub(crate) fn run_redstone(
    config: Res<RedstoneConfig>,
    sources: Sources,
    states: LevelStates,
    mut level: DimensionsMut,
    switches: Query<(Has<Redstone>, Has<Pistons>), With<Dimension>>,
    mut state: ResMut<RedstoneState>,
    mut changes: ParamSet<(MessageReader<BlockUpdated>, MessageWriter<BlockUpdated>)>,
    mut inputs: Inputs,
    mut outputs: Outputs,
    mut storage: Storage,
) {
    let blocks = &sources.signals;
    let own = state.take_own_changes();
    let mut powered = FxHashSet::default();
    let mut still = Vec::new();
    for dimension in level.iter() {
        let (redstone, pistons) = level.entity(dimension.id()).and_then(|entity| switches.get(entity).ok()).unwrap_or_default();
        if redstone {
            powered.insert(dimension.id());
        }
        if !pistons {
            still.push(dimension.id());
        }
    }
    let mut inbox = Inbox {
        changes: changes
            .p0()
            .read()
            .filter(|message| !own.contains(&(message.dimension, IVec3::from(message.pos), message.block)))
            .map(|message| (message.dimension, IVec3::from(message.pos)))
            .collect(),
        due: due_ticks(&level, blocks),
        uses: inputs.uses.read().copied().collect(),
        contacts: state.take_sensed(),
        containers: inputs.containers.read().map(|message| (message.dimension_id, message.position)).collect(),
        views: inputs.views.read().map(|message| ((message.dimension_id, message.position), message.viewers)).collect(),
        strikes: inputs
            .strikes
            .read()
            .map(|message| {
                (
                    (message.dimension, message.position),
                    Strike {
                        point: message.point,
                        lingers: message.lingers,
                    },
                )
            })
            .collect(),
    };
    inbox.changes.retain(|(dimension, _)| powered.contains(dimension));
    inbox.due.retain(|(dimension, _)| powered.contains(dimension));
    inbox.uses.retain(|message| powered.contains(&message.dimension));
    inbox.contacts.retain(|((dimension, _), _)| powered.contains(dimension));
    inbox.containers.retain(|(dimension, _)| powered.contains(dimension));
    inbox.strikes.retain(|((dimension, _), _)| powered.contains(dimension));
    inbox.views.retain(|((dimension, _), _)| powered.contains(dimension));
    let limits = Limits {
        updates: config.updates_per_tick,
        wires: config.wires_per_tick,
    };
    let environments = level.iter().filter_map(|dimension| Some((dimension.id(), environment(states.state(dimension.id())?)))).collect();
    let mut engine = Engine::new(
        &mut level,
        &mut storage.containers,
        sources.registries(),
        &mut state,
        states.default().world_ticks,
        environments,
        limits,
    )
    .without_pistons(still);
    engine.process(inbox);
    engine.run();
    let Engine {
        changes: block_changes,
        structural,
        ignitions,
        shoves,
        ejections,
        relocations,
        arrivals,
        sounds,
        destroyed,
        ..
    } = engine;
    storage.relocations.0.extend(relocations);
    storage.arrivals.0.extend(arrivals.into_iter().map(|arrival| (arrival, None)));
    changes.p1().write_batch(block_changes);
    for (dimension, position) in structural {
        storage.updates.notify(dimension, position);
    }
    outputs.ignitions.write_batch(ignitions);
    outputs.shoves.write_batch(shoves);
    outputs.ejections.write_batch(ejections);
    outputs.sounds.write_batch(sounds);
    outputs.destroyed.write_batch(destroyed.into_iter().map(|broken| BlockDestroyed {
        dimension: broken.dimension,
        position: broken.position,
        block_id: broken.block_id,
    }));
}

pub(crate) fn break_piston_base(
    mut broken: MessageReader<BlockBroken>,
    players: Query<&Gamemode>,
    sources: Sources,
    mut level: DimensionsMut,
    mut changes: MessageWriter<BlockUpdated>,
    mut storage: Storage,
) {
    let blocks = &sources.signals;
    for message in broken.read() {
        let Some(arm) = super::pistons::part(blocks.signals().get(message.block_id), super::signal::Kind::PistonArm) else {
            continue;
        };
        if !players.get(message.entity).is_ok_and(|gamemode| *gamemode == Gamemode::Creative) {
            continue;
        }
        let Some(base) = super::pistons::base_of_arm(&Grid::new(&level, &NoEntities, sources.registries(), message.dimension), message.position, arm) else {
            continue;
        };
        let air = blocks.air();
        if level.set_block(message.dimension, base.into(), 0, air, &mut changes) {
            storage.updates.notify(message.dimension, base);
        }
    }
}

const EJECT_OFFSET: f32 = 0.7;
const EJECT_SPEED: f32 = 0.3;

fn spawn_ejections(mut ejections: MessageReader<Ejection>, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for ejection in ejections.read() {
        let stack = ejection.item.clone();
        let direction = ejection.facing.offset().as_vec3();
        let position = ejection.from.as_vec3() + Vec3::splat(0.5) + direction * EJECT_OFFSET;
        spawn_item_at(&mut commands, &mut server_state, ItemEntity::new(stack), position, direction * EJECT_SPEED, ejection.dimension);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockId;
    use crate::block::placement::{Elevation, Placer, orient};
    use crate::core::math::enums::block_face::BlockFace;
    use crate::player::PLAYER_HEIGHT;
    use chorus_vanilla_data::block_id;

    struct Vanilla {
        registry: BlockRegistry,
        blocks: RedstoneBlocks,
    }

    impl Vanilla {
        fn new() -> Self {
            let mut registry = BlockRegistry::new();
            registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
            let blocks = RedstoneBlocks::from_registry(&registry, &crate::tests::vanilla_dispatch());
            Self { registry, blocks }
        }

        fn facing_down(&self, identifier: &str) -> BlockId {
            let block = self.registry.get_block_id(identifier).unwrap();
            self.blocks.signals().with_facing(block, BlockFace::Down).unwrap()
        }

        fn place_as(&self, block: BlockId, placer: Placer) -> BlockFace {
            self.blocks.signals().get(orient(&self.registry, block, &placer, |_| None).unwrap()).facing.unwrap()
        }

        fn place(&self, identifier: &str, face: BlockFace, feet: Vec3, yaw: f32, position: IVec3) -> BlockFace {
            self.place_as(self.facing_down(identifier), Placer::new(face, position, feet, PLAYER_HEIGHT, yaw, 0.0))
        }
    }

    fn clicking(face: BlockFace) -> Placer {
        Placer::new(face, IVec3::new(0, 64, 3), Vec3::new(0.5, 64.0, 0.5), PLAYER_HEIGHT, 0.0, 0.0)
    }

    fn looking(player: BlockFace) -> f32 {
        match player {
            BlockFace::South => 0.0,
            BlockFace::West => 90.0,
            BlockFace::North => 180.0,
            _ => 270.0,
        }
    }

    #[test]
    fn piston_head_faces_the_player() {
        let vanilla = Vanilla::new();
        let feet = Vec3::new(0.5, 64.0, 0.5);
        let piston = block_id::PISTON;
        assert_eq!(vanilla.place(piston, BlockFace::Up, feet, 0.0, IVec3::new(0, 64, 5)), BlockFace::North);
        assert_eq!(vanilla.place(piston, BlockFace::Up, feet, 90.0, IVec3::new(-5, 64, 0)), BlockFace::East);
        assert_eq!(vanilla.place(piston, BlockFace::Up, feet, 180.0, IVec3::new(0, 64, -5)), BlockFace::South);
        assert_eq!(vanilla.place(piston, BlockFace::Up, feet, 270.0, IVec3::new(5, 64, 0)), BlockFace::West);
    }

    #[test]
    fn dispenser_faces_the_player() {
        let vanilla = Vanilla::new();
        let feet = Vec3::new(0.5, 64.0, 0.5);
        let dispenser = block_id::DISPENSER;
        assert_eq!(vanilla.place(dispenser, BlockFace::Up, feet, 0.0, IVec3::new(0, 64, 5)), BlockFace::North);
        assert_eq!(vanilla.place(dispenser, BlockFace::Up, feet, 90.0, IVec3::new(-5, 64, 0)), BlockFace::East);
        assert_eq!(vanilla.place(dispenser, BlockFace::Up, feet, 180.0, IVec3::new(0, 64, -5)), BlockFace::South);
        assert_eq!(vanilla.place(dispenser, BlockFace::Up, feet, 270.0, IVec3::new(5, 64, 0)), BlockFace::West);
    }

    #[test]
    fn blocks_next_to_the_player_face_vertically() {
        let vanilla = Vanilla::new();
        let feet = Vec3::new(0.5, 64.0, 0.5);
        let below = IVec3::new(0, 63, 1);
        let above = IVec3::new(0, 66, 1);
        assert_eq!(vanilla.place(block_id::DISPENSER, BlockFace::Up, feet, 0.0, below), BlockFace::Up);
        assert_eq!(vanilla.place(block_id::DISPENSER, BlockFace::Down, feet, 0.0, above), BlockFace::Down);
        assert_eq!(vanilla.place(block_id::PISTON, BlockFace::Up, feet, 0.0, below), BlockFace::Up);
        assert_eq!(vanilla.place(block_id::PISTON, BlockFace::Down, feet, 0.0, above), BlockFace::Down);
        assert_eq!(vanilla.place(block_id::DISPENSER, BlockFace::Up, feet, 0.0, IVec3::new(0, 63, 4)), BlockFace::North);
    }

    #[test]
    fn hopper_points_away_from_the_clicked_face() {
        let vanilla = Vanilla::new();
        let hopper = vanilla.blocks.signals().with_facing(vanilla.registry.get_block_id(block_id::HOPPER).unwrap(), BlockFace::Up).unwrap();
        for (face, expected) in [
            (BlockFace::Down, BlockFace::Down),
            (BlockFace::Up, BlockFace::Down),
            (BlockFace::North, BlockFace::South),
            (BlockFace::South, BlockFace::North),
            (BlockFace::West, BlockFace::East),
            (BlockFace::East, BlockFace::West),
        ] {
            assert_eq!(vanilla.place_as(hopper, clicking(face)), expected);
        }
    }

    #[test]
    fn a_tripwire_hook_faces_the_clicked_side() {
        let vanilla = Vanilla::new();
        let hook = vanilla.registry.get_block_id(block_id::TRIPWIRE_HOOK).unwrap();
        for face in BlockFace::HORIZONTAL {
            assert_eq!(vanilla.place_as(hook, clicking(face)), face);
        }
        for face in [BlockFace::Up, BlockFace::Down] {
            assert_eq!(orient(&vanilla.registry, hook, &clicking(face), |_| None), None);
        }
    }

    #[test]
    fn a_lever_on_a_floor_or_ceiling_follows_the_player_axis() {
        let vanilla = Vanilla::new();
        let lever = vanilla.registry.get_block_id(block_id::LEVER).unwrap();
        let direction = |block: BlockId| vanilla.registry.get_permutation(block).unwrap().get_state_value("lever_direction").cloned();
        let place = |face: BlockFace, player: BlockFace| {
            let placer = Placer {
                position: IVec3::ZERO,
                clicked: face,
                click_height: 0.0,
                yaw: looking(player),
                pitch: 0.0,
                elevation: Elevation::Level,
                sneaking: false,
            };
            direction(orient(&vanilla.registry, lever, &placer, |_| None).unwrap())
        };
        assert_eq!(place(BlockFace::Up, BlockFace::East), Some("up_east_west".into()));
        assert_eq!(place(BlockFace::Up, BlockFace::North), Some("up_north_south".into()));
        assert_eq!(place(BlockFace::Down, BlockFace::West), Some("down_east_west".into()));
        assert_eq!(place(BlockFace::Down, BlockFace::South), Some("down_north_south".into()));
        assert_eq!(place(BlockFace::North, BlockFace::East), Some("north".into()));
    }
}
