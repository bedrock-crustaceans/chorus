use crate::entity::components::actor_id::ActorId;
use crate::inventory::stack_request::{Applied, Container, SlotAddress, SlotRef, StackAction};
use crate::inventory::window::{OpenWindow, WindowBehavior, WindowBehaviors, WindowCloseRequested, window_inventory};
use crate::inventory::{
    ARMOR_SIZE, CURSOR_SIZE, CraftOffers, EnderChest, HOTBAR_SIZE, Inventory, InventoryActivity, InventoryChanged, InventoryOutcome, InventoryRequest, InventoryRequested, InventoryResolved,
    MAIN_SIZE, OFFHAND_SIZE, PlayerInventory, RequestTag, WindowScratch,
};
use crate::item::item_stack::ItemStack;
use crate::item::recipe::{self, GRID_SIZE};
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::player::health::Dead;
use crate::player::wear::{ItemWorn, WearTarget};
use crate::protocol::ProtoVersionTypes;
use crate::protocol::{BedrockProtocol, PacketReceived, in_arrival_order};
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::server::ServerState;
use crate::world::block_entity::ActiveBlockEntities;
use crate::world::chunks::net::ClientWorldState;
use crate::world::workbench::OpenWorkbench;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::BlockPickRequestPacket;
use bedrock::protocol::v662::packets::ContainerOpenPacket;
use bedrock::protocol::v662::packets::ItemStackRequestPacket;
use bedrock::protocol::v662::packets::ItemStackResponsePacket;
use bedrock::protocol::v662::packets::PlayerHotbarPacket;
use bedrock::protocol::v662::packets::RequestsEntry;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v662::types::InventoryTransactionData;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v712::types::ItemStackResponseContainerInfo;
use bedrock::protocol::v729::types::FullContainerName;
use bedrock::protocol::v898::packets::InteractPacket;
use bedrock::protocol::v898::packets::InteractPacketAction;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v975::packets::InventorySlotPacket;
use bedrock::protocol::v975::packets::MobEquipmentPacket;
use bedrock::protocol::v1001::packets::InventoryContentPacket;
use bedrock::protocol::v1001::types::InventorySourceKind;
use bedrock::protocol::v2168::enums::ItemStackNetResult;
use bedrock::protocol::v2168::types::RedactableString;
use bedrock::protocol::v2193::packets::InventoryTransactionPacket;
use bedrock::protocol::v2193::types::ItemStackResponseInfo;
use bedrock::protocol::v2193::types::ItemStackResponseSlotInfo;
use bedrock::protocol::v2259::enums::ContainerEnumName;
use bedrock::protocol::v2259::enums::ContainerType;
use bedrock::protocol::v2259::enums::ItemStackRequestActionType;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Has, Local, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use glam::IVec3;
use std::collections::HashMap;
use tracing::debug;

const PLAYER_WINDOW: ContainerID = ContainerID::FIRST;
const MAX_STACK_REQUESTS_PER_PACKET: usize = 64;
const MAX_ACTIONS_PER_STACK_REQUEST: usize = 256;

type InventoryActor = (
    &'static mut Session,
    &'static mut PlayerInventory,
    &'static ActorId,
    Has<Dead>,
    Option<&'static OpenWorkbench>,
    Option<&'static OpenWindow>,
    Option<&'static EnderChest>,
    Option<&'static WindowScratch>,
    Option<&'static CraftOffers>,
);

pub fn send_changed_inventories(
    mut reader: MessageReader<InventoryChanged>,
    server: Res<ServerState>,
    mut players: Query<(&mut Session, &PlayerInventory, Option<&ClientWorldState>)>,
    mut deferred: Local<Vec<Entity>>,
) {
    let tick = server.tick();
    let mut due: Vec<(Entity, bool)> = std::mem::take(&mut *deferred).into_iter().map(|entity| (entity, true)).collect();
    for message in reader.read() {
        if !due.iter().any(|(entity, _)| *entity == message.entity) {
            due.push((message.entity, false));
        }
    }
    for (entity, was_deferred) in due {
        let Ok((mut session, inventory, world_state)) = players.get_mut(entity) else {
            continue;
        };
        if world_state.is_some_and(|state| state.is_loading(tick)) {
            deferred.push(entity);
            continue;
        }
        resync(&mut session, inventory);
        if was_deferred {
            send_held_item(&mut session, inventory);
        }
    }
}

pub fn send_initial_inventory(mut sessions: Query<(&mut Session, &mut PlayerInventory)>, mut state_reader: MessageReader<SessionStateChanged>) {
    for ev in state_reader.read() {
        if ev.to != SessionState::Play {
            continue;
        }

        let Ok((mut session, inventory)) = sessions.get_mut(ev.entity) else {
            continue;
        };

        for container in [ContainerID::INVENTORY, ContainerID::OFFHAND, ContainerID::ARMOR] {
            send_content(&mut session, &inventory, container);
        }

        send_held_item(&mut session, &inventory);
    }
}

enum PendingReply {
    SelectSlot,
    Drop { slot: usize },
    PickBlock,
    Stack { client_request_id: i32, layout: SlotLayout },
}

#[derive(Resource, Default)]
pub struct InventoryReplies {
    next_tag: RequestTag,
    pending: HashMap<RequestTag, (Entity, PendingReply)>,
}

impl InventoryReplies {
    fn register(&mut self, entity: Entity, reply: PendingReply) -> RequestTag {
        self.next_tag += 1;
        self.pending.insert(self.next_tag, (entity, reply));
        self.next_tag
    }
}

#[derive(SystemParam)]
pub struct InventoryPacketsParams<'w, 's> {
    interactions: MessageReader<'w, 's, PacketReceived<InteractPacket<BedrockProtocol>>>,
    closes: MessageReader<'w, 's, PacketReceived<ContainerClosePacket<BedrockProtocol>>>,
    equipment: MessageReader<'w, 's, PacketReceived<MobEquipmentPacket<BedrockProtocol>>>,
    transactions: MessageReader<'w, 's, PacketReceived<InventoryTransactionPacket<BedrockProtocol>>>,
    picks: MessageReader<'w, 's, PacketReceived<BlockPickRequestPacket<BedrockProtocol>>>,
    stack_requests: MessageReader<'w, 's, PacketReceived<ItemStackRequestPacket<BedrockProtocol>>>,
    items: Res<'w, ItemRegistry>,
    recipes: Res<'w, RecipeRegistry>,
    block_entities: Res<'w, ActiveBlockEntities>,
    windows: Res<'w, WindowBehaviors>,
    replies: ResMut<'w, InventoryReplies>,
    query: Query<'w, 's, InventoryActor>,
    messages: MessageWriter<'w, InventoryActivity>,
    close_requests: MessageWriter<'w, WindowCloseRequested>,
    requests: MessageWriter<'w, InventoryRequested>,
}

enum InventoryPacket<'a> {
    Interact(&'a InteractPacket<BedrockProtocol>),
    Close(&'a ContainerClosePacket<BedrockProtocol>),
    Equipment(&'a MobEquipmentPacket<BedrockProtocol>),
    Transaction(&'a InventoryTransactionPacket<BedrockProtocol>),
    Pick(&'a BlockPickRequestPacket<BedrockProtocol>),
    Stack(&'a ItemStackRequestPacket<BedrockProtocol>),
}

pub fn decode_inventory_requests(params: InventoryPacketsParams) {
    let InventoryPacketsParams {
        mut interactions,
        mut closes,
        mut equipment,
        mut transactions,
        mut picks,
        mut stack_requests,
        items,
        recipes,
        block_entities,
        windows,
        mut replies,
        mut query,
        mut messages,
        mut close_requests,
        mut requests,
    } = params;
    let received: Vec<(u64, (Entity, InventoryPacket))> = interactions
        .read()
        .map(|ev| (ev.sequence, (ev.entity, InventoryPacket::Interact(&ev.packet))))
        .chain(closes.read().map(|ev| (ev.sequence, (ev.entity, InventoryPacket::Close(&ev.packet)))))
        .chain(equipment.read().map(|ev| (ev.sequence, (ev.entity, InventoryPacket::Equipment(&ev.packet)))))
        .chain(
            transactions
                .read()
                .filter(|ev| matches!(ev.packet.data, InventoryTransactionData::Normal))
                .map(|ev| (ev.sequence, (ev.entity, InventoryPacket::Transaction(&ev.packet)))),
        )
        .chain(picks.read().map(|ev| (ev.sequence, (ev.entity, InventoryPacket::Pick(&ev.packet)))))
        .chain(stack_requests.read().map(|ev| (ev.sequence, (ev.entity, InventoryPacket::Stack(&ev.packet)))))
        .collect();
    for (entity, packet) in in_arrival_order(received) {
        let Ok((mut session, inventory, actor, dead, workbench, window, ender, scratch, offers)) = query.get_mut(entity) else {
            continue;
        };
        if dead || session.get_state() != SessionState::Play {
            debug!("inventory packet dropped: player={:?} dead={} state={:?}", entity, dead, session.get_state());
            continue;
        }

        match packet {
            InventoryPacket::Interact(packet) => {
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

                messages.write(InventoryActivity::Opened {
                    entity,
                    container_id: PLAYER_WINDOW.0 as u32,
                });
            }
            InventoryPacket::Close(packet) => {
                close_requests.write(WindowCloseRequested {
                    entity,
                    window: packet.container_id.0 as u32,
                });
                session.send(BedrockProtocol::ContainerClosePacket(
                    ContainerClosePacket {
                        container_id: packet.container_id,
                        container_type: packet.container_type.clone(),
                        server_initiated_close: false,
                    }
                    .into(),
                ));
            }
            InventoryPacket::Equipment(packet) => {
                if !matches!(packet.container_id, ContainerID::INVENTORY) {
                    debug!("equipment packet dropped: player={:?} container {:?} is not the inventory", entity, packet.container_id);
                    continue;
                }
                let tag = replies.register(entity, PendingReply::SelectSlot);
                requests.write(InventoryRequested {
                    entity,
                    tag,
                    request: InventoryRequest::SelectSlot { slot: packet.selected_slot as u8 },
                });
            }
            InventoryPacket::Transaction(packet) => {
                let Some(drop) = hotbar_drop(packet) else {
                    debug!("normal inventory transaction ignored: player={:?} actions={}", entity, packet.actions.len());
                    continue;
                };
                if !drop.matches(&inventory) {
                    debug!("hotbar drop rejected: player={:?} slot={} amount={} item={}", entity, drop.slot, drop.amount, drop.item);
                    resync(&mut session, &inventory);
                    send_slot(&mut session, &inventory, ContainerID::INVENTORY, drop.slot);
                    continue;
                }
                let tag = replies.register(entity, PendingReply::Drop { slot: drop.slot });
                requests.write(InventoryRequested {
                    entity,
                    tag,
                    request: InventoryRequest::Drop {
                        slot: drop.slot,
                        amount: drop.amount,
                        randomly: drop.randomly,
                    },
                });
            }
            InventoryPacket::Pick(packet) => {
                let tag = replies.register(entity, PendingReply::PickBlock);
                requests.write(InventoryRequested {
                    entity,
                    tag,
                    request: InventoryRequest::PickBlock {
                        position: IVec3::new(packet.position.x, packet.position.y, packet.position.z),
                    },
                });
            }
            InventoryPacket::Stack(packet) => {
                let behavior = window.and_then(|window| windows.get(window.kind)).map(|behavior| &**behavior);
                let open_inventory =
                    window.and_then(|window| window_inventory(&window.source, &block_entities, window.source.personal(ender.map(|chest| &chest.0), scratch.map(|scratch| &scratch.0))));
                let open_layout = open_inventory.as_ref().and(behavior);
                let mut rejected = Vec::new();

                if packet.requests.len() > MAX_STACK_REQUESTS_PER_PACKET {
                    debug!("item stack packet dropped: player={:?} sent {} requests", entity, packet.requests.len());
                    resync(&mut session, &inventory);
                    send_held_item(&mut session, &inventory);
                    continue;
                }

                for request in &packet.requests {
                    if request.actions.len() > MAX_ACTIONS_PER_STACK_REQUEST {
                        debug!("item stack request {} dropped: player={:?} sent {} actions", request.client_request_id, entity, request.actions.len());
                        rejected.push(error_response(request.client_request_id));
                        continue;
                    }
                    let Some((actions, layout)) = convert_request(&items, &recipes, request, open_layout, offers, workbench.is_some()) else {
                        debug!(
                            "item stack request {} dropped: player={:?} not convertible, {} actions [{}] window={} workbench={}",
                            request.client_request_id,
                            entity,
                            request.actions.len(),
                            action_names(request),
                            window.map_or("none".to_string(), |window| format!("{:?}", window.kind)),
                            workbench.is_some()
                        );
                        rejected.push(error_response(request.client_request_id));
                        continue;
                    };
                    let tag = replies.register(
                        entity,
                        PendingReply::Stack {
                            client_request_id: request.client_request_id,
                            layout,
                        },
                    );
                    requests.write(InventoryRequested {
                        entity,
                        tag,
                        request: InventoryRequest::Stack {
                            request_id: request.client_request_id,
                            actions,
                        },
                    });
                }

                if !rejected.is_empty() {
                    session.send(BedrockProtocol::ItemStackResponsePacket(ItemStackResponsePacket { responses: rejected }.into()));
                    resync(&mut session, &inventory);
                    send_grid(&mut session, &inventory, workbench.is_some());
                    send_held_item(&mut session, &inventory);
                }
            }
        }
    }
}

type ResultActor = (
    &'static mut Session,
    &'static PlayerInventory,
    Option<&'static OpenWorkbench>,
    Option<&'static OpenWindow>,
    Option<&'static EnderChest>,
    Option<&'static WindowScratch>,
);

pub fn send_inventory_results(
    mut reader: MessageReader<InventoryResolved>,
    mut replies: ResMut<InventoryReplies>,
    windows: Res<WindowBehaviors>,
    block_entities: Res<ActiveBlockEntities>,
    mut players: Query<ResultActor>,
) {
    let mut batches: Vec<(Entity, Vec<ItemStackResponseInfo<BedrockProtocol>>, bool)> = Vec::new();
    for result in reader.read() {
        let Some((_, reply)) = replies.pending.remove(&result.tag) else {
            continue;
        };
        let Ok((mut session, inventory, _workbench, window, ender, scratch)) = players.get_mut(result.entity) else {
            continue;
        };
        match (reply, &result.outcome) {
            (PendingReply::SelectSlot, InventoryOutcome::Applied(_)) => {}
            (PendingReply::SelectSlot, InventoryOutcome::Rejected) => {
                debug!("hotbar selection rejected, held item resent: player={:?}", result.entity);
                send_held_item(&mut session, inventory)
            }
            (PendingReply::Drop { slot }, InventoryOutcome::Applied(_)) => send_slot(&mut session, inventory, ContainerID::INVENTORY, slot),
            (PendingReply::Drop { slot }, InventoryOutcome::Rejected) => {
                debug!("hotbar drop rejected: player={:?} slot={}", result.entity, slot);
                resync(&mut session, inventory);
                send_slot(&mut session, inventory, ContainerID::INVENTORY, slot);
            }
            (PendingReply::PickBlock, InventoryOutcome::Applied(_)) => {
                send_content(&mut session, inventory, ContainerID::INVENTORY);
                send_held_item(&mut session, inventory);
            }
            (PendingReply::PickBlock, InventoryOutcome::Rejected) => debug!("pick block rejected: player={:?}", result.entity),
            (PendingReply::Stack { client_request_id, layout }, outcome) => {
                let (response, rejected) = match outcome {
                    InventoryOutcome::Applied(applied) => {
                        let open = window.and_then(|window| window_inventory(&window.source, &block_entities, window.source.personal(ender.map(|chest| &chest.0), scratch.map(|scratch| &scratch.0))));
                        (success_response(inventory, open.as_ref(), client_request_id, applied, &layout), false)
                    }
                    InventoryOutcome::Rejected => (error_response(client_request_id), true),
                };
                match batches.iter_mut().find(|(entity, ..)| *entity == result.entity) {
                    Some((_, responses, failed)) => {
                        responses.push(response);
                        *failed |= rejected;
                    }
                    None => batches.push((result.entity, vec![response], rejected)),
                }
            }
        }
    }

    for (entity, responses, rejected) in batches {
        let Ok((mut session, inventory, workbench, window, ender, scratch)) = players.get_mut(entity) else {
            continue;
        };
        session.send(BedrockProtocol::ItemStackResponsePacket(ItemStackResponsePacket { responses }.into()));
        if !rejected {
            continue;
        }
        debug!(
            "item stack request rejected, inventory, grid, held slot {} and cursor resent: player={:?}",
            inventory.held_slot(),
            entity
        );
        resync(&mut session, inventory);
        send_grid(&mut session, inventory, workbench.is_some());
        send_held_item(&mut session, inventory);
        let behavior = window.and_then(|window| windows.get(window.kind));
        let open = window.and_then(|window| window_inventory(&window.source, &block_entities, window.source.personal(ender.map(|chest| &chest.0), scratch.map(|scratch| &scratch.0))));
        if let (Some(window), Some(behavior), Some(contents)) = (window, behavior, open.as_ref()) {
            for packet in behavior.slot_packets(window.window, contents) {
                session.send(packet);
            }
        }
    }
    if !replies.pending.is_empty() {
        replies.pending.retain(|_, (entity, _)| players.contains(*entity));
    }
}

type SlotLayout = Vec<(SlotAddress, FullContainerName<BedrockProtocol>, i8)>;

#[derive(Clone, Copy)]
struct Window<'a> {
    open: Option<&'a dyn WindowBehavior>,
    offers: Option<&'a CraftOffers>,
    filtered: &'a [String],
    workbench: bool,
}

fn action_names(request: &RequestsEntry<BedrockProtocol>) -> String {
    request
        .actions
        .iter()
        .map(|action| {
            let text = format!("{action:?}");
            text.split(|character: char| !character.is_alphanumeric()).next().unwrap_or_default().to_string()
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn convert_request(
    items: &ItemRegistry,
    recipes: &RecipeRegistry,
    request: &RequestsEntry<BedrockProtocol>,
    open: Option<&dyn WindowBehavior>,
    offers: Option<&CraftOffers>,
    workbench: bool,
) -> Option<(Vec<StackAction>, SlotLayout)> {
    let window = Window {
        open,
        offers: open.and(offers),
        filtered: &request.strings_to_filter,
        workbench,
    };
    let mut layout = SlotLayout::new();
    let mut actions = Vec::with_capacity(request.actions.len());

    for action in &request.actions {
        #[allow(deprecated)]
        if matches!(action, ItemStackRequestActionType::CraftResults { .. }) {
            continue;
        }
        actions.push(convert_action(items, recipes, action, window, &mut layout)?);
    }

    (!actions.is_empty()).then_some((actions, layout))
}

fn convert_action(items: &ItemRegistry, recipes: &RecipeRegistry, action: &ItemStackRequestActionType<BedrockProtocol>, window: Window, layout: &mut SlotLayout) -> Option<StackAction> {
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
        } => match window.offers.and_then(|offers| offers.get(*recipe_network_id)) {
            Some(offer) => StackAction::CraftOffer { offer: offer.clone() },
            None => StackAction::CraftRecipe {
                recipe: recipes.recipe(*recipe_network_id)?.clone(),
                times: amount_of(*number_of_requested_crafts)?,
            },
        },
        ItemStackRequestActionType::CraftRecipeOptional { filtered_strings_index, .. } if window.open.is_some() => StackAction::CraftAnvil {
            rename: usize::try_from(*filtered_strings_index).ok().and_then(|index| window.filtered.get(index)).cloned(),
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
    if let Some(behavior) = window.open
        && let Some(index) = behavior.slot_of(&container.container, slot)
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

pub fn resync(session: &mut Session, inventory: &PlayerInventory) {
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

/// Tells the client what the crafting grid holds. The grid is part of the cursor's UI container.
pub fn send_grid(session: &mut Session, inventory: &PlayerInventory, workbench: bool) {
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

pub fn send_worn_slots(
    mut reader: MessageReader<ItemWorn>,
    server: Res<ServerState>,
    mut players: Query<(&mut Session, &PlayerInventory, Option<&ClientWorldState>)>,
    mut changed: MessageWriter<InventoryChanged>,
) {
    for message in reader.read() {
        let Ok((mut session, inventory, world_state)) = players.get_mut(message.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        if world_state.is_some_and(|state| state.is_loading(server.tick())) {
            changed.write(InventoryChanged { entity: message.entity });
            continue;
        }
        let (container, slot) = match message.target {
            WearTarget::Main(slot) => (ContainerID::INVENTORY, slot),
            WearTarget::Offhand(slot) => (ContainerID::OFFHAND, slot),
            WearTarget::Armor(slot) => (ContainerID::ARMOR, slot),
        };
        send_slot(&mut session, inventory, container, slot);
    }
}

pub fn send_slot(session: &mut Session, inventory: &PlayerInventory, container: ContainerID, slot: usize) {
    let source = container_of(inventory, &container);
    let item = source.get(slot).cloned().unwrap_or_else(ItemStack::air);
    session.send(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: container.0 as u32,
            slot: slot as u32,
            container_name_data: Some(FullContainerName {
                container: container_name(&container),
                dynamic_id: None,
            }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| source.stack_id(slot))),
        }
        .into(),
    ));
}

pub fn send_content(session: &mut Session, inventory: &PlayerInventory, container: ContainerID) {
    send_inventory(session, container_of(inventory, &container), container, container_name(&container));
}

pub fn send_inventory(session: &mut Session, inventory: &Inventory, container: ContainerID, name: ContainerEnumName) {
    session.send(inventory_content_packet(inventory, container, name));
}

pub fn inventory_content_packet(inventory: &Inventory, container: ContainerID, name: ContainerEnumName) -> BedrockProtocol {
    let slots = (0..inventory.size())
        .map(|slot| {
            let item = inventory.get(slot).cloned().unwrap_or_else(ItemStack::air);
            item.to_descriptor((!item.is_empty()).then(|| inventory.stack_id(slot)))
        })
        .collect();

    BedrockProtocol::InventoryContentPacket(
        InventoryContentPacket {
            inventory_id: container.0 as u32,
            slots,
            container_name_data: FullContainerName { container: name, dynamic_id: None },
            storage_item: ItemStack::air().to_descriptor(None),
        }
        .into(),
    )
}

pub fn send_held_item(session: &mut Session, inventory: &PlayerInventory) {
    let held_slot = inventory.held_slot();
    send_slot(session, inventory, ContainerID::INVENTORY, usize::from(held_slot));
    session.send(BedrockProtocol::PlayerHotbarPacket(
        PlayerHotbarPacket {
            selected_slot: u32::from(held_slot),
            container_id: ContainerID::INVENTORY,
            should_select_slot: true,
        }
        .into(),
    ));
}

struct HotbarDrop {
    slot: usize,
    item: i16,
    before: u16,
    amount: u16,
    randomly: bool,
}

impl HotbarDrop {
    fn matches(&self, inventory: &PlayerInventory) -> bool {
        inventory
            .main()
            .get(self.slot)
            .is_some_and(|stack| !stack.is_empty() && stack.id == self.item && stack.count == self.before && stack.count >= self.amount)
    }
}

fn hotbar_drop(packet: &InventoryTransactionPacket<BedrockProtocol>) -> Option<HotbarDrop> {
    let [first, second] = packet.actions.as_slice() else {
        return None;
    };
    let (world, container) = match (first.source.source_type, second.source.source_type) {
        (InventorySourceKind::WorldInteraction, InventorySourceKind::Container) => (first, second),
        (InventorySourceKind::Container, InventorySourceKind::WorldInteraction) => (second, first),
        _ => return None,
    };
    let dropped = &world.to_item_descriptor;
    let before = &container.from_item_descriptor;
    let after = &container.to_item_descriptor;
    let slot = usize::try_from(container.slot).ok().filter(|slot| *slot < MAIN_SIZE)?;
    let valid = world.from_item_descriptor.stack_size == 0
        && container.source.container_id == Some(ContainerID::INVENTORY.0)
        && dropped.stack_size > 0
        && before.id == dropped.id
        && before.stack_size.checked_sub(after.stack_size) == Some(dropped.stack_size)
        && (after.stack_size == 0 || after.id == before.id);
    valid.then(|| HotbarDrop {
        slot,
        item: dropped.id,
        before: before.stack_size,
        amount: dropped.stack_size,
        randomly: world.source.flags.is_some_and(|flags| flags & 1 != 0),
    })
}

fn container_of<'a>(inventory: &'a PlayerInventory, container: &ContainerID) -> &'a Inventory {
    match *container {
        ContainerID::OFFHAND => inventory.offhand(),
        ContainerID::ARMOR => inventory.armor(),
        _ => inventory.main(),
    }
}

fn container_name(container: &ContainerID) -> ContainerEnumName {
    match *container {
        ContainerID::OFFHAND => ContainerEnumName::OffhandContainer,
        ContainerID::ARMOR => ContainerEnumName::ArmorContainer,
        _ => ContainerEnumName::CombinedHotbarAndInventoryContainer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::CraftOffer;

    fn offers_of(levels: i32) -> (CraftOffers, CraftOffer) {
        let offer = CraftOffer {
            output: ItemStack::air(),
            consumed: Vec::new(),
            charged: Vec::new(),
            levels_required: levels,
            levels_spent: 1,
        };
        let mut offers = CraftOffers::default();
        offers.replace(vec![Some(offer.clone())]);
        (offers, offer)
    }

    fn stack(id: i16, count: u16) -> ItemStack {
        ItemStack { id, count, ..ItemStack::default() }
    }

    fn action(source_type: InventorySourceKind, container_id: Option<i8>, flags: Option<u32>, slot: u32, from: &ItemStack, to: &ItemStack) -> <BedrockProtocol as ProtoVersionTypes>::InventoryAction {
        bedrock::protocol::v1001::types::InventoryAction {
            source: bedrock::protocol::v2193::types::InventorySource { source_type, container_id, flags },
            slot,
            from_item_descriptor: from.to_descriptor(None),
            to_item_descriptor: to.to_descriptor(None),
        }
    }

    fn drop_transaction(slot: u32, before: u16, dropped: u16, after: u16) -> InventoryTransactionPacket<BedrockProtocol> {
        let air = ItemStack::air();
        InventoryTransactionPacket {
            legacy_request_id: 0,
            legacy_set_item_slots: None,
            actions: vec![
                action(InventorySourceKind::WorldInteraction, None, Some(1), 0, &air, &stack(5, dropped)),
                action(InventorySourceKind::Container, Some(0), None, slot, &stack(5, before), &stack(5, after)),
            ],
            data: InventoryTransactionData::Normal,
        }
    }

    fn inventory_holding(slot: usize, item: &ItemStack) -> PlayerInventory {
        let mut inventory = PlayerInventory::default();
        inventory.main_mut().set(slot, item.clone());
        inventory
    }

    #[test]
    fn a_hotbar_drop_transaction_decodes_to_the_slot_and_dropped_amount() {
        let drop = hotbar_drop(&drop_transaction(3, 8, 1, 7)).expect("a drop");
        assert_eq!((drop.slot, drop.item, drop.before, drop.amount, drop.randomly), (3, 5, 8, 1, true));
        assert!(drop.matches(&inventory_holding(3, &stack(5, 8))));
        assert!(!drop.matches(&inventory_holding(3, &stack(5, 9))));
        assert!(!drop.matches(&inventory_holding(3, &stack(6, 8))));
        assert!(!drop.matches(&inventory_holding(4, &stack(5, 8))));
    }

    #[test]
    fn a_whole_stack_drop_leaves_the_slot_empty() {
        let drop = hotbar_drop(&drop_transaction(0, 4, 4, 0)).expect("a drop");
        assert_eq!(drop.amount, 4);
    }

    #[test]
    fn transactions_that_do_not_balance_are_not_drops() {
        assert!(hotbar_drop(&drop_transaction(0, 8, 2, 7)).is_none());
        assert!(hotbar_drop(&drop_transaction(MAIN_SIZE as u32, 8, 1, 7)).is_none());
        let mut lone = drop_transaction(0, 8, 1, 7);
        lone.actions.pop();
        assert!(hotbar_drop(&lone).is_none());
    }

    fn craft(id: u32) -> ItemStackRequestActionType<BedrockProtocol> {
        ItemStackRequestActionType::CraftRecipe {
            recipe_network_id: id,
            number_of_requested_crafts: 1,
        }
    }

    #[test]
    fn a_recipe_craft_naming_an_offer_converts_to_that_offer() {
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&items);
        let (offers, offer) = offers_of(3);
        let window = Window {
            open: None,
            offers: Some(&offers),
            filtered: &[],
            workbench: false,
        };
        let action = convert_action(&items, &recipes, &craft(offers.first_id()), window, &mut SlotLayout::new());
        assert_eq!(action, Some(StackAction::CraftOffer { offer }));
    }

    #[test]
    fn a_recipe_craft_naming_no_offer_converts_to_the_recipe() {
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&items);
        let (offers, _) = offers_of(3);
        let recipe = recipes.recipes().last().expect("the registry has recipes").network_id;
        assert!(recipe > offers.first_id());
        let window = Window {
            open: None,
            offers: Some(&offers),
            filtered: &[],
            workbench: false,
        };
        let action = convert_action(&items, &recipes, &craft(recipe), window, &mut SlotLayout::new());
        assert!(matches!(action, Some(StackAction::CraftRecipe { .. })));
    }

    struct Plain;

    impl WindowBehavior for Plain {
        fn window_id(&self) -> ContainerID {
            ContainerID(9)
        }

        fn container_type(&self) -> ContainerType {
            ContainerType::Anvil
        }

        fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
            None
        }

        fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, _slot: usize, _stack: &ItemStack) -> bool {
            true
        }

        fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
            Vec::new()
        }
    }

    fn optional_craft(index: i32) -> ItemStackRequestActionType<BedrockProtocol> {
        ItemStackRequestActionType::CraftRecipeOptional {
            recipe_network_id: 1,
            filtered_strings_index: index,
        }
    }

    fn converted_rename(open: Option<&dyn WindowBehavior>, filtered: &[String], index: i32) -> Option<StackAction> {
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&items);
        let window = Window {
            open,
            offers: None,
            filtered,
            workbench: false,
        };
        convert_action(&items, &recipes, &optional_craft(index), window, &mut SlotLayout::new())
    }

    #[test]
    fn an_optional_craft_in_an_open_window_carries_the_filtered_string() {
        let filtered = ["Excalibur".to_string(), String::new()];
        let rename = |index| converted_rename(Some(&Plain), &filtered, index);
        assert_eq!(rename(0), Some(StackAction::CraftAnvil { rename: Some("Excalibur".into()) }));
        assert_eq!(rename(1), Some(StackAction::CraftAnvil { rename: Some(String::new()) }));
    }

    #[test]
    fn an_optional_craft_with_no_valid_string_index_has_no_rename() {
        let filtered = ["Excalibur".to_string()];
        assert_eq!(converted_rename(Some(&Plain), &filtered, -1), Some(StackAction::CraftAnvil { rename: None }));
        assert_eq!(converted_rename(Some(&Plain), &filtered, 1), Some(StackAction::CraftAnvil { rename: None }));
    }

    #[test]
    fn an_optional_craft_without_an_open_window_is_unsupported() {
        assert_eq!(converted_rename(None, &["Excalibur".to_string()], 0), None);
    }
}
