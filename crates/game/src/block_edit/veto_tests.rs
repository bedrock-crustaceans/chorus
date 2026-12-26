use super::block_use::{BlockInteractAttempt, BlockUsed};
use super::net::resync_rejected_edits;
use super::*;
use crate::block::state::block_state::BlockState;
use crate::chat::PlayerTextRequest;
use crate::core::config::NetworkLimitsConfig;
use crate::network::session::login::LoginConfig;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::network::transport::SessionId;
use crate::protocol::BedrockProtocol;
use bedrock::network::login::{LoginOptions, NetworkSettings};
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::system::RunSystemOnce;
use std::sync::Arc;

const TARGET: IVec3 = IVec3::new(8, 3, 8);
const ABOVE: IVec3 = IVec3::new(8, 4, 8);
const UP: i32 = 1;

struct Harness {
    world: World,
    player: Entity,
}

#[derive(Resource, Default)]
struct Clicks(Vec<Vec3>);

#[derive(Resource, Default)]
struct Seen(Vec<(BlockActionKind, BlockId, i16, i32)>);

fn harness(gamemode: Gamemode) -> Harness {
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let dimension = tests::flat_dimension(&blocks);
    let mut world = World::new();
    world.run_system_once(ItemRegistry::init).expect("item registry loads");
    world.insert_resource(blocks);
    tests::spawn_level(&mut world, dimension);
    world.insert_resource(InteractionRules::default());
    world.init_resource::<BreakLimitsConfig>();
    world.init_resource::<BlockUpdates>();
    world.init_resource::<Seen>();
    world.init_resource::<Clicks>();
    world.init_resource::<Messages<BlockActionRequest>>();
    world.init_resource::<Messages<BlockEffectRequest>>();
    world.init_resource::<Messages<LevelSoundRequest>>();
    world.init_resource::<Messages<BlockUpdated>>();
    world.init_resource::<Messages<BlockBroken>>();
    world.init_resource::<Messages<BlockBreakStarted>>();
    world.init_resource::<Messages<BlockBreakAborted>>();
    world.init_resource::<Messages<BlockPlaced>>();
    world.init_resource::<Messages<BlockEditRejected>>();
    world.init_resource::<Messages<BlockWindowRequest>>();
    world.init_resource::<Messages<BlockUsed>>();
    world.init_resource::<Messages<PlayerTextRequest>>();
    world.init_resource::<Messages<SessionStateChanged>>();
    let session = Session::new(
        Entity::PLACEHOLDER,
        SessionId {
            transport: "test",
            key: Arc::from("player"),
            encryption: false,
        },
        LoginConfig {
            options: LoginOptions::default(),
            settings: NetworkSettings::default(),
            encryption: false,
        },
        &NetworkLimitsConfig::default(),
    );
    let player = world
        .spawn((
            session,
            Transform::at(Vec3::new(8.5, 5.6, 6.5)),
            BlockBreaking::default(),
            PlayerInventory::default(),
            ChunkView::default(),
            gamemode,
            PlayerFlags::default(),
            Effects::default(),
            DimensionId(0),
        ))
        .id();
    world
        .run_system_once(|mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
            for mut session in &mut sessions {
                session.set_state(SessionState::Play, &mut writer);
            }
        })
        .expect("sessions enter play");
    world.get_mut::<Session>(player).unwrap().take_outgoing();
    world.add_observer(|edit: On<BlockEdit>, mut seen: ResMut<Seen>| {
        seen.0.push((edit.kind, edit.block_id, edit.item.id, edit.face));
    });
    Harness { world, player }
}

impl Harness {
    fn block(&self, name: &str) -> BlockId {
        self.world.resource::<BlockRegistry>().get_block_id(name).expect(name)
    }

    fn hold(&mut self, name: &str, count: u16) -> ItemStack {
        let id = self.world.resource::<ItemRegistry>().get(name).expect(name);
        let stack = ItemStack { id, count, ..ItemStack::default() };
        let mut inventory = self.world.get_mut::<PlayerInventory>(self.player).unwrap();
        inventory.main_mut().set(0, stack.clone());
        inventory.set_held_slot(0);
        stack
    }

    fn set(&mut self, position: IVec3, name: &str) {
        let block = self.block(name);
        crate::level::levels::dimension_mut(&mut self.world, DimensionId(0)).unwrap().set_block(position.into(), 0, block);
    }

    fn act(&mut self, action: BlockAction, position: IVec3) {
        let request = self.request(action, position);
        self.send(request);
    }

    fn request(&self, action: BlockAction, position: IVec3) -> BlockActionRequest {
        BlockActionRequest {
            entity: self.player,
            action,
            position,
            face: UP,
            slot: Some(0),
            predicted: true,
            click_position: Vec3::ZERO,
            target_block: None,
            sequence: 0,
        }
    }

    fn stand_at(&mut self, feet: Vec3) {
        self.world.get_mut::<Transform>(self.player).unwrap().position = feet + Vec3::Y * PLAYER_EYE_HEIGHT;
    }

    fn send(&mut self, request: BlockActionRequest) {
        self.world.write_message(request);
        self.world.run_system_once(handle_block_actions).expect("block actions run");
        self.world.flush();
        self.world.run_system_once(consume_placed_items).expect("consumption runs");
        self.world.run_system_once(resync_rejected_edits).expect("resync runs");
        self.world.resource_mut::<Messages<BlockActionRequest>>().clear();
    }

    fn at(&self, position: IVec3) -> BlockId {
        crate::level::levels::dimension(&self.world, DimensionId(0))
            .and_then(|dimension| dimension.get_block(position.into(), 0))
            .expect("loaded")
    }

    fn rejections(&mut self) -> Vec<(IVec3, BlockActionKind, RejectReason)> {
        self.world
            .resource_mut::<Messages<BlockEditRejected>>()
            .drain()
            .map(|rejection| (rejection.position, rejection.kind, rejection.reason))
            .collect()
    }

    fn resent_blocks(&self) -> Vec<(IVec3, u32)> {
        self.world
            .get::<Session>(self.player)
            .unwrap()
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::UpdateBlockPacket(update) if update.layer == 0 => {
                    Some((IVec3::new(update.block_position.x, update.block_position.y, update.block_position.z), update.block_runtime_id))
                }
                _ => None,
            })
            .collect()
    }

    fn resent_slots(&self) -> usize {
        let session = self.world.get::<Session>(self.player).unwrap();
        session.queued().iter().filter(|packet| matches!(packet, BedrockProtocol::InventorySlotPacket(_))).count()
    }

    fn held_count(&self) -> u16 {
        self.world.get::<PlayerInventory>(self.player).unwrap().held_item().count
    }
}

fn cancel_edits(mut edit: On<BlockEdit>) {
    edit.cancel();
}

#[test]
fn a_vetoed_placement_keeps_the_level_and_the_item_and_resyncs_the_client() {
    let mut harness = harness(Gamemode::Survival);
    let stack = harness.hold("minecraft:stone", 2);
    harness.world.add_observer(cancel_edits);
    harness.act(BlockAction::Place, TARGET);

    let (stone, air) = (harness.block("minecraft:stone"), harness.world.resource::<BlockRegistry>().air());
    assert_eq!(harness.world.resource::<Seen>().0, vec![(BlockActionKind::Place, stone, stack.id, UP)]);
    assert_eq!(harness.at(ABOVE), air);
    assert_eq!(harness.held_count(), 2);
    assert!(harness.world.resource::<Messages<BlockPlaced>>().is_empty());
    assert_eq!(harness.rejections(), vec![(ABOVE, BlockActionKind::Place, RejectReason::Vetoed)]);
    assert_eq!(harness.resent_slots(), 1);
    assert!(harness.resent_blocks().contains(&(ABOVE, air.raw() as u32)));
}

#[test]
fn an_unvetoed_placement_consumes_the_item() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:stone", 2);
    harness.act(BlockAction::Place, TARGET);
    assert_eq!(harness.at(ABOVE), harness.block("minecraft:stone"));
    assert_eq!(harness.held_count(), 1);
    assert!(harness.rejections().is_empty());
}

#[test]
fn a_vetoed_break_keeps_the_block_and_resends_it() {
    let mut harness = harness(Gamemode::Creative);
    let stack = harness.hold("minecraft:diamond_pickaxe", 1);
    harness.world.add_observer(cancel_edits);
    harness.act(BlockAction::FinishBreak, TARGET);

    let stone = harness.block("minecraft:stone");
    assert_eq!(harness.world.resource::<Seen>().0, vec![(BlockActionKind::Break, stone, stack.id, UP)]);
    assert_eq!(harness.at(TARGET), stone);
    assert!(harness.world.resource::<Messages<BlockBroken>>().is_empty());
    assert_eq!(harness.rejections(), vec![(TARGET, BlockActionKind::Break, RejectReason::Vetoed)]);
    assert_eq!(harness.resent_slots(), 1);
    assert!(harness.resent_blocks().contains(&(TARGET, stone.raw() as u32)));
}

#[test]
fn a_vetoed_break_resends_the_block_entity_of_the_block() {
    let mut harness = harness(Gamemode::Creative);
    harness.hold("minecraft:diamond_pickaxe", 1);
    let mut tag = indexmap::IndexMap::new();
    tag.insert("id".into(), nbtx::Value::String("Bed".into()));
    tag.insert("color".into(), nbtx::Value::Byte(11));
    for (key, value) in [("x", TARGET.x), ("y", TARGET.y), ("z", TARGET.z)] {
        tag.insert(key.into(), nbtx::Value::Int(value));
    }
    harness.world.init_resource::<crate::level::block_entity::BlockEntityCodecs>();
    harness.set(TARGET, "minecraft:bed");
    crate::level::block_entity::track_block_entity_chunks(&mut harness.world);
    crate::level::block_entity::reconcile_block_entities(&mut harness.world);
    let bed = crate::level::block_entity::block_entity_at(&harness.world, DimensionId(0), TARGET).expect("the bed has a block entity");
    crate::level::block_entity::restore_block_entity(&mut harness.world, bed, &tag);
    harness.world.add_observer(cancel_edits);
    harness.act(BlockAction::FinishBreak, TARGET);

    let resent: Vec<_> = harness
        .world
        .get::<Session>(harness.player)
        .unwrap()
        .queued()
        .iter()
        .filter_map(|packet| match packet {
            BedrockProtocol::BlockActorDataPacket(data) => Some((
                IVec3::new(data.block_position.x, data.block_position.y, data.block_position.z),
                data.actor_data_tags.get("color").cloned(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(resent, vec![(TARGET, Some(nbtx::Value::Byte(11)))]);
}

#[test]
fn a_vetoed_interaction_never_reaches_the_block_and_tells_the_player() {
    let mut harness = harness(Gamemode::Survival);
    harness.set(ABOVE, "minecraft:lever");
    let stack = harness.hold("minecraft:stone", 3);
    harness.world.add_observer(|mut attempt: On<BlockInteractAttempt>, mut seen: ResMut<Seen>| {
        seen.0.push((BlockActionKind::Place, attempt.block, attempt.item.id, attempt.face));
        attempt.cancel_with("no");
    });
    harness.act(BlockAction::Place, ABOVE);

    let lever = harness.block("minecraft:lever");
    assert_eq!(harness.world.resource::<Seen>().0, vec![(BlockActionKind::Place, lever, stack.id, UP)]);
    assert!(harness.world.resource::<Messages<BlockUsed>>().is_empty());
    assert_eq!(harness.at(ABOVE), lever);
    assert_eq!(harness.held_count(), 3);
    assert_eq!(harness.rejections(), vec![(ABOVE, BlockActionKind::Place, RejectReason::Vetoed)]);
    assert_eq!(harness.world.resource::<Messages<PlayerTextRequest>>().len(), 1);
    assert_eq!(harness.resent_slots(), 1);
    assert!(harness.resent_blocks().contains(&(ABOVE, lever.raw() as u32)));
}

#[test]
fn an_unvetoed_interaction_is_routed_to_the_block() {
    let mut harness = harness(Gamemode::Survival);
    harness.set(ABOVE, "minecraft:lever");
    harness.set(ABOVE + IVec3::X, "minecraft:crafting_table");
    harness.set(ABOVE - IVec3::X, "minecraft:chest");
    harness.hold("minecraft:stone", 3);
    harness.act(BlockAction::Place, ABOVE);
    harness.act(BlockAction::Place, ABOVE + IVec3::X);
    harness.act(BlockAction::Place, ABOVE - IVec3::X);
    assert_eq!(harness.world.resource::<Messages<BlockUsed>>().len(), 1);
    assert_eq!(harness.world.resource::<Messages<BlockWindowRequest>>().len(), 2);
    assert!(harness.world.resource::<Seen>().0.is_empty());
    assert!(harness.rejections().is_empty());
}

#[test]
fn a_window_block_that_also_responds_to_use_is_routed_to_use_not_to_the_window() {
    let mut harness = harness(Gamemode::Survival);
    harness.set(ABOVE, "minecraft:lectern");
    harness.hold("minecraft:stone", 3);
    harness.act(BlockAction::Place, ABOVE);
    assert_eq!(harness.world.resource::<Messages<BlockUsed>>().len(), 1);
    assert!(harness.world.resource::<Messages<BlockWindowRequest>>().is_empty());
}

#[test]
fn a_vetoed_window_open_is_dropped() {
    let mut harness = harness(Gamemode::Survival);
    harness.set(ABOVE, "minecraft:chest");
    harness.world.add_observer(|mut attempt: On<BlockInteractAttempt>| attempt.cancel());
    harness.act(BlockAction::Place, ABOVE);
    assert!(harness.world.resource::<Messages<BlockWindowRequest>>().is_empty());
    assert!(harness.world.resource::<Messages<BlockUsed>>().is_empty());
    assert_eq!(harness.rejections(), vec![(ABOVE, BlockActionKind::Place, RejectReason::Vetoed)]);
    assert!(harness.world.resource::<Messages<PlayerTextRequest>>().is_empty());
}

#[test]
fn a_placed_fence_takes_its_connection_from_the_fence_beside_it() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:oak_fence", 2);
    harness.set(ABOVE + IVec3::X, "minecraft:oak_fence");
    harness.act(BlockAction::Place, TARGET);

    let registry = harness.world.resource::<BlockRegistry>();
    let placed = registry.get_permutation(harness.at(ABOVE)).unwrap();
    assert_eq!(placed.get_state_value("minecraft:connection_east"), Some(&BlockState::Bool(true)));
    assert_eq!(placed.get_state_value("minecraft:connection_west"), Some(&BlockState::Bool(false)));
}

fn corner_offset(corner: IVec3, distance: f32) -> Vec3 {
    corner.as_vec3() + Vec3::new(distance, 0.0, 0.0)
}

#[test]
fn survival_breaking_is_measured_to_the_block_corner_inside_the_pick_range() {
    let mut harness = harness(Gamemode::Survival);
    harness.stand_at(corner_offset(TARGET, 10.0));
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.rejections(), vec![(TARGET, BlockActionKind::Break, RejectReason::TooEarly)]);
    harness.stand_at(corner_offset(TARGET, 10.2));
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.rejections(), vec![(TARGET, BlockActionKind::Break, RejectReason::OutOfReach)]);
}

#[test]
fn creative_breaking_is_measured_to_the_block_corner_inside_the_pick_range() {
    let mut harness = harness(Gamemode::Creative);
    harness.hold("minecraft:diamond_pickaxe", 1);
    harness.stand_at(corner_offset(TARGET, 18.1));
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.rejections(), vec![(TARGET, BlockActionKind::Break, RejectReason::OutOfReach)]);
    harness.stand_at(corner_offset(TARGET, 17.9));
    harness.act(BlockAction::FinishBreak, TARGET);
    assert!(harness.rejections().is_empty());
    assert_eq!(harness.at(TARGET), harness.world.resource::<BlockRegistry>().air());
}

#[test]
fn item_use_reaches_half_a_block_past_the_pick_range() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:stone", 4);
    harness.stand_at(corner_offset(TARGET, 7.1));
    harness.act(BlockAction::Place, TARGET);
    assert!(harness.rejections().is_empty());
    assert_eq!(harness.at(ABOVE), harness.block("minecraft:stone"));
    harness.stand_at(corner_offset(TARGET, 7.3));
    harness.act(BlockAction::Place, ABOVE + IVec3::Y);
    assert_eq!(harness.rejections(), vec![(ABOVE + IVec3::Y, BlockActionKind::Place, RejectReason::OutOfReach)]);
}

#[test]
fn the_placement_cell_is_not_checked_for_reach() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:stone", 4);
    harness.stand_at(TARGET.as_vec3() - Vec3::new(0.0, 7.1, 0.0));
    harness.act(BlockAction::Place, TARGET);
    assert!(harness.rejections().is_empty());
    assert_eq!(harness.at(ABOVE), harness.block("minecraft:stone"));
}

#[test]
fn a_target_block_the_server_does_not_hold_is_resent_instead_of_placed() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:stone", 4);
    let air = harness.world.resource::<BlockRegistry>().air();
    let stone = harness.block("minecraft:stone");
    let mut request = harness.request(BlockAction::Place, TARGET);
    request.target_block = Some(harness.block("minecraft:dirt"));
    harness.send(request);
    assert_eq!(harness.rejections(), vec![(TARGET, BlockActionKind::Place, RejectReason::TargetMismatch)]);
    assert_eq!(harness.at(ABOVE), air);
    assert_eq!(harness.held_count(), 4);
    assert!(harness.resent_blocks().contains(&(TARGET, stone.raw() as u32)));
    assert!(harness.resent_blocks().contains(&(ABOVE, air.raw() as u32)));
}

#[test]
fn a_matching_target_block_places_normally() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:stone", 4);
    let mut request = harness.request(BlockAction::Place, TARGET);
    request.target_block = Some(harness.block("minecraft:stone"));
    harness.send(request);
    assert!(harness.rejections().is_empty());
    assert_eq!(harness.at(ABOVE), harness.block("minecraft:stone"));
}

#[test]
fn the_click_position_reaches_the_block_use_and_the_placement_handlers() {
    let click = Vec3::new(0.25, 0.5, 0.75);
    let mut harness = harness(Gamemode::Survival);
    harness.set(ABOVE, "minecraft:lever");
    harness.hold("minecraft:stone", 4);
    harness
        .world
        .add_observer(|attempt: On<BlockInteractAttempt>, mut clicks: ResMut<Clicks>| clicks.0.push(attempt.click_position));
    harness.world.add_observer(|edit: On<BlockEdit>, mut clicks: ResMut<Clicks>| clicks.0.push(edit.click_position));

    let mut request = harness.request(BlockAction::Place, ABOVE);
    request.click_position = click;
    harness.send(request);
    let used: Vec<Vec3> = harness.world.resource::<Messages<BlockUsed>>().iter_current_update_messages().map(|used| used.click_position).collect();
    assert_eq!(used, vec![click]);

    let mut request = harness.request(BlockAction::Place, TARGET + IVec3::NEG_X);
    request.click_position = click;
    harness.send(request);
    assert_eq!(harness.world.resource::<Clicks>().0, vec![click, click]);
}

#[test]
fn a_target_claim_matching_the_empty_extra_layer_is_accepted() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:stone", 4);
    let air = harness.world.resource::<BlockRegistry>().air();
    let mut request = harness.request(BlockAction::Place, TARGET);
    request.target_block = Some(air);
    harness.send(request);
    assert!(harness.rejections().is_empty());
    assert_eq!(harness.at(ABOVE), harness.block("minecraft:stone"));
}

#[test]
fn cocoa_beans_do_not_plant_into_a_replaceable_cell() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:cocoa_beans", 2);
    harness.set(TARGET, "minecraft:jungle_log");
    harness.set(TARGET + IVec3::NEG_Z, "minecraft:short_grass");
    let mut request = harness.request(BlockAction::Place, TARGET);
    request.face = 2;
    harness.send(request);

    assert_eq!(harness.at(TARGET + IVec3::NEG_Z), harness.block("minecraft:short_grass"));
    assert_eq!(harness.rejections(), vec![(TARGET + IVec3::NEG_Z, BlockActionKind::Place, RejectReason::Occupied)]);
    assert_eq!(harness.held_count(), 2);
}

#[test]
fn a_session_closed_earlier_in_the_tick_cannot_edit_blocks() {
    let mut harness = harness(Gamemode::Creative);
    let before = harness.at(TARGET);
    harness.world.get_mut::<Session>(harness.player).unwrap().close(None);
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.at(TARGET), before);
    assert!(harness.world.resource::<Seen>().0.is_empty());
}

fn drained<M: bevy_ecs::message::Message>(harness: &mut Harness) -> Vec<M> {
    harness.world.resource_mut::<Messages<M>>().drain().collect()
}

#[test]
fn a_break_reports_its_start_its_end_and_the_time_it_should_take() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:diamond_pickaxe", 1);
    let request = |harness: &Harness, action, position, sequence| BlockActionRequest {
        sequence,
        ..harness.request(action, position)
    };
    let start = request(&harness, BlockAction::StartBreak, TARGET, 5);
    harness.send(start);
    let stone = harness.block("minecraft:stone");
    let timing = BreakTiming { expected_ticks: 6, creative: false };
    let started = |position, sequence| BlockBreakStarted {
        entity: harness.player,
        dimension: DimensionId(0),
        position,
        block_id: stone,
        timing,
        sequence,
    };
    let (first, next) = (started(TARGET, 5), started(TARGET + IVec3::X, 21));
    assert_eq!(drained::<BlockBreakStarted>(&mut harness), [first]);

    for _ in 0..timing.expected_ticks {
        harness.world.run_system_once(update_block_breaking).unwrap();
    }
    for (action, position, sequence) in [
        (BlockAction::ContinueBreak, TARGET, 20),
        (BlockAction::FinishBreak, TARGET, 21),
        (BlockAction::ContinueBreak, TARGET + IVec3::X, 21),
        (BlockAction::AbortBreak, TARGET + IVec3::X, 22),
        (BlockAction::AbortBreak, TARGET + IVec3::X, 23),
    ] {
        let request = request(&harness, action, position, sequence);
        harness.send(request);
    }
    let broken = drained::<BlockBroken>(&mut harness);
    assert_eq!(broken.len(), 1);
    assert_eq!((broken[0].position, broken[0].sequence, broken[0].timing), (TARGET, Some(21), Some(timing)));
    assert_eq!(drained::<BlockBreakStarted>(&mut harness), [next]);
    let aborted = BlockBreakAborted {
        entity: harness.player,
        dimension: DimensionId(0),
        position: TARGET + IVec3::X,
        sequence: Some(22),
    };
    assert_eq!(drained::<BlockBreakAborted>(&mut harness), [aborted]);
}

#[test]
fn a_tool_swapped_in_during_a_break_changes_the_speed_from_then_on() {
    let mut harness = harness(Gamemode::Survival);
    harness.hold("minecraft:diamond_pickaxe", 1);
    harness.act(BlockAction::StartBreak, TARGET);
    harness.world.run_system_once(update_block_breaking).unwrap();

    harness.hold("minecraft:dirt", 1);
    for _ in 0..20 {
        harness.world.run_system_once(update_block_breaking).unwrap();
    }
    harness.act(BlockAction::FinishBreak, TARGET);
    assert!(drained::<BlockBroken>(&mut harness).is_empty());

    harness.act(BlockAction::StartBreak, TARGET);
    for _ in 0..30 {
        harness.world.run_system_once(update_block_breaking).unwrap();
    }
    harness.hold("minecraft:diamond_pickaxe", 1);
    for _ in 0..5 {
        harness.world.run_system_once(update_block_breaking).unwrap();
    }
    harness.act(BlockAction::FinishBreak, TARGET);
    let broken = drained::<BlockBroken>(&mut harness);
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].timing, Some(BreakTiming { expected_ticks: 35, creative: false }));
    let changes = drained::<BlockEffectRequest>(&mut harness);
    assert_eq!(changes.iter().filter(|request| matches!(request.effect, BlockEffect::CrackingChanged)).count(), 2);
}

#[test]
fn a_break_the_player_walked_away_from_is_aborted_without_a_packet() {
    let mut harness = harness(Gamemode::Survival);
    harness.act(BlockAction::StartBreak, TARGET);
    harness.stand_at(Vec3::new(8.5, 4.0, 60.0));
    harness.world.run_system_once(update_block_breaking).unwrap();
    let aborted = drained::<BlockBreakAborted>(&mut harness);
    assert_eq!(aborted.iter().map(|aborted| (aborted.position, aborted.sequence)).collect::<Vec<_>>(), [(TARGET, None)]);
}

#[test]
fn a_creative_break_takes_no_time() {
    let mut harness = harness(Gamemode::Creative);
    harness.act(BlockAction::FinishBreak, TARGET);
    let broken = drained::<BlockBroken>(&mut harness);
    let timing = BreakTiming { expected_ticks: 0, creative: true };
    assert_eq!(broken[0].timing, Some(timing));
}

fn send_all(harness: &mut Harness, requests: Vec<BlockActionRequest>) {
    harness.world.resource_mut::<Messages<BlockActionRequest>>().write_batch(requests);
    harness.world.run_system_once(handle_block_actions).unwrap();
    harness.world.resource_mut::<Messages<BlockActionRequest>>().clear();
    harness.world.run_system_once(update_block_breaking).unwrap();
}

fn cells() -> impl Iterator<Item = IVec3> {
    (0..4).flat_map(|y| (6..11).flat_map(move |x| (5..10).map(move |z| IVec3::new(x, y, z))))
}

fn instant_breaks(harness: &mut Harness, cells: &[IVec3]) -> Vec<BlockActionRequest> {
    cells.iter().for_each(|cell| harness.set(*cell, "minecraft:slime"));
    let pair = |cell: &IVec3| [BlockAction::StartBreak, BlockAction::FinishBreak].map(|action| harness.request(action, *cell));
    cells.iter().flat_map(pair).collect()
}

#[test]
fn a_nuker_burst_is_cut_off_and_the_blocks_come_back() {
    for gamemode in [Gamemode::Creative, Gamemode::Survival] {
        let mut harness = harness(gamemode);
        let cells: Vec<IVec3> = cells().collect();
        let burst = harness.world.resource::<BreakLimitsConfig>().burst as usize;
        let requests = instant_breaks(&mut harness, &cells);
        send_all(&mut harness, requests);

        assert_eq!(drained::<BlockBroken>(&mut harness).len(), burst);
        harness.world.run_system_once(resync_rejected_edits).unwrap();
        let resent = harness.resent_blocks();
        let slime = harness.block("minecraft:slime");
        assert!(cells[burst..].iter().all(|cell| harness.at(*cell) == slime && resent.contains(&(*cell, slime.raw() as u32))));
        let rejections = harness.rejections();
        assert_eq!(rejections.len(), cells.len() - burst);
        assert!(rejections.iter().all(|(_, kind, reason)| (*kind, *reason) == (BlockActionKind::Break, RejectReason::TooManyBreaks)));

        let by_server = BlockEdit::new(harness.player, BlockActionKind::Break, DimensionId(0), cells[burst], slime, UP);
        edit_command(by_server).apply(&mut harness.world);
        assert_eq!(drained::<BlockBroken>(&mut harness).len(), 1);
    }
}

#[test]
fn a_player_without_a_session_can_break_blocks() {
    let mut harness = harness(Gamemode::Creative);
    harness.world.entity_mut(harness.player).remove::<Session>();
    let cells: Vec<IVec3> = cells().collect();
    let requests = instant_breaks(&mut harness, &cells[..1]);
    send_all(&mut harness, requests);
    assert_eq!(drained::<BlockBroken>(&mut harness).len(), 1);
}

#[test]
fn instant_breaking_every_tick_and_a_stall_of_two_seconds_stay_within_the_budget() {
    const STALL_TICKS: usize = 40;
    for gamemode in [Gamemode::Creative, Gamemode::Survival] {
        let mut harness = harness(gamemode);
        let cells: Vec<IVec3> = cells().collect();
        for tick in 0..200 {
            let requests = instant_breaks(&mut harness, &cells[tick % cells.len()..][..1]);
            send_all(&mut harness, requests);
        }
        assert_eq!(drained::<BlockBroken>(&mut harness).len(), 200);
        for _ in 0..STALL_TICKS {
            send_all(&mut harness, Vec::new());
        }
        for _ in 0..2 {
            let requests = instant_breaks(&mut harness, &cells[..STALL_TICKS]);
            send_all(&mut harness, requests);
            assert_eq!(drained::<BlockBroken>(&mut harness).len(), STALL_TICKS);
            for _ in 0..STALL_TICKS {
                send_all(&mut harness, Vec::new());
            }
        }
        assert!(harness.rejections().is_empty());
    }
}
