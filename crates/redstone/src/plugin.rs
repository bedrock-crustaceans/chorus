use super::collect::collect_dropped_items;
use super::devices::{Contacts, Environment};
use super::engine::{Cell, Collection, Ejection, Engine, Inbox, Limits, RedstoneState, Shove};
use super::inventory::sync_active_containers;
use super::pistons;
use super::power::{Grid, Registries};
use super::reaction::SignalReactions;
use super::signal::SignalTable;
use super::table::RedstoneBlocks;
use crate::actor::item::spawn_item_at;
use crate::actor::query::{ActorView, ActorViewItem};
use crate::block::BlockId;
use crate::block::component::signal_component::{ContactArea, Placement};
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::{BlockActionKind, BlockBroken, BlockDestroyed, BlockEdit};
use crate::config::RedstoneConfig;
use crate::core::config::AppConfigExt;
use crate::core::math::enums::block_face::BlockFace;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::recipe_registry::RecipeRegistry;
use crate::level::world_state::{TICKS_PER_DAY, WorldState};
use crate::level::{BlockUpdated, DimensionId, LevelSoundRequest};
use crate::level::{Dimension, DimensionAccess, DimensionAccessMut, Dimensions, DimensionsMut, LevelStates};
use crate::player::gamemode::Gamemode;
use crate::player::health::Health;
use crate::player::persistence::item_stack;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{Actors, TickOrder};
use crate::server::ServerState;
use crate::world::behavior::BlockUpdates;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityKey};
use crate::world::tnt::Ignition;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Component, DetectChanges, Has, IntoScheduleConfigs, ParamSet, Query, Res, ResMut, With};
use bevy_ecs::schedule::ScheduleLabel;
use bevy_ecs::system::SystemParam;
use chorus_game::inventory::container::BlockContainerChanged;
use chorus_game::inventory::container::BlockEntityChanged;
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
        if !app.world().contains_resource::<SignalReactions>() {
            app.insert_resource(super::vanilla::reactions());
        }
        app.register_required_components::<Dimension, Redstone>()
            .register_required_components::<Dimension, Pistons>()
            .init_resource::<RedstoneState>()
            .init_resource::<RedstoneBlocks>()
            .init_resource::<super::push::ActivePistons>()
            .init_resource::<crate::actor::physics::MovingShapes>()
            .add_message::<Ignition>()
            .add_message::<Ejection>()
            .add_message::<Collection>()
            .add_message::<Shove>()
            .add_observer(orient_placement)
            .add_systems(
                Circuits,
                (
                    RedstoneBlocks::refresh.run_if(signal_inputs_changed),
                    sense_contacts,
                    break_piston_base,
                    run_redstone,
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

fn signal_inputs_changed(registry: Res<BlockRegistry>, reactions: Res<SignalReactions>) -> bool {
    registry.is_changed() || reactions.is_changed()
}

fn redstone_enabled(config: Res<RedstoneConfig>) -> bool {
    config.enabled
}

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
    fn of(actor: &ActorViewItem, position: IVec3) -> Stance {
        Stance::new(actor.feet(), actor.dimensions().unwrap_or_default().height, actor.transform.rotation.y, position)
    }

    fn new(feet: Vec3, height: f32, yaw: f32, position: IVec3) -> Stance {
        let near = (feet.x.floor() as i32 - position.x).abs() < 2 && (feet.z.floor() as i32 - position.z).abs() < 2;
        let vertical = if !near {
            Vertical::Level
        } else if (position.y as f32) < feet.y {
            Vertical::Below
        } else if feet.y + height < position.y as f32 {
            Vertical::Above
        } else {
            Vertical::Level
        };
        Stance {
            player: BlockFace::from_yaw(yaw),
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

fn placed(signals: &SignalTable, block: BlockId, face: BlockFace, stance: Stance) -> BlockId {
    let signal = signals.get(block);
    let Some(rule) = signal.placement else {
        return block;
    };
    let (facing, second) = match rule {
        Placement::ClickedFace => (face, false),
        Placement::ClickedSide if face.is_horizontal() => (face, false),
        Placement::Mount => (face.get_opposite(), !face.is_horizontal() && !matches!(stance.player, BlockFace::East | BlockFace::West)),
        Placement::StandingMount if face != BlockFace::Down => (face.get_opposite(), false),
        Placement::AwayFromClickedSide if face.is_horizontal() => (face.get_opposite(), false),
        Placement::AwayFromClickedSide => (BlockFace::Down, false),
        Placement::PlayerBehind => (stance.player.get_opposite(), false),
        Placement::TowardPlayer => (stance.toward_player(), false),
        Placement::LookDirection => (stance.observer(), false),
        Placement::ClickedSide | Placement::StandingMount => return block,
    };
    if rule != Placement::Mount && signal.facing == Some(facing) {
        return block;
    }
    signals.with_facing(block, facing, second).unwrap_or(block)
}

pub(crate) fn orient_placement(mut edit: On<BlockEdit>, signals: Res<RedstoneBlocks>, players: Query<ActorView>) {
    if edit.kind != BlockActionKind::Place || signals.signals().find(edit.block_id).is_none() {
        return;
    }
    let (Ok(actor), Ok(face)) = (players.get(edit.entity), BlockFace::from_index(edit.face as usize)) else {
        return;
    };
    edit.block_id = placed(signals.signals(), edit.block_id, face, Stance::of(&actor, edit.position));
}

#[derive(SystemParam)]
pub(crate) struct Inputs<'w, 's> {
    uses: MessageReader<'w, 's, BlockUsed>,
    containers: MessageReader<'w, 's, BlockContainerChanged>,
}

#[derive(SystemParam)]
pub(crate) struct Outputs<'w> {
    ejections: MessageWriter<'w, Ejection>,
    collections: MessageWriter<'w, Collection>,
    shoves: MessageWriter<'w, Shove>,
    ignitions: MessageWriter<'w, Ignition>,
    sounds: MessageWriter<'w, LevelSoundRequest>,
    destroyed: MessageWriter<'w, BlockDestroyed>,
    entities: MessageWriter<'w, BlockEntityChanged>,
}

#[derive(SystemParam)]
pub(crate) struct Storage<'w> {
    updates: ResMut<'w, BlockUpdates>,
    active: ResMut<'w, ActiveBlockEntities>,
    items: Res<'w, ItemRegistry>,
    recipes: Res<'w, RecipeRegistry>,
    registry: Res<'w, BlockRegistry>,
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
        let grid = Grid::new(&level, sources.registries(), *dimension);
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
    };
    inbox.changes.retain(|(dimension, _)| powered.contains(dimension));
    inbox.due.retain(|(dimension, _)| powered.contains(dimension));
    inbox.uses.retain(|message| powered.contains(&message.dimension));
    inbox.contacts.retain(|((dimension, _), _)| powered.contains(dimension));
    inbox.containers.retain(|(dimension, _)| powered.contains(dimension));
    let limits = Limits {
        updates: config.updates_per_tick,
        wires: config.wires_per_tick,
    };
    let environments = level.iter().filter_map(|dimension| Some((dimension.id(), environment(states.state(dimension.id())?)))).collect();
    let mut engine = Engine::new(&mut level, sources.registries(), &mut state, states.default().world_ticks, environments, limits).without_pistons(still);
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
        if let Some(nbt) = storage
            .active
            .take_as_nbt(&level, &storage.registry, &storage.items, &storage.recipes, BlockEntityKey::new(dimension, from), block)
        {
            pistons::carry_entity(&mut level, dimension, to, nbt);
        }
    }
    changes.p1().write_batch(block_changes);
    for (dimension, position) in structural {
        storage.updates.notify(dimension, position);
    }
    sync_active_containers(&level, &storage.registry, &storage.items, &mut storage.active, &entity_changes);
    outputs
        .entities
        .write_batch(entity_changes.into_iter().map(|(dimension_id, position)| BlockEntityChanged { dimension_id, position }));
    outputs.ignitions.write_batch(ignitions);
    outputs.shoves.write_batch(shoves);
    outputs.ejections.write_batch(ejections);
    outputs.collections.write_batch(collections);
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
        let Some(base) = super::pistons::base_of_arm(&Grid::new(&level, sources.registries(), message.dimension), message.position, arm) else {
            continue;
        };
        let air = blocks.air();
        if level.set_block(message.dimension, base.into(), 0, air, &mut changes) {
            level.remove_block_entity(message.dimension, base.into());
            storage.updates.notify(message.dimension, base);
        }
    }
}

const EJECT_OFFSET: f32 = 0.7;
const EJECT_SPEED: f32 = 0.3;

fn spawn_ejections(mut ejections: MessageReader<Ejection>, items: Res<ItemRegistry>, level: Dimensions, mut server_state: ResMut<ServerState>, mut commands: Commands) {
    for ejection in ejections.read() {
        let Some(stack) = item_stack(&ejection.item, &items, &|tag| level.resolve_block_tag(ejection.dimension, tag)) else {
            continue;
        };
        let direction = ejection.facing.offset().as_vec3();
        let position = ejection.from.as_vec3() + Vec3::splat(0.5) + direction * EJECT_OFFSET;
        spawn_item_at(&mut commands, &mut server_state, ItemEntity::new(stack), position, direction * EJECT_SPEED, ejection.dimension);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            let blocks = RedstoneBlocks::from_registry(&registry, &crate::vanilla::reactions());
            Self { registry, blocks }
        }

        fn facing_down(&self, identifier: &str) -> BlockId {
            let block = self.registry.get_block_id(identifier).unwrap();
            self.blocks.signals().with_facing(block, BlockFace::Down, false).unwrap()
        }

        fn place_as(&self, block: BlockId, face: BlockFace, stance: Stance) -> BlockFace {
            let signals = self.blocks.signals();
            signals.get(placed(signals, block, face, stance)).facing.unwrap()
        }

        fn place(&self, identifier: &str, face: BlockFace, feet: Vec3, yaw: f32, position: IVec3) -> BlockFace {
            self.place_as(self.facing_down(identifier), face, Stance::new(feet, PLAYER_HEIGHT, yaw, position))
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
        let stance = Stance::new(Vec3::new(0.5, 64.0, 0.5), PLAYER_HEIGHT, 0.0, IVec3::new(0, 64, 3));
        let hopper = vanilla
            .blocks
            .signals()
            .with_facing(vanilla.registry.get_block_id(block_id::HOPPER).unwrap(), BlockFace::Up, false)
            .unwrap();
        for (face, expected) in [
            (BlockFace::Down, BlockFace::Down),
            (BlockFace::Up, BlockFace::Down),
            (BlockFace::North, BlockFace::South),
            (BlockFace::South, BlockFace::North),
            (BlockFace::West, BlockFace::East),
            (BlockFace::East, BlockFace::West),
        ] {
            assert_eq!(vanilla.place_as(hopper, face, stance), expected);
        }
    }

    #[test]
    fn a_tripwire_hook_faces_the_clicked_side() {
        let vanilla = Vanilla::new();
        let stance = Stance::new(Vec3::new(0.5, 64.0, 0.5), PLAYER_HEIGHT, 0.0, IVec3::new(0, 64, 3));
        let hook = vanilla.registry.get_block_id(block_id::TRIPWIRE_HOOK).unwrap();
        let resting = vanilla.blocks.signals().get(hook).facing.unwrap();
        for face in BlockFace::HORIZONTAL {
            assert_eq!(vanilla.place_as(hook, face, stance), face);
        }
        assert_eq!(vanilla.place_as(hook, BlockFace::Up, stance), resting);
    }

    #[test]
    fn a_lever_on_a_floor_or_ceiling_follows_the_player_axis() {
        let vanilla = Vanilla::new();
        let lever = vanilla.registry.get_block_id(block_id::LEVER).unwrap();
        let direction = |block: BlockId| vanilla.registry.get_permutation(block).unwrap().get_state_value("lever_direction").cloned();
        let place = |face: BlockFace, player: BlockFace| {
            let stance = Stance { player, vertical: Vertical::Level };
            direction(placed(vanilla.blocks.signals(), lever, face, stance))
        };
        assert_eq!(place(BlockFace::Up, BlockFace::East), Some("up_east_west".into()));
        assert_eq!(place(BlockFace::Up, BlockFace::North), Some("up_north_south".into()));
        assert_eq!(place(BlockFace::Down, BlockFace::West), Some("down_east_west".into()));
        assert_eq!(place(BlockFace::Down, BlockFace::South), Some("down_north_south".into()));
        assert_eq!(place(BlockFace::North, BlockFace::East), Some("north".into()));
    }
}
