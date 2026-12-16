use super::window::{BASE_SLOT, MATERIAL_SLOT, register};
use crate::core::config::NetworkLimitsConfig;
use crate::entity::components::transform::Transform;
use crate::inventory::block_window::BlockWindow;
use crate::inventory::stack_request::{Container, SlotAddress, SlotRef, StackAction};
use crate::inventory::systems::handle_inventory_requests;
use crate::inventory::window::{Window, WindowBehaviors, WindowOf};
use crate::inventory::{CraftOffers, InventoryActivity, InventoryOutcome, InventoryRequest, InventoryRequested, InventoryResolved, PlayerInventory};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::{DefaultLevel, Level};
use crate::loot::vanilla::vanilla_loot_tables;
use crate::network::session::Session;
use crate::network::session::login::LoginConfig;
use crate::network::transport::SessionId;
use crate::player::chunk_view::ChunkView;
use crate::player::experience::Experience;
use crate::player::gamemode::Gamemode;
use crate::player::interaction::InteractionRules;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityKey};
use bedrock::network::login::{LoginOptions, NetworkSettings};
use bedrock::protocol::v662::enums::ContainerID;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{Entity, World};
use bevy_ecs::system::RunSystemOnce;
use chorus_vanilla_data::window_kind;
use glam::{IVec3, Vec3};
use std::sync::Arc;

struct Anvil {
    world: World,
    player: Entity,
}

fn anvil(levels: i32, gamemode: Gamemode, base: (&str, u16, i32), material: Option<(&str, u16)>) -> Anvil {
    let mut world = World::new();
    world.run_system_once(ItemRegistry::init).unwrap();
    world.run_system_once(RecipeRegistry::init).unwrap();
    world.insert_resource(BlockRegistry::new());
    let level = world.spawn(Level::in_memory("anvil", 0)).id();
    world.insert_resource(DefaultLevel(level));
    world.insert_resource(vanilla_loot_tables());
    world.init_resource::<ActiveBlockEntities>();
    world.init_resource::<InteractionRules>();
    world.init_resource::<Messages<InventoryRequested>>();
    world.init_resource::<Messages<InventoryResolved>>();
    world.init_resource::<Messages<InventoryActivity>>();
    let mut windows = WindowBehaviors::default();
    register(&mut windows, vanilla_loot_tables());
    world.insert_resource(windows);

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
    let mut experience = Experience::default();
    experience.set_level(levels);
    let items = world.resource::<ItemRegistry>();
    let stack = |name: &str, count: u16| ItemStack {
        id: items.get(name).expect("item exists"),
        count,
        ..ItemStack::default()
    };
    let mut inventory = PlayerInventory::default();
    let mut base_stack = stack(base.0, base.1);
    base_stack.edit_data(|data| data.damage = base.2);
    inventory.ui_mut().set(BASE_SLOT, base_stack);
    if let Some((name, count)) = material {
        inventory.ui_mut().set(MATERIAL_SLOT, stack(name, count));
    }
    let player = world
        .spawn((
            session,
            experience,
            gamemode,
            inventory,
            ChunkView::default(),
            CraftOffers::default(),
            Transform::at(Vec3::new(0.5, 64.6, 0.5)),
        ))
        .id();
    world.spawn((
        Window {
            kind: window_kind::ANVIL,
            id: ContainerID(6),
        },
        WindowOf(player),
        BlockWindow(BlockEntityKey::new(DimensionId(0), IVec3::new(0, 64, 0))),
    ));
    Anvil { world, player }
}

impl Anvil {
    fn craft(&mut self, rename: Option<&str>, base_consumed: u16, material_consumed: u16) -> InventoryOutcome {
        let inventory = self.world.get::<PlayerInventory>(self.player).unwrap();
        let open = |slot: usize| SlotRef {
            address: SlotAddress::new(Container::Ui, slot),
            stack_id: inventory.ui().stack_id(slot),
        };
        let mut actions = vec![
            StackAction::CraftAnvil { rename: rename.map(str::to_owned) },
            StackAction::Consume {
                amount: base_consumed,
                source: open(BASE_SLOT),
            },
        ];
        if material_consumed > 0 {
            actions.push(StackAction::Consume {
                amount: material_consumed,
                source: open(MATERIAL_SLOT),
            });
        }
        actions.push(StackAction::Take {
            amount: 1,
            source: SlotRef {
                address: SlotAddress::new(Container::CreatedOutput, 0),
                stack_id: 0,
            },
            destination: open(BASE_SLOT),
        });
        self.world.write_message(InventoryRequested {
            entity: self.player,
            tag: 1,
            request: InventoryRequest::Stack { request_id: -1, actions },
        });
        self.world.run_system_once(handle_inventory_requests).unwrap();
        self.world.resource_mut::<Messages<InventoryResolved>>().drain().next().expect("the request resolves").outcome
    }

    fn slot(&self, slot: usize) -> ItemStack {
        self.world.get::<PlayerInventory>(self.player).unwrap().ui().get(slot).cloned().unwrap()
    }

    fn level(&self) -> i32 {
        self.world.get::<Experience>(self.player).unwrap().level()
    }

    fn crafted(&self) -> usize {
        self.world
            .resource::<Messages<InventoryActivity>>()
            .iter_current_update_messages()
            .filter(|message| matches!(message, InventoryActivity::OfferCrafted { window, .. } if *window == window_kind::ANVIL))
            .count()
    }
}

#[test]
fn a_repair_replaces_the_sword_keeps_the_spare_ingots_and_charges_the_levels() {
    let mut anvil = anvil(10, Gamemode::Survival, ("minecraft:iron_sword", 1, 100), Some(("minecraft:iron_ingot", 3)));
    assert!(matches!(anvil.craft(None, 1, 2), InventoryOutcome::Applied(_)));
    let sword = anvil.slot(BASE_SLOT);
    assert_eq!(sword.damage(), 0);
    assert_eq!(sword.data.as_ref().unwrap().repair_cost, 1);
    assert_eq!(anvil.slot(MATERIAL_SLOT).count, 1);
    assert_eq!(anvil.level(), 8);
    assert_eq!(anvil.crafted(), 1);
}

#[test]
fn a_rename_takes_the_name_from_the_request_and_costs_a_level() {
    let mut anvil = anvil(5, Gamemode::Survival, ("minecraft:diamond_sword", 1, 0), None);
    assert!(matches!(anvil.craft(Some("Excalibur"), 1, 0), InventoryOutcome::Applied(_)));
    assert_eq!(anvil.slot(BASE_SLOT).data.as_ref().unwrap().custom_name.as_deref(), Some("Excalibur"));
    assert!(anvil.slot(MATERIAL_SLOT).is_empty());
    assert_eq!(anvil.level(), 4);
}

#[test]
fn a_craft_the_player_cannot_afford_changes_nothing() {
    let mut anvil = anvil(1, Gamemode::Survival, ("minecraft:iron_sword", 1, 100), Some(("minecraft:iron_ingot", 3)));
    assert!(matches!(anvil.craft(None, 1, 2), InventoryOutcome::Rejected));
    assert_eq!((anvil.slot(BASE_SLOT).damage(), anvil.slot(MATERIAL_SLOT).count, anvil.level()), (100, 3, 1));
    assert_eq!(anvil.crafted(), 0);
}

#[test]
fn a_request_that_consumes_more_than_the_result_needs_is_rejected() {
    let mut anvil = anvil(10, Gamemode::Survival, ("minecraft:iron_sword", 1, 100), Some(("minecraft:iron_ingot", 3)));
    assert!(matches!(anvil.craft(None, 1, 3), InventoryOutcome::Rejected));
    assert_eq!((anvil.slot(BASE_SLOT).damage(), anvil.slot(MATERIAL_SLOT).count, anvil.level()), (100, 3, 10));
}

#[test]
fn creative_players_pay_no_levels_but_still_use_up_their_inputs() {
    let mut anvil = anvil(0, Gamemode::Creative, ("minecraft:iron_sword", 1, 100), Some(("minecraft:iron_ingot", 3)));
    assert!(matches!(anvil.craft(None, 1, 2), InventoryOutcome::Applied(_)));
    assert_eq!(anvil.slot(BASE_SLOT).damage(), 0);
    assert_eq!(anvil.slot(MATERIAL_SLOT).count, 1);
    assert_eq!(anvil.level(), 0);
}

#[test]
fn nothing_to_change_is_not_a_craft() {
    let mut anvil = anvil(10, Gamemode::Survival, ("minecraft:iron_sword", 1, 0), Some(("minecraft:iron_ingot", 3)));
    assert!(matches!(anvil.craft(None, 1, 1), InventoryOutcome::Rejected));
    assert_eq!((anvil.slot(MATERIAL_SLOT).count, anvil.level()), (3, 10));
}
