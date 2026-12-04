use crate::actor::physics::{BlocksBuilding, Physics, collision_volumes_of};
use crate::block::component::interactable_component::InteractableComponent;
use crate::block::component::mineable_component::MineableComponent;
use crate::block::component::replaceable_component::ReplaceableComponent;
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::interaction::BlockReach;
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::level::{BlockUpdatedMessage, LevelSoundMessage};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::tool::{Tool, efficiency_speed, mining};
use crate::player::wear::{ItemWearMessage, block_break_wear, held_wear};
use crate::player::{Player, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::interaction::{InteractionRules, body_bounds};
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::AuthoritativeMovement;
use crate::world::bed::{SleepRequest, bed_placeable, is_bed, placeable_block};
use crate::world::behavior::BlockUpdates;
use crate::world::interaction::BlockUseMessage;
use crate::world::window::{OpenWindowRequest, has_window};
use crate::world::workbench::{OpenWorkbenchRequest, is_workbench};
use bevy_ecs::change_detection::ResMut;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Event, FromWorld, Has, Local, Mut, Or, Query, Resource, With, World};
use bevy_ecs::system::{Command, Res, SystemParam, SystemState};
use glam::{IVec3, Vec3};
use std::collections::HashMap;
use tracing::{debug, warn};

pub mod breaking;

#[cfg(test)]
mod inventory_sync_tests;
#[cfg(test)]
mod placement_tests;

pub use breaking::{BlockBreakHandler, BlockBreaking, BreakTick, break_speed};

const SOUND_HIT: &str = "hit";

/// Block edit steps inside [`crate::schedule::PlayerStage::Edit`], in order: games review requested edits, the edits are applied, then plugins react to them.
#[derive(bevy_ecs::schedule::SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockEditStage {
    Review,
    Apply,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockEffect {
    Destroyed,
    CrackingStarted,
    CrackingStopped,
    Cracking { face: i32 },
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEffectMessage {
    pub dimension_id: i32,
    pub effect: BlockEffect,
    pub position: Vec3,
    pub data: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockAction {
    Crack,
    StartBreak,
    ContinueBreak,
    AbortBreak,
    StopBreak,
    FinishBreak,
    Place,
}

#[derive(Message, Clone, Debug)]
pub struct BlockActionMessage {
    pub entity: Entity,
    pub action: BlockAction,
    pub position: IVec3,
    pub face: i32,
    pub slot: Option<u8>,
}

#[derive(Message, Clone, Debug)]
pub struct BlockBreakMessage {
    pub entity: Entity,
    pub dimension: i32,
    pub position: IVec3,
    pub block_id: i32,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockDestroyedMessage {
    pub dimension: i32,
    pub position: IVec3,
    pub block_id: i32,
}

#[derive(Message, Clone, Debug)]
pub struct BlockPlaceMessage {
    pub entity: Entity,
    pub position: IVec3,
    pub block_id: i32,
    pub face: i32,
    pub consumed_slot: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    NotAllowed,
    NotPlaceable,
    OutOfReach,
    Occupied,
    Unbreakable,
    Stale,
    Obstructed,
    Unsupported,
    Vetoed,
    TooEarly,
}

impl RejectReason {
    pub fn client_predicted(self) -> bool {
        self != Self::Obstructed
    }
}

#[derive(Message, Clone, Debug)]
pub struct BlockEditRejected {
    pub entity: Entity,
    pub position: IVec3,
    pub target: IVec3,
    pub kind: BlockActionKind,
    pub reason: RejectReason,
}

fn reject(writer: &mut MessageWriter<BlockEditRejected>, entity: Entity, position: IVec3, target: IVec3, kind: BlockActionKind, reason: RejectReason) {
    writer.write(BlockEditRejected {
        entity,
        position,
        target,
        kind,
        reason,
    });
}

struct EditTrace<'a> {
    level: &'a Level,
    registry: &'a BlockRegistry,
    dimension: i32,
    entity: Entity,
    kind: BlockActionKind,
    action: &'a BlockActionMessage,
    cell: IVec3,
    distance: f32,
    limit: f32,
    held: Option<&'a str>,
}

impl EditTrace<'_> {
    fn block_name(&self, position: IVec3) -> &str {
        block_name(self.level, self.registry, self.dimension, position)
    }

    fn reject(&self, writer: &mut MessageWriter<BlockEditRejected>, reason: RejectReason) {
        let predicted = BlockFace::from_index(self.action.face as usize).map_or(self.action.position, |face| self.action.position + face.get_unit_vec().as_ivec3());
        debug!(
            "block {:?} rejected ({:?}): player={:?} target={} cell={} face={} held={} reach={:.2}/{:.2} server_target={} server_cell={} client_cell={} client_predicted={}",
            self.kind,
            reason,
            self.entity,
            self.action.position,
            self.cell,
            self.action.face,
            self.held.unwrap_or("none"),
            self.distance,
            self.limit,
            self.block_name(self.action.position),
            self.block_name(self.cell),
            predicted,
            reason.client_predicted(),
        );
        reject(writer, self.entity, self.cell, self.action.position, self.kind, reason);
    }
}

fn block_name<'a>(level: &Level, registry: &'a BlockRegistry, dimension: i32, position: IVec3) -> &'a str {
    level
        .get_block(dimension, position.x, position.y, position.z, 0)
        .and_then(|block| registry.get_permutation(block))
        .map_or("unloaded", |permutation| permutation.get_identifier())
}

fn reject_action(action: &BlockActionMessage, gamemode: Gamemode, writer: &mut MessageWriter<BlockEditRejected>) {
    debug!(
        "block {:?} rejected (NotAllowed): player={:?} target={} face={} gamemode={:?}",
        action.action, action.entity, action.position, action.face, gamemode
    );
    match action.action {
        BlockAction::Place => {
            if let Ok(face) = BlockFace::from_index(action.face as usize) {
                reject(
                    writer,
                    action.entity,
                    action.position + face.get_unit_vec().as_ivec3(),
                    action.position,
                    BlockActionKind::Place,
                    RejectReason::NotAllowed,
                );
            }
        }
        BlockAction::FinishBreak => {
            reject(writer, action.entity, action.position, action.position, BlockActionKind::Break, RejectReason::NotAllowed);
        }
        _ => {}
    }
}

pub fn adventure_permits(gamemode: Gamemode, action: &BlockAction, held: &ItemStack, target: Option<&str>) -> bool {
    let (Gamemode::Adventure, Some(data), Some(target)) = (gamemode, held.data.as_deref(), target) else {
        return false;
    };
    match action {
        BlockAction::Place => data.may_place_on(target),
        _ => data.may_destroy(target),
    }
}

fn responds_to_use(registry: &BlockRegistry, block: i32, held: Option<&str>) -> bool {
    registry.component::<InteractableComponent>(block).is_some_and(|interactable| interactable.responds_to(held))
}

pub(crate) fn placement_free(level: &Level, registry: &BlockRegistry, dimension: i32, position: IVec3) -> bool {
    let air_id = registry.air();
    level
        .get_block(dimension, position.x, position.y, position.z, 0)
        .is_some_and(|existing| existing == air_id || is_replaceable(registry, existing))
}

pub(crate) fn resync_block(level: &Level, dimension: i32, position: IVec3, writer: &mut MessageWriter<BlockUpdatedMessage>) {
    if let Some(block_id) = level.get_block(dimension, position.x, position.y, position.z, 0) {
        writer.write(BlockUpdatedMessage {
            dimension_id: dimension,
            x: position.x,
            y: position.y,
            z: position.z,
            layer: 0,
            block_id,
        });
    }
}

pub(crate) fn is_replaceable(registry: &BlockRegistry, block_id: i32) -> bool {
    registry
        .get_components(block_id)
        .and_then(|components| components.get::<ReplaceableComponent>())
        .is_some_and(|component| component.replaceable)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockActionKind {
    Place,
    Break,
}

#[derive(Event, Clone, Debug)]
pub struct BlockEdit {
    pub entity: Entity,
    pub kind: BlockActionKind,
    pub dimension: i32,
    pub position: IVec3,
    pub block_id: i32,
    pub face: i32,
    pub target: IVec3,
    pub consumed_slot: Option<u8>,
    rejection: Option<RejectReason>,
}

impl BlockEdit {
    pub fn new(entity: Entity, kind: BlockActionKind, dimension: i32, position: IVec3, block_id: i32, face: i32) -> Self {
        Self {
            entity,
            kind,
            dimension,
            position,
            block_id,
            face,
            target: position,
            consumed_slot: None,
            rejection: None,
        }
    }

    pub fn targeting(mut self, target: IVec3) -> Self {
        self.target = target;
        self
    }

    pub fn consuming(mut self, slot: u8) -> Self {
        self.consumed_slot = Some(slot);
        self
    }

    pub fn cancel(&mut self) {
        self.reject(RejectReason::Vetoed);
    }

    pub fn reject(&mut self, reason: RejectReason) {
        self.rejection.get_or_insert(reason);
    }

    pub fn is_cancelled(&self) -> bool {
        self.rejection.is_some()
    }

    pub fn rejection(&self) -> Option<RejectReason> {
        self.rejection
    }
}

#[derive(SystemParam)]
struct EditParams<'w> {
    level: ResMut<'w, Level>,
    registry: Res<'w, BlockRegistry>,
    events: MessageWriter<'w, BlockEffectMessage>,
    blocks: MessageWriter<'w, BlockUpdatedMessage>,
    broken: MessageWriter<'w, BlockBreakMessage>,
    placed: MessageWriter<'w, BlockPlaceMessage>,
    rejected: MessageWriter<'w, BlockEditRejected>,
    updates: ResMut<'w, BlockUpdates>,
}

#[derive(Resource)]
struct BlockEditState(SystemState<EditParams<'static>>);

impl FromWorld for BlockEditState {
    fn from_world(world: &mut World) -> Self {
        Self(SystemState::new(world))
    }
}

pub(crate) fn edit_command(mut edit: BlockEdit) -> impl Command {
    move |world: &mut World| {
        world.trigger_ref(&mut edit);
        if !world.contains_resource::<BlockEditState>() {
            world.init_resource::<BlockEditState>();
        }
        world.resource_scope(|world, mut state: Mut<BlockEditState>| {
            match state.0.get_mut(world) {
                Ok(mut params) => resolve_block_edit(&mut params, edit),
                Err(error) => warn!("a block edit was dropped: {error}"),
            }
            state.0.apply(world);
        });
    }
}

fn resolve_block_edit(params: &mut EditParams, edit: BlockEdit) {
    let EditParams {
        level,
        registry,
        events,
        blocks,
        broken,
        placed,
        rejected,
        updates,
    } = params;
    let position = edit.position;
    let refuse = |rejected: &mut MessageWriter<BlockEditRejected>, level: &Level, reason: RejectReason| {
        debug!(
            "block {:?} rejected ({:?}) while applying: player={:?} target={} cell={} face={} block={} server_cell={}",
            edit.kind,
            reason,
            edit.entity,
            edit.target,
            position,
            edit.face,
            registry.get_permutation(edit.block_id).map_or("unknown", |permutation| permutation.get_identifier()),
            block_name(level, registry, edit.dimension, position),
        );
        reject(rejected, edit.entity, position, edit.target, edit.kind, reason);
    };
    if let Some(reason) = edit.rejection {
        refuse(rejected, level, reason);
        return;
    }
    let air_id = registry.air();
    let Some(current) = level.get_block(edit.dimension, position.x, position.y, position.z, 0) else {
        refuse(rejected, level, RejectReason::Stale);
        return;
    };

    match edit.kind {
        BlockActionKind::Place => {
            if current == edit.block_id {
                return;
            }
            if current != air_id && !is_replaceable(registry, current) {
                refuse(rejected, level, RejectReason::Occupied);
                return;
            }
            if !level.set_block(edit.dimension, position.x, position.y, position.z, 0, edit.block_id, blocks) {
                refuse(rejected, level, RejectReason::Stale);
                return;
            }
            updates.notify(edit.dimension, position);
            placed.write(BlockPlaceMessage {
                entity: edit.entity,
                position,
                block_id: edit.block_id,
                face: edit.face,
                consumed_slot: edit.consumed_slot,
            });
        }
        BlockActionKind::Break => {
            if current != edit.block_id {
                refuse(rejected, level, RejectReason::Stale);
                return;
            }
            events.write(BlockEffectMessage {
                dimension_id: edit.dimension,
                effect: BlockEffect::Destroyed,
                position: position.as_vec3() + Vec3::splat(0.5),
                data: edit.block_id,
            });
            if !level.set_block_keeping_entity(edit.dimension, position.x, position.y, position.z, 0, air_id, blocks) {
                refuse(rejected, level, RejectReason::Stale);
                return;
            }
            updates.notify(edit.dimension, position);
            broken.write(BlockBreakMessage {
                entity: edit.entity,
                dimension: edit.dimension,
                position,
                block_id: edit.block_id,
            });
        }
    }
}

type Builder = (
    &'static Session,
    &'static Transform,
    &'static mut BlockBreaking,
    &'static mut PlayerInventory,
    &'static ChunkView,
    &'static Gamemode,
    Has<Dead>,
    &'static PlayerFlags,
    &'static Effects,
);

type Obstacle = (
    Entity,
    &'static Transform,
    &'static DimensionId,
    Option<&'static AuthoritativeMovement>,
    Option<&'static Physics>,
    Option<&'static Gamemode>,
    Has<Player>,
    Has<Dead>,
);

type Obstacles<'w, 's> = Query<'w, 's, Obstacle, Or<(With<Player>, With<BlocksBuilding>)>>;

#[derive(SystemParam)]
pub struct BlockActionParams<'w, 's> {
    action_reader: MessageReader<'w, 's, BlockActionMessage>,
    query: Query<'w, 's, Builder>,
    obstacles: Obstacles<'w, 's>,
    reserved: Local<'s, HashMap<(Entity, u8), u16>>,
    level: Res<'w, Level>,
    registry: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    rules: Res<'w, InteractionRules>,
    commands: Commands<'w, 's>,
    event_writer: MessageWriter<'w, BlockEffectMessage>,
    rejected: MessageWriter<'w, BlockEditRejected>,
    workbench_requests: MessageWriter<'w, OpenWorkbenchRequest>,
    window_requests: MessageWriter<'w, OpenWindowRequest>,
    sleep_requests: MessageWriter<'w, SleepRequest>,
    uses: MessageWriter<'w, BlockUseMessage>,
}

pub fn handle_block_actions(params: BlockActionParams) {
    let BlockActionParams {
        mut action_reader,
        mut query,
        obstacles,
        mut reserved,
        level,
        registry,
        items,
        rules,
        mut commands,
        mut event_writer,
        mut rejected,
        mut workbench_requests,
        mut window_requests,
        mut sleep_requests,
        mut uses,
    } = params;
    reserved.clear();
    for action in action_reader.read() {
        let Ok((session, transform, mut breaking, mut inventory, view, gamemode, dead, flags, effects)) = query.get_mut(action.entity) else {
            continue;
        };
        let dimension = view.dimension;
        let reach = Reach {
            rules: rules.block_reach,
            creative: *gamemode == Gamemode::Creative,
        };
        if dead || session.get_state() != SessionState::Play {
            debug!("block {:?} dropped: player={:?} dead={} state={:?}", action.action, action.entity, dead, session.get_state());
            continue;
        }
        if let (BlockAction::Place, Some(slot)) = (&action.action, action.slot)
            && slot != inventory.held_slot()
        {
            inventory.set_held_slot(slot);
        }
        if matches!(action.action, BlockAction::Place) && !in_reach(transform, action.position, &reach) {
            debug!("block Place out of reach: player={:?} target={} face={}", action.entity, action.position, action.face);
            reject(&mut rejected, action.entity, action.position, action.position, BlockActionKind::Place, RejectReason::OutOfReach);
            continue;
        }
        if matches!(action.action, BlockAction::Place) && gamemode.allows_interaction() {
            let clicked = level.get_block(dimension, action.position.x, action.position.y, action.position.z, 0);
            let places_instead = flags.sneaking && !inventory.held_item().is_empty();
            if !places_instead && clicked.is_some_and(|block| is_workbench(&registry, block)) {
                debug!("block Place routed to workbench: player={:?} target={} face={}", action.entity, action.position, action.face);
                workbench_requests.write(OpenWorkbenchRequest {
                    entity: action.entity,
                    dimension,
                    position: action.position,
                });
                continue;
            }
            if !places_instead && clicked.is_some_and(|block| has_window(&registry, block)) {
                debug!("block Place routed to window: player={:?} target={} face={}", action.entity, action.position, action.face);
                window_requests.write(OpenWindowRequest {
                    entity: action.entity,
                    dimension,
                    position: action.position,
                });
                continue;
            }
            if !places_instead && clicked.is_some_and(|block| is_bed(&registry, block)) {
                debug!("block Place routed to bed: player={:?} target={} face={}", action.entity, action.position, action.face);
                sleep_requests.write(SleepRequest {
                    entity: action.entity,
                    dimension,
                    position: action.position,
                });
                continue;
            }
            let held = items.identifier(inventory.held_item().id);
            if !places_instead && clicked.is_some_and(|block| responds_to_use(&registry, block, held)) {
                debug!(
                    "block Place routed to use: player={:?} target={} face={} held={}",
                    action.entity,
                    action.position,
                    action.face,
                    held.unwrap_or("none")
                );
                uses.write(BlockUseMessage {
                    entity: action.entity,
                    dimension,
                    position: action.position,
                    face: action.face,
                });
                continue;
            }
        }
        let target = level
            .get_block(dimension, action.position.x, action.position.y, action.position.z, 0)
            .and_then(|block| registry.get_permutation(block))
            .map(|permutation| permutation.get_identifier());
        if !gamemode.allows_editing() && !adventure_permits(*gamemode, &action.action, inventory.held_item(), target) {
            stop_break(&mut breaking, dimension, &mut event_writer);
            reject_action(action, *gamemode, &mut rejected);
            continue;
        }

        {
            match action.action {
                BlockAction::Crack => {
                    if let Some(handler) = breaking.current.as_mut()
                        && handler.targets(action.position)
                    {
                        handler.set_face(action.face);
                    }
                }
                BlockAction::StartBreak | BlockAction::ContinueBreak => {
                    attack_block(action, transform, &reach, &inventory, effects, &mut breaking, dimension, &level, &registry, &items, &mut event_writer);
                }
                BlockAction::AbortBreak | BlockAction::StopBreak => {
                    stop_break(&mut breaking, dimension, &mut event_writer);
                }
                BlockAction::Place => {
                    place_block(
                        action.entity,
                        action,
                        transform,
                        &reach,
                        &inventory,
                        *gamemode,
                        dimension,
                        &level,
                        &registry,
                        &items,
                        &obstacles,
                        &mut reserved,
                        &mut commands,
                        &mut rejected,
                    );
                }
                BlockAction::FinishBreak => {
                    break_block(
                        action.entity,
                        action,
                        transform,
                        &reach,
                        &mut breaking,
                        dimension,
                        &level,
                        &registry,
                        &mut event_writer,
                        &mut commands,
                        &mut rejected,
                        items.identifier(inventory.held_item().id).filter(|_| !inventory.held_item().is_empty()),
                        *gamemode,
                    );
                }
            }
        }
    }
}

pub(crate) fn placement_position(level: &Level, registry: &BlockRegistry, dimension: i32, clicked: IVec3, face: BlockFace) -> IVec3 {
    let replaces_clicked = level.get_block(dimension, clicked.x, clicked.y, clicked.z, 0).is_some_and(|block| is_replaceable(registry, block));
    if replaces_clicked { clicked } else { clicked + face.get_unit_vec().as_ivec3() }
}

fn place_block(
    player_entity: Entity,
    action: &BlockActionMessage,
    transform: &Transform,
    reach: &Reach,
    inventory: &PlayerInventory,
    gamemode: Gamemode,
    dimension: i32,
    level: &Level,
    registry: &BlockRegistry,
    items: &ItemRegistry,
    obstacles: &Obstacles,
    reserved: &mut HashMap<(Entity, u8), u16>,
    commands: &mut Commands,
    rejected: &mut MessageWriter<BlockEditRejected>,
) {
    let Ok(face) = BlockFace::from_index(action.face as usize) else {
        reject(rejected, player_entity, action.position, action.position, BlockActionKind::Place, RejectReason::Stale);
        return;
    };
    let position = placement_position(level, registry, dimension, action.position, face);
    let trace = EditTrace {
        level,
        registry,
        dimension,
        entity: player_entity,
        kind: BlockActionKind::Place,
        action,
        cell: position,
        distance: transform.position.distance(cell_center(position)),
        limit: reach.rules.max_distance(reach.creative),
        held: items.identifier(inventory.held_item().id).filter(|_| !inventory.held_item().is_empty()),
    };

    let Some(block_id) = placeable_block(inventory.held_item(), registry, items) else {
        trace.reject(rejected, RejectReason::NotPlaceable);
        return;
    };

    let slot = inventory.held_slot();
    let consumes = gamemode != Gamemode::Creative;
    let reservation = reserved.entry((player_entity, slot)).or_default();
    if consumes && *reservation >= inventory.held_item().count {
        trace.reject(rejected, RejectReason::NotPlaceable);
        return;
    }

    if !in_reach(transform, position, reach) {
        trace.reject(rejected, RejectReason::OutOfReach);
        return;
    }

    let air_id = registry.air();
    if level
        .get_block(dimension, action.position.x, action.position.y, action.position.z, 0)
        .is_none_or(|clicked| clicked == air_id)
    {
        trace.reject(rejected, RejectReason::Unsupported);
        return;
    }
    let current = level.get_block(dimension, position.x, position.y, position.z, 0);
    if current == Some(block_id) {
        debug!("block Place ignored: player={:?} cell={} already holds the block", player_entity, position);
        return;
    }
    let occupied = current.is_none_or(|current| current != air_id && !is_replaceable(registry, current));
    if occupied {
        trace.reject(rejected, RejectReason::Occupied);
        return;
    }

    if is_bed(registry, block_id) && !bed_placeable(level, registry, dimension, position, transform.rotation.y) {
        trace.reject(rejected, RejectReason::Obstructed);
        return;
    }

    if let Some(obstacle) = obstructing_entity(registry, block_id, Some(air_id), dimension, position, obstacles) {
        debug!("block Place obstructed: player={:?} cell={} entity={:?}", player_entity, position, obstacle);
        trace.reject(rejected, RejectReason::Occupied);
        return;
    }

    debug!(
        "block Place accepted: player={:?} block={} cell={} target={} face={} held={} replaces={}",
        player_entity,
        registry.get_permutation(block_id).map_or("unknown", |permutation| permutation.get_identifier()),
        position,
        action.position,
        action.face,
        trace.held.unwrap_or("none"),
        trace.block_name(position),
    );

    let mut edit = BlockEdit::new(player_entity, BlockActionKind::Place, dimension, position, block_id, action.face).targeting(action.position);
    if consumes {
        *reservation += 1;
        edit = edit.consuming(slot);
    }
    commands.queue(edit_command(edit));
}

fn obstructing_entity(registry: &BlockRegistry, block_id: i32, air: Option<i32>, dimension: i32, position: IVec3, obstacles: &Obstacles) -> Option<Entity> {
    let mut volumes = Vec::new();
    collision_volumes_of(registry, block_id, air, position, &mut |min, max| volumes.push((min, max)));
    if volumes.is_empty() {
        return None;
    }
    obstacles
        .iter()
        .filter(|(_, _, entity_dimension, _, _, gamemode, _, dead)| entity_dimension.0 == dimension && !dead && gamemode.is_none_or(Gamemode::has_collision))
        .find(|(_, transform, _, movement, physics, _, player, _)| {
            body_bounds(transform, *movement, *physics, *player).is_some_and(|body| volumes.iter().any(|&(min, max)| body.min.cmplt(max).all() && min.cmplt(body.max).all()))
        })
        .map(|(entity, ..)| entity)
}

fn attack_block(
    action: &BlockActionMessage,
    transform: &Transform,
    reach: &Reach,
    inventory: &PlayerInventory,
    effects: &Effects,
    breaking: &mut BlockBreaking,
    dimension: i32,
    level: &Level,
    registry: &BlockRegistry,
    items: &ItemRegistry,
    event_writer: &mut MessageWriter<BlockEffectMessage>,
) {
    let starting = action.action == BlockAction::StartBreak;
    let skipped = |why: &str| {
        if starting {
            debug!(
                "block break not started ({}): player={:?} target={} face={} reach={:.2}/{:.2} server_target={}",
                why,
                action.entity,
                action.position,
                action.face,
                transform.position.distance(action.position.as_vec3()),
                reach.rules.max_distance(reach.creative),
                block_name(level, registry, dimension, action.position),
            );
        }
    };
    if !in_reach(transform, action.position, reach) {
        skipped("out of reach");
        return;
    }

    let Some(block_id) = level.get_block(dimension, action.position.x, action.position.y, action.position.z, 0) else {
        skipped("unloaded");
        return;
    };

    let Some(hardness) = registry
        .get_components(block_id)
        .and_then(|components| components.get::<MineableComponent>())
        .map(|mineable| mineable.hardness)
    else {
        skipped("no hardness");
        return;
    };
    let identifier = registry.get_permutation(block_id).map(|permutation| permutation.get_identifier()).unwrap_or_default();
    let mining = mining(identifier, held_tool(inventory, items));
    let tool_speed = efficiency_speed(mining.speed, inventory.held_item().enchantment_level(enchantment::EFFICIENCY));
    let speed = break_speed(hardness, tool_speed * effects.mining_multiplier(), mining.can_harvest);

    if breaking.current.as_ref().is_some_and(|handler| handler.targets(action.position)) {
        return;
    }

    stop_break(breaking, dimension, event_writer);

    if speed <= 0. {
        skipped("unbreakable");
        return;
    }

    breaking.current = Some(BlockBreakHandler::new(action.position, action.face, block_id, speed));

    event_writer.write(BlockEffectMessage {
        dimension_id: dimension,
        effect: BlockEffect::CrackingStarted,
        position: action.position.as_vec3(),
        data: (65535. * speed) as i32,
    });
}

pub(crate) fn held_tool(inventory: &PlayerInventory, items: &ItemRegistry) -> Option<Tool> {
    items.identifier(inventory.held_item().id).and_then(Tool::from_item)
}

fn stop_break(breaking: &mut BlockBreaking, dimension: i32, event_writer: &mut MessageWriter<BlockEffectMessage>) {
    let Some(handler) = breaking.current.take() else {
        return;
    };

    event_writer.write(BlockEffectMessage {
        dimension_id: dimension,
        effect: BlockEffect::CrackingStopped,
        position: handler.position().as_vec3(),
        data: 0,
    });
}

fn break_block(
    player_entity: Entity,
    action: &BlockActionMessage,
    transform: &Transform,
    reach: &Reach,
    breaking: &mut BlockBreaking,
    dimension: i32,
    level: &Level,
    registry: &BlockRegistry,
    event_writer: &mut MessageWriter<BlockEffectMessage>,
    commands: &mut Commands,
    rejected: &mut MessageWriter<BlockEditRejected>,
    held: Option<&str>,
    gamemode: Gamemode,
) {
    let position = action.position;
    let completed = gamemode == Gamemode::Creative || breaking.current.as_ref().is_some_and(|handler| handler.targets(position) && handler.is_complete());
    stop_break(breaking, dimension, event_writer);

    let trace = EditTrace {
        level,
        registry,
        dimension,
        entity: player_entity,
        kind: BlockActionKind::Break,
        action,
        cell: position,
        distance: transform.position.distance(cell_center(position)),
        limit: reach.rules.max_distance(reach.creative),
        held,
    };
    if !in_reach(transform, position, reach) {
        trace.reject(rejected, RejectReason::OutOfReach);
        return;
    }

    if !completed {
        trace.reject(rejected, RejectReason::TooEarly);
        return;
    }

    let Some(block_id) = level.get_block(dimension, position.x, position.y, position.z, 0) else {
        trace.reject(rejected, RejectReason::Stale);
        return;
    };

    let unbreakable = registry
        .get_components(block_id)
        .and_then(|components| components.get::<MineableComponent>())
        .is_none_or(|mineable| mineable.hardness < 0.);

    let air_id = registry.air();
    if unbreakable || block_id == air_id {
        let reason = if unbreakable { RejectReason::Unbreakable } else { RejectReason::Stale };
        trace.reject(rejected, reason);
        return;
    }

    debug!(
        "block Break accepted: player={:?} block={} cell={} face={} held={}",
        player_entity,
        trace.block_name(position),
        position,
        action.face,
        held.unwrap_or("none"),
    );

    commands.queue(edit_command(BlockEdit::new(player_entity, BlockActionKind::Break, dimension, position, block_id, action.face)));
}

pub fn consume_held_item(inventory: &mut PlayerInventory) {
    let slot = inventory.held_slot();
    consume_slot(inventory, slot);
}

fn consume_slot(inventory: &mut PlayerInventory, slot: u8) {
    let slot = slot as usize;
    let Some(mut stack) = inventory.main().get(slot).cloned() else {
        return;
    };

    stack.count = stack.count.saturating_sub(1);
    if stack.count == 0 {
        stack = ItemStack::air();
    }
    inventory.main_mut().set(slot, stack);
}

pub fn consume_placed_items(mut placed: MessageReader<BlockPlaceMessage>, mut players: Query<&mut PlayerInventory>) {
    for message in placed.read() {
        let Some(slot) = message.consumed_slot else {
            continue;
        };
        if let Ok(mut inventory) = players.get_mut(message.entity) {
            consume_slot(&mut inventory, slot);
        }
    }
}

pub fn wear_tools_on_break(
    mut broken: MessageReader<BlockBreakMessage>,
    players: Query<(&PlayerInventory, &Gamemode)>,
    registry: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut wear_writer: MessageWriter<ItemWearMessage>,
) {
    for message in broken.read() {
        let Ok((inventory, gamemode)) = players.get(message.entity) else {
            continue;
        };
        let hard = registry
            .get_components(message.block_id)
            .and_then(|components| components.get::<MineableComponent>())
            .is_some_and(|mineable| mineable.hardness > 0.);
        if *gamemode == Gamemode::Survival
            && hard
            && let Some(wear) = held_wear(message.entity, inventory, &items, block_break_wear)
        {
            wear_writer.write(wear);
        }
    }
}

pub fn update_block_breaking(mut query: Query<(&Transform, &mut BlockBreaking, &ChunkView)>, mut event_writer: MessageWriter<BlockEffectMessage>, mut sound_writer: MessageWriter<LevelSoundMessage>) {
    for (transform, mut breaking, view) in query.iter_mut() {
        let dimension_id = view.dimension;
        let Some(handler) = breaking.current.as_mut() else {
            continue;
        };

        match handler.update(transform.position) {
            BreakTick::Continue { fx: false } | BreakTick::Complete => {}
            BreakTick::Continue { fx: true } => {
                let position = handler.position().as_vec3();

                event_writer.write(BlockEffectMessage {
                    dimension_id,
                    effect: BlockEffect::Cracking { face: handler.face() },
                    position,
                    data: handler.block_id(),
                });

                sound_writer.write(LevelSoundMessage {
                    dimension_id,
                    name: SOUND_HIT,
                    position,
                    data: handler.block_id(),
                });
            }
            BreakTick::Stop => stop_break(&mut breaking, dimension_id, &mut event_writer),
        }
    }
}

#[derive(Clone, Copy)]
struct Reach {
    rules: BlockReach,
    creative: bool,
}

fn in_reach(transform: &Transform, position: IVec3, reach: &Reach) -> bool {
    reach.rules.contains(transform.position, cell_center(position), reach.creative)
}

fn cell_center(position: IVec3) -> Vec3 {
    position.as_vec3() + Vec3::splat(0.5)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::level::dimension_type::DimensionType;
    use crate::worldgen::flat::{FlatGenerator, FlatLayer};
    use bevy_ecs::message::Messages;
    use bevy_ecs::observer::On;

    pub(crate) fn flat_level(blocks: &BlockRegistry) -> Level {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let id = |name: &str| blocks.get_block_id(name).expect(name);
        let mut level = Level::in_memory("test", 0);
        let dimension = level.insert_dimension(
            DimensionType::Overworld,
            FlatGenerator {
                layers: vec![FlatLayer {
                    block_id: id("minecraft:stone"),
                    height: 4,
                }],
                biome: 1,
                air_id: id("minecraft:air"),
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        dimension.request_chunk(0, 0);
        while dimension.tick().is_empty() {
            std::thread::yield_now();
        }
        level
    }

    struct Setup {
        world: World,
        entity: Entity,
        stone: i32,
        air: i32,
    }

    fn setup() -> Setup {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);

        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let air = blocks.air();
        let stone = blocks.get_block_id("minecraft:stone").expect("stone");

        let mut level = Level::in_memory("block_edit_test", 0);
        let dimension = level.insert_dimension(
            DimensionType::Overworld,
            FlatGenerator {
                layers: vec![FlatLayer { block_id: stone, height: 4 }],
                biome: 1,
                air_id: air,
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        dimension.request_chunk(0, 0);
        while dimension.tick().is_empty() {
            std::thread::yield_now();
        }

        let mut world = World::new();
        world.insert_resource(blocks);
        world.insert_resource(level);
        world.insert_resource(Messages::<BlockEffectMessage>::default());
        world.insert_resource(Messages::<BlockUpdatedMessage>::default());
        world.insert_resource(Messages::<BlockBreakMessage>::default());
        world.insert_resource(Messages::<BlockPlaceMessage>::default());
        world.insert_resource(Messages::<BlockEditRejected>::default());
        world.init_resource::<BlockUpdates>();
        let entity = world.spawn_empty().id();
        Setup { world, entity, stone, air }
    }

    fn submit(setup: &mut Setup, kind: BlockActionKind, position: IVec3, block_id: i32) {
        let edit = BlockEdit::new(setup.entity, kind, 0, position, block_id, 0);
        setup.world.commands().queue(edit_command(edit));
        setup.world.flush();
    }

    fn block_at(setup: &Setup, position: IVec3) -> Option<i32> {
        setup.world.resource::<Level>().get_block(0, position.x, position.y, position.z, 0)
    }

    fn rejections(setup: &mut Setup) -> Vec<RejectReason> {
        setup.world.resource_mut::<Messages<BlockEditRejected>>().drain().map(|rejection| rejection.reason).collect()
    }

    #[test]
    fn adventure_players_edit_only_blocks_their_item_names() {
        let mut held = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        held.edit_data(|data| {
            data.can_place_on = vec!["minecraft:stone".into()];
            data.can_destroy = vec!["minecraft:dirt".into()];
        });
        let permits = |gamemode, action: BlockAction, target| adventure_permits(gamemode, &action, &held, Some(target));
        assert!(permits(Gamemode::Adventure, BlockAction::Place, "minecraft:stone"));
        assert!(!permits(Gamemode::Adventure, BlockAction::Place, "minecraft:dirt"));
        assert!(permits(Gamemode::Adventure, BlockAction::StartBreak, "minecraft:dirt"));
        assert!(permits(Gamemode::Adventure, BlockAction::FinishBreak, "minecraft:dirt"));
        assert!(!permits(Gamemode::Adventure, BlockAction::FinishBreak, "minecraft:stone"));
        assert!(!permits(Gamemode::Spectator, BlockAction::Place, "minecraft:stone"));
        assert!(!adventure_permits(Gamemode::Adventure, &BlockAction::Place, &ItemStack::air(), Some("minecraft:stone")));
    }

    #[test]
    fn an_edit_nobody_cancels_reaches_the_level() {
        let mut setup = setup();
        let stone = setup.stone;
        let position = IVec3::new(8, 4, 8);
        submit(&mut setup, BlockActionKind::Place, position, stone);
        assert_eq!(block_at(&setup, position), Some(setup.stone));
        assert!(rejections(&mut setup).is_empty());

        submit(&mut setup, BlockActionKind::Break, position, stone);
        assert_eq!(block_at(&setup, position), Some(setup.air));
    }

    #[test]
    fn an_observer_can_cancel_an_edit_before_it_is_applied() {
        let mut setup = setup();
        let stone = setup.stone;
        setup.world.add_observer(|mut edit: On<BlockEdit>| {
            if edit.position.x == 9 {
                edit.cancel();
            }
        });

        submit(&mut setup, BlockActionKind::Place, IVec3::new(9, 4, 8), stone);
        assert_eq!(block_at(&setup, IVec3::new(9, 4, 8)), Some(setup.air), "a cancelled placement must not touch the level");
        assert_eq!(rejections(&mut setup), vec![RejectReason::Vetoed]);

        submit(&mut setup, BlockActionKind::Place, IVec3::new(10, 4, 8), stone);
        assert_eq!(block_at(&setup, IVec3::new(10, 4, 8)), Some(setup.stone), "the observer leaves other edits alone");
    }

    #[test]
    fn the_first_reason_to_reject_an_edit_is_kept() {
        let mut edit = BlockEdit::new(Entity::PLACEHOLDER, BlockActionKind::Place, 0, IVec3::ZERO, 1, 0);
        assert!(!edit.is_cancelled());
        edit.reject(RejectReason::Obstructed);
        edit.cancel();
        assert_eq!(edit.rejection(), Some(RejectReason::Obstructed));
        assert!(!RejectReason::Obstructed.client_predicted());
        assert!(RejectReason::Vetoed.client_predicted());
    }

    #[test]
    fn placing_the_same_block_twice_is_quietly_ignored() {
        let mut setup = setup();
        let stone = setup.stone;
        let position = IVec3::new(8, 4, 9);
        submit(&mut setup, BlockActionKind::Place, position, stone);
        submit(&mut setup, BlockActionKind::Place, position, stone);
        assert_eq!(block_at(&setup, position), Some(setup.stone));
        assert!(rejections(&mut setup).is_empty());
    }

    #[test]
    fn placing_into_an_occupied_cell_is_rejected() {
        let mut setup = setup();
        let stone = setup.stone;
        let dirt = setup.world.resource::<BlockRegistry>().get_block_id("minecraft:dirt").expect("dirt");
        submit(&mut setup, BlockActionKind::Place, IVec3::new(8, 2, 8), dirt);
        assert_eq!(rejections(&mut setup), vec![RejectReason::Occupied]);
        assert_eq!(block_at(&setup, IVec3::new(8, 2, 8)), Some(stone));
    }

    #[test]
    fn interactable_blocks_respond_to_their_items_only() {
        let setup = setup();
        let registry = setup.world.resource::<BlockRegistry>();
        let id = |name: &str| registry.get_block_id(name).expect(name);
        assert!(responds_to_use(registry, id("minecraft:lever"), None));
        assert!(responds_to_use(registry, id("minecraft:lever"), Some("minecraft:stone")));
        assert!(!responds_to_use(registry, id("minecraft:tnt"), None));
        assert!(!responds_to_use(registry, id("minecraft:tnt"), Some("minecraft:stone")));
        assert!(responds_to_use(registry, id("minecraft:tnt"), Some("minecraft:flint_and_steel")));
        assert!(!responds_to_use(registry, id("minecraft:stone"), None));
    }

    #[test]
    fn items_place_the_blocks_that_name_them() {
        let setup = setup();
        let registry = setup.world.resource::<BlockRegistry>();
        assert_eq!(registry.block_for_item("minecraft:redstone"), registry.get_block_id("minecraft:redstone_wire"));
        assert_eq!(registry.block_for_item("minecraft:bed"), registry.get_block_id("minecraft:bed"));
        assert_eq!(registry.block_for_item("minecraft:stick"), None);
    }
}
