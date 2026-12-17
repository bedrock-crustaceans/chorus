use super::messages::InventoryActivity;
use super::pick::picked_item;
use super::requests::{InventoryOutcome, InventoryRequest, InventoryRequestAttempt, InventoryRequested, InventoryResolved, SlotSnapshot};
use super::slots::PlayerInventory;
use super::stack_request::{Applied, Container, OfferEvaluator, RequestRules, SlotAddress, SlotRef, StackAction, apply_with_open};
use crate::block::component::liquid_component::LiquidComponent;
use crate::block::component::pickable_component::PickableComponent;
use crate::block_edit::player_feet;
use crate::chat::PlayerTextRequest;
use crate::entity::components::transform::Transform;
use crate::inventory::Inventory;
use crate::inventory::window::{ContainerChanged, Window, WindowBehavior, current_window, window_behavior};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::{Dimension, levels};
use crate::math::BlockPos;
use crate::player::chunk_view::ChunkView;
use crate::player::combat::armor_slot;
use crate::player::experience::Experience;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::interaction::InteractionRules;
use crate::player::movement::AuthoritativeMovement;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::{Entity, Local, SystemSet, World};
use glam::Vec3;
use std::sync::Arc;
use tracing::debug;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InventoryStage {
    Handle,
    Encode,
}

struct Actor {
    inventory: PlayerInventory,
    gamemode: Gamemode,
    dimension: DimensionId,
    feet: Vec3,
    window: Option<Entity>,
}

fn load_actor(world: &World, entity: Entity) -> Option<Actor> {
    let actor = world.get_entity(entity).ok()?;
    if actor.contains::<Dead>() {
        return None;
    }
    Some(Actor {
        inventory: actor.get::<PlayerInventory>()?.clone(),
        gamemode: *actor.get::<Gamemode>()?,
        dimension: actor.get::<ChunkView>()?.dimension(),
        feet: player_feet(actor.get::<Transform>()?, actor.get::<AuthoritativeMovement>()),
        window: current_window(world, entity),
    })
}

pub fn handle_inventory_requests(world: &mut World, mut cursor: Local<MessageCursor<InventoryRequested>>) {
    let pending: Vec<InventoryRequested> = cursor.read(world.resource::<Messages<InventoryRequested>>()).cloned().collect();
    for message in pending {
        let (outcome, slots) = resolve_request(world, &message);
        world.write_message(InventoryResolved {
            entity: message.entity,
            tag: message.tag,
            outcome,
            slots,
        });
    }
}

fn resolve_request(world: &mut World, message: &InventoryRequested) -> (InventoryOutcome, Vec<SlotSnapshot>) {
    let entity = message.entity;
    let Some(mut actor) = load_actor(world, entity) else {
        debug!(
            "inventory request {} rejected: player={:?} is dead or missing, request={}",
            message.tag,
            entity,
            summary(&message.request)
        );
        return (InventoryOutcome::Rejected, Vec::new());
    };
    let mut activity = Vec::new();
    let (outcome, slots) = match &message.request {
        InventoryRequest::SelectSlot { slot } => (select_slot(entity, &mut actor.inventory, *slot, &mut activity), Vec::new()),
        InventoryRequest::PickBlock { position }
            if !world
                .resource::<InteractionRules>()
                .block_reach
                .allows_pick(actor.feet, position.as_vec3(), actor.gamemode == Gamemode::Creative) =>
        {
            debug!("pick block at {} refused: out of reach", position);
            (InventoryOutcome::Rejected, Vec::new())
        }
        InventoryRequest::PickBlock { position } => {
            let (level, blocks, items) = (levels::dimension(world, actor.dimension), world.resource::<BlockRegistry>(), world.resource::<ItemRegistry>());
            (pick_block(&mut actor.inventory, actor.gamemode, level, blocks, items, position.to_array()), Vec::new())
        }
        InventoryRequest::Drop { slot, amount, randomly } => {
            let source = SlotRef {
                address: SlotAddress::new(Container::Main, *slot),
                stack_id: actor.inventory.main().stack_id(*slot),
            };
            apply_stack(
                world,
                entity,
                &mut actor,
                0,
                &[StackAction::Drop {
                    amount: *amount,
                    source,
                    randomly: *randomly,
                }],
                &mut activity,
            )
        }
        InventoryRequest::Stack { request_id, actions } => apply_stack(world, entity, &mut actor, *request_id, actions, &mut activity),
    };
    if matches!(outcome, InventoryOutcome::Applied(_))
        && let Some(mut inventory) = world.get_mut::<PlayerInventory>(entity)
    {
        *inventory = actor.inventory;
    }
    for message in activity {
        world.write_message(message);
    }
    (outcome, slots)
}

fn summary(request: &InventoryRequest) -> String {
    truncated(format!("{request:?}"))
}

fn truncated(text: String) -> String {
    match text.char_indices().nth(SUMMARY_LIMIT) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text,
    }
}

const SUMMARY_LIMIT: usize = 400;

fn select_slot(entity: Entity, inventory: &mut PlayerInventory, slot: u8, activity: &mut Vec<InventoryActivity>) -> InventoryOutcome {
    if !inventory.set_held_slot(slot) {
        debug!("hotbar slot {} refused for {:?}: out of range", slot, entity);
        return InventoryOutcome::Rejected;
    }
    activity.push(InventoryActivity::HeldItemChanged { entity, slot });
    InventoryOutcome::Applied(Applied::default())
}

fn pick_block(inventory: &mut PlayerInventory, gamemode: Gamemode, level: Option<&Dimension>, blocks: &BlockRegistry, items: &ItemRegistry, position: [i32; 3]) -> InventoryOutcome {
    if !gamemode.allows_interaction() {
        debug!("pick block at {:?} refused: gamemode {:?} cannot interact", position, gamemode);
        return InventoryOutcome::Rejected;
    }
    let Some(block_id) = level.and_then(|level| level.get_block(BlockPos::new(position[0], position[1], position[2]), 0)) else {
        debug!("pick block at {:?} refused: chunk not loaded", position);
        return InventoryOutcome::Rejected;
    };
    if blocks.component::<LiquidComponent>(block_id).is_some() {
        debug!("pick block at {:?} refused: liquid", position);
        return InventoryOutcome::Rejected;
    }
    if blocks.component::<PickableComponent>(block_id).is_some_and(|component| !component.pickable) {
        debug!("pick block at {:?} refused: not pickable", position);
        return InventoryOutcome::Rejected;
    }
    let Some(item) = picked_item(blocks, items, block_id) else {
        debug!(
            "pick block at {:?} refused: no item for {}",
            position,
            blocks.get_permutation(block_id).map_or("unknown", |permutation| permutation.get_identifier())
        );
        return InventoryOutcome::Rejected;
    };
    if inventory.pick_item(item, gamemode == Gamemode::Creative) {
        InventoryOutcome::Applied(Applied::default())
    } else {
        debug!("pick block at {:?} refused: no room or no matching stack", position);
        InventoryOutcome::Rejected
    }
}

fn apply_stack(world: &mut World, entity: Entity, actor: &mut Actor, request_id: i32, actions: &[StackAction], activity: &mut Vec<InventoryActivity>) -> (InventoryOutcome, Vec<SlotSnapshot>) {
    let mut attempt = InventoryRequestAttempt {
        viewer: entity,
        window: actor.window,
        actions: actions.to_vec(),
        cancelled: None,
    };
    world.trigger_ref(&mut attempt);
    if let Some(reason) = attempt.cancelled {
        debug!("item stack request cancelled: player={:?} actions={}", entity, truncated(format!("{actions:?}")));
        if let Some(text) = reason {
            world.write_message(PlayerTextRequest { entity, text });
        }
        return (InventoryOutcome::Rejected, Vec::new());
    }
    let behavior: Option<Arc<dyn WindowBehavior>> = actor.window.and_then(|window| window_behavior(world, window));
    let kind = actor.window.and_then(|window| world.get::<Window>(window)).map(|open| open.kind.clone());
    let mut open_inventory = actor.window.zip(behavior.as_deref()).and_then(|(window, behavior)| behavior.inventory(world, window));
    let levels = world.get::<Experience>(entity).map_or(0, Experience::level);
    let result = {
        let (items, recipes) = (world.resource::<ItemRegistry>(), world.resource::<RecipeRegistry>());
        let behavior = behavior.as_deref();
        let window_accepts = behavior.map(|behavior| move |slot: usize, stack: &ItemStack| behavior.accepts(items, recipes, slot, stack));
        let armor_accepts = |slot: usize, stack: &ItemStack| stack.count == 1 && armor_slot(items, stack) == Some(slot);
        let evaluate_offer = behavior.map(|behavior| move |ui: &Inventory, rename: Option<&str>, creative: bool, levels: i32| behavior.offer(items, ui, rename, creative, levels));
        let ui_accepts = behavior.map(|behavior| move |slot: usize, stack: &ItemStack| !behavior.ui_slots().iter().any(|range| range.contains(&slot)) || behavior.accepts(items, recipes, slot, stack));
        let rules = RequestRules {
            creative: actor.gamemode == Gamemode::Creative,
            can_drop: actor.gamemode.allows_interaction(),
            levels,
            large_grid: behavior.is_some_and(WindowBehavior::large_grid),
            max_stack: &|stack| items.max_stack_size(stack.id),
            open_accepts: window_accepts.as_ref().map(|accepts| accepts as &dyn Fn(usize, &ItemStack) -> bool),
            armor_accepts: Some(&armor_accepts),
            ui_accepts: ui_accepts.as_ref().map(|accepts| accepts as &dyn Fn(usize, &ItemStack) -> bool),
            craft_offer: evaluate_offer.as_ref().map(|evaluate| evaluate as OfferEvaluator),
        };
        apply_with_open(&mut actor.inventory, open_inventory.as_mut(), actions, &rules)
    };

    let applied = match result {
        Ok(applied) => applied,
        Err(error) => {
            debug!(
                "item stack request rejected ({:?}): player={:?} gamemode={:?} window={} actions={:?}",
                error,
                entity,
                actor.gamemode,
                kind.map_or("none".to_string(), |kind| format!("{kind:?}")),
                truncated(format!("{actions:?}"))
            );
            return (InventoryOutcome::Rejected, Vec::new());
        }
    };

    let stack_ids: Vec<(SlotAddress, i32)> = applied
        .touched
        .iter()
        .map(|address| (*address, touched_stack_id(&actor.inventory, open_inventory.as_ref(), *address)))
        .collect();
    actor.inventory.remember_request(request_id, stack_ids);
    let slots: Vec<SlotSnapshot> = applied
        .touched
        .iter()
        .map(|address| {
            let (stack, stack_id) = stack_at(&actor.inventory, open_inventory.as_ref(), *address);
            SlotSnapshot { address: *address, stack, stack_id }
        })
        .collect();

    for (stack, randomly) in applied.drops.iter().cloned() {
        activity.push(InventoryActivity::Dropped { entity, stack, randomly });
    }
    if applied.levels_spent > 0
        && let Some(mut experience) = world.get_mut::<Experience>(entity)
    {
        experience.remove_levels(applied.levels_spent);
    }
    if let Some(kind) = kind {
        for _ in 0..applied.offers_crafted {
            activity.push(InventoryActivity::OfferCrafted { entity, window: kind.clone() });
        }
    }
    let held = SlotAddress::new(Container::Main, actor.inventory.held_slot() as usize);
    if applied.touched.contains(&held) {
        activity.push(InventoryActivity::HeldItemChanged {
            entity,
            slot: actor.inventory.held_slot(),
        });
    }
    if applied.touched.iter().any(|address| address.container == Container::Open)
        && let (Some(window), Some(behavior), Some(edited)) = (actor.window, behavior.as_deref(), open_inventory.take())
    {
        behavior.commit(world, window, edited);
        let slots = applied.touched.iter().filter(|address| address.container == Container::Open).map(|address| address.slot).collect();
        world.write_message(ContainerChanged { viewer: entity, window, slots });
    }
    (InventoryOutcome::Applied(applied), slots)
}

fn touched_stack_id(inventory: &PlayerInventory, open: Option<&Inventory>, address: SlotAddress) -> i32 {
    let container = match address.container {
        Container::Main => Some(inventory.main()),
        Container::Armor => Some(inventory.armor()),
        Container::Offhand => Some(inventory.offhand()),
        Container::Ui => Some(inventory.ui()),
        Container::Open => open,
        Container::CreatedOutput => None,
    };
    container.map_or(0, |container| container.stack_id(address.slot))
}

fn stack_at(inventory: &PlayerInventory, open: Option<&Inventory>, address: SlotAddress) -> (ItemStack, i32) {
    let container = match address.container {
        Container::Main => inventory.main(),
        Container::Armor => inventory.armor(),
        Container::Offhand => inventory.offhand(),
        Container::Open => open.unwrap_or(inventory.ui()),
        Container::Ui | Container::CreatedOutput => inventory.ui(),
    };

    (container.get(address.slot).cloned().unwrap_or_else(ItemStack::air), container.stack_id(address.slot))
}

#[cfg(test)]
mod tests {
    use chorus_vanilla_data::VanillaBlocks;
    #[test]
    fn long_summaries_are_cut_on_a_character_boundary() {
        assert_eq!(super::truncated("short".to_string()), "short");
        let long = "\u{e9}".repeat(super::SUMMARY_LIMIT + 10);
        let cut = super::truncated(long);
        assert!(cut.ends_with("..."));
        assert_eq!(cut.chars().count(), super::SUMMARY_LIMIT + 3);
    }

    use super::*;
    use crate::inventory::requests::RequestTag;
    use crate::inventory::window::WindowBehaviors;
    use crate::level::{DefaultLevel, Level};
    use crate::world::block_entity::ActiveBlockEntities;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;
    use glam::{IVec3, Vec3};

    fn world_with_player() -> (World, Entity) {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(RecipeRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let level = world.spawn(Level::in_memory("inventory_requests", 0)).id();
        world.insert_resource(DefaultLevel(level));
        world.init_resource::<ActiveBlockEntities>();
        world.init_resource::<WindowBehaviors>();
        world.init_resource::<InteractionRules>();
        world.init_resource::<Messages<InventoryRequested>>();
        world.init_resource::<Messages<InventoryResolved>>();
        world.init_resource::<Messages<InventoryActivity>>();
        let player = world
            .spawn((PlayerInventory::default(), Gamemode::Survival, ChunkView::default(), Transform::at(Vec3::new(0.5, 65.6, 0.5))))
            .id();
        (world, player)
    }

    fn stack_of(world: &World, identifier: &str) -> ItemStack {
        ItemStack {
            id: world.resource::<ItemRegistry>().get(identifier).expect(identifier),
            count: 1,
            ..ItemStack::default()
        }
    }

    fn move_to_armor(world: &mut World, player: Entity, identifier: &str) -> InventoryOutcome {
        let stack = stack_of(world, identifier);
        let (source, destination) = {
            let mut inventory = world.get_mut::<PlayerInventory>(player).unwrap();
            inventory.main_mut().set(0, stack);
            let main = SlotRef {
                address: SlotAddress::new(Container::Main, 0),
                stack_id: inventory.main().stack_id(0),
            };
            let armor = SlotRef {
                address: SlotAddress::new(Container::Armor, 0),
                stack_id: inventory.armor().stack_id(0),
            };
            (main, armor)
        };
        let tag: RequestTag = 1;
        world.write_message(InventoryRequested {
            entity: player,
            tag,
            request: InventoryRequest::Stack {
                request_id: -1,
                actions: vec![StackAction::Place { amount: 1, source, destination }],
            },
        });
        world.run_system_once(handle_inventory_requests).unwrap();
        world.resource_mut::<Messages<InventoryResolved>>().drain().next().expect("a result").outcome
    }

    #[test]
    fn a_block_out_of_reach_cannot_be_picked() {
        let (mut world, player) = world_with_player();
        *world.get_mut::<Gamemode>(player).unwrap() = Gamemode::Creative;
        world.write_message(InventoryRequested {
            entity: player,
            tag: 1,
            request: InventoryRequest::PickBlock { position: IVec3::new(0, 64, 100) },
        });
        world.run_system_once(handle_inventory_requests).unwrap();
        let outcome = world.resource_mut::<Messages<InventoryResolved>>().drain().next().expect("a result").outcome;
        assert!(matches!(outcome, InventoryOutcome::Rejected));
    }

    const PICKED: IVec3 = IVec3::new(8, 3, 8);

    fn pick_from(feet: Vec3, set: &[(IVec3, &str)], position: IVec3) -> InventoryOutcome {
        let (mut world, player) = world_with_player();
        let dimension = {
            let blocks = world.resource::<BlockRegistry>();
            let mut dimension = crate::block_edit::tests::flat_dimension(blocks);
            for (cell, name) in set {
                let id = blocks.get_block_id(name).expect(name);
                dimension.set_block((*cell).into(), 0, id);
            }
            dimension
        };
        let level = world.resource::<DefaultLevel>().0;
        world.spawn((dimension, crate::level::InLevel(level)));
        *world.get_mut::<Gamemode>(player).unwrap() = Gamemode::Creative;
        world.get_mut::<Transform>(player).unwrap().position = feet + Vec3::Y * 1.62;
        world.write_message(InventoryRequested {
            entity: player,
            tag: 1,
            request: InventoryRequest::PickBlock { position },
        });
        world.run_system_once(handle_inventory_requests).unwrap();
        world.resource_mut::<Messages<InventoryResolved>>().drain().next().expect("a result").outcome
    }

    #[test]
    fn a_block_is_picked_within_the_pick_range_and_margin_of_the_feet() {
        let below = |distance: f32| PICKED.as_vec3() + Vec3::new(0.0, distance, 0.0);
        assert!(matches!(pick_from(below(13.9), &[], PICKED), InventoryOutcome::Applied(_)));
        assert!(matches!(pick_from(below(14.1), &[], PICKED), InventoryOutcome::Rejected));
    }

    #[test]
    fn a_liquid_cannot_be_picked() {
        let feet = PICKED.as_vec3() + Vec3::new(0.0, 2.0, 0.0);
        let cell = PICKED + IVec3::Y;
        assert!(matches!(pick_from(feet, &[(cell, "minecraft:water")], cell), InventoryOutcome::Rejected));
        assert!(matches!(pick_from(feet, &[(cell, "minecraft:lava")], cell), InventoryOutcome::Rejected));
    }

    #[test]
    fn fire_and_air_cannot_be_picked_but_solid_blocks_can() {
        let feet = PICKED.as_vec3() + Vec3::new(0.0, 2.0, 0.0);
        let cell = PICKED + IVec3::Y;
        assert!(matches!(pick_from(feet, &[(cell, "minecraft:fire")], cell), InventoryOutcome::Rejected));
        assert!(matches!(pick_from(feet, &[(cell, "minecraft:soul_fire")], cell), InventoryOutcome::Rejected));
        assert!(matches!(pick_from(feet, &[], cell), InventoryOutcome::Rejected));
        assert!(matches!(pick_from(feet, &[], PICKED), InventoryOutcome::Applied(_)));
    }

    fn drop_from_slot(world: &mut World, player: Entity, slot: usize, amount: u16) -> InventoryOutcome {
        world.write_message(InventoryRequested {
            entity: player,
            tag: 1,
            request: InventoryRequest::Drop { slot, amount, randomly: false },
        });
        world.run_system_once(handle_inventory_requests).unwrap();
        world.resource_mut::<Messages<InventoryResolved>>().drain().next().expect("a result").outcome
    }

    #[test]
    fn a_hotbar_drop_takes_the_amount_from_the_slot_and_announces_it() {
        let (mut world, player) = world_with_player();
        let stone = ItemStack {
            count: 5,
            ..stack_of(&world, "minecraft:stone")
        };
        world.get_mut::<PlayerInventory>(player).unwrap().main_mut().set(2, stone);
        assert!(matches!(drop_from_slot(&mut world, player, 2, 2), InventoryOutcome::Applied(_)));
        assert_eq!(world.get::<PlayerInventory>(player).unwrap().main().get(2).unwrap().count, 3);
        let dropped: Vec<_> = world.resource_mut::<Messages<InventoryActivity>>().drain().collect();
        assert!(dropped.iter().any(|activity| matches!(activity, InventoryActivity::Dropped { stack, .. } if stack.count == 2)));
    }

    #[test]
    fn a_hotbar_drop_of_more_than_the_slot_holds_is_rejected() {
        let (mut world, player) = world_with_player();
        let stone = ItemStack {
            count: 1,
            ..stack_of(&world, "minecraft:stone")
        };
        world.get_mut::<PlayerInventory>(player).unwrap().main_mut().set(2, stone);
        assert!(matches!(drop_from_slot(&mut world, player, 2, 2), InventoryOutcome::Rejected));
        assert_eq!(world.get::<PlayerInventory>(player).unwrap().main().get(2).unwrap().count, 1);
    }

    #[test]
    fn armor_slots_refuse_items_that_are_not_armor() {
        let (mut world, player) = world_with_player();
        assert!(matches!(move_to_armor(&mut world, player, "minecraft:stone"), InventoryOutcome::Rejected));
        assert!(world.get::<PlayerInventory>(player).unwrap().armor().get(0).is_none_or(|stack| stack.is_empty()));
    }

    #[test]
    fn armor_slots_take_the_piece_that_belongs_to_them() {
        let (mut world, player) = world_with_player();
        assert!(matches!(move_to_armor(&mut world, player, "minecraft:iron_helmet"), InventoryOutcome::Applied(_)));
        assert!(!world.get::<PlayerInventory>(player).unwrap().armor().get(0).unwrap().is_empty());
    }
}
