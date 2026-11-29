use crate::entity::components::actor_id::ActorId;
use crate::item::item_stack::ItemStack;
use crate::item::recipe::{self, GRID_SIZE};
use crate::level::level::Level;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChangedMessage};
use crate::player::chunk_view::ChunkView;
use crate::player::combat::armor_slot;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::inventory::{ARMOR_SIZE, CURSOR_SIZE, HOTBAR_SIZE, Inventory, MAIN_SIZE, OFFHAND_SIZE, PlayerInventory};
use crate::player::stack_request::{Applied, Container, RequestRules, SlotAddress, SlotRef, StackAction, apply_with_open};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::world::container::{ContainerClosedMessage, ContainerStore, OpenContainer};
use crate::world::furnace::{self, FurnaceKind, FurnaceStore, OpenFurnace, send_furnace_slots};
use crate::world::workbench::{OpenWorkbench, settle_grid};
use bedrock::protocol::ProtoVersionTypes;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::{ContainerOpenPacket, ItemStackResponsePacket, RequestsEntry};
use bedrock::protocol::v662::types::{ActorRuntimeID, ActorUniqueID};
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v712::types::ItemStackResponseContainerInfo;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v898::packets::InteractPacketAction;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v975::packets::{InventorySlotPacket, MobEquipmentPacket};
use bedrock::protocol::v1001::packets::InventoryContentPacket;
use bedrock::protocol::v2168::enums::ItemStackNetResult;
use bedrock::protocol::v2168::types::RedactableString;
use bedrock::protocol::v2193::types::{ItemStackResponseInfo, ItemStackResponseSlotInfo};
use bedrock::protocol::v2225::enums::{ContainerEnumName, ContainerType, ItemStackRequestActionType};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Has, Query, Res, ResMut};
use bevy_ecs::system::SystemParam;
use tracing::debug;

use crate::block::state::block_state::BlockState;

const PLAYER_WINDOW: ContainerID = ContainerID::FIRST;

const PLACEMENT_STATES: [&str; 8] = [
    "facing_direction",
    "minecraft:cardinal_direction",
    "minecraft:facing_direction",
    "open_bit",
    "weirdo_direction",
    "upside_down_bit",
    "top_slot_bit",
    "direction",
];

#[derive(Message, Clone, Debug)]
pub enum InventoryMessage {
    Opened {
        entity: Entity,
        container_id: u32,
    },
    Closed {
        entity: Entity,
        container_id: u32,
    },
    HeldItemChanged {
        entity: Entity,
        slot: u8,
    },
    /// A player threw items out of their inventory. They are already gone from it, whoever reads
    /// this puts them in the world.
    Dropped {
        entity: Entity,
        stack: ItemStack,
        /// Scatter the item in a random direction instead of throwing it where the player looks.
        randomly: bool,
    },
}

type InventoryActor = (
    &'static mut Session,
    &'static mut PlayerInventory,
    &'static ActorId,
    &'static Gamemode,
    &'static ChunkView,
    Has<Dead>,
    Option<&'static OpenContainer>,
    Option<&'static OpenWorkbench>,
    Option<&'static OpenFurnace>,
);

pub fn send_initial_inventory(mut sessions: Query<(&mut Session, &mut PlayerInventory, &ActorId)>, mut state_reader: MessageReader<SessionStateChangedMessage>) {
    for ev in state_reader.read() {
        if ev.to != SessionState::Play {
            continue;
        }

        let Ok((mut session, inventory, actor)) = sessions.get_mut(ev.entity) else {
            continue;
        };

        for container in [ContainerID::INVENTORY, ContainerID::OFFHAND, ContainerID::ARMOR] {
            send_content(&mut session, &inventory, container);
        }

        send_held_item(&mut session, &inventory, actor);
    }
}

#[derive(SystemParam)]
pub struct InventoryPacketsParams<'w, 's> {
    packet_reader: MessageReader<'w, 's, PacketReceivedMessage>,
    blocks: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    level: Res<'w, Level>,
    store: ResMut<'w, ContainerStore>,
    furnaces: ResMut<'w, FurnaceStore>,
    query: Query<'w, 's, InventoryActor>,
    commands: Commands<'w, 's>,
    writer: MessageWriter<'w, InventoryMessage>,
    closed_writer: MessageWriter<'w, ContainerClosedMessage>,
}

pub fn handle_inventory_packets(params: InventoryPacketsParams) {
    let InventoryPacketsParams {
        mut packet_reader,
        blocks,
        items,
        level,
        mut store,
        mut furnaces,
        mut query,
        mut commands,
        mut writer,
        mut closed_writer,
    } = params;
    for ev in packet_reader.read() {
        let Ok((mut session, mut inventory, actor, gamemode, view, dead, open, workbench, furnace)) = query.get_mut(ev.entity) else {
            continue;
        };
        if dead || session.get_state() != SessionState::Play {
            continue;
        }

        match &ev.packet {
            BedrockProtocol::InteractPacket(packet) => {
                if !matches!(packet.action, InteractPacketAction::OpenInventory) {
                    continue;
                }

                debug!("opening inventory for {}", actor.unique_id);

                session.send(BedrockProtocol::ContainerOpenPacket(
                    ContainerOpenPacket {
                        container_id: PLAYER_WINDOW,
                        container_type: ContainerType::Inventory,
                        position: NetworkBlockPosition { x: 0, y: 0, z: 0 },
                        target_actor_id: ActorUniqueID(actor.unique_id),
                    }
                    .into(),
                ));

                writer.write(InventoryMessage::Opened {
                    entity: ev.entity,
                    container_id: PLAYER_WINDOW.0 as u32,
                });
            }
            // the client expects an ACK for every close, otherwise it refuses to open
            // another window afterwards. interesting
            BedrockProtocol::ContainerClosePacket(packet) => {
                let workbench_open = workbench.filter(|workbench| workbench.window == packet.container_id);
                if workbench_open.is_some() {
                    commands.entity(ev.entity).remove::<OpenWorkbench>();
                }
                settle_grid(ev.entity, &mut session, &mut inventory, &items, workbench_open.is_some(), &mut writer);

                if furnace.is_some_and(|furnace| furnace.window == packet.container_id) {
                    commands.entity(ev.entity).remove::<OpenFurnace>();
                }

                if let Some(open) = open.filter(|open| open.window == packet.container_id) {
                    commands.entity(ev.entity).remove::<OpenContainer>();
                    closed_writer.write(ContainerClosedMessage {
                        entity: ev.entity,
                        dimension: open.dimension,
                        position: open.position,
                    });
                }

                session.send(BedrockProtocol::ContainerClosePacket(
                    ContainerClosePacket {
                        container_id: packet.container_id,
                        container_type: packet.container_type.clone(),
                        server_initiated_close: false,
                    }
                    .into(),
                ));

                writer.write(InventoryMessage::Closed {
                    entity: ev.entity,
                    container_id: packet.container_id.0 as u32,
                });
            }
            BedrockProtocol::MobEquipmentPacket(packet) => {
                // the offhand uses the same packet, only the main inventory changes the held slot
                if !matches!(packet.container_id, ContainerID::INVENTORY) {
                    continue;
                }

                let slot = packet.selected_slot as u8;
                if !inventory.set_held_slot(slot) {
                    send_held_item(&mut session, &inventory, actor);
                    continue;
                }

                writer.write(InventoryMessage::HeldItemChanged { entity: ev.entity, slot });

                let claimed = ItemStack::from_network(
                    packet.item.id,
                    packet.item.stack_size,
                    packet.item.aux_value,
                    packet.item.block_runtime_id as i32,
                    &packet.item.user_data_buffer,
                );

                let held = inventory.held_item().clone();
                let matches_held = if claimed.is_empty() {
                    held.is_empty()
                } else {
                    claimed.count == held.count && claimed.is_same(&held)
                };
                if !matches_held {
                    send_held_item(&mut session, &inventory, actor);
                }
            }
            // middle click - the client asks the server to hand it the block it is looking at
            BedrockProtocol::BlockPickRequestPacket(packet) => {
                if !gamemode.allows_interaction() {
                    continue;
                }
                let position = &packet.position;
                let Some(block_id) = level.get_block(view.dimension, position.x, position.y, position.z, 0) else {
                    continue;
                };

                if Some(block_id) == blocks.get_block_id("minecraft:air") {
                    continue;
                }

                let Some(item) = picked_item(&blocks, &items, block_id) else {
                    debug!("no item for block {}", block_id);
                    continue;
                };

                // only creative players get a stack they do not own yet
                let allow_new = *gamemode == Gamemode::Creative;
                if !inventory.pick_item(item, allow_new) {
                    continue;
                }

                send_content(&mut session, &inventory, ContainerID::INVENTORY);
                send_held_item(&mut session, &inventory, actor);
            }
            BedrockProtocol::ItemStackRequestPacket(packet) => {
                let smelting = items.smelting();
                let furnace_accepts = furnace.map(|furnace| {
                    let kind = furnace.kind;
                    move |slot: usize, stack: &ItemStack| furnace::accepts(kind, smelting, slot, stack)
                });
                let armor_accepts = |slot: usize, stack: &ItemStack| stack.count == 1 && items.identifier(stack.id).is_some_and(|identifier| armor_slot(identifier) == Some(slot));
                let rules = RequestRules {
                    creative: *gamemode == Gamemode::Creative,
                    can_drop: gamemode.allows_interaction(),
                    max_stack: &|stack| items.max_stack_size(stack.id),
                    open_accepts: furnace_accepts.as_ref().map(|accepts| accepts as &dyn Fn(usize, &ItemStack) -> bool),
                    armor_accepts: Some(&armor_accepts),
                };
                let mut responses = Vec::with_capacity(packet.requests.len());
                let mut rejected = false;
                let mut changed_open = false;
                let key = open.map(OpenContainer::key);
                let furnace_key = furnace.map(OpenFurnace::key);
                let mut open_inventory = match (key.as_ref(), furnace_key.as_ref()) {
                    (Some(key), _) => store.get_mut(key),
                    (None, Some(key)) => furnaces.inventory_mut(key),
                    (None, None) => None,
                };
                let open_window = match (open_inventory.is_some(), furnace) {
                    (false, _) => None,
                    (true, Some(furnace)) if key.is_none() => Some(OpenWindow::Furnace(furnace.kind)),
                    (true, _) => open_inventory.as_deref().map(|inventory| OpenWindow::Chest(inventory.size())),
                };

                for request in &packet.requests {
                    let Some((actions, layout)) = convert_request(&items, request, open_window, workbench.is_some()) else {
                        debug!("unsupported item stack request {} from {}", request.client_request_id, actor.unique_id);
                        rejected = true;
                        responses.push(error_response(request.client_request_id));
                        continue;
                    };

                    match apply_with_open(&mut inventory, open_inventory.as_deref_mut(), &actions, &rules) {
                        Ok(applied) => {
                            changed_open |= applied.touched.iter().any(|address| address.container == Container::Open);
                            for (stack, randomly) in applied.drops.iter().cloned() {
                                writer.write(InventoryMessage::Dropped { entity: ev.entity, stack, randomly });
                            }
                            let held = SlotAddress::new(Container::Main, inventory.held_slot() as usize);
                            if applied.touched.contains(&held) {
                                writer.write(InventoryMessage::HeldItemChanged {
                                    entity: ev.entity,
                                    slot: inventory.held_slot(),
                                });
                            }
                            responses.push(success_response(&inventory, open_inventory.as_deref(), request.client_request_id, &applied, &layout));
                        }
                        Err(error) => {
                            debug!("rejecting item stack request {} from {}: {:?}", request.client_request_id, actor.unique_id, error);
                            rejected = true;
                            responses.push(error_response(request.client_request_id));
                        }
                    }
                }

                if !responses.is_empty() {
                    session.send(BedrockProtocol::ItemStackResponsePacket(ItemStackResponsePacket { responses }.into()));
                }
                if rejected {
                    resync(&mut session, &inventory);
                    send_grid(&mut session, &inventory, workbench.is_some());
                    if let (Some(open), Some(contents)) = (open, open_inventory.as_deref()) {
                        send_inventory(&mut session, contents, open.window, ContainerEnumName::LevelEntityContainer);
                    }
                    if let (Some(furnace), Some(state)) = (furnace, furnace_key.as_ref().and_then(|key| furnaces.get(key))) {
                        send_furnace_slots(&mut session, furnace.window, furnace.kind, state);
                    }
                }
                if changed_open {
                    match (key, furnace_key) {
                        (Some(key), _) => store.mark_changed(key, ev.entity),
                        (None, Some(key)) => furnaces.mark_edited(key, ev.entity),
                        (None, None) => {}
                    }
                }
            }
            _ => {}
        }
    }
}

type SlotLayout = Vec<(SlotAddress, FullContainerName<BedrockProtocol>, i8)>;

#[derive(Clone, Copy)]
enum OpenWindow {
    Chest(usize),
    Furnace(FurnaceKind),
}

#[derive(Clone, Copy)]
struct Window {
    open: Option<OpenWindow>,
    workbench: bool,
}

fn convert_request(items: &ItemRegistry, request: &RequestsEntry<BedrockProtocol>, open: Option<OpenWindow>, workbench: bool) -> Option<(Vec<StackAction>, SlotLayout)> {
    let window = Window { open, workbench };
    let mut layout = SlotLayout::new();
    let mut actions = Vec::with_capacity(request.actions.len());

    for action in &request.actions {
        #[allow(deprecated)]
        if matches!(action, ItemStackRequestActionType::CraftResults { .. }) {
            continue;
        }
        actions.push(convert_action(items, action, window, &mut layout)?);
    }

    (!actions.is_empty()).then_some((actions, layout))
}

fn convert_action(items: &ItemRegistry, action: &ItemStackRequestActionType<BedrockProtocol>, window: Window, layout: &mut SlotLayout) -> Option<StackAction> {
    Some(match action {
        ItemStackRequestActionType::Take { amount, source, destination } => StackAction::Take {
            amount: amount_of(*amount)?,
            source: slot_ref(source, window, layout)?,
            destination: slot_ref(destination, window, layout)?,
        },
        ItemStackRequestActionType::Place { amount, source, destination } => StackAction::Place {
            amount: amount_of(*amount)?,
            source: slot_ref(source, window, layout)?,
            destination: slot_ref(destination, window, layout)?,
        },
        ItemStackRequestActionType::Swap { source, destination } => StackAction::Swap {
            source: slot_ref(source, window, layout)?,
            destination: slot_ref(destination, window, layout)?,
        },
        ItemStackRequestActionType::Drop { amount, source, randomly } => StackAction::Drop {
            amount: amount_of(*amount)?,
            source: slot_ref(source, window, layout)?,
            randomly: *randomly,
        },
        ItemStackRequestActionType::Destroy { amount, source } => StackAction::Destroy {
            amount: amount_of(*amount)?,
            source: slot_ref(source, window, layout)?,
        },
        ItemStackRequestActionType::Consume { amount, source } => StackAction::Consume {
            amount: amount_of(*amount)?,
            source: slot_ref(source, window, layout)?,
        },
        ItemStackRequestActionType::CraftRecipe {
            recipe_network_id,
            number_of_requested_crafts,
        } => StackAction::CraftRecipe {
            recipe: items.recipe(*recipe_network_id)?.clone(),
            times: amount_of(*number_of_requested_crafts)?,
        },
        ItemStackRequestActionType::CraftCreative { creative_item_network_id, .. } => StackAction::CraftCreative {
            item: items.creative_item(*creative_item_network_id)?,
        },
        _ => return None,
    })
}

fn amount_of(amount: i8) -> Option<u16> {
    u16::try_from(amount).ok().filter(|amount| *amount > 0)
}

fn slot_ref(info: &<BedrockProtocol as ProtoVersionTypes>::ItemStackRequestSlotInfo, window: Window, layout: &mut SlotLayout) -> Option<SlotRef> {
    let address = slot_address(&info.container_name, info.slot, window)?;
    layout.push((address, info.container_name.clone(), info.slot));

    Some(SlotRef { address, stack_id: info.raw_id })
}

/// Maps a request's container and slot onto the player's inventories. The hotbar is the first nine
/// slots of the main inventory, so the containers that cover it share the same indices.
fn slot_address(container: &FullContainerName<BedrockProtocol>, slot: i8, window: Window) -> Option<SlotAddress> {
    let slot = usize::try_from(slot).ok()?;
    let has_open = window.open.is_some();
    if let Some(OpenWindow::Furnace(kind)) = window.open
        && let Some(index) = kind.slot_of(&container.container, slot)
    {
        return Some(SlotAddress::new(Container::Open, index));
    }
    let (container, range) = match container.container {
        ContainerEnumName::HotbarContainer => (Container::Main, 0..HOTBAR_SIZE),
        ContainerEnumName::InventoryContainer => (Container::Main, HOTBAR_SIZE..MAIN_SIZE),
        ContainerEnumName::CombinedHotbarAndInventoryContainer => (Container::Main, 0..MAIN_SIZE),
        ContainerEnumName::ArmorContainer => (Container::Armor, 0..ARMOR_SIZE),
        ContainerEnumName::OffhandContainer => (Container::Offhand, 0..OFFHAND_SIZE),
        ContainerEnumName::CursorContainer => (Container::Cursor, 0..CURSOR_SIZE),
        ContainerEnumName::LevelEntityContainer if let Some(OpenWindow::Chest(size)) = window.open => (Container::Open, 0..size),
        ContainerEnumName::CraftingInputContainer if !has_open => return recipe::grid_slot(slot, window.workbench).map(|slot| SlotAddress::new(Container::Crafting, slot)),
        ContainerEnumName::CreatedOutputContainer => return Some(SlotAddress::new(Container::CreatedOutput, 0)),
        _ => return None,
    };

    range.contains(&slot).then_some(SlotAddress::new(container, slot))
}

fn error_response(client_request_id: i32) -> ItemStackResponseInfo<BedrockProtocol> {
    ItemStackResponseInfo {
        result: ItemStackNetResult::Error,
        client_request_id,
        containers: None,
    }
}

/// Tells the client what every touched slot holds now, with the stack ids it must expect next.
fn success_response(inventory: &PlayerInventory, open: Option<&Inventory>, client_request_id: i32, applied: &Applied, layout: &SlotLayout) -> ItemStackResponseInfo<BedrockProtocol> {
    let mut containers: Vec<ItemStackResponseContainerInfo<BedrockProtocol>> = Vec::new();

    for address in &applied.touched {
        let Some((_, name, requested)) = layout.iter().find(|(known, _, _)| known == address) else {
            continue;
        };
        let (stack, stack_id) = stack_at(inventory, open, *address);
        let info = ItemStackResponseSlotInfo {
            requested_slot: *requested,
            slot: *requested,
            amount: stack.count.min(i8::MAX as u16) as i8,
            item_stack_net_id: (!stack.is_empty()).then_some(stack_id),
            custom_name: RedactableString {
                unredacted: String::new(),
                redacted: None,
            },
            durability_correction: 0,
        };

        match containers
            .iter_mut()
            .find(|known| std::mem::discriminant(&known.container_name.container) == std::mem::discriminant(&name.container))
        {
            Some(known) => known.slots.push(info),
            None => containers.push(ItemStackResponseContainerInfo {
                container_name: name.clone(),
                slots: vec![info],
            }),
        }
    }

    ItemStackResponseInfo {
        result: ItemStackNetResult::Success,
        client_request_id,
        containers: Some(containers),
    }
}

fn stack_at(inventory: &PlayerInventory, open: Option<&Inventory>, address: SlotAddress) -> (ItemStack, i32) {
    let container = match address.container {
        Container::Main => inventory.main(),
        Container::Armor => inventory.armor(),
        Container::Offhand => inventory.offhand(),
        Container::Open => open.unwrap_or(inventory.cursor()),
        Container::Crafting => inventory.craft(),
        Container::Cursor | Container::CreatedOutput => inventory.cursor(),
    };

    (container.get(address.slot).cloned().unwrap_or_else(ItemStack::air), container.stack_id(address.slot))
}

pub(crate) fn resync(session: &mut Session, inventory: &PlayerInventory) {
    for container in [ContainerID::INVENTORY, ContainerID::OFFHAND, ContainerID::ARMOR] {
        send_content(session, inventory, container);
    }

    let cursor = inventory.cursor();
    let item = cursor.get(0).cloned().unwrap_or_else(ItemStack::air);
    session.send(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: ContainerID::PLAYER_ONLY_UI.0 as u32,
            slot: 0,
            container_name_data: Some(FullContainerName {
                container: ContainerEnumName::CursorContainer,
                dynamic_id: None,
            }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| cursor.stack_id(0))),
        }
        .into(),
    ));
}

/// Resolves the item a block hands out when it is picked. Block and item share the identifier.
pub(crate) fn picked_item(blocks: &BlockRegistry, items: &ItemRegistry, block_id: i32) -> Option<ItemStack> {
    let permutation = blocks.get_permutation(block_id)?;
    let identifier = permutation.get_identifier();
    let identifier = identifier
        .strip_prefix("minecraft:lit_")
        .map(|rest| format!("minecraft:{rest}"))
        .filter(|unlit| items.get(unlit).is_some())
        .unwrap_or_else(|| identifier.to_string());
    let id = items.get(&identifier)?;
    let block_runtime_id = if identifier == crate::block::block_id::BED {
        0
    } else {
        let kept: Vec<(&str, BlockState)> = permutation
            .get_states()
            .iter()
            .filter(|(name, _)| !PLACEMENT_STATES.contains(&name.as_ref()))
            .map(|(name, value)| (name.as_ref(), value.clone()))
            .collect();
        blocks.get_block_id_with_states(&identifier, &kept).or_else(|| blocks.get_block_id(&identifier)).unwrap_or(block_id)
    };

    Some(ItemStack {
        id,
        count: 1,
        meta: 0,
        block_runtime_id,
        data: None,
    })
}

/// Tells the client what the crafting grid holds. The grid is part of the cursor's UI container.
pub(crate) fn send_grid(session: &mut Session, inventory: &PlayerInventory, workbench: bool) {
    for slot in 0..GRID_SIZE {
        let in_small_grid = slot % recipe::GRID_WIDTH < recipe::SMALL_GRID_WIDTH && slot / recipe::GRID_WIDTH < recipe::SMALL_GRID_WIDTH;
        if !workbench && !in_small_grid {
            continue;
        }

        let item = inventory.craft().get(slot).cloned().unwrap_or_else(ItemStack::air);
        session.send(BedrockProtocol::InventorySlotPacket(
            InventorySlotPacket {
                container_id: ContainerID::PLAYER_ONLY_UI.0 as u32,
                slot: recipe::client_slot(slot, workbench) as u32,
                container_name_data: Some(FullContainerName {
                    container: ContainerEnumName::CraftingInputContainer,
                    dynamic_id: None,
                }),
                storage_item: Some(ItemStack::air().to_descriptor(None)),
                item: item.to_descriptor((!item.is_empty()).then(|| inventory.craft().stack_id(slot))),
            }
            .into(),
        ));
    }
}

pub(crate) fn send_slot(session: &mut Session, inventory: &PlayerInventory, container: ContainerID, slot: usize) {
    let source = container_of(inventory, &container);
    let item = source.get(slot).cloned().unwrap_or_else(ItemStack::air);
    session.send(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: container.0 as u32,
            slot: slot as u32,
            container_name_data: Some(FullContainerName {
                container: ContainerEnumName::AnvilInputContainer,
                dynamic_id: None,
            }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| source.stack_id(slot))),
        }
        .into(),
    ));
}

pub(crate) fn send_content(session: &mut Session, inventory: &PlayerInventory, container: ContainerID) {
    send_inventory(session, container_of(inventory, &container), container, ContainerEnumName::AnvilInputContainer);
}

pub(crate) fn send_inventory(session: &mut Session, inventory: &Inventory, container: ContainerID, name: ContainerEnumName) {
    let slots = (0..inventory.size())
        .map(|slot| {
            let item = inventory.get(slot).cloned().unwrap_or_else(ItemStack::air);
            item.to_descriptor((!item.is_empty()).then(|| inventory.stack_id(slot)))
        })
        .collect();

    session.send(BedrockProtocol::InventoryContentPacket(
        InventoryContentPacket {
            inventory_id: container.0 as u32,
            slots,
            container_name_data: FullContainerName { container: name, dynamic_id: None },
            storage_item: ItemStack::air().to_descriptor(None),
        }
        .into(),
    ));
}

fn send_held_item(session: &mut Session, inventory: &PlayerInventory, actor: &ActorId) {
    let held_slot = inventory.held_slot() as i8;

    session.send(BedrockProtocol::MobEquipmentPacket(
        MobEquipmentPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            item: inventory.held_item().to_descriptor(None),
            slot: held_slot,
            selected_slot: held_slot,
            container_id: ContainerID::INVENTORY,
        }
        .into(),
    ));
}

fn container_of<'a>(inventory: &'a PlayerInventory, container: &ContainerID) -> &'a Inventory {
    match *container {
        ContainerID::OFFHAND => inventory.offhand(),
        ContainerID::ARMOR => inventory.armor(),
        _ => inventory.main(),
    }
}
