pub mod vanilla;

use crate::block::BlockId;
use crate::block::state::block_state::BlockState;
use crate::block_edit::{BlockAction, BlockActionKind, BlockActionRequest, BlockEdit, player_feet, reviewed_edit_command};
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::level::{BlockUpdated, DimensionAccess, DimensionAccessMut, DimensionId, Dimensions, DimensionsMut, LevelEventRequest, LevelSoundRequest};
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::interaction::InteractionRules;
use crate::player::item_use::using::{ActiveUse, ItemInUse};
use crate::player::movement::AuthoritativeMovement;
use crate::player::wear::{ItemWearRequest, WearTarget};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::world::block_entity::BlockEntityKey;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoScheduleConfigs, Query, Res, ResMut, Resource, With};
use glam::{IVec3, Vec3};
use std::collections::HashMap;

const BRUSH: &str = "minecraft:brush";
const SUSPICIOUS_SAND: &str = "minecraft:suspicious_sand";
const SUSPICIOUS_GRAVEL: &str = "minecraft:suspicious_gravel";
const SAND: &str = "minecraft:sand";
const GRAVEL: &str = "minecraft:gravel";
const NO_FACE: u8 = 6;

pub fn is_brush(stack: &ItemStack, items: &ItemRegistry) -> bool {
    !stack.is_empty() && items.identifier(stack.id) == Some(BRUSH)
}

pub fn brushed_into(block: BlockId, blocks: &BlockRegistry) -> Option<&'static str> {
    match blocks.get_permutation(block)?.get_identifier() {
        SUSPICIOUS_SAND => Some(SAND),
        SUSPICIOUS_GRAVEL => Some(GRAVEL),
        _ => None,
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct BrushRules {
    pub strokes_to_finish: u32,
    pub stroke_interval: i64,
    pub decay_after: i64,
    pub decay_strokes: u32,
    pub decay_interval: i64,
    pub decay_poll: i64,
    pub use_ticks: u32,
    pub sound_interval: i64,
    pub brushing_sound: &'static str,
    pub completed_sound: &'static str,
    pub completed_event: i32,
    pub durability: i32,
    pub progress_state: &'static str,
    pub stage_thresholds: Vec<u32>,
    pub carried_states: Vec<&'static str>,
}

impl BrushRules {
    pub fn stage(&self, strokes: u32) -> u32 {
        self.stage_thresholds.iter().filter(|threshold| strokes > **threshold).count() as u32
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrushState {
    pub strokes: u32,
    pub face: u8,
    cooldown_until: Option<i64>,
    decay_until: Option<i64>,
    next_update: i64,
    pub stage: u32,
}

impl Default for BrushState {
    fn default() -> Self {
        Self {
            strokes: 0,
            face: NO_FACE,
            cooldown_until: None,
            decay_until: None,
            next_update: 0,
            stage: 0,
        }
    }
}

impl BrushState {
    pub fn stroke(&mut self, now: i64, face: u8, rules: &BrushRules) -> Option<bool> {
        if self.cooldown_until.is_some_and(|until| now < until) {
            return None;
        }
        if self.face == NO_FACE {
            self.face = face;
        }
        self.cooldown_until = Some(self.cooldown_until.unwrap_or(now) + rules.stroke_interval);
        self.strokes += 1;
        self.decay_until = Some(now + rules.decay_after);
        self.next_update = now + rules.decay_after;
        Some(self.strokes >= rules.strokes_to_finish)
    }

    pub fn update(&mut self, now: i64, rules: &BrushRules) -> bool {
        if now < self.next_update {
            return true;
        }
        if let Some(until) = self.decay_until {
            if now < until {
                self.next_update = now + rules.decay_poll;
                return true;
            }
            self.decay_until = None;
        }
        if self.strokes == 0 {
            return false;
        }
        self.strokes = self.strokes.saturating_sub(rules.decay_strokes);
        self.next_update = now + rules.decay_interval;
        true
    }
}

#[derive(Resource, Default, Debug)]
pub struct BrushedBlocks(pub HashMap<BlockEntityKey, BrushState>);

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct BrushSoundCooldown(pub i64);

#[derive(Message, Clone, Copy, Debug)]
pub struct BrushFinishRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub block: BlockId,
    pub slot: u8,
}

fn centre(position: IVec3) -> Vec3 {
    position.as_vec3() + Vec3::splat(0.5)
}

fn progress_block(blocks: &BlockRegistry, rules: &BrushRules, block: BlockId, stage: u32) -> Option<BlockId> {
    let permutation = blocks.get_permutation(block)?;
    let mut states: Vec<(&str, BlockState)> = vec![(rules.progress_state, BlockState::from(stage as i32))];
    for carried in &rules.carried_states {
        if let Some(value) = permutation.get_state_value(carried) {
            states.push((carried, value.clone()));
        }
    }
    blocks.get_block_id_with_states(permutation.get_identifier(), &states)
}

type Brushing = (
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static PlayerInventory,
    &'static mut ItemInUse,
    Option<&'static mut BrushSoundCooldown>,
    Has<Dead>,
    Option<&'static AuthoritativeMovement>,
);

#[allow(clippy::too_many_arguments)]
pub fn brush_blocks(
    mut actions: MessageReader<BlockActionRequest>,
    rules: Res<BrushRules>,
    items: Res<ItemRegistry>,
    interaction: Res<InteractionRules>,
    server: Res<ServerState>,
    blocks: Res<BlockRegistry>,
    level: Option<DimensionsMut>,
    mut brushed: ResMut<BrushedBlocks>,
    mut players: Query<Brushing, With<Player>>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut updates: MessageWriter<BlockUpdated>,
    mut commands: Commands,
) {
    let Some(mut level) = level else { return };
    let now = server.tick();
    for action in actions.read() {
        if action.action != BlockAction::Place {
            continue;
        }
        let Ok((transform, dimension, gamemode, inventory, mut using, sound_cooldown, dead, movement)) = players.get_mut(action.entity) else {
            continue;
        };
        let slot = action.slot.unwrap_or_else(|| inventory.held_slot());
        let holds_brush = inventory.main().get(slot as usize).is_some_and(|stack| is_brush(stack, &items));
        let creative = *gamemode == Gamemode::Creative;
        if dead || !holds_brush || !gamemode.allows_interaction() || !interaction.block_reach.contains(player_feet(transform, movement), action.position.as_vec3(), creative) {
            continue;
        }
        let position = action.position;
        let Some(block) = level.get_block(*dimension, position.into(), 0) else {
            continue;
        };
        if block == blocks.air() {
            continue;
        }
        let identifier = blocks.get_permutation(block).map(|permutation| permutation.get_identifier().to_owned());
        let key = BlockEntityKey::new(*dimension, position);
        if brushed_into(block, &blocks).is_some() {
            let state = brushed.0.entry(key).or_default();
            if state.stroke(now, action.face.clamp(0, 5) as u8, &rules) == Some(true) {
                let held = inventory.main().get(slot as usize).cloned().unwrap_or_else(ItemStack::air);
                let edit = BlockEdit::new(action.entity, BlockActionKind::Break, *dimension, position, block, action.face)
                    .sequenced(action.sequence)
                    .holding(held);
                let request = BrushFinishRequest {
                    entity: action.entity,
                    dimension: *dimension,
                    position,
                    block,
                    slot,
                };
                commands.queue(reviewed_edit_command(edit, move |world, _| {
                    world.write_message(request);
                }));
            } else if let Some(state) = brushed.0.get_mut(&key) {
                let stage = rules.stage(state.strokes);
                if stage != state.stage {
                    state.stage = stage;
                    if let Some(next) = progress_block(&blocks, &rules, block, stage) {
                        level.set_block(*dimension, position.into(), 0, next, &mut updates);
                    }
                }
            }
        }
        let active = using.0.is_some_and(|active| active.slot == slot);
        if !active {
            let item = inventory.main().get(slot as usize).map_or(0, |stack| stack.id);
            using.0 = Some(ActiveUse {
                item,
                slot,
                remaining: Some(rules.use_ticks),
                since: now,
            });
        }
        let sound_due = sound_cooldown.as_ref().is_none_or(|cooldown| now >= cooldown.0);
        if sound_due {
            let default_state = identifier.as_deref().and_then(|identifier| blocks.get_block_id(identifier)).unwrap_or(block);
            sounds.write(LevelSoundRequest {
                dimension: *dimension,
                name: rules.brushing_sound.into(),
                position: centre(position),
                data: default_state.raw(),
                source: None,
            });
            match sound_cooldown {
                Some(mut cooldown) => cooldown.0 = now + rules.sound_interval,
                None => {
                    commands.entity(action.entity).insert(BrushSoundCooldown(now + rules.sound_interval));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn finish_brushing(
    mut requests: MessageReader<BrushFinishRequest>,
    rules: Res<BrushRules>,
    blocks: Res<BlockRegistry>,
    level: Option<DimensionsMut>,
    mut brushed: ResMut<BrushedBlocks>,
    players: Query<(&Gamemode, &PlayerInventory)>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut events: MessageWriter<LevelEventRequest>,
    mut updates: MessageWriter<BlockUpdated>,
    mut wear: MessageWriter<ItemWearRequest>,
) {
    let Some(mut level) = level else { return };
    for request in requests.read() {
        let (dimension, position, block) = (request.dimension, request.position, request.block);
        let Some(completed) = brushed_into(block, &blocks).filter(|_| level.get_block(dimension, position.into(), 0) == Some(block)) else {
            continue;
        };
        brushed.0.remove(&BlockEntityKey::new(dimension, position));
        if let Ok((gamemode, inventory)) = players.get(request.entity)
            && *gamemode != Gamemode::Creative
            && rules.durability > 0
            && inventory.main().get(request.slot as usize).is_some_and(|stack| !stack.is_empty())
        {
            wear.write(ItemWearRequest {
                entity: request.entity,
                target: WearTarget::Main(request.slot as usize),
                amount: rules.durability,
            });
        }
        sounds.write(LevelSoundRequest {
            dimension,
            name: rules.completed_sound.into(),
            position: centre(position),
            data: -1,
            source: None,
        });
        events.write(LevelEventRequest {
            dimension,
            event_id: rules.completed_event,
            position: centre(position),
            data: block.raw(),
        });
        if let Some(replacement) = blocks.get_block_id(completed) {
            level.set_block(dimension, position.into(), 0, replacement, &mut updates);
        }
    }
}

pub fn decay_brushed_blocks(
    server: Res<ServerState>,
    rules: Res<BrushRules>,
    blocks: Res<BlockRegistry>,
    level: Option<DimensionsMut>,
    mut brushed: ResMut<BrushedBlocks>,
    mut updates: MessageWriter<BlockUpdated>,
) {
    let Some(mut level) = level else { return };
    let now = server.tick();
    let mut finished = Vec::new();
    for (key, state) in &mut brushed.0 {
        if !state.update(now, &rules) {
            finished.push(*key);
            continue;
        }
        let stage = rules.stage(state.strokes);
        if stage == state.stage {
            continue;
        }
        state.stage = stage;
        let position = key.position;
        if let Some(block) = level.get_block(key.dimension, position.into(), 0)
            && let Some(next) = progress_block(&blocks, &rules, block, stage)
        {
            level.set_block(key.dimension, position.into(), 0, next, &mut updates);
        }
    }
    for key in finished {
        brushed.0.remove(&key);
    }
}

pub fn forget_replaced_blocks(blocks: Res<BlockRegistry>, level: Option<Dimensions>, mut brushed: ResMut<BrushedBlocks>) {
    let Some(level) = level else { return };
    brushed
        .0
        .retain(|key, _| level.get_block(key.dimension, key.position.into(), 0).is_some_and(|block| brushed_into(block, &blocks).is_some()));
}

pub struct BrushPlugin;

impl Plugin for BrushPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(vanilla::vanilla_brush_rules())
            .init_resource::<BrushedBlocks>()
            .add_message::<BrushFinishRequest>()
            .add_systems(
                crate::schedule::Players,
                (brush_blocks, finish_brushing, decay_brushed_blocks, forget_replaced_blocks)
                    .chain()
                    .in_set(crate::schedule::PlayerStage::Act),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::levels;

    fn rules() -> BrushRules {
        BrushRules {
            strokes_to_finish: 10,
            stroke_interval: 10,
            decay_after: 40,
            decay_strokes: 2,
            decay_interval: 10,
            decay_poll: 20,
            stage_thresholds: vec![0, 2, 5],
            ..BrushRules::default()
        }
    }

    #[test]
    fn strokes_come_one_per_ten_ticks_and_ten_finish_the_block() {
        let rules = rules();
        let mut state = BrushState::default();
        let mut finished_at = None;
        for tick in 0..200 {
            if state.stroke(tick, 1, &rules) == Some(true) {
                finished_at = Some(tick);
                break;
            }
        }
        assert_eq!(finished_at, Some(90));
        assert_eq!(state.strokes, 10);
        assert_eq!(state.face, 1);
    }

    #[test]
    fn a_stroke_inside_the_cooldown_is_ignored() {
        let rules = rules();
        let mut state = BrushState::default();
        assert_eq!(state.stroke(0, 2, &rules), Some(false));
        assert_eq!(state.stroke(5, 2, &rules), None);
        assert_eq!(state.strokes, 1);
        assert_eq!(state.stroke(10, 2, &rules), Some(false));
    }

    #[test]
    fn strokes_decay_two_at_a_time_ten_ticks_after_forty_idle_ticks() {
        let rules = rules();
        let mut state = BrushState::default();
        for tick in [0, 10, 20, 30, 40] {
            state.stroke(tick, 1, &rules);
        }
        assert_eq!(state.strokes, 5);
        assert!(state.update(79, &rules));
        assert_eq!(state.strokes, 5);
        assert!(state.update(80, &rules));
        assert_eq!(state.strokes, 3);
        assert!(state.update(89, &rules));
        assert_eq!(state.strokes, 3);
        assert!(state.update(90, &rules));
        assert_eq!(state.strokes, 1);
        assert!(state.update(100, &rules));
        assert_eq!(state.strokes, 0);
        assert!(!state.update(110, &rules));
    }

    #[test]
    fn the_progress_stage_follows_the_stroke_count() {
        let rules = rules();
        let stages: Vec<u32> = (0..8).map(|strokes| rules.stage(strokes)).collect();
        assert_eq!(stages, vec![0, 1, 1, 2, 2, 2, 3, 3]);
    }

    struct Brushing {
        world: bevy_ecs::prelude::World,
        player: Entity,
        target: IVec3,
        sand: BlockId,
    }

    fn brushing() -> Brushing {
        use crate::block_edit::BlockEditRejected;
        use crate::tests::flat_dimension;
        use bevy_ecs::message::Messages;
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let (suspicious, sand) = (blocks.get_block_id("minecraft:suspicious_sand").unwrap(), blocks.get_block_id("minecraft:sand").unwrap());
        let brush = world.resource::<ItemRegistry>().get("minecraft:brush").unwrap();
        let level = flat_dimension(&blocks);
        let target = IVec3::new(1, 10, 1);
        world.init_resource::<Messages<BlockUpdated>>();
        world.init_resource::<Messages<BlockActionRequest>>();
        world.init_resource::<Messages<LevelSoundRequest>>();
        world.init_resource::<Messages<LevelEventRequest>>();
        world.init_resource::<Messages<ItemWearRequest>>();
        world.init_resource::<Messages<BrushFinishRequest>>();
        world.init_resource::<Messages<BlockEditRejected>>();
        crate::tests::spawn_level(&mut world, level);
        world
            .run_system_once(move |mut level: DimensionsMut, mut writer: MessageWriter<BlockUpdated>| {
                level.set_block(DimensionId(0), target.into(), 0, suspicious, &mut writer);
            })
            .expect("block placed");
        world.insert_resource(blocks);
        world.insert_resource(crate::player::brush::vanilla::vanilla_brush_rules());
        world.insert_resource(InteractionRules::default());
        world.insert_resource(ServerState::new());
        world.init_resource::<BrushedBlocks>();
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(
            0,
            ItemStack {
                id: brush,
                count: 1,
                ..ItemStack::default()
            },
        );
        let player = world
            .spawn((
                Player,
                inventory,
                ItemInUse::default(),
                Transform {
                    position: Vec3::new(1.5, 11.6, 0.0),
                    ..Transform::default()
                },
                DimensionId(0),
                Gamemode::Survival,
            ))
            .id();
        Brushing { world, player, target, sand }
    }

    impl Brushing {
        fn brush_ten_times(&mut self) {
            use crate::server::Server;
            use bevy_ecs::message::Messages;
            use bevy_ecs::prelude::Schedule;
            use bevy_ecs::system::RunSystemOnce;

            let mut schedule = Schedule::default();
            schedule.add_systems((brush_blocks, finish_brushing).chain());
            for _ in 0..10 {
                for _ in 0..10 {
                    self.world.run_system_once(Server::start_tick).expect("tick advances");
                }
                self.world.resource_mut::<Messages<BlockActionRequest>>().write(BlockActionRequest {
                    entity: self.player,
                    action: BlockAction::Place,
                    position: self.target,
                    face: 1,
                    slot: Some(0),
                    predicted: true,
                    click_position: Vec3::ZERO,
                    target_block: None,
                    sequence: 0,
                });
                schedule.run(&mut self.world);
            }
        }

        fn block(&self) -> Option<BlockId> {
            levels::dimension(&self.world, DimensionId(0)).and_then(|dimension| dimension.get_block(self.target.into(), 0))
        }

        fn drain<M: bevy_ecs::message::Message>(&mut self) -> Vec<M> {
            self.world.resource_mut::<bevy_ecs::message::Messages<M>>().drain().collect()
        }
    }

    #[test]
    fn ten_strokes_turn_suspicious_sand_into_sand_and_cost_one_durability() {
        let mut brushing = brushing();
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = seen.clone();
        brushing.world.add_observer(move |edit: bevy_ecs::observer::On<BlockEdit>| {
            assert_eq!(edit.kind, BlockActionKind::Break);
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        brushing.brush_ten_times();
        assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(brushing.block(), Some(brushing.sand));
        let worn: Vec<i32> = brushing.drain::<ItemWearRequest>().into_iter().map(|message| message.amount).collect();
        assert_eq!(worn, vec![1]);
        let sounds: Vec<String> = brushing.drain::<LevelSoundRequest>().into_iter().map(|sound| sound.name.to_string()).collect();
        assert_eq!(sounds.iter().filter(|name| *name == "brush_completed").count(), 1);
        assert!(sounds.iter().filter(|name| *name == "brush").count() >= 9);
        let events: Vec<i32> = brushing.drain::<LevelEventRequest>().into_iter().map(|event| event.event_id).collect();
        assert_eq!(events, vec![2021]);
        assert!(brushing.world.get::<ItemInUse>(brushing.player).is_some_and(|using| using.0.is_some()));
        assert!(brushing.world.resource::<BrushedBlocks>().0.is_empty());
    }

    #[test]
    fn a_vetoed_finish_keeps_the_suspicious_block_and_the_brush_unworn() {
        use crate::block_edit::{BlockEditRejected, RejectReason};

        let mut brushing = brushing();
        brushing.world.add_observer(|mut edit: bevy_ecs::observer::On<BlockEdit>| edit.cancel());
        brushing.brush_ten_times();
        let block = brushing.block().unwrap();
        assert_ne!(block, brushing.sand);
        assert_eq!(brushed_into(block, brushing.world.resource::<BlockRegistry>()), Some(SAND));
        assert!(brushing.drain::<ItemWearRequest>().is_empty());
        assert!(brushing.drain::<LevelSoundRequest>().iter().all(|sound| sound.name.as_ref() != "brush_completed"));
        assert!(brushing.drain::<LevelEventRequest>().is_empty());
        let rejections: Vec<_> = brushing
            .drain::<BlockEditRejected>()
            .into_iter()
            .map(|rejection| (rejection.position, rejection.kind, rejection.reason))
            .collect();
        assert_eq!(rejections, vec![(brushing.target, BlockActionKind::Break, RejectReason::Vetoed)]);
    }
}
