use crate::block::state::block_state::BlockState;
use crate::entity::components::transform::Transform;
use crate::level::{BlockUpdatedMessage, DimensionId, Level, LevelEventMessage, LevelSoundMessage};
use crate::player::Player;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::using::{ActiveUse, ItemInUse};
use crate::player::wear::{ItemWearMessage, WearTarget};
use crate::registry::block_registry::BlockRegistry;
use crate::server::ServerState;
use crate::server_auth::block::{BlockAction, BlockActionMessage};
use crate::server_auth::interaction::InteractionRules;
use crate::server_auth::inventory::PlayerInventory;
use crate::world::block_entity::BlockEntityKey;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Has, IntoScheduleConfigs, Query, Res, ResMut, Resource, With};
use glam::{IVec3, Vec3};
use std::collections::{HashMap, HashSet};

const NO_FACE: u8 = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrushableBlock {
    pub completed: &'static str,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct BrushRules {
    pub items: HashSet<i16>,
    pub blocks: HashMap<&'static str, BrushableBlock>,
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

fn centre(position: IVec3) -> Vec3 {
    position.as_vec3() + Vec3::splat(0.5)
}

fn progress_block(blocks: &BlockRegistry, rules: &BrushRules, block: i32, stage: u32) -> Option<i32> {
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
);

#[allow(clippy::too_many_arguments)]
pub fn brush_blocks(
    mut actions: MessageReader<BlockActionMessage>,
    rules: Res<BrushRules>,
    interaction: Res<InteractionRules>,
    server: Res<ServerState>,
    blocks: Res<BlockRegistry>,
    level: Option<ResMut<Level>>,
    mut brushed: ResMut<BrushedBlocks>,
    mut players: Query<Brushing, With<Player>>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut events: MessageWriter<LevelEventMessage>,
    mut updates: MessageWriter<BlockUpdatedMessage>,
    mut wear: MessageWriter<ItemWearMessage>,
    mut commands: Commands,
) {
    let Some(mut level) = level else { return };
    let now = server.tick();
    for action in actions.read() {
        if action.action != BlockAction::Place {
            continue;
        }
        let Ok((transform, dimension, gamemode, inventory, mut using, sound_cooldown, dead)) = players.get_mut(action.entity) else {
            continue;
        };
        let slot = action.slot.unwrap_or_else(|| inventory.held_slot());
        let holds_brush = inventory.main().get(slot as usize).is_some_and(|stack| !stack.is_empty() && rules.items.contains(&stack.id));
        let creative = *gamemode == Gamemode::Creative;
        if dead || !holds_brush || !gamemode.allows_interaction() || !interaction.block_reach.contains(transform.position, centre(action.position), creative) {
            continue;
        }
        let position = action.position;
        let Some(block) = level.get_block(dimension.0, position.x, position.y, position.z, 0) else {
            continue;
        };
        if block == blocks.air() {
            continue;
        }
        let identifier = blocks.get_permutation(block).map(|permutation| permutation.get_identifier().to_owned());
        let key = BlockEntityKey::new(dimension.0, position);
        if let Some(brushable) = identifier.as_deref().and_then(|identifier| rules.blocks.get(identifier)) {
            let state = brushed.0.entry(key).or_default();
            if state.stroke(now, action.face.clamp(0, 5) as u8, &rules) == Some(true) {
                brushed.0.remove(&key);
                let held = inventory.main().get(slot as usize).map_or(0, |stack| stack.id);
                if held != 0 && rules.durability > 0 && !creative {
                    wear.write(ItemWearMessage {
                        entity: action.entity,
                        target: WearTarget::Main(slot as usize),
                        amount: rules.durability,
                    });
                }
                sounds.write(LevelSoundMessage {
                    dimension_id: dimension.0,
                    name: rules.completed_sound,
                    position: centre(position),
                    data: -1,
                });
                events.write(LevelEventMessage {
                    dimension_id: dimension.0,
                    event_id: rules.completed_event,
                    position: centre(position),
                    data: block,
                });
                if let Some(replacement) = blocks.get_block_id(brushable.completed) {
                    level.set_block(dimension.0, position.x, position.y, position.z, 0, replacement, &mut updates);
                }
            } else if let Some(state) = brushed.0.get_mut(&key) {
                let stage = rules.stage(state.strokes);
                if stage != state.stage {
                    state.stage = stage;
                    if let Some(next) = progress_block(&blocks, &rules, block, stage) {
                        level.set_block(dimension.0, position.x, position.y, position.z, 0, next, &mut updates);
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
            sounds.write(LevelSoundMessage {
                dimension_id: dimension.0,
                name: rules.brushing_sound,
                position: centre(position),
                data: default_state,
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

pub fn decay_brushed_blocks(
    server: Res<ServerState>,
    rules: Res<BrushRules>,
    blocks: Res<BlockRegistry>,
    level: Option<ResMut<Level>>,
    mut brushed: ResMut<BrushedBlocks>,
    mut updates: MessageWriter<BlockUpdatedMessage>,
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
        if let Some(block) = level.get_block(key.dimension, position.x, position.y, position.z, 0)
            && let Some(next) = progress_block(&blocks, &rules, block, stage)
        {
            level.set_block(key.dimension, position.x, position.y, position.z, 0, next, &mut updates);
        }
    }
    for key in finished {
        brushed.0.remove(&key);
    }
}

pub fn forget_replaced_blocks(rules: Res<BrushRules>, blocks: Res<BlockRegistry>, level: Option<Res<Level>>, mut brushed: ResMut<BrushedBlocks>) {
    let Some(level) = level else { return };
    brushed.0.retain(|key, _| {
        level
            .get_block(key.dimension, key.position.x, key.position.y, key.position.z, 0)
            .and_then(|block| blocks.get_permutation(block))
            .is_some_and(|permutation| rules.blocks.contains_key(permutation.get_identifier()))
    });
}

pub struct BrushPlugin;

impl Plugin for BrushPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BrushRules>()
            .init_resource::<BrushedBlocks>()
            .add_message::<BlockActionMessage>()
            .add_message::<LevelSoundMessage>()
            .add_message::<LevelEventMessage>()
            .add_message::<BlockUpdatedMessage>()
            .add_message::<ItemWearMessage>()
            .add_systems(
                crate::schedule::Players,
                (brush_blocks, decay_brushed_blocks, forget_replaced_blocks).chain().in_set(crate::schedule::PlayerStage::Act),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::item_registry::ItemRegistry;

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

    #[test]
    fn ten_strokes_turn_suspicious_sand_into_sand_and_cost_one_durability() {
        use crate::item::item_stack::ItemStack;
        use crate::server::Server;
        use crate::server_auth::block::tests::flat_level;
        use bevy_ecs::message::Messages;
        use bevy_ecs::prelude::{Schedule, World};
        use bevy_ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        let (suspicious, sand) = (blocks.get_block_id("minecraft:suspicious_sand").unwrap(), blocks.get_block_id("minecraft:sand").unwrap());
        let brush = world.resource::<ItemRegistry>().get("minecraft:brush").unwrap();
        let level = flat_level(&blocks);
        let target = IVec3::new(1, 10, 1);
        world.init_resource::<Messages<BlockUpdatedMessage>>();
        world.init_resource::<Messages<BlockActionMessage>>();
        world.init_resource::<Messages<LevelSoundMessage>>();
        world.init_resource::<Messages<LevelEventMessage>>();
        world.init_resource::<Messages<ItemWearMessage>>();
        world.insert_resource(level);
        world
            .run_system_once(move |mut level: ResMut<Level>, mut writer: MessageWriter<BlockUpdatedMessage>| {
                level.set_block(0, target.x, target.y, target.z, 0, suspicious, &mut writer);
            })
            .expect("block placed");
        world.insert_resource(blocks);
        world.insert_resource(crate::vanilla::brush::vanilla_brush_rules());
        world.resource_mut::<BrushRules>().items.insert(brush);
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
                Transform {
                    position: Vec3::new(1.5, 11.6, 0.0),
                    ..Transform::default()
                },
                DimensionId(0),
                Gamemode::Survival,
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(brush_blocks);
        for _ in 0..10 {
            for _ in 0..10 {
                world.run_system_once(Server::start_tick).expect("tick advances");
            }
            world.resource_mut::<Messages<BlockActionMessage>>().write(BlockActionMessage {
                entity: player,
                action: BlockAction::Place,
                position: target,
                face: 1,
                slot: Some(0),
            });
            schedule.run(&mut world);
        }
        let level = world.resource::<Level>();
        assert_eq!(level.get_block(0, target.x, target.y, target.z, 0), Some(sand));
        let worn: Vec<i32> = world.resource_mut::<Messages<ItemWearMessage>>().drain().map(|message| message.amount).collect();
        assert_eq!(worn, vec![1]);
        let sounds: Vec<&str> = world.resource_mut::<Messages<LevelSoundMessage>>().drain().map(|sound| sound.name).collect();
        assert_eq!(sounds.iter().filter(|name| **name == "brush_completed").count(), 1);
        assert!(sounds.iter().filter(|name| **name == "brush").count() >= 9);
        let events: Vec<i32> = world.resource_mut::<Messages<LevelEventMessage>>().drain().map(|event| event.event_id).collect();
        assert_eq!(events, vec![2021]);
        assert!(world.get::<ItemInUse>(player).is_some_and(|using| using.0.is_some()));
    }
}
