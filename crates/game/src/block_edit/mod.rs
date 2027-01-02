use crate::actor::item::NoBlockDrops;
use crate::actor::physics::{BlocksBuilding, Physics, collision_volumes_of};
use crate::block::BlockId;
use crate::block::component::interactable_component::InteractableComponent;
use crate::block::component::liquid_component::{can_hold_liquid, liquid_of};
use crate::block::component::mineable_component::MineableComponent;
use crate::block::component::placement_component::PlacementComponent;
use crate::block::component::replaceable_component::ReplaceableComponent;
use crate::block::placed::placed_cells;
use crate::block::stacking::{other_half, stacked, upper_half};
use crate::block::support;
use crate::block_edit::block_use::{BlockInteractAttempt, BlockUsed, Interaction, interact_command};
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::interaction::BlockReach;
use crate::inventory::PlayerInventory;
use crate::inventory::block_window::{BlockWindowRequest, has_window};
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::block_entity::{BlockEntityAt, DropsWithheld};
use crate::level::{BlockUpdated, LevelSoundRequest};
use crate::level::{DimensionAccess, DimensionAccessMut, Dimensions, DimensionsMut, levels};
use crate::math::Aabb;
use crate::network::session::Session;
use crate::player::chunk_view::ChunkView;
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::interaction::{InteractionRules, body_bounds};
use crate::player::movement::AuthoritativeMovement;
use crate::player::tool::{Tool, efficiency_speed, mining};
use crate::player::wear::{ItemWearRequest, block_break_wear, held_wear};
use crate::player::{PLAYER_EYE_HEIGHT, Player, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::world::bed::{bed_placeable, is_bed, placeable_block};
use crate::world::behavior::BlockUpdates;
use crate::world::door::{door_placeable, is_door};
use crate::world::hanging_sign;
use bevy_ecs::change_detection::ResMut;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Event, FromWorld, Has, Local, Mut, Or, Query, Resource, With, World};
use bevy_ecs::system::{Command, Res, SystemParam, SystemState};
use glam::{IVec3, Vec3};
use std::collections::HashMap;
use tracing::{debug, warn};

pub mod block_use;
pub mod breaking;
pub mod limits;
pub mod net;
pub mod orientation;
#[cfg(test)]
mod veto_tests;

use limits::BreakLimitsConfig;

pub use breaking::{BlockBreakHandler, BlockBreaking, BreakTick, BreakTiming, break_speed};

const SOUND_HIT: &str = "hit";
const SOUND_PLACE: &str = "place";
const TOUCH_TOLERANCE: f32 = 1e-3;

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
    DestroyedSilently,
    CrackingStarted,
    CrackingChanged,
    CrackingStopped,
    Cracking { face: i32 },
}

#[derive(Message, Clone, Copy, Debug)]
pub struct BlockEffectRequest {
    pub dimension_id: DimensionId,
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
pub struct BlockActionRequest {
    pub entity: Entity,
    pub action: BlockAction,
    pub position: IVec3,
    pub face: i32,
    pub slot: Option<u8>,
    pub predicted: bool,
    pub click_position: Vec3,
    pub target_block: Option<BlockId>,
    pub sequence: u64,
}

#[derive(Message, Clone, Debug)]
pub struct BlockBroken {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub block_id: BlockId,
    pub sequence: Option<u64>,
    pub timing: Option<BreakTiming>,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBreakStarted {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub block_id: BlockId,
    pub timing: BreakTiming,
    pub sequence: u64,
}

/// A started break that ended without the player asking to finish it. `sequence` is missing when no packet ended it.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBreakAborted {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub sequence: Option<u64>,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockDestroyed {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub block_id: BlockId,
}

#[derive(Message, Clone, Debug)]
pub struct BlockPlaced {
    pub entity: Entity,
    pub position: IVec3,
    pub block_id: BlockId,
    pub face: i32,
    pub consumed_slot: Option<u8>,
    pub item: ItemStack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    NotAllowed,
    NotPlaceable,
    OutOfReach,
    Occupied,
    Unbreakable,
    Stale,
    TargetMismatch,
    Obstructed,
    Unsupported,
    Vetoed,
    TooEarly,
    TooManyBreaks,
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
    pub predicted: bool,
}

fn reject(writer: &mut MessageWriter<BlockEditRejected>, entity: Entity, position: IVec3, target: IVec3, kind: BlockActionKind, reason: RejectReason, predicted: bool) {
    writer.write(BlockEditRejected {
        entity,
        position,
        target,
        kind,
        reason,
        predicted,
    });
}

struct EditTrace<'a> {
    level: &'a dyn DimensionAccess,
    registry: &'a BlockRegistry,
    dimension: DimensionId,
    entity: Entity,
    kind: BlockActionKind,
    action: &'a BlockActionRequest,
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
        reject(writer, self.entity, self.cell, self.action.position, self.kind, reason, self.action.predicted);
    }
}

fn block_name<'a>(level: &dyn DimensionAccess, registry: &'a BlockRegistry, dimension: DimensionId, position: IVec3) -> &'a str {
    level
        .get_block(dimension, position.into(), 0)
        .and_then(|block| registry.get_permutation(block))
        .map_or("unloaded", |permutation| permutation.get_identifier())
}

fn reject_action(action: &BlockActionRequest, gamemode: Gamemode, writer: &mut MessageWriter<BlockEditRejected>) {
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
                    action.predicted,
                );
            }
        }
        BlockAction::FinishBreak => {
            reject(
                writer,
                action.entity,
                action.position,
                action.position,
                BlockActionKind::Break,
                RejectReason::NotAllowed,
                action.predicted,
            );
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

fn responds_to_use(registry: &BlockRegistry, block: BlockId, held: Option<&str>) -> bool {
    registry.component::<InteractableComponent>(block).is_some_and(|interactable| interactable.responds_to(held))
}

fn yields_to_placement(registry: &BlockRegistry, items: &ItemRegistry, block: BlockId, held: &ItemStack, would_place: impl FnOnce() -> bool) -> bool {
    let Some(tag) = registry.component::<InteractableComponent>(block).and_then(|interactable| interactable.yields_to.as_deref()) else {
        return false;
    };
    !held.is_empty() && items.has_tag(held.id, tag) && would_place()
}

pub fn placement_free(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    let air_id = registry.air();
    level
        .get_block(dimension, position.into(), 0)
        .is_some_and(|existing| existing == air_id || is_replaceable(registry, existing))
}

pub const LAYERS: usize = 2;

pub fn resync_block(level: &dyn DimensionAccess, dimension: DimensionId, position: IVec3, writer: &mut MessageWriter<BlockUpdated>) {
    for layer in 0..LAYERS {
        if let Some(block_id) = level.get_block(dimension, position.into(), layer) {
            writer.write(BlockUpdated {
                dimension,
                pos: position.into(),
                layer,
                block: block_id,
            });
        }
    }
}

pub fn is_replaceable(registry: &BlockRegistry, block_id: BlockId) -> bool {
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
    pub dimension: DimensionId,
    pub position: IVec3,
    pub block_id: BlockId,
    pub face: i32,
    pub target: IVec3,
    pub consumed_slot: Option<u8>,
    pub item: ItemStack,
    pub click_position: Vec3,
    pub sequence: Option<u64>,
    pub timing: Option<BreakTiming>,
    pub onto: Option<BlockId>,
    rejection: Option<RejectReason>,
}

impl BlockEdit {
    pub fn new(entity: Entity, kind: BlockActionKind, dimension: DimensionId, position: IVec3, block_id: BlockId, face: i32) -> Self {
        Self {
            entity,
            kind,
            dimension,
            position,
            block_id,
            face,
            target: position,
            consumed_slot: None,
            item: ItemStack::air(),
            click_position: Vec3::ZERO,
            sequence: None,
            timing: None,
            onto: None,
            rejection: None,
        }
    }

    pub fn stacking_onto(mut self, block: Option<BlockId>) -> Self {
        self.onto = block;
        self
    }

    pub fn timed(mut self, timing: BreakTiming) -> Self {
        self.timing = Some(timing);
        self
    }

    pub fn sequenced(mut self, sequence: u64) -> Self {
        self.sequence = Some(sequence);
        self
    }

    pub fn clicking(mut self, click_position: Vec3) -> Self {
        self.click_position = click_position;
        self
    }

    pub fn holding(mut self, item: ItemStack) -> Self {
        self.item = item;
        self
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
struct EditParams<'w, 's> {
    level: DimensionsMut<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    events: MessageWriter<'w, BlockEffectRequest>,
    sounds: MessageWriter<'w, LevelSoundRequest>,
    blocks: MessageWriter<'w, BlockUpdated>,
    broken: MessageWriter<'w, BlockBroken>,
    placed: MessageWriter<'w, BlockPlaced>,
    rejected: MessageWriter<'w, BlockEditRejected>,
    updates: ResMut<'w, BlockUpdates>,
    breakers: Query<'w, 's, (&'static Gamemode, Has<NoBlockDrops>)>,
    block_entities: BlockEntityAt<'w, 's>,
    commands: Commands<'w, 's>,
}

#[derive(Resource)]
struct BlockEditState(SystemState<EditParams<'static, 'static>>);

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

pub fn review_block_edit(world: &mut World, edit: &mut BlockEdit) -> bool {
    world.trigger_ref(edit);
    let Some(reason) = edit.rejection else {
        return true;
    };
    debug!(
        "block {:?} rejected ({:?}) on review: player={:?} target={} cell={} held={}",
        edit.kind, reason, edit.entity, edit.target, edit.position, edit.item.id
    );
    world.write_message(BlockEditRejected {
        entity: edit.entity,
        position: edit.position,
        target: edit.target,
        kind: edit.kind,
        reason,
        predicted: true,
    });
    false
}

pub fn reviewed_edit_command(mut edit: BlockEdit, apply: impl FnOnce(&mut World, BlockEdit) + Send + 'static) -> impl Command {
    move |world: &mut World| {
        if review_block_edit(world, &mut edit) {
            apply(world, edit);
        }
    }
}

const LIQUID_LAYER: usize = 1;

fn fill_cell(level: &mut DimensionsMut, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, block: BlockId, blocks: &mut MessageWriter<BlockUpdated>) -> bool {
    let layers = [0, LIQUID_LAYER].map(|layer| level.get_block(dimension, position.into(), layer));
    let liquid = layers.into_iter().flatten().find(|&held| liquid_of(registry, held).is_some());
    let kept = liquid.filter(|&liquid| can_hold_liquid(registry, block, liquid)).unwrap_or(registry.air());
    if !level.set_block(dimension, position.into(), 0, block, blocks) {
        return false;
    }
    if layers[LIQUID_LAYER].unwrap_or(registry.air()) != kept {
        level.set_block(dimension, position.into(), LIQUID_LAYER, kept, blocks);
    }
    true
}

fn empty_cell(level: &mut DimensionsMut, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, blocks: &mut MessageWriter<BlockUpdated>) -> bool {
    let air = registry.air();
    let liquid = level.get_block(dimension, position.into(), LIQUID_LAYER).filter(|&held| liquid_of(registry, held).is_some());
    if !level.set_block(dimension, position.into(), 0, liquid.unwrap_or(air), blocks) {
        return false;
    }
    if liquid.is_some() {
        level.set_block(dimension, position.into(), LIQUID_LAYER, air, blocks);
    }
    true
}

fn resolve_block_edit(params: &mut EditParams, edit: BlockEdit) {
    let EditParams {
        level,
        registry,
        events,
        sounds,
        blocks,
        broken,
        placed,
        rejected,
        updates,
        breakers,
        block_entities,
        commands,
    } = params;
    let position = edit.position;
    let refuse = |rejected: &mut MessageWriter<BlockEditRejected>, level: &dyn DimensionAccess, reason: RejectReason| {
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
        reject(rejected, edit.entity, position, edit.target, edit.kind, reason, true);
    };
    if let Some(reason) = edit.rejection {
        refuse(rejected, level, reason);
        return;
    }
    let air_id = registry.air();
    let Some(current) = level.get_block(edit.dimension, position.into(), 0) else {
        refuse(rejected, level, RejectReason::Stale);
        return;
    };

    match edit.kind {
        BlockActionKind::Place => {
            if current == edit.block_id {
                return;
            }
            let free = match edit.onto {
                Some(onto) => current == onto,
                None => current == air_id || is_replaceable(registry, current),
            };
            if !free {
                refuse(rejected, level, RejectReason::Occupied);
                return;
            }
            if edit.target != position && level.get_block(edit.dimension, edit.target.into(), 0).is_none_or(|target| target == air_id) {
                refuse(rejected, level, RejectReason::Unsupported);
                return;
            }
            if !support::is_supported(registry, edit.block_id, position, |cell| level.get_block(edit.dimension, cell.into(), 0)) {
                refuse(rejected, level, RejectReason::Unsupported);
                return;
            }
            if upper_half(registry, edit.block_id).is_some() && !placement_free(level, registry, edit.dimension, position + IVec3::Y) {
                refuse(rejected, level, RejectReason::Obstructed);
                return;
            }
            let cells = placed_cells(registry, edit.block_id, position, rand::random(), |cell| level.get_block(edit.dimension, cell.into(), 0));
            let filled: Vec<IVec3> = cells
                .into_iter()
                .filter(|&(cell, block)| fill_cell(level, registry, edit.dimension, cell, block, blocks))
                .map(|(cell, _)| cell)
                .collect();
            if !filled.contains(&position) {
                refuse(rejected, level, RejectReason::Stale);
                return;
            }
            for cell in filled {
                updates.notify(edit.dimension, cell);
            }
            sounds.write(LevelSoundRequest {
                dimension: edit.dimension,
                name: SOUND_PLACE.into(),
                position: position.as_vec3() + Vec3::splat(0.5),
                data: edit.block_id.raw(),
                source: None,
            });
            placed.write(BlockPlaced {
                entity: edit.entity,
                position,
                block_id: edit.block_id,
                face: edit.face,
                consumed_slot: edit.consumed_slot,
                item: edit.item.clone(),
            });
        }
        BlockActionKind::Break => {
            if current != edit.block_id {
                refuse(rejected, level, RejectReason::Stale);
                return;
            }
            let other = other_half(registry, current, position, |cell| level.get_block(edit.dimension, cell.into(), 0));
            for cell in [Some(position), other].into_iter().flatten() {
                events.write(BlockEffectRequest {
                    dimension_id: edit.dimension,
                    effect: BlockEffect::Destroyed,
                    position: cell.as_vec3() + Vec3::splat(0.5),
                    data: edit.block_id.raw(),
                });
            }
            if !empty_cell(level, registry, edit.dimension, position, blocks) {
                refuse(rejected, level, RejectReason::Stale);
                return;
            }
            if let Ok((gamemode, no_drops)) = breakers.get(edit.entity)
                && (*gamemode == Gamemode::Creative || no_drops)
                && let Some(entity) = block_entities.get(edit.dimension, position)
            {
                commands.entity(entity).insert(DropsWithheld);
            }
            if let Some(other) = other {
                empty_cell(level, registry, edit.dimension, other, blocks);
            }
            for cell in [Some(position), other].into_iter().flatten() {
                updates.notify(edit.dimension, cell);
            }
            broken.write(BlockBroken {
                entity: edit.entity,
                dimension: edit.dimension,
                position,
                block_id: edit.block_id,
                sequence: edit.sequence,
                timing: edit.timing,
            });
        }
    }
}

type Builder = (
    Option<&'static Session>,
    &'static Transform,
    &'static mut BlockBreaking,
    &'static mut PlayerInventory,
    &'static ChunkView,
    &'static Gamemode,
    Has<Dead>,
    &'static PlayerFlags,
    &'static Effects,
    Option<&'static AuthoritativeMovement>,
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

#[derive(Default)]
struct QueuedBlocks(HashMap<(DimensionId, IVec3), BlockId>);

impl QueuedBlocks {
    fn block(&self, level: &dyn DimensionAccess, dimension: DimensionId, position: IVec3) -> Option<BlockId> {
        self.0.get(&(dimension, position)).copied().or_else(|| level.get_block(dimension, position.into(), 0))
    }

    fn queue(&mut self, commands: &mut Commands, edit: BlockEdit, block_id: BlockId) {
        self.0.insert((edit.dimension, edit.position), block_id);
        commands.queue(edit_command(edit));
    }
}

#[derive(SystemParam)]
pub struct BreakEvents<'w> {
    effects: MessageWriter<'w, BlockEffectRequest>,
    started: MessageWriter<'w, BlockBreakStarted>,
    aborted: MessageWriter<'w, BlockBreakAborted>,
}

#[derive(SystemParam)]
pub struct BlockActionParams<'w, 's> {
    action_reader: MessageReader<'w, 's, BlockActionRequest>,
    query: Query<'w, 's, Builder>,
    obstacles: Obstacles<'w, 's>,
    reserved: Local<'s, HashMap<(Entity, u8), u16>>,
    queued: Local<'s, QueuedBlocks>,
    level: Dimensions<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    rules: Res<'w, InteractionRules>,
    break_limits: Res<'w, BreakLimitsConfig>,
    commands: Commands<'w, 's>,
    break_events: BreakEvents<'w>,
    rejected: MessageWriter<'w, BlockEditRejected>,
}

pub fn handle_block_actions(params: BlockActionParams) {
    let BlockActionParams {
        mut action_reader,
        mut query,
        obstacles,
        mut reserved,
        mut queued,
        level,
        registry,
        items,
        rules,
        break_limits,
        mut commands,
        mut break_events,
        mut rejected,
    } = params;
    reserved.clear();
    queued.0.clear();
    for action in action_reader.read() {
        let Ok((session, transform, mut breaking, mut inventory, view, gamemode, dead, flags, effects, movement)) = query.get_mut(action.entity) else {
            continue;
        };
        let dimension = view.dimension;
        let reach = Reach {
            rules: rules.block_reach,
            creative: *gamemode == Gamemode::Creative,
            origin: player_feet(transform, movement),
        };
        if dead || session.is_some_and(|session| !session.is_playing()) {
            debug!(
                "block {:?} dropped: player={:?} dead={} state={:?} closed={:?}",
                action.action,
                action.entity,
                dead,
                session.map(Session::get_state),
                session.map(Session::is_closed)
            );
            continue;
        }
        if let (BlockAction::Place, Some(slot)) = (&action.action, action.slot)
            && slot != inventory.held_slot()
        {
            inventory.set_held_slot(slot);
        }
        if matches!(action.action, BlockAction::Place) && !in_use_reach(action.position, &reach) {
            debug!("block Place out of reach: player={:?} target={} face={}", action.entity, action.position, action.face);
            reject(
                &mut rejected,
                action.entity,
                action.position,
                action.position,
                BlockActionKind::Place,
                RejectReason::OutOfReach,
                action.predicted,
            );
            continue;
        }
        if matches!(action.action, BlockAction::Place) && !target_matches(action, &queued, &level, dimension) {
            debug!(
                "block Place target mismatch: player={:?} target={} face={} claimed={:?}",
                action.entity, action.position, action.face, action.target_block
            );
            reject(
                &mut rejected,
                action.entity,
                action.position,
                action.position,
                BlockActionKind::Place,
                RejectReason::TargetMismatch,
                action.predicted,
            );
            continue;
        }
        if matches!(action.action, BlockAction::Place) && gamemode.allows_interaction() {
            let clicked = queued.block(&level, dimension, action.position);
            let places_instead = flags.sneaking && !inventory.held_item().is_empty();
            let held = items.identifier(inventory.held_item().id);
            let yields = clicked.zip(BlockFace::from_index(action.face as usize).ok()).is_some_and(|(block, face)| {
                yields_to_placement(&registry, &items, block, inventory.held_item(), || {
                    placeable_block(inventory.held_item(), &registry, &items).is_some_and(|item_block| {
                        hanging_sign::block_to_place(&registry, item_block, action.position + face.get_unit_vec().as_ivec3(), face, looking_of(transform, flags), &|cell| {
                            queued.block(&level, dimension, cell)
                        })
                        .is_some()
                    })
                })
            });
            let interaction = clicked.filter(|_| !places_instead && !yields).and_then(|block| {
                let interaction = if has_window(&registry, block) && !responds_to_use(&registry, block, held) {
                    Interaction::Window(BlockWindowRequest {
                        entity: action.entity,
                        dimension,
                        position: action.position,
                    })
                } else if responds_to_use(&registry, block, held) {
                    Interaction::Use(BlockUsed {
                        entity: action.entity,
                        dimension,
                        position: action.position,
                        face: action.face,
                        click_position: action.click_position,
                    })
                } else {
                    return None;
                };
                Some((block, interaction))
            });
            if let Some((block, interaction)) = interaction {
                debug!(
                    "block Place routed to {:?}: player={:?} target={} face={} held={}",
                    interaction,
                    action.entity,
                    action.position,
                    action.face,
                    held.unwrap_or("none")
                );
                let attempt = BlockInteractAttempt::new(action.entity, dimension, action.position, action.face, block, inventory.held_item().clone()).clicking(action.click_position);
                commands.queue(interact_command(attempt, interaction, action.predicted));
                continue;
            }
        }
        let target = queued
            .block(&level, dimension, action.position)
            .and_then(|block| registry.get_permutation(block))
            .map(|permutation| permutation.get_identifier());
        if !gamemode.allows_editing() && !adventure_permits(*gamemode, &action.action, inventory.held_item(), target) {
            abort_break(action.entity, Some(action.sequence), &mut breaking, dimension, &mut break_events);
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
                    attack_block(action, &reach, &inventory, effects, &mut breaking, dimension, &level, &registry, &items, &mut break_events);
                }
                BlockAction::AbortBreak | BlockAction::StopBreak => {
                    abort_break(action.entity, Some(action.sequence), &mut breaking, dimension, &mut break_events);
                }
                BlockAction::Place => {
                    place_block(
                        action.entity,
                        action,
                        looking_of(transform, flags),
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
                        &mut queued,
                        &mut commands,
                        &mut rejected,
                    );
                }
                BlockAction::FinishBreak => {
                    break_block(
                        action.entity,
                        action,
                        &reach,
                        &mut breaking,
                        dimension,
                        &level,
                        &registry,
                        &mut break_events,
                        &mut queued,
                        &mut commands,
                        &mut rejected,
                        items.identifier(inventory.held_item().id).filter(|_| !inventory.held_item().is_empty()),
                        inventory.held_item(),
                        *gamemode,
                        &break_limits,
                    );
                }
            }
        }
    }
}

fn target_matches(action: &BlockActionRequest, queued: &QueuedBlocks, level: &dyn DimensionAccess, dimension: DimensionId) -> bool {
    let Some(claimed) = action.target_block else {
        return true;
    };
    queued.block(level, dimension, action.position) == Some(claimed) || level.get_block(dimension, action.position.into(), 1) == Some(claimed)
}

fn looking_of(transform: &Transform, flags: &PlayerFlags) -> hanging_sign::Looking {
    hanging_sign::Looking {
        yaw: transform.rotation.y,
        pitch: transform.rotation.x,
        sneaking: flags.sneaking,
    }
}

fn placement_position(level: &dyn DimensionAccess, queued: &QueuedBlocks, registry: &BlockRegistry, dimension: DimensionId, clicked: IVec3, face: BlockFace) -> IVec3 {
    let replaces_clicked = queued.block(level, dimension, clicked).is_some_and(|block| is_replaceable(registry, block));
    if replaces_clicked { clicked } else { clicked + face.get_unit_vec().as_ivec3() }
}

fn place_block(
    player_entity: Entity,
    action: &BlockActionRequest,
    looking: hanging_sign::Looking,
    transform: &Transform,
    reach: &Reach,
    inventory: &PlayerInventory,
    gamemode: Gamemode,
    dimension: DimensionId,
    level: &dyn DimensionAccess,
    registry: &BlockRegistry,
    items: &ItemRegistry,
    obstacles: &Obstacles,
    reserved: &mut HashMap<(Entity, u8), u16>,
    queued: &mut QueuedBlocks,
    commands: &mut Commands,
    rejected: &mut MessageWriter<BlockEditRejected>,
) {
    let Ok(face) = BlockFace::from_index(action.face as usize) else {
        reject(rejected, player_entity, action.position, action.position, BlockActionKind::Place, RejectReason::Stale, action.predicted);
        return;
    };
    let placeable = placeable_block(inventory.held_item(), registry, items);
    let stack = placeable.and_then(|block| stacked(registry, block, action.position, face, |cell| queued.block(level, dimension, cell)));
    let position = match stack {
        Some(stack) => stack.position,
        None => placement_position(level, queued, registry, dimension, action.position, face),
    };
    let trace = EditTrace {
        level,
        registry,
        dimension,
        entity: player_entity,
        kind: BlockActionKind::Place,
        action,
        cell: position,
        distance: reach.origin.distance(action.position.as_vec3()),
        limit: reach.rules.max_distance(reach.creative),
        held: items.identifier(inventory.held_item().id).filter(|_| !inventory.held_item().is_empty()),
    };

    let Some(mut block_id) = stack.map(|stack| stack.block).or(placeable) else {
        trace.reject(rejected, RejectReason::NotPlaceable);
        return;
    };
    if hanging_sign::is_hanging_sign(registry, block_id) {
        let Some(oriented) = hanging_sign::block_to_place(registry, block_id, position, face, looking, &|cell| queued.block(level, dimension, cell)) else {
            trace.reject(rejected, RejectReason::Unsupported);
            return;
        };
        block_id = oriented;
    }

    let slot = inventory.held_slot();
    let consumes = gamemode != Gamemode::Creative;
    let reservation = reserved.entry((player_entity, slot)).or_default();
    if consumes && *reservation >= inventory.held_item().count {
        trace.reject(rejected, RejectReason::NotPlaceable);
        return;
    }

    let air_id = registry.air();
    if queued.block(level, dimension, action.position).is_none_or(|clicked| clicked == air_id) {
        trace.reject(rejected, RejectReason::Unsupported);
        return;
    }
    let current = queued.block(level, dimension, position);
    if current == Some(block_id) {
        debug!("block Place ignored: player={:?} cell={} already holds the block", player_entity, position);
        return;
    }
    let needs_empty_cell = registry.component::<PlacementComponent>(block_id).is_some_and(|placement| placement.needs_empty_cell);
    let occupied = stack.is_none() && current.is_none_or(|current| current != air_id && (needs_empty_cell || !is_replaceable(registry, current)));
    if occupied {
        trace.reject(rejected, RejectReason::Occupied);
        return;
    }

    if is_bed(registry, block_id) && !bed_placeable(level, registry, dimension, position, transform.rotation.y) {
        trace.reject(rejected, RejectReason::Obstructed);
        return;
    }

    if is_door(registry, block_id) {
        if position != action.position && face != BlockFace::Up {
            trace.reject(rejected, RejectReason::Unsupported);
            return;
        }
        if !door_placeable(level, registry, dimension, position) {
            trace.reject(rejected, RejectReason::Obstructed);
            return;
        }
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

    let mut edit = BlockEdit::new(player_entity, BlockActionKind::Place, dimension, position, block_id, action.face)
        .targeting(action.position)
        .clicking(action.click_position)
        .stacking_onto(stack.map(|stack| stack.onto))
        .sequenced(action.sequence)
        .holding(inventory.held_item().clone());
    if consumes {
        *reservation += 1;
        edit = edit.consuming(slot);
    }
    queued.queue(commands, edit, block_id);
}

fn obstructing_entity(registry: &BlockRegistry, block_id: BlockId, air: Option<BlockId>, dimension: DimensionId, position: IVec3, obstacles: &Obstacles) -> Option<Entity> {
    let mut volumes = Vec::new();
    collision_volumes_of(registry, block_id, air, position, &mut |min, max| volumes.push((min, max)));
    if volumes.is_empty() {
        return None;
    }
    obstacles
        .iter()
        .filter(|(_, _, entity_dimension, _, _, gamemode, _, dead)| **entity_dimension == dimension && !dead && gamemode.is_none_or(Gamemode::has_collision))
        .find(|(_, transform, _, movement, physics, _, player, _)| {
            body_bounds(transform, *movement, *physics, *player).is_some_and(|body| volumes.iter().any(|&(min, max)| is_inside(&body, min, max)))
        })
        .map(|(entity, ..)| entity)
}

fn is_inside(body: &Aabb, min: Vec3, max: Vec3) -> bool {
    (body.min + TOUCH_TOLERANCE).cmplt(max).all() && (min + TOUCH_TOLERANCE).cmplt(body.max).all()
}

fn attack_block(
    action: &BlockActionRequest,
    reach: &Reach,
    inventory: &PlayerInventory,
    effects: &Effects,
    breaking: &mut BlockBreaking,
    dimension: DimensionId,
    level: &dyn DimensionAccess,
    registry: &BlockRegistry,
    items: &ItemRegistry,
    events: &mut BreakEvents,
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
                reach.origin.distance(action.position.as_vec3()),
                reach.rules.break_distance(reach.creative),
                block_name(level, registry, dimension, action.position),
            );
        }
    };
    if !in_break_reach(action.position, reach) {
        skipped("out of reach");
        return;
    }

    let Some(block_id) = level.get_block(dimension, action.position.into(), 0) else {
        skipped("unloaded");
        return;
    };

    let Some(speed) = mining_speed(registry, items, block_id, inventory, effects) else {
        skipped("no hardness");
        return;
    };

    if breaking.current.as_ref().is_some_and(|handler| handler.targets(action.position)) {
        return;
    }

    abort_break(action.entity, Some(action.sequence), breaking, dimension, events);

    if speed <= 0. {
        skipped("unbreakable");
        return;
    }

    breaking.current = Some(BlockBreakHandler::new(action.position, action.face, block_id, speed));

    events.started.write(BlockBreakStarted {
        entity: action.entity,
        dimension,
        position: action.position,
        block_id,
        timing: BreakTiming::new(speed, reach.creative),
        sequence: action.sequence,
    });
    events.effects.write(BlockEffectRequest {
        dimension_id: dimension,
        effect: BlockEffect::CrackingStarted,
        position: action.position.as_vec3(),
        data: cracking_rate(speed),
    });
}

fn cracking_rate(speed: f32) -> i32 {
    (65535. * speed) as i32
}

fn mining_speed(registry: &BlockRegistry, items: &ItemRegistry, block_id: BlockId, inventory: &PlayerInventory, effects: &Effects) -> Option<f32> {
    let hardness = registry.get_components(block_id)?.get::<MineableComponent>()?.hardness;
    let identifier = registry.get_permutation(block_id).map(|permutation| permutation.get_identifier()).unwrap_or_default();
    let mining = mining(identifier, held_tool(inventory, items));
    let tool_speed = efficiency_speed(mining.speed, inventory.held_item().enchantment_level(enchantment::EFFICIENCY));
    Some(break_speed(hardness, tool_speed * effects.mining_multiplier(), mining.can_harvest))
}

pub(crate) fn held_tool(inventory: &PlayerInventory, items: &ItemRegistry) -> Option<Tool> {
    items.identifier(inventory.held_item().id).and_then(Tool::from_item)
}

fn stop_break(breaking: &mut BlockBreaking, dimension: DimensionId, event_writer: &mut MessageWriter<BlockEffectRequest>) {
    let Some(handler) = breaking.current.take() else {
        return;
    };

    event_writer.write(BlockEffectRequest {
        dimension_id: dimension,
        effect: BlockEffect::CrackingStopped,
        position: handler.position().as_vec3(),
        data: 0,
    });
}

fn abort_break(entity: Entity, sequence: Option<u64>, breaking: &mut BlockBreaking, dimension: DimensionId, events: &mut BreakEvents) {
    if let Some(position) = breaking.current.as_ref().map(BlockBreakHandler::position) {
        events.aborted.write(BlockBreakAborted {
            entity,
            dimension,
            position,
            sequence,
        });
    }
    stop_break(breaking, dimension, &mut events.effects);
}

fn break_block(
    player_entity: Entity,
    action: &BlockActionRequest,
    reach: &Reach,
    breaking: &mut BlockBreaking,
    dimension: DimensionId,
    level: &dyn DimensionAccess,
    registry: &BlockRegistry,
    events: &mut BreakEvents,
    queued: &mut QueuedBlocks,
    commands: &mut Commands,
    rejected: &mut MessageWriter<BlockEditRejected>,
    held: Option<&str>,
    item: &ItemStack,
    gamemode: Gamemode,
    limits: &BreakLimitsConfig,
) {
    let position = action.position;
    let creative = gamemode == Gamemode::Creative;
    let started = breaking.current.as_ref().filter(|handler| handler.targets(position));
    let completed = creative || started.is_some_and(BlockBreakHandler::is_complete);
    let timing = BreakTiming::finished(started, creative);
    if started.is_some() {
        stop_break(breaking, dimension, &mut events.effects);
    } else {
        abort_break(player_entity, Some(action.sequence), breaking, dimension, events);
    }

    let trace = EditTrace {
        level,
        registry,
        dimension,
        entity: player_entity,
        kind: BlockActionKind::Break,
        action,
        cell: position,
        distance: reach.origin.distance(position.as_vec3()),
        limit: reach.rules.break_distance(reach.creative),
        held,
    };
    if !in_break_reach(position, reach) {
        trace.reject(rejected, RejectReason::OutOfReach);
        return;
    }

    if !completed {
        trace.reject(rejected, RejectReason::TooEarly);
        return;
    }

    let Some(block_id) = queued.block(level, dimension, position) else {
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

    if !breaking.budget.spend(limits) {
        trace.reject(rejected, RejectReason::TooManyBreaks);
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

    let edit = BlockEdit::new(player_entity, BlockActionKind::Break, dimension, position, block_id, action.face)
        .sequenced(action.sequence)
        .timed(timing)
        .holding(item.clone());
    queued.queue(commands, edit, air_id);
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

pub fn consume_placed_items(mut placed: MessageReader<BlockPlaced>, mut players: Query<&mut PlayerInventory>) {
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
    mut broken: MessageReader<BlockBroken>,
    players: Query<(&PlayerInventory, &Gamemode)>,
    registry: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut wear_writer: MessageWriter<ItemWearRequest>,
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

pub fn update_block_breaking(
    mut query: Query<(Entity, &Transform, &mut BlockBreaking, &ChunkView, &PlayerInventory, &Effects)>,
    limits: Res<BreakLimitsConfig>,
    level: Dimensions,
    registry: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut events: BreakEvents,
    mut sound_writer: MessageWriter<LevelSoundRequest>,
) {
    for (entity, transform, mut breaking, view, inventory, effects) in query.iter_mut() {
        breaking.budget.refill(&limits);
        let dimension_id = view.dimension;
        let Some(handler) = breaking.current.as_mut() else {
            continue;
        };

        let block = level.get_block(dimension_id, handler.position().into(), 0);
        if let Some(speed) = block.and_then(|block| mining_speed(&registry, &items, block, inventory, effects))
            && handler.set_speed(speed)
        {
            events.effects.write(BlockEffectRequest {
                dimension_id,
                effect: BlockEffect::CrackingChanged,
                position: handler.position().as_vec3(),
                data: cracking_rate(speed),
            });
        }

        match handler.update(transform.position) {
            BreakTick::Continue { fx: false } | BreakTick::Complete => {}
            BreakTick::Continue { fx: true } => {
                let position = handler.position().as_vec3();

                events.effects.write(BlockEffectRequest {
                    dimension_id,
                    effect: BlockEffect::Cracking { face: handler.face() },
                    position,
                    data: handler.block_id().raw(),
                });

                sound_writer.write(LevelSoundRequest {
                    dimension: dimension_id,
                    name: SOUND_HIT.into(),
                    position,
                    data: handler.block_id().raw(),
                    source: None,
                });
            }
            BreakTick::Stop => abort_break(entity, None, &mut breaking, dimension_id, &mut events),
        }
    }
}

#[derive(Clone, Copy)]
struct Reach {
    rules: BlockReach,
    creative: bool,
    origin: Vec3,
}

pub fn player_feet(transform: &Transform, movement: Option<&AuthoritativeMovement>) -> Vec3 {
    transform.position - Vec3::Y * movement.map_or(PLAYER_EYE_HEIGHT, |movement| movement.state.dimensions.eye_height)
}

fn in_use_reach(position: IVec3, reach: &Reach) -> bool {
    reach.rules.contains(reach.origin, position.as_vec3(), reach.creative)
}

fn in_break_reach(position: IVec3, reach: &Reach) -> bool {
    reach.rules.allows_break(reach.origin, position.as_vec3(), reach.creative)
}

#[derive(bevy_ecs::prelude::EntityEvent, Clone, Debug)]
pub struct BlockActionAttempt {
    #[event_target]
    pub entity: Entity,
    pub action: BlockAction,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub face: i32,
    pub block: Option<BlockId>,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(BlockActionAttempt);

pub fn review_block_actions(world: &mut World, mut cursor: Local<bevy_ecs::message::MessageCursor<BlockActionRequest>>) {
    let pending: Vec<BlockActionRequest> = cursor.read(world.resource::<bevy_ecs::message::Messages<BlockActionRequest>>()).cloned().collect();
    let mut kept = Vec::with_capacity(pending.len());
    let mut vetoed = Vec::new();
    for action in pending {
        let dimension = world.get::<DimensionId>(action.entity).copied().unwrap_or_default();
        let block = levels::dimension(world, dimension).and_then(|level| level.get_block(action.position.into(), 0));
        let mut attempt = BlockActionAttempt {
            entity: action.entity,
            action: action.action,
            dimension,
            position: action.position,
            face: action.face,
            block,
            cancelled: None,
        };
        world.trigger_ref(&mut attempt);
        match attempt.cancelled {
            Some(reason) => vetoed.push((action, reason)),
            None => kept.push(action),
        }
    }
    if vetoed.is_empty() {
        return;
    }
    let mut messages = world.resource_mut::<bevy_ecs::message::Messages<BlockActionRequest>>();
    messages.drain().for_each(drop);
    messages.write_batch(kept);
    *cursor = messages.get_cursor_current();
    for (action, reason) in vetoed {
        let kind = match action.action {
            BlockAction::Place => Some(BlockActionKind::Place),
            BlockAction::FinishBreak | BlockAction::StartBreak => Some(BlockActionKind::Break),
            _ => None,
        };
        if let Some(kind) = kind {
            world.write_message(BlockEditRejected {
                entity: action.entity,
                position: action.position,
                target: action.position,
                kind,
                reason: RejectReason::Vetoed,
                predicted: action.predicted,
            });
        }
        if let Some(reason) = reason {
            world.write_message(crate::chat::PlayerTextRequest { entity: action.entity, text: reason });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::level::block_entity::{BlockEntity, BlockEntityOf};
    use crate::level::dimension_type::DimensionType;
    use crate::level::{DefaultLevel, Dimension, InLevel, Level, levels};
    use crate::movement::ActorSize;
    use crate::worldgen::flat::{FlatGenerator, FlatLayer};
    use bevy_ecs::message::Messages;
    use bevy_ecs::observer::On;

    #[test]
    fn a_vetoed_block_action_leaves_the_queue_and_is_resynced() {
        let mut world = World::new();
        world.init_resource::<Messages<BlockActionRequest>>();
        world.init_resource::<Messages<BlockEditRejected>>();
        world.init_resource::<Messages<crate::chat::PlayerTextRequest>>();
        world.add_observer(|mut attempt: On<BlockActionAttempt>| {
            if attempt.action == BlockAction::Place {
                attempt.cancel_with("no");
            }
        });
        let player = world.spawn(DimensionId(0)).id();
        for (action, x) in [(BlockAction::Place, 1), (BlockAction::StartBreak, 2), (BlockAction::Place, 3)] {
            world.write_message(BlockActionRequest {
                entity: player,
                action,
                position: IVec3::new(x, 0, 0),
                face: 1,
                slot: None,
                predicted: true,
                click_position: Vec3::ZERO,
                target_block: None,
                sequence: 0,
            });
        }
        let review = world.register_system(review_block_actions);
        world.run_system(review).unwrap();
        let kept: Vec<i32> = world
            .resource::<Messages<BlockActionRequest>>()
            .iter_current_update_messages()
            .map(|action| action.position.x)
            .collect();
        assert_eq!(kept, [2]);
        assert_eq!(world.resource::<Messages<BlockEditRejected>>().len(), 2);
        assert_eq!(world.resource::<Messages<crate::chat::PlayerTextRequest>>().len(), 2);

        world.resource_mut::<Messages<BlockActionRequest>>().update();
        world.run_system(review).unwrap();
        assert_eq!(world.resource::<Messages<BlockActionRequest>>().len(), 1);
        assert_eq!(world.resource::<Messages<BlockEditRejected>>().len(), 2);
    }

    pub(crate) fn store_block_entity(dimension: &mut Dimension, position: glam::IVec3, tag: nbtx::Compound) {
        let (x, z) = (position.x >> 4, position.z >> 4);
        let mut chunk = dimension.get_chunk(x, z).expect("the chunk is loaded").clone();
        chunk.set_block_entity(position.x, position.y, position.z, nbtx::Value::Compound(tag));
        dimension.insert_chunk(x, z, chunk);
    }

    pub(crate) fn flat_dimension(blocks: &BlockRegistry) -> Dimension {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let id = |name: &str| blocks.get_block_id(name).expect(name);
        let mut dimension = Dimension::new(
            DimensionType::Overworld,
            FlatGenerator {
                layers: vec![FlatLayer {
                    block_id: id("minecraft:stone").raw(),
                    height: 4,
                }],
                biome: 1,
                air_id: id("minecraft:air").raw(),
                min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
            },
        );
        dimension.request_chunk(0, 0);
        while dimension.tick().is_empty() {
            std::thread::yield_now();
        }
        dimension
    }

    pub(crate) fn spawn_level(world: &mut World, dimension: Dimension) -> Entity {
        let level = {
            let level = world.spawn(Level::in_memory("test", 0)).id();
            world.insert_resource(DefaultLevel(level));
            level
        };
        world.spawn((dimension, InLevel(level)));
        level
    }

    #[test]
    fn block_names_in_diagnostics_fall_back_for_unloaded_cells() {
        let mut registry = BlockRegistry::new();
        registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let dimension = flat_dimension(&registry);
        assert_eq!(block_name(&dimension, &registry, DimensionId(0), IVec3::new(8, 3, 8)), "minecraft:stone");
        assert_eq!(block_name(&dimension, &registry, DimensionId(0), IVec3::new(5000, 4, 5000)), "unloaded");
    }

    struct Setup {
        world: World,
        entity: Entity,
        stone: BlockId,
        air: BlockId,
    }

    fn setup() -> Setup {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);

        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let air = blocks.air();
        let stone = blocks.get_block_id("minecraft:stone").expect("stone");

        let mut dimension = Dimension::new(
            DimensionType::Overworld,
            FlatGenerator {
                layers: vec![FlatLayer { block_id: stone.raw(), height: 4 }],
                biome: 1,
                air_id: air.raw(),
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
        let level = {
            let level = world.spawn(Level::in_memory("block_edit_test", 0)).id();
            world.insert_resource(DefaultLevel(level));
            level
        };
        world.spawn((dimension, InLevel(level)));
        world.insert_resource(Messages::<BlockEffectRequest>::default());
        world.insert_resource(Messages::<LevelSoundRequest>::default());
        world.insert_resource(Messages::<BlockUpdated>::default());
        world.insert_resource(Messages::<BlockBroken>::default());
        world.insert_resource(Messages::<BlockPlaced>::default());
        world.insert_resource(Messages::<BlockEditRejected>::default());
        world.init_resource::<BlockUpdates>();
        let entity = world.spawn_empty().id();
        Setup { world, entity, stone, air }
    }

    fn submit(setup: &mut Setup, kind: BlockActionKind, position: IVec3, block_id: BlockId) {
        let edit = BlockEdit::new(setup.entity, kind, DimensionId(0), position, block_id, 0);
        setup.world.commands().queue(edit_command(edit));
        setup.world.flush();
    }

    fn block_at(setup: &Setup, position: IVec3) -> Option<BlockId> {
        levels::dimension(&setup.world, DimensionId(0)).and_then(|dimension| dimension.get_block(position.into(), 0))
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

    fn block_entity_broken_by(gamemode: Gamemode, no_drops: bool) -> bool {
        let mut setup = setup();
        let stone = setup.stone;
        let position = IVec3::new(8, 2, 8);
        let dimension = setup.world.query::<(Entity, &Dimension)>().single(&setup.world).unwrap().0;
        let block_entity = setup.world.spawn((BlockEntityOf(dimension), BlockEntity { pos: position })).id();
        setup.world.entity_mut(setup.entity).insert(gamemode);
        if no_drops {
            setup.world.entity_mut(setup.entity).insert(NoBlockDrops);
        }
        submit(&mut setup, BlockActionKind::Break, position, stone);
        assert_eq!(block_at(&setup, position), Some(setup.air));
        setup.world.entity(block_entity).contains::<DropsWithheld>()
    }

    #[test]
    fn a_block_entity_broken_by_a_player_who_collects_no_drops_has_its_drops_withheld() {
        assert!(block_entity_broken_by(Gamemode::Creative, false));
        assert!(block_entity_broken_by(Gamemode::Survival, true));
        assert!(!block_entity_broken_by(Gamemode::Survival, false));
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
        let mut edit = BlockEdit::new(Entity::PLACEHOLDER, BlockActionKind::Place, DimensionId(0), IVec3::ZERO, BlockId(1), 0);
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
    fn a_placement_against_a_block_that_never_landed_is_rejected_when_applied() {
        let mut setup = setup();
        let stone = setup.stone;
        let support = IVec3::new(8, 4, 8);
        let above = IVec3::new(8, 5, 8);
        let place_above = |setup: &mut Setup| {
            let edit = BlockEdit::new(setup.entity, BlockActionKind::Place, DimensionId(0), above, stone, 1).targeting(support);
            setup.world.commands().queue(edit_command(edit));
            setup.world.flush();
        };
        place_above(&mut setup);
        assert_eq!(rejections(&mut setup), vec![RejectReason::Unsupported]);
        assert_eq!(block_at(&setup, above), Some(setup.air));

        submit(&mut setup, BlockActionKind::Place, support, stone);
        place_above(&mut setup);
        assert!(rejections(&mut setup).is_empty());
        assert_eq!(block_at(&setup, above), Some(stone));
    }

    #[test]
    fn queued_edits_are_seen_before_they_reach_the_level() {
        let setup = setup();
        let level = levels::dimension(&setup.world, DimensionId(0)).expect("overworld");
        let mut queued = QueuedBlocks::default();
        let position = IVec3::new(8, 4, 8);
        assert_eq!(queued.block(level, DimensionId(0), position), Some(setup.air));
        queued.0.insert((DimensionId(0), position), setup.stone);
        assert_eq!(queued.block(level, DimensionId(0), position), Some(setup.stone));
        assert_eq!(queued.block(level, DimensionId(0), IVec3::new(8, 3, 8)), Some(setup.stone));
    }

    #[test]
    fn a_placement_filter_is_enforced_when_placing() {
        let mut setup = setup();
        let registry = setup.world.resource::<BlockRegistry>();
        let (poppy, dirt) = (registry.get_block_id("minecraft:poppy").expect("poppy"), registry.get_block_id("minecraft:dirt").expect("dirt"));
        submit(&mut setup, BlockActionKind::Place, IVec3::new(8, 4, 8), poppy);
        assert_eq!(rejections(&mut setup), vec![RejectReason::Unsupported]);
        assert_eq!(block_at(&setup, IVec3::new(8, 4, 8)), Some(setup.air));

        submit(&mut setup, BlockActionKind::Place, IVec3::new(9, 4, 8), dirt);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(9, 5, 8), poppy);
        assert!(rejections(&mut setup).is_empty());
        assert_eq!(block_at(&setup, IVec3::new(9, 5, 8)), Some(poppy));
    }

    #[test]
    fn kelp_stacked_cactus_and_snow_on_stone_are_supported() {
        let mut setup = setup();
        let registry = setup.world.resource::<BlockRegistry>();
        let id = |name: &str| registry.get_block_id(name).expect(name);
        let (kelp, cactus, sand, snow, magma) = (id("minecraft:kelp"), id("minecraft:cactus"), id("minecraft:sand"), id("minecraft:snow_layer"), id("minecraft:magma"));
        submit(&mut setup, BlockActionKind::Place, IVec3::new(8, 4, 8), kelp);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(9, 4, 8), sand);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(9, 5, 8), cactus);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(9, 6, 8), cactus);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(10, 4, 8), snow);
        assert!(rejections(&mut setup).is_empty());
        assert_eq!(block_at(&setup, IVec3::new(8, 4, 8)), Some(kelp));
        assert_eq!(block_at(&setup, IVec3::new(9, 6, 8)), Some(cactus));
        assert_eq!(block_at(&setup, IVec3::new(10, 4, 8)), Some(snow));

        submit(&mut setup, BlockActionKind::Place, IVec3::new(11, 4, 8), magma);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(11, 5, 8), kelp);
        assert_eq!(rejections(&mut setup), vec![RejectReason::Unsupported]);
    }

    #[test]
    fn a_plate_is_placed_on_a_top_slab_but_not_on_a_bottom_slab() {
        let mut setup = setup();
        let registry = setup.world.resource::<BlockRegistry>();
        let slab = |half: &str| {
            registry
                .get_block_id_with_states("minecraft:spruce_slab", &[("minecraft:vertical_half", crate::block::state::block_state::BlockState::from(half))])
                .expect("slab")
        };
        let (top, bottom) = (slab("top"), slab("bottom"));
        let plate = registry.get_block_id("minecraft:stone_pressure_plate").expect("plate");
        submit(&mut setup, BlockActionKind::Place, IVec3::new(10, 4, 8), top);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(10, 5, 8), plate);
        assert!(rejections(&mut setup).is_empty());
        assert_eq!(block_at(&setup, IVec3::new(10, 5, 8)), Some(plate));

        submit(&mut setup, BlockActionKind::Place, IVec3::new(11, 4, 8), bottom);
        submit(&mut setup, BlockActionKind::Place, IVec3::new(11, 5, 8), plate);
        assert_eq!(rejections(&mut setup), vec![RejectReason::Unsupported]);
        assert_eq!(block_at(&setup, IVec3::new(11, 5, 8)), Some(setup.air));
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
    fn whoever_stands_on_a_block_is_not_inside_it() {
        let size = ActorSize::default();
        for block in -64..320 {
            let eyes = Vec3::new(0.5, block as f32 + 1.0 + size.eye_height, 0.5);
            let feet = eyes - Vec3::Y * size.eye_height;
            let min = Vec3::new(0.0, block as f32, 0.0);
            let is_in_the_way = |feet: Vec3| is_inside(&Aabb::from_feet(feet, size.half_width, size.height), min, min + 1.0);
            assert!(!is_in_the_way(feet), "feet at {}", feet.y);
            assert!(is_in_the_way(feet - Vec3::Y * 0.1));
        }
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
    fn a_hanging_sign_yields_only_to_a_held_hanging_sign_that_would_place() {
        use bevy_ecs::system::RunSystemOnce;
        let mut setup = setup();
        setup.world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let registry = setup.world.resource::<BlockRegistry>();
        let items = setup.world.resource::<ItemRegistry>();
        let sign = registry.get_block_id("minecraft:oak_hanging_sign").expect("hanging sign");
        let wall_sign = registry.get_block_id("minecraft:wall_sign").expect("wall sign");
        let stack = |name: &str| ItemStack {
            id: items.get(name).expect(name),
            count: 1,
            ..ItemStack::air()
        };
        let hanging = stack("minecraft:oak_hanging_sign");
        assert!(yields_to_placement(registry, items, sign, &hanging, || true));
        assert!(!yields_to_placement(registry, items, sign, &hanging, || false));
        assert!(!yields_to_placement(registry, items, sign, &stack("minecraft:honeycomb"), || true));
        assert!(!yields_to_placement(registry, items, sign, &ItemStack::air(), || true));
        assert!(!yields_to_placement(registry, items, wall_sign, &hanging, || true));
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
