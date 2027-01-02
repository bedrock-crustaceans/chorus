use crate::RedstoneConfig;
use crate::actor::physics::{BlocksBuilding, Physics};
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::*;
use crate::core::config::NetworkLimitsConfig;
use crate::core::math::enums::block_face::BlockFace;
use crate::engine::RedstoneState;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::{BlockUpdated, LevelSoundRequest};
use crate::level::{DefaultLevel, InLevel, levels};
use crate::network::session::Session;
use crate::network::session::login::LoginConfig;
use crate::network::session::state::SessionState;
use crate::network::transport::SessionId;
use crate::player::chunk_view::ChunkView;
use crate::player::effect::Effects;
use crate::player::gamemode::Gamemode;
use crate::player::interaction::InteractionRules;
use crate::player::{Player, PlayerFlags};
use crate::plugin::run_redstone;
use crate::protocol::{BedrockProtocol, PacketReceived};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::table::RedstoneBlocks;
use crate::tests::flat_dimension;
use crate::world::behavior::BlockUpdates;
use bedrock::network::login::{LoginOptions, NetworkSettings};
use bedrock::protocol::v662::packets::BlockPickRequestPacket;
use bedrock::protocol::v662::packets::ItemStackRequestPacket;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v898::packets::InteractPacket;
use bedrock::protocol::v975::packets::MobEquipmentPacket;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{Entity, Query, World};
use bevy_ecs::system::RunSystemOnce;
use chorus_game::inventory::PlayerInventory;
use chorus_game::inventory::block_window::BlockWindowRequest;
use chorus_game::inventory::container::BlockContainerChanged;
use glam::{IVec3, Vec3};
use std::sync::Arc;

pub(super) const FLOOR: i32 = 3;
pub(super) const TARGET: IVec3 = IVec3::new(8, FLOOR, 8);
pub(super) const UP: i32 = 1;

pub(super) struct Harness {
    pub(super) world: World,
    pub(super) player: Entity,
}

pub(super) fn harness() -> Harness {
    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let level = flat_dimension(&blocks);
    let mut world = World::new();
    world.run_system_once(ItemRegistry::init).expect("item registry loads");
    world.run_system_once(RecipeRegistry::init).expect("recipe registry loads");
    let table = RedstoneBlocks::from_registry(&blocks, &crate::tests::vanilla_dispatch());
    world.insert_resource(table);
    world.add_observer(crate::block_edit::orientation::orient_placement);
    world.insert_resource(blocks);
    let level_entity = {
        let level = world.spawn(crate::level::Level::in_memory("test", 0)).id();
        world.insert_resource(DefaultLevel(level));
        level
    };
    world.spawn((level, InLevel(level_entity)));
    world.insert_resource(InteractionRules::default());
    world.init_resource::<crate::block_edit::limits::BreakLimitsConfig>();
    world.insert_resource(RedstoneConfig::default());
    world.insert_resource(RedstoneState::default());
    world.init_resource::<crate::plugin::Relocations>();
    world.init_resource::<crate::plugin::Arrivals>();
    world.init_resource::<crate::plugin::InFlight>();
    world.init_resource::<crate::entities::Staged<crate::entities::Note>>();
    world.init_resource::<crate::entities::Staged<crate::entities::ComparatorOutput>>();
    world.init_resource::<crate::entities::Staged<crate::entities::PistonArm>>();
    world.init_resource::<crate::entities::Staged<crate::entities::MovingBlock>>();
    world.init_resource::<crate::entities::Emissions>();
    world.insert_resource(BlockUpdates::default());
    world.init_resource::<Messages<BlockActionRequest>>();
    world.init_resource::<Messages<BlockEffectRequest>>();
    world.init_resource::<Messages<BlockUpdated>>();
    world.init_resource::<Messages<BlockBroken>>();
    world.init_resource::<Messages<crate::block_edit::BlockBreakStarted>>();
    world.init_resource::<Messages<crate::block_edit::BlockBreakAborted>>();
    world.init_resource::<Messages<BlockPlaced>>();
    world.init_resource::<Messages<BlockDestroyed>>();
    world.init_resource::<Messages<BlockEditRejected>>();
    world.init_resource::<Messages<BlockWindowRequest>>();
    world.init_resource::<Messages<BlockUsed>>();
    world.init_resource::<Messages<crate::world::strike::BlockStruck>>();
    world.init_resource::<Messages<chorus_game::inventory::window::ContainerViewed>>();
    world.init_resource::<Messages<BlockContainerChanged>>();
    world.init_resource::<Messages<crate::engine::Ejection>>();
    world.init_resource::<Messages<crate::hopper::Collection>>();
    world.init_resource::<Messages<crate::engine::Shove>>();
    world.init_resource::<Messages<crate::world::tnt::Ignition>>();
    world.init_resource::<Messages<LevelSoundRequest>>();
    world.init_resource::<Messages<crate::network::session::state::SessionStateChanged>>();
    world.init_resource::<Messages<PacketReceived<InteractPacket<BedrockProtocol>>>>();
    world.init_resource::<Messages<PacketReceived<ContainerClosePacket<BedrockProtocol>>>>();
    world.init_resource::<Messages<PacketReceived<MobEquipmentPacket<BedrockProtocol>>>>();
    world.init_resource::<Messages<PacketReceived<BlockPickRequestPacket<BedrockProtocol>>>>();
    world.init_resource::<Messages<PacketReceived<ItemStackRequestPacket<BedrockProtocol>>>>();
    world.init_resource::<Messages<PacketReceived<InventoryTransactionPacket<BedrockProtocol>>>>();
    world.init_resource::<Messages<chorus_game::inventory::InventoryActivity>>();
    world.init_resource::<Messages<chorus_game::inventory::InventoryRequested>>();
    world.init_resource::<Messages<chorus_game::inventory::InventoryResolved>>();
    world.init_resource::<Messages<chorus_game::inventory::window::WindowCloseRequest>>();
    world.init_resource::<Messages<chorus_game::inventory::window::WindowRefreshRequest>>();
    world.init_resource::<chorus_game::inventory::window::WindowBehaviors>();
    world.init_resource::<chorus_game::inventory::net::InventoryReplies>();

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
            crate::entity::components::actor_id::ActorId { unique_id: 1, runtime_id: 1 },
            ChunkView::default(),
            Gamemode::Creative,
            PlayerFlags::default(),
            Effects::default(),
            DimensionId(0),
        ))
        .id();
    world
        .run_system_once(|mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
            for mut session in &mut sessions {
                session.set_state(SessionState::Play, &mut writer);
            }
        })
        .expect("sessions enter play");
    Harness { world, player }
}

impl Harness {
    pub(super) fn hold(&mut self, stack: ItemStack) {
        let mut inventory = self.world.get_mut::<PlayerInventory>(self.player).unwrap();
        inventory.main_mut().set(0, stack);
        inventory.set_held_slot(0);
    }

    pub(super) fn creative_stack(&self, identifier: &str) -> ItemStack {
        let items = self.world.resource::<ItemRegistry>();
        let id = items.get(identifier).unwrap_or_else(|| panic!("no item {identifier}"));
        let block_runtime_id = items
            .to_creative_packet()
            .contents
            .iter()
            .find(|content| content.item_instance.id as i16 == id && content.item_instance.aux_value == 0)
            .map_or(0, |content| content.item_instance.block_runtime_id);
        ItemStack {
            id,
            count: 64,
            meta: 0,
            block_runtime_id,
            data: None,
        }
    }

    fn bare_stack(&self, identifier: &str) -> ItemStack {
        let items = self.world.resource::<ItemRegistry>();
        ItemStack {
            id: items.get(identifier).unwrap_or_else(|| panic!("no item {identifier}")),
            count: 64,
            meta: 0,
            block_runtime_id: 0,
            data: None,
        }
    }

    pub(super) fn set(&mut self, position: IVec3, identifier: &str) {
        let block = self.world.resource::<BlockRegistry>().get_block_id(identifier).unwrap_or_else(|| panic!("no block {identifier}"));
        levels::dimension_mut(&mut self.world, DimensionId(0)).unwrap().set_block(position.into(), 0, block);
    }

    pub(super) fn click(&mut self, position: IVec3, face: i32) {
        self.world.resource_mut::<Messages<BlockActionRequest>>().write(BlockActionRequest {
            entity: self.player,
            action: BlockAction::Place,
            position,
            face,
            slot: Some(0),
            predicted: true,
            click_position: Vec3::ZERO,
            target_block: None,
            sequence: 0,
        });
        self.world.run_system_once(handle_block_actions).expect("block actions run");
        self.world.resource_mut::<Messages<BlockActionRequest>>().clear();
        self.world.flush();
        self.world.run_system_once(run_redstone).expect("redstone runs");
        self.world.flush();
    }

    pub(super) fn identifier_at(&self, position: IVec3) -> String {
        let block = levels::dimension(&self.world, DimensionId(0))
            .and_then(|dimension| dimension.get_block(position.into(), 0))
            .expect("loaded");
        self.world.resource::<BlockRegistry>().get_permutation(block).expect("known block").get_identifier().to_string()
    }

    pub(super) fn rejections(&mut self) -> Vec<(IVec3, RejectReason)> {
        self.world
            .resource_mut::<Messages<BlockEditRejected>>()
            .drain()
            .map(|rejection| (rejection.position, rejection.reason))
            .collect()
    }
}

#[test]
fn harness_places_stone() {
    let mut harness = harness();
    let stack = harness.creative_stack("minecraft:stone");
    harness.hold(stack);
    harness.click(TARGET, UP);
    assert_eq!(harness.identifier_at(TARGET + IVec3::Y), "minecraft:stone");
}

#[test]
fn a_block_placed_against_air_is_rejected() {
    let mut harness = harness();
    let stack = harness.creative_stack("minecraft:stone");
    harness.hold(stack);
    let floating = TARGET + IVec3::new(0, 3, 0);
    harness.click(floating, UP);
    assert_eq!(harness.identifier_at(floating), "minecraft:air");
    assert_eq!(harness.identifier_at(floating + IVec3::Y), "minecraft:air");
    assert_eq!(harness.rejections(), vec![(floating, RejectReason::Unsupported)]);
}

fn assert_family(items: &[(&str, &str)]) {
    for (item, expected) in items {
        for creative in [true, false] {
            let mut harness = harness();
            let stack = if creative { harness.creative_stack(item) } else { harness.bare_stack(item) };
            harness.hold(stack);
            harness.click(TARGET, UP);
            let rejected = harness.rejections();
            let placed = harness.identifier_at(TARGET + IVec3::Y);
            assert_eq!(&placed, expected, "{item} (creative stack: {creative}) rejected: {rejected:?}");
        }
    }
}

#[test]
fn redstone_dust_places() {
    assert_family(&[("minecraft:redstone", "minecraft:redstone_wire")]);
}

#[test]
fn diodes_place() {
    assert_family(&[("minecraft:repeater", "minecraft:unpowered_repeater"), ("minecraft:comparator", "minecraft:unpowered_comparator")]);
}

#[test]
fn torches_levers_and_buttons_place() {
    assert_family(&[
        ("minecraft:redstone_torch", "minecraft:redstone_torch"),
        ("minecraft:lever", "minecraft:lever"),
        ("minecraft:stone_button", "minecraft:stone_button"),
        ("minecraft:wooden_button", "minecraft:wooden_button"),
        ("minecraft:spruce_button", "minecraft:spruce_button"),
        ("minecraft:crimson_button", "minecraft:crimson_button"),
        ("minecraft:polished_blackstone_button", "minecraft:polished_blackstone_button"),
    ]);
}

#[test]
fn pressure_plates_place() {
    assert_family(&[
        ("minecraft:stone_pressure_plate", "minecraft:stone_pressure_plate"),
        ("minecraft:wooden_pressure_plate", "minecraft:wooden_pressure_plate"),
        ("minecraft:light_weighted_pressure_plate", "minecraft:light_weighted_pressure_plate"),
        ("minecraft:heavy_weighted_pressure_plate", "minecraft:heavy_weighted_pressure_plate"),
    ]);
}

#[test]
fn pistons_and_observers_place() {
    assert_family(&[
        ("minecraft:piston", "minecraft:piston"),
        ("minecraft:sticky_piston", "minecraft:sticky_piston"),
        ("minecraft:observer", "minecraft:observer"),
    ]);
}

#[test]
fn containers_and_launchers_place() {
    assert_family(&[
        ("minecraft:hopper", "minecraft:hopper"),
        ("minecraft:dropper", "minecraft:dropper"),
        ("minecraft:dispenser", "minecraft:dispenser"),
    ]);
}

#[test]
fn plain_redstone_blocks_place() {
    assert_family(&[
        ("minecraft:tnt", "minecraft:tnt"),
        ("minecraft:noteblock", "minecraft:noteblock"),
        ("minecraft:redstone_lamp", "minecraft:redstone_lamp"),
        ("minecraft:redstone_block", "minecraft:redstone_block"),
        ("minecraft:jukebox", "minecraft:jukebox"),
        ("minecraft:daylight_detector", "minecraft:daylight_detector"),
        ("minecraft:target", "minecraft:target"),
    ]);
}

const NORTH: i32 = 2;
const EAST: i32 = 5;

#[test]
fn cocoa_beans_plant_cocoa_only_on_the_side_of_jungle_wood() {
    use crate::block::state::block_state::BlockState;
    let mut harness = harness();
    harness.world.entity_mut(harness.player).insert(Gamemode::Survival);
    let jungle = TARGET + IVec3::Y;
    let oak = jungle + IVec3::Z * 3;
    harness.set(jungle, "minecraft:jungle_log");
    harness.set(oak, "minecraft:oak_log");
    let stack = harness.bare_stack("minecraft:cocoa_beans");
    harness.hold(stack);
    harness.click(jungle, UP);
    harness.click(oak, EAST);
    assert_eq!(harness.identifier_at(jungle + IVec3::Y), "minecraft:air");
    assert_eq!(harness.identifier_at(oak + IVec3::X), "minecraft:air");
    harness.click(jungle, EAST);
    harness.world.run_system_once(consume_placed_items).expect("items consumed");
    let cocoa = jungle + IVec3::X;
    assert_eq!(harness.identifier_at(cocoa), "minecraft:cocoa");
    let block = levels::dimension(&harness.world, DimensionId(0)).and_then(|dimension| dimension.get_block(cocoa.into(), 0)).unwrap();
    let permutation = harness.world.resource::<BlockRegistry>().get_permutation(block).unwrap();
    assert_eq!(permutation.get_state_value("direction"), Some(&BlockState::Int(1)));
    assert_eq!(permutation.get_state_value("age"), Some(&BlockState::Int(0)));
    assert_eq!(harness.world.get::<PlayerInventory>(harness.player).unwrap().held_item().count, 63);
}

fn grassy() -> Harness {
    let mut harness = harness();
    harness.set(TARGET, "minecraft:grass_block");
    harness.set(TARGET + IVec3::Y, "minecraft:short_grass");
    harness
}

#[test]
fn a_block_clicked_on_replaceable_grass_replaces_the_grass() {
    for (item, expected) in [
        ("minecraft:piston", "minecraft:piston"),
        ("minecraft:redstone", "minecraft:redstone_wire"),
        ("minecraft:stone", "minecraft:stone"),
    ] {
        let mut harness = grassy();
        let stack = harness.creative_stack(item);
        harness.hold(stack);
        harness.click(TARGET + IVec3::Y, UP);
        assert_eq!(harness.identifier_at(TARGET + IVec3::Y), expected, "{item}");
        assert_eq!(harness.identifier_at(TARGET + IVec3::Y * 2), "minecraft:air", "{item} must not float above the grass");
        assert!(harness.rejections().is_empty(), "{item}");
    }
}

#[test]
fn dust_over_a_hole_is_rejected_instead_of_placed_and_destroyed() {
    let mut harness = harness();
    harness.set(TARGET + IVec3::Y, "minecraft:stone");
    harness.set(TARGET + IVec3::X, "minecraft:air");
    let stack = harness.creative_stack("minecraft:redstone");
    harness.hold(stack);
    harness.click(TARGET + IVec3::Y, EAST);
    assert_eq!(harness.identifier_at(TARGET + IVec3::X + IVec3::Y), "minecraft:air");
    assert_eq!(harness.rejections(), vec![(TARGET + IVec3::X + IVec3::Y, RejectReason::Unsupported)]);
}

#[test]
fn a_lever_on_a_side_face_places_on_that_wall() {
    let mut harness = harness();
    harness.set(TARGET + IVec3::Y, "minecraft:stone");
    let stack = harness.creative_stack("minecraft:lever");
    harness.hold(stack);
    harness.click(TARGET + IVec3::Y, NORTH);
    assert_eq!(harness.identifier_at(TARGET + IVec3::Y - IVec3::Z), "minecraft:lever");
}

#[test]
fn a_rejected_placement_names_the_clicked_block_and_the_predicted_cell() {
    let mut harness = harness();
    *harness.world.get_mut::<Gamemode>(harness.player).unwrap() = Gamemode::Spectator;
    let stack = harness.creative_stack("minecraft:piston");
    harness.hold(stack);
    harness.click(TARGET, UP);
    let rejected: Vec<_> = harness.world.resource_mut::<Messages<BlockEditRejected>>().drain().collect();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].position, TARGET + IVec3::Y);
    assert_eq!(rejected[0].target, TARGET);
    assert_eq!(rejected[0].reason, RejectReason::NotAllowed);
}

#[test]
fn an_unsupported_dust_rejection_carries_its_target() {
    let mut harness = harness();
    harness.set(TARGET + IVec3::Y, "minecraft:stone");
    harness.set(TARGET + IVec3::X, "minecraft:air");
    let stack = harness.creative_stack("minecraft:redstone");
    harness.hold(stack);
    harness.click(TARGET + IVec3::Y, EAST);
    let rejected: Vec<_> = harness.world.resource_mut::<Messages<BlockEditRejected>>().drain().collect();
    assert_eq!(rejected[0].target, TARGET + IVec3::Y);
}

#[test]
fn breaking_the_arm_in_creative_breaks_the_piston_base_but_not_in_survival() {
    use crate::plugin::break_piston_base;
    for sticky in [false, true] {
        for gamemode in [Gamemode::Creative, Gamemode::Survival] {
            for facing in [BlockFace::East, BlockFace::North, BlockFace::Up, BlockFace::Down] {
                let mut harness = harness();
                let base = TARGET + IVec3::Y * 4;
                let arm_cell = facing.step(base);
                let (base_id, arm_id) = {
                    let registry = harness.world.resource::<BlockRegistry>();
                    let signals = harness.world.resource::<RedstoneBlocks>().signals();
                    let turned = |identifier: &str| signals.with_facing(registry.get_block_id(identifier).unwrap(), facing).unwrap();
                    let (piston, arm) = if sticky {
                        (chorus_vanilla_data::block_id::STICKY_PISTON, chorus_vanilla_data::block_id::STICKY_PISTON_ARM_COLLISION)
                    } else {
                        (chorus_vanilla_data::block_id::PISTON, chorus_vanilla_data::block_id::PISTON_ARM_COLLISION)
                    };
                    (turned(piston), turned(arm))
                };
                {
                    let mut dimension = levels::dimension_mut(&mut harness.world, DimensionId(0)).unwrap();
                    dimension.set_block(base.into(), 0, base_id);
                    dimension.set_block(arm_cell.into(), 0, arm_id);
                }
                *harness.world.get_mut::<Gamemode>(harness.player).unwrap() = gamemode;
                harness.world.resource_mut::<Messages<BlockBroken>>().write(BlockBroken {
                    entity: harness.player,
                    dimension: DimensionId(0),
                    position: arm_cell,
                    block_id: arm_id,
                    sequence: None,
                    timing: None,
                });
                harness.world.run_system_once(break_piston_base).expect("base break runs");
                let remaining = harness.identifier_at(base);
                let expected = match (gamemode, sticky) {
                    (Gamemode::Creative, _) => "minecraft:air",
                    (_, false) => "minecraft:piston",
                    (_, true) => "minecraft:sticky_piston",
                };
                assert_eq!(remaining, expected, "{gamemode:?} sticky={sticky} {facing:?}");
            }
        }
    }
}

const BESIDE_FEET: IVec3 = IVec3::new(8, FLOOR, 6);

fn embodied() -> Harness {
    let mut harness = harness();
    harness.world.entity_mut(harness.player).insert(Player);
    harness
}

#[test]
fn a_block_is_not_placed_inside_the_placing_player() {
    let mut harness = embodied();
    let stack = harness.creative_stack("minecraft:stone");
    harness.hold(stack);
    harness.click(BESIDE_FEET, UP);
    assert_eq!(harness.identifier_at(BESIDE_FEET + IVec3::Y), "minecraft:air");
    assert_eq!(harness.rejections(), vec![(BESIDE_FEET + IVec3::Y, RejectReason::Occupied)]);
}

#[test]
fn a_block_without_collision_is_placed_inside_the_player() {
    let mut harness = embodied();
    let stack = harness.creative_stack("minecraft:torch");
    harness.hold(stack);
    harness.click(BESIDE_FEET, UP);
    assert_eq!(harness.identifier_at(BESIDE_FEET + IVec3::Y), "minecraft:torch");
    assert!(harness.rejections().is_empty());
}

#[test]
fn a_spectator_does_not_obstruct_placement() {
    let mut harness = embodied();
    harness.world.spawn((Player, Transform::at(Vec3::new(8.5, 5.6, 6.5)), DimensionId(0), Gamemode::Spectator));
    harness.world.entity_mut(harness.player).insert(Transform::at(Vec3::new(8.5, 5.6, 12.5)));
    let stack = harness.creative_stack("minecraft:stone");
    harness.hold(stack);
    harness.click(BESIDE_FEET, UP);
    assert_eq!(harness.identifier_at(BESIDE_FEET + IVec3::Y), "minecraft:stone");
}

#[test]
fn a_mob_that_blocks_building_obstructs_placement_but_an_item_does_not() {
    for (blocks_building, expected) in [(true, "minecraft:air"), (false, "minecraft:stone")] {
        let mut harness = harness();
        let mut mob = harness
            .world
            .spawn((Transform::at(Vec3::new(8.5, FLOOR as f32 + 1.0, 6.5)), DimensionId(0), Physics::new(0.9, 0.9, 0.08, 0.98)));
        if blocks_building {
            mob.insert(BlocksBuilding);
        }
        let stack = harness.creative_stack("minecraft:stone");
        harness.hold(stack);
        harness.click(BESIDE_FEET, UP);
        assert_eq!(harness.identifier_at(BESIDE_FEET + IVec3::Y), expected, "blocks_building={blocks_building}");
    }
}

#[test]
fn an_entity_in_another_dimension_does_not_obstruct_placement() {
    let mut harness = harness();
    harness.world.spawn((
        Transform::at(Vec3::new(8.5, FLOOR as f32 + 1.0, 6.5)),
        DimensionId(1),
        Physics::new(0.9, 0.9, 0.08, 0.98),
        BlocksBuilding,
    ));
    let stack = harness.creative_stack("minecraft:stone");
    harness.hold(stack);
    harness.click(BESIDE_FEET, UP);
    assert_eq!(harness.identifier_at(BESIDE_FEET + IVec3::Y), "minecraft:stone");
}

#[test]
fn one_item_places_one_block_however_many_placements_arrive_in_a_tick() {
    let mut harness = harness();
    harness.world.entity_mut(harness.player).insert(Gamemode::Survival);
    let mut stack = harness.creative_stack("minecraft:stone");
    stack.count = 1;
    harness.hold(stack);
    let cells = [TARGET, TARGET + IVec3::X, TARGET - IVec3::X];
    for cell in cells {
        harness.world.resource_mut::<Messages<BlockActionRequest>>().write(BlockActionRequest {
            entity: harness.player,
            action: BlockAction::Place,
            position: cell,
            face: UP,
            slot: Some(0),
            predicted: true,
            click_position: Vec3::ZERO,
            target_block: None,
            sequence: 0,
        });
    }
    harness.world.run_system_once(handle_block_actions).expect("block actions run");
    harness.world.flush();
    harness.world.run_system_once(consume_placed_items).expect("items consumed");
    let placed = cells.iter().filter(|cell| harness.identifier_at(**cell + IVec3::Y) == "minecraft:stone").count();
    assert_eq!(placed, 1);
    assert!(harness.world.get::<PlayerInventory>(harness.player).unwrap().held_item().is_empty());
}

impl Harness {
    pub(crate) fn act(&mut self, action: BlockAction, position: IVec3) {
        self.world.resource_mut::<Messages<BlockActionRequest>>().write(BlockActionRequest {
            entity: self.player,
            action,
            position,
            face: UP,
            slot: None,
            predicted: true,
            click_position: Vec3::ZERO,
            target_block: None,
            sequence: 0,
        });
        self.world.run_system_once(handle_block_actions).expect("block actions run");
        self.world.flush();
    }

    fn tick_breaking(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.world.run_system_once(update_block_breaking).expect("breaking ticks");
        }
    }
}

fn surviving_on_dirt() -> Harness {
    let mut harness = harness();
    harness.world.entity_mut(harness.player).insert(Gamemode::Survival);
    harness.set(TARGET, "minecraft:dirt");
    harness
}

#[test]
fn a_survival_break_finished_without_mining_is_rejected() {
    let mut harness = surviving_on_dirt();
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.identifier_at(TARGET), "minecraft:dirt");
    assert_eq!(harness.rejections(), vec![(TARGET, RejectReason::TooEarly)]);
}

#[test]
fn a_survival_break_finished_too_early_is_rejected() {
    let mut harness = surviving_on_dirt();
    harness.act(BlockAction::StartBreak, TARGET);
    harness.tick_breaking(5);
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.identifier_at(TARGET), "minecraft:dirt");
}

#[test]
fn a_survival_break_finished_after_its_break_time_breaks_the_block() {
    let mut harness = surviving_on_dirt();
    harness.act(BlockAction::StartBreak, TARGET);
    harness.tick_breaking(20);
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.identifier_at(TARGET), "minecraft:air");
}

#[test]
fn a_creative_break_needs_no_mining_time() {
    let mut harness = harness();
    harness.set(TARGET, "minecraft:dirt");
    harness.act(BlockAction::FinishBreak, TARGET);
    assert_eq!(harness.identifier_at(TARGET), "minecraft:air");
}

#[test]
fn a_block_clicked_out_of_reach_is_neither_used_nor_built_on() {
    let mut harness = harness();
    let far = TARGET + IVec3::new(0, 0, 40);
    harness.set(far, "minecraft:stone");
    harness.set(far + IVec3::Y, "minecraft:lever");
    let stack = harness.creative_stack("minecraft:stone");
    harness.hold(stack);
    harness.click(far + IVec3::Y, UP);
    assert!(harness.world.resource::<Messages<BlockUsed>>().is_empty());
    assert_eq!(harness.rejections(), vec![(far + IVec3::Y, RejectReason::OutOfReach)]);
}
