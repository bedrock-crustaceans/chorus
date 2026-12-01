use super::container::PlayerInventory;
use super::messages::InventoryMessage;
use super::pick::picked_item;
use super::requests::{InventoryOutcome, InventoryRequest, InventoryRequestMessage, InventoryResultMessage};
use super::stack_request::{Applied, Container, RequestRules, SlotAddress, StackAction, apply_with_open};
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::level::Level;
use crate::player::chunk_view::ChunkView;
use crate::player::combat::armor_slot;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::interaction::InteractionRules;
use crate::server_auth::inventory::Inventory;
use crate::server_auth::inventory::container::EnderChest;
use crate::world::block_entity::ActiveBlockEntities;
use crate::world::window::{OpenWindow, WindowBehaviors, WindowSource, commit_window_inventory, note_edit, window_inventory};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Has, Mut, Query, Res, ResMut, SystemSet};
use bevy_ecs::system::SystemParam;
use tracing::debug;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InventorySet {
    Decode,
    Handle,
    Encode,
}

type InventoryActor = (
    &'static mut PlayerInventory,
    &'static Gamemode,
    &'static ChunkView,
    &'static Transform,
    Has<Dead>,
    Option<&'static OpenWindow>,
    Option<&'static mut EnderChest>,
);

#[derive(SystemParam)]
pub struct InventoryRequestParams<'w, 's> {
    requests: MessageReader<'w, 's, InventoryRequestMessage>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    level: Res<'w, Level>,
    block_entities: ResMut<'w, ActiveBlockEntities>,
    windows: Res<'w, WindowBehaviors>,
    rules: Res<'w, InteractionRules>,
    players: Query<'w, 's, InventoryActor>,
    messages: MessageWriter<'w, InventoryMessage>,
    results: MessageWriter<'w, InventoryResultMessage>,
}

pub fn handle_inventory_requests(params: InventoryRequestParams) {
    let InventoryRequestParams {
        mut requests,
        blocks,
        items,
        level,
        mut block_entities,
        windows,
        rules,
        mut players,
        mut messages,
        mut results,
    } = params;
    for message in requests.read() {
        let outcome = match players.get_mut(message.entity) {
            Ok((mut inventory, gamemode, view, transform, dead, window, ender)) if !dead => match &message.request {
                InventoryRequest::SelectSlot { slot } => select_slot(message.entity, &mut inventory, *slot, &mut messages),
                InventoryRequest::PickBlock { position } if !rules.block_reach.contains(transform.position, position.as_vec3(), *gamemode == Gamemode::Creative) => {
                    debug!("pick block at {} refused: out of reach", position);
                    InventoryOutcome::Rejected
                }
                InventoryRequest::PickBlock { position } => pick_block(&mut inventory, *gamemode, view, &level, &blocks, &items, position.to_array()),
                InventoryRequest::Stack { actions } => apply_stack(message.entity, &mut inventory, *gamemode, window, ender, &items, &windows, &mut block_entities, actions, &mut messages),
            },
            _ => {
                debug!(
                    "inventory request {} rejected: player={:?} is dead or missing, request={}",
                    message.tag,
                    message.entity,
                    summary(&message.request)
                );
                InventoryOutcome::Rejected
            }
        };
        results.write(InventoryResultMessage {
            entity: message.entity,
            tag: message.tag,
            outcome,
        });
    }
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

fn select_slot(entity: Entity, inventory: &mut PlayerInventory, slot: u8, messages: &mut MessageWriter<InventoryMessage>) -> InventoryOutcome {
    if !inventory.set_held_slot(slot) {
        debug!("hotbar slot {} refused for {:?}: out of range", slot, entity);
        return InventoryOutcome::Rejected;
    }
    messages.write(InventoryMessage::HeldItemChanged { entity, slot });
    InventoryOutcome::Applied(Applied::default())
}

fn pick_block(inventory: &mut PlayerInventory, gamemode: Gamemode, view: &ChunkView, level: &Level, blocks: &BlockRegistry, items: &ItemRegistry, position: [i32; 3]) -> InventoryOutcome {
    if !gamemode.allows_interaction() {
        debug!("pick block at {:?} refused: gamemode {:?} cannot interact", position, gamemode);
        return InventoryOutcome::Rejected;
    }
    let Some(block_id) = level.get_block(view.dimension, position[0], position[1], position[2], 0) else {
        debug!("pick block at {:?} refused: chunk not loaded", position);
        return InventoryOutcome::Rejected;
    };
    if block_id == blocks.air() {
        debug!("pick block at {:?} refused: air", position);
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

#[allow(clippy::too_many_arguments)]
fn apply_stack(
    entity: Entity,
    inventory: &mut PlayerInventory,
    gamemode: Gamemode,
    window: Option<&OpenWindow>,
    mut ender: Option<Mut<EnderChest>>,
    items: &ItemRegistry,
    windows: &WindowBehaviors,
    block_entities: &mut ActiveBlockEntities,
    actions: &[StackAction],
    messages: &mut MessageWriter<InventoryMessage>,
) -> InventoryOutcome {
    let behavior = window.and_then(|window| windows.get(window.kind)).map(|behavior| &**behavior);
    let window_accepts = behavior.map(|behavior| move |slot: usize, stack: &ItemStack| behavior.accepts(items, slot, stack));
    let armor_accepts = |slot: usize, stack: &ItemStack| stack.count == 1 && armor_slot(items, stack) == Some(slot);
    let rules = RequestRules {
        creative: gamemode == Gamemode::Creative,
        can_drop: gamemode.allows_interaction(),
        max_stack: &|stack| items.max_stack_size(stack.id),
        open_accepts: window_accepts.as_ref().map(|accepts| accepts as &dyn Fn(usize, &ItemStack) -> bool),
        armor_accepts: Some(&armor_accepts),
    };
    let mut open_inventory = window.and_then(|window| window_inventory(&window.source, block_entities, ender.as_deref().map(|chest| &chest.0)));
    let before = open_inventory.clone();

    let applied = match apply_with_open(inventory, open_inventory.as_mut(), actions, &rules) {
        Ok(applied) => applied,
        Err(error) => {
            debug!(
                "item stack request rejected ({:?}): player={:?} gamemode={:?} window={} actions={:?}",
                error,
                entity,
                gamemode,
                window.map_or("none".to_string(), |window| format!("{:?}", window.kind)),
                truncated(format!("{actions:?}"))
            );
            return InventoryOutcome::Rejected;
        }
    };

    for (stack, randomly) in applied.drops.iter().cloned() {
        messages.write(InventoryMessage::Dropped { entity, stack, randomly });
    }
    let held = SlotAddress::new(Container::Main, inventory.held_slot() as usize);
    if applied.touched.contains(&held) {
        messages.write(InventoryMessage::HeldItemChanged { entity, slot: inventory.held_slot() });
    }
    if applied.touched.iter().any(|address| address.container == Container::Open)
        && let (Some(window), Some(edited)) = (window, open_inventory.take())
    {
        let experience = match (&window.source, &before) {
            (WindowSource::Block(key), Some(before)) => taken_from(before, &edited, &applied.touched)
                .filter_map(|(slot, taken)| Some(block_entities.state_of_mut(key)?.experience_on_take(items, slot, &taken)))
                .sum(),
            _ => 0,
        };
        commit_window_inventory(&window.source, block_entities, ender.as_deref_mut().map(|chest| &mut chest.0), edited);
        note_edit(block_entities, &window.source, entity);
        if experience > 0 {
            messages.write(InventoryMessage::ExperienceEarned { entity, amount: experience });
        }
    }
    InventoryOutcome::Applied(applied)
}

fn taken_from<'a>(before: &'a Inventory, after: &'a Inventory, touched: &'a [SlotAddress]) -> impl Iterator<Item = (usize, ItemStack)> + 'a {
    touched.iter().filter(|address| address.container == Container::Open).filter_map(|address| {
        let held = before.get(address.slot).filter(|stack| !stack.is_empty())?;
        let left = after.get(address.slot).filter(|stack| stack.id == held.id).map_or(0, |stack| stack.count);
        (left < held.count).then(|| {
            (
                address.slot,
                ItemStack {
                    count: held.count - left,
                    ..held.clone()
                },
            )
        })
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_summaries_are_cut_on_a_character_boundary() {
        assert_eq!(super::truncated("short".to_string()), "short");
        let long = "\u{e9}".repeat(super::SUMMARY_LIMIT + 10);
        let cut = super::truncated(long);
        assert!(cut.ends_with("..."));
        assert_eq!(cut.chars().count(), super::SUMMARY_LIMIT + 3);
    }

    use super::*;
    use crate::server_auth::inventory::requests::RequestTag;
    use crate::server_auth::inventory::stack_request::SlotRef;
    use crate::world::block_entity::ActiveBlockEntities;
    use crate::world::window::WindowBehaviors;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;
    use glam::{IVec3, Vec3};

    fn world_with_player() -> (World, Entity) {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        world.insert_resource(Level::in_memory("inventory_requests", 0));
        world.init_resource::<ActiveBlockEntities>();
        world.init_resource::<WindowBehaviors>();
        world.init_resource::<InteractionRules>();
        world.init_resource::<Messages<InventoryRequestMessage>>();
        world.init_resource::<Messages<InventoryResultMessage>>();
        world.init_resource::<Messages<InventoryMessage>>();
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
        world.write_message(InventoryRequestMessage {
            entity: player,
            tag,
            request: InventoryRequest::Stack {
                actions: vec![StackAction::Place { amount: 1, source, destination }],
            },
        });
        world.run_system_once(handle_inventory_requests).unwrap();
        world.resource_mut::<Messages<InventoryResultMessage>>().drain().next().expect("a result").outcome
    }

    #[test]
    fn a_block_out_of_reach_cannot_be_picked() {
        let (mut world, player) = world_with_player();
        *world.get_mut::<Gamemode>(player).unwrap() = Gamemode::Creative;
        world.write_message(InventoryRequestMessage {
            entity: player,
            tag: 1,
            request: InventoryRequest::PickBlock { position: IVec3::new(0, 64, 100) },
        });
        world.run_system_once(handle_inventory_requests).unwrap();
        let outcome = world.resource_mut::<Messages<InventoryResultMessage>>().drain().next().expect("a result").outcome;
        assert!(matches!(outcome, InventoryOutcome::Rejected));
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
