use crate::entity::components::actor_id::ActorId;
use crate::inventory::stack_request::{Applied, Container, SlotAddress, SlotRef, StackAction};
use crate::inventory::window::{OpenWindows, Window as OpenWindow, WindowBehavior, WindowBehaviors, WindowCloseRequest, WindowRefreshRequest};
use crate::inventory::{
    ARMOR_SIZE, CraftOffers, HOTBAR_SIZE, Inventory, InventoryActivity, InventoryOutcome, InventoryRequest, InventoryRequested, InventoryResolved, MAIN_SIZE, PlayerInventory, RequestTag,
    SlotSnapshot, UI_CURSOR,
};
use crate::item::item_stack::ItemStack;
use crate::item::recipe::{self, GRID_SIZE};
use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::player::health::Dead;
use crate::protocol::ProtoVersionTypes;
use crate::protocol::{BedrockProtocol, PacketReceived, in_arrival_order};
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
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
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Has, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use glam::IVec3;
use std::collections::HashMap;
use tracing::debug;

const PLAYER_WINDOW: ContainerID = ContainerID::FIRST;
const MAX_STACK_REQUESTS_PER_PACKET: usize = 100;
const MAX_ACTIONS_PER_STACK_REQUEST: usize = 256;

type InventoryActor = (
    &'static mut Session,
    &'static mut PlayerInventory,
    &'static ActorId,
    Has<Dead>,
    Option<&'static OpenWindows>,
    Option<&'static CraftOffers>,
);

pub fn sync_player_inventories(mut players: Query<(Entity, &mut Session, &mut PlayerInventory, Option<&OpenWindows>)>, mut refreshes: MessageWriter<WindowRefreshRequest>) {
    for (entity, mut session, mut inventory, windows) in &mut players {
        if !inventory.is_dirty() || session.get_state() != SessionState::Play {
            continue;
        }
        let inventory = inventory.bypass_change_detection();
        if is_bulk_edit(inventory) {
            send_whole_inventory(&mut session, inventory, true);
            refresh_open_window(&mut refreshes, entity, windows);
        } else {
            for container in [ContainerID::INVENTORY, ContainerID::OFFHAND, ContainerID::ARMOR] {
                for slot in container_of(inventory, &container).dirty_slots() {
                    send_slot(&mut session, inventory, container, *slot);
                }
            }
            if inventory.ui().dirty_slots().contains(&UI_CURSOR) {
                send_cursor(&mut session, inventory);
            }
            if inventory.is_held_slot_dirty() {
                send_hotbar(&mut session, inventory.held_slot(), true);
            }
        }
        inventory.clean();
    }
}

fn is_bulk_edit(inventory: &PlayerInventory) -> bool {
    [ContainerID::INVENTORY, ContainerID::OFFHAND, ContainerID::ARMOR].iter().any(|container| {
        let source = container_of(inventory, container);
        source.dirty_slots().len() > source.size() / 2
    })
}

fn refresh_open_window(refreshes: &mut MessageWriter<WindowRefreshRequest>, viewer: Entity, windows: Option<&OpenWindows>) {
    if let Some(window) = windows.and_then(OpenWindows::current) {
        refreshes.write(WindowRefreshRequest {
            viewer,
            window,
            slots: true,
            progress: false,
        });
    }
}

pub fn send_initial_inventory(mut sessions: Query<(&mut Session, &mut PlayerInventory)>, mut state_reader: MessageReader<SessionStateChanged>) {
    for ev in state_reader.read() {
        if ev.to != SessionState::Play {
            continue;
        }

        let Ok((mut session, mut inventory)) = sessions.get_mut(ev.entity) else {
            continue;
        };

        send_whole_inventory(&mut session, &inventory, true);
        inventory.bypass_change_detection().clean();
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
    windows: Res<'w, WindowBehaviors>,
    open: Query<'w, 's, &'static OpenWindow>,
    replies: ResMut<'w, InventoryReplies>,
    query: Query<'w, 's, InventoryActor>,
    messages: MessageWriter<'w, InventoryActivity>,
    close_requests: MessageWriter<'w, WindowCloseRequest>,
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
        windows,
        open,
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
        let Ok((mut session, inventory, actor, dead, windows_of, offers)) = query.get_mut(entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            debug!("inventory packet dropped: player={:?} state={:?}", entity, session.get_state());
            continue;
        }
        if dead {
            debug!("inventory packet dropped: player={:?} is dead", entity);
            if let InventoryPacket::Stack(packet) = packet {
                refuse_stack_requests(&mut session, packet);
            }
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
                close_requests.write(WindowCloseRequest {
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
                    send_whole_inventory(&mut session, &inventory, false);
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
                let window = windows_of.and_then(OpenWindows::current).and_then(|window| open.get(window).ok());
                let open_layout = window.and_then(|window| windows.get(&window.kind)).map(|behavior| &**behavior);
                let mut rejected = Vec::new();

                if packet.requests.len() > MAX_STACK_REQUESTS_PER_PACKET {
                    debug!("item stack packet dropped: player={:?} sent {} requests", entity, packet.requests.len());
                    refuse_stack_requests(&mut session, packet);
                    continue;
                }
                debug!("item stack requests received: player={:?} ids={:?}", entity, request_ids(packet));

                for request in &packet.requests {
                    if request.actions.len() > MAX_ACTIONS_PER_STACK_REQUEST {
                        debug!("item stack request {} dropped: player={:?} sent {} actions", request.client_request_id, entity, request.actions.len());
                        rejected.push(error_response(request.client_request_id));
                        continue;
                    }
                    let Some((actions, layout)) = convert_request(&items, &recipes, request, open_layout, offers) else {
                        debug!(
                            "item stack request {} dropped: player={:?} not convertible, {} actions [{}] window={}",
                            request.client_request_id,
                            entity,
                            request.actions.len(),
                            action_names(request),
                            window.map_or("none".to_string(), |window| format!("{:?}", window.kind))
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
                    debug!("item stack responses sent: player={:?} errors={:?}", entity, response_ids(&rejected));
                    session.send(BedrockProtocol::ItemStackResponsePacket(ItemStackResponsePacket { responses: rejected }.into()));
                }
            }
        }
    }
}

type ResultActor = (&'static mut Session, &'static mut PlayerInventory);

pub fn send_inventory_results(mut reader: MessageReader<InventoryResolved>, mut replies: ResMut<InventoryReplies>, mut players: Query<ResultActor>) {
    let mut batches: Vec<(Entity, Vec<ItemStackResponseInfo<BedrockProtocol>>)> = Vec::new();
    for result in reader.read() {
        let Some((_, reply)) = replies.pending.remove(&result.tag) else {
            continue;
        };
        let Ok((mut session, mut inventory)) = players.get_mut(result.entity) else {
            continue;
        };
        match (reply, &result.outcome) {
            (PendingReply::SelectSlot, InventoryOutcome::Applied(_)) => inventory.bypass_change_detection().clean_held_slot(),
            (PendingReply::SelectSlot, InventoryOutcome::Rejected) => {
                debug!("hotbar selection rejected, held item resent: player={:?}", result.entity);
                send_held_item(&mut session, &inventory)
            }
            (PendingReply::Drop { .. }, InventoryOutcome::Applied(_)) => {}
            (PendingReply::Drop { slot }, InventoryOutcome::Rejected) => {
                debug!("hotbar drop rejected: player={:?} slot={}", result.entity, slot);
                send_whole_inventory(&mut session, &inventory, false);
            }
            (PendingReply::PickBlock, InventoryOutcome::Applied(_)) => {}
            (PendingReply::PickBlock, InventoryOutcome::Rejected) => debug!("pick block rejected: player={:?}", result.entity),
            (PendingReply::Stack { client_request_id, layout }, outcome) => {
                let response = match outcome {
                    InventoryOutcome::Applied(applied) => {
                        let inventory = inventory.bypass_change_detection();
                        for snapshot in result.slots.iter().filter(|snapshot| layout.iter().any(|(address, ..)| *address == snapshot.address)) {
                            inventory.acknowledge(snapshot.address, snapshot.stack_id);
                        }
                        success_response(client_request_id, applied, &result.slots, &layout)
                    }
                    InventoryOutcome::Rejected => error_response(client_request_id),
                };
                match batches.iter_mut().find(|(entity, _)| *entity == result.entity) {
                    Some((_, responses)) => responses.push(response),
                    None => batches.push((result.entity, vec![response])),
                }
            }
        }
    }

    for (entity, responses) in batches {
        let Ok((mut session, _)) = players.get_mut(entity) else {
            continue;
        };
        debug!("item stack responses sent: player={:?} ids={:?}", entity, response_ids(&responses));
        session.send(BedrockProtocol::ItemStackResponsePacket(ItemStackResponsePacket { responses }.into()));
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
}

impl Window<'_> {
    fn large_grid(&self) -> bool {
        self.open.is_some_and(WindowBehavior::large_grid)
    }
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
) -> Option<(Vec<StackAction>, SlotLayout)> {
    let window = Window {
        open,
        offers: open.and(offers),
        filtered: &request.strings_to_filter,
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

/// The client counts both hands as one container, the offhand comes second.
const OFFHAND_REQUEST_SLOT: usize = 1;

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
        ContainerEnumName::OffhandContainer => return (slot == OFFHAND_REQUEST_SLOT).then_some(SlotAddress::new(Container::Offhand, 0)),
        ContainerEnumName::CraftingInputContainer if !has_open || window.large_grid() => return recipe::grid_slot(slot, window.large_grid()).map(|_| SlotAddress::new(Container::Ui, slot)),
        ContainerEnumName::CreatedOutputContainer => return Some(SlotAddress::new(Container::CreatedOutput, 0)),
        _ => return ui_address(&container.container, slot, window),
    };

    range.contains(&slot).then_some(SlotAddress::new(container, slot))
}

fn ui_address(container: &ContainerEnumName, slot: usize, window: Window) -> Option<SlotAddress> {
    let offset = ui_offset(container)?;
    let owned = offset == UI_CURSOR || window.open.is_some_and(|behavior| behavior.ui_slots().iter().any(|range| range.contains(&offset)));
    (owned && (slot == 0 || slot == offset)).then_some(SlotAddress::new(Container::Ui, offset))
}

fn ui_offset(container: &ContainerEnumName) -> Option<usize> {
    Some(match container {
        ContainerEnumName::CursorContainer => UI_CURSOR,
        ContainerEnumName::AnvilInputContainer => 1,
        ContainerEnumName::AnvilMaterialContainer => 2,
        ContainerEnumName::StonecutterInputContainer => 3,
        ContainerEnumName::Trade2Ingredient1Container => 4,
        ContainerEnumName::Trade2Ingredient2Container => 5,
        ContainerEnumName::TradeIngredient1Container => 6,
        ContainerEnumName::TradeIngredient2Container => 7,
        ContainerEnumName::MaterialReducerInput => 8,
        ContainerEnumName::LoomInputContainer => 9,
        ContainerEnumName::LoomDyeContainer => 10,
        ContainerEnumName::LoomMaterialContainer => 11,
        ContainerEnumName::CartographyInputContainer => 12,
        ContainerEnumName::CartographyAdditionalContainer => 13,
        ContainerEnumName::EnchantingInputContainer => 14,
        ContainerEnumName::EnchantingMaterialContainer => 15,
        ContainerEnumName::GrindstoneInputContainer => 16,
        ContainerEnumName::GrindstoneAdditionalContainer => 17,
        ContainerEnumName::CompoundCreatorInput => 18,
        ContainerEnumName::BeaconPaymentContainer => 27,
        ContainerEnumName::MaterialReducerOutput => 41,
        ContainerEnumName::SmithingTableInputContainer => 51,
        ContainerEnumName::SmithingTableMaterialContainer => 52,
        ContainerEnumName::SmithingTableTemplateContainer => 53,
        ContainerEnumName::DiscPressBlock => 54,
        ContainerEnumName::DiscPressDye => 55,
        ContainerEnumName::DiscPressDisc => 56,
        _ => return None,
    })
}

pub(super) fn error_response(client_request_id: i32) -> ItemStackResponseInfo<BedrockProtocol> {
    ItemStackResponseInfo {
        result: ItemStackNetResult::Error,
        client_request_id,
        containers: None,
    }
}

pub(super) fn slot_info(slot: i8, stack: &ItemStack, stack_id: i32) -> ItemStackResponseSlotInfo<BedrockProtocol> {
    ItemStackResponseSlotInfo {
        requested_slot: slot,
        slot,
        amount: stack.count.min(i8::MAX as u16) as i8,
        item_stack_net_id: (!stack.is_empty()).then_some(stack_id),
        custom_name: RedactableString {
            unredacted: String::new(),
            redacted: None,
        },
        durability_correction: stack.damage(),
    }
}

/// Tells the client what every touched slot holds now, with the stack ids it must expect next.
fn success_response(client_request_id: i32, applied: &Applied, slots: &[SlotSnapshot], layout: &SlotLayout) -> ItemStackResponseInfo<BedrockProtocol> {
    let mut containers: Vec<ItemStackResponseContainerInfo<BedrockProtocol>> = Vec::new();

    for address in &applied.touched {
        let Some((_, name, requested)) = layout.iter().find(|(known, _, _)| known == address) else {
            continue;
        };
        let Some(snapshot) = slots.iter().find(|snapshot| snapshot.address == *address) else {
            continue;
        };
        let info = slot_info(*requested, &snapshot.stack, snapshot.stack_id);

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

pub fn send_whole_inventory(session: &mut Session, inventory: &PlayerInventory, select: bool) {
    send_content(session, inventory, ContainerID::INVENTORY);
    send_content(session, inventory, ContainerID::ARMOR);
    send_inventory(session, inventory.ui(), ContainerID::PLAYER_ONLY_UI, ContainerEnumName::CursorContainer);
    send_content(session, inventory, ContainerID::OFFHAND);
    send_hotbar(session, inventory.held_slot(), select);
}

fn refuse_stack_requests(session: &mut Session, packet: &ItemStackRequestPacket<BedrockProtocol>) {
    let responses: Vec<_> = packet.requests.iter().map(|request| error_response(request.client_request_id)).collect();
    debug!("item stack responses sent: errors={:?}", response_ids(&responses));
    session.send(BedrockProtocol::ItemStackResponsePacket(ItemStackResponsePacket { responses }.into()));
}

fn request_ids(packet: &ItemStackRequestPacket<BedrockProtocol>) -> Vec<i32> {
    packet.requests.iter().map(|request| request.client_request_id).collect()
}

fn response_ids(responses: &[ItemStackResponseInfo<BedrockProtocol>]) -> Vec<i32> {
    responses.iter().map(|response| response.client_request_id).collect()
}

fn send_cursor(session: &mut Session, inventory: &PlayerInventory) {
    let ui = inventory.ui();
    let item = ui.get(UI_CURSOR).cloned().unwrap_or_else(ItemStack::air);
    session.send(BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: ContainerID::PLAYER_ONLY_UI.0 as u32,
            slot: UI_CURSOR as u32,
            container_name_data: Some(FullContainerName {
                container: ContainerEnumName::CursorContainer,
                dynamic_id: None,
            }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then(|| ui.stack_id(UI_CURSOR))),
        }
        .into(),
    ));
}

/// Tells the client what the crafting grid holds. The grid is part of the cursor's UI container.
pub fn send_grid(session: &mut Session, inventory: &PlayerInventory, large: bool) {
    for cell in (0..GRID_SIZE).filter(|cell| recipe::in_grid(*cell, large)) {
        let slot = recipe::client_slot(cell, large);
        let item = inventory.ui().get(slot).cloned().unwrap_or_else(ItemStack::air);
        session.send(BedrockProtocol::InventorySlotPacket(
            InventorySlotPacket {
                container_id: ContainerID::PLAYER_ONLY_UI.0 as u32,
                slot: slot as u32,
                container_name_data: Some(FullContainerName {
                    container: ContainerEnumName::CraftingInputContainer,
                    dynamic_id: None,
                }),
                storage_item: Some(ItemStack::air().to_descriptor(None)),
                item: item.to_descriptor((!item.is_empty()).then(|| inventory.ui().stack_id(slot))),
            }
            .into(),
        ));
    }
}

/// The client keeps the old stack id of worn items and the offhand when the new item looks the same,
/// so these are emptied before they are filled.
fn keeps_old_stack_ids(container: &ContainerID) -> bool {
    matches!(*container, ContainerID::ARMOR | ContainerID::OFFHAND)
}

/// The client ignores slot packets for the offhand, it only takes whole contents.
pub fn send_slot(session: &mut Session, inventory: &PlayerInventory, container: ContainerID, slot: usize) {
    if matches!(container, ContainerID::OFFHAND) {
        send_content(session, inventory, container);
        return;
    }
    let source = container_of(inventory, &container);
    let item = source.get(slot).cloned().unwrap_or_else(ItemStack::air);
    if keeps_old_stack_ids(&container) && !item.is_empty() {
        session.send(slot_packet(&container, slot, &ItemStack::air(), 0));
    }
    session.send(slot_packet(&container, slot, &item, source.stack_id(slot)));
}

fn slot_packet(container: &ContainerID, slot: usize, item: &ItemStack, stack_id: i32) -> BedrockProtocol {
    BedrockProtocol::InventorySlotPacket(
        InventorySlotPacket {
            container_id: container.0 as u32,
            slot: slot as u32,
            container_name_data: Some(FullContainerName {
                container: container_name(container),
                dynamic_id: None,
            }),
            storage_item: Some(ItemStack::air().to_descriptor(None)),
            item: item.to_descriptor((!item.is_empty()).then_some(stack_id)),
        }
        .into(),
    )
}

pub fn send_content(session: &mut Session, inventory: &PlayerInventory, container: ContainerID) {
    let source = container_of(inventory, &container);
    if keeps_old_stack_ids(&container) && !source.slots().iter().all(ItemStack::is_empty) {
        send_inventory(session, &Inventory::new(source.size()), container, container_name(&container));
    }
    send_inventory(session, source, container, container_name(&container));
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
    send_hotbar(session, held_slot, true);
}

fn send_hotbar(session: &mut Session, held_slot: u8, select: bool) {
    session.send(BedrockProtocol::PlayerHotbarPacket(
        PlayerHotbarPacket {
            selected_slot: u32::from(held_slot),
            container_id: ContainerID::INVENTORY,
            should_select_slot: select,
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
    use crate::inventory::window::test_support::LargeGridWindow;
    use crate::inventory::{CraftOffer, UI_SIZE};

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
        };
        let action = convert_action(&items, &recipes, &craft(recipe), window, &mut SlotLayout::new());
        assert!(matches!(action, Some(StackAction::CraftRecipe { .. })));
    }

    #[test]
    fn every_ui_container_resolves_to_its_protocol_offset() {
        use ContainerEnumName::*;
        let table = [
            (CursorContainer, 0),
            (AnvilInputContainer, 1),
            (AnvilMaterialContainer, 2),
            (StonecutterInputContainer, 3),
            (Trade2Ingredient1Container, 4),
            (Trade2Ingredient2Container, 5),
            (TradeIngredient1Container, 6),
            (TradeIngredient2Container, 7),
            (MaterialReducerInput, 8),
            (LoomInputContainer, 9),
            (LoomDyeContainer, 10),
            (LoomMaterialContainer, 11),
            (CartographyInputContainer, 12),
            (CartographyAdditionalContainer, 13),
            (EnchantingInputContainer, 14),
            (EnchantingMaterialContainer, 15),
            (GrindstoneInputContainer, 16),
            (GrindstoneAdditionalContainer, 17),
            (CompoundCreatorInput, 18),
            (BeaconPaymentContainer, 27),
            (MaterialReducerOutput, 41),
            (SmithingTableInputContainer, 51),
            (SmithingTableMaterialContainer, 52),
            (SmithingTableTemplateContainer, 53),
            (DiscPressBlock, 54),
            (DiscPressDye, 55),
            (DiscPressDisc, 56),
        ];
        for (container, offset) in &table {
            assert_eq!(ui_offset(container), Some(*offset), "{container:?}");
            assert!(*offset < UI_SIZE);
        }
        let outside = [
            FurnaceFuelContainer,
            FurnaceIngredientContainer,
            FurnaceResultContainer,
            BrewingStandInputContainer,
            BrewingStandResultContainer,
            BrewingStandFuelContainer,
            LevelEntityContainer,
            BarrelContainer,
            VirtualContainer,
            CraftingInputContainer,
            CreatedOutputContainer,
            HotbarContainer,
            InventoryContainer,
        ];
        for container in &outside {
            assert_eq!(ui_offset(container), None, "{container:?}");
        }
    }

    struct Inputs;

    impl WindowBehavior for Inputs {
        fn container_type(&self) -> ContainerType {
            ContainerType::Anvil
        }

        fn slot_of(&self, _container: &ContainerEnumName, _slot: usize) -> Option<usize> {
            None
        }

        fn ui_slots(&self) -> &'static [std::ops::Range<usize>] {
            const RANGE: std::ops::Range<usize> = 14..16;
            std::slice::from_ref(&RANGE)
        }

        fn accepts(&self, _items: &ItemRegistry, _recipes: &RecipeRegistry, _slot: usize, _stack: &ItemStack) -> bool {
            true
        }

        fn slot_packets(&self, _window: ContainerID, _inventory: &Inventory) -> Vec<BedrockProtocol> {
            Vec::new()
        }

        fn open(&self, _world: &mut bevy_ecs::prelude::World, _window: Entity) -> bool {
            true
        }

        fn is_valid(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> bool {
            true
        }

        fn inventory(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> Option<Inventory> {
            None
        }

        fn commit(&self, _world: &mut bevy_ecs::prelude::World, _window: Entity, _edited: Inventory) {}

        fn open_packets(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> Vec<BedrockProtocol> {
            Vec::new()
        }

        fn close_packets(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> Vec<BedrockProtocol> {
            Vec::new()
        }
    }

    fn address(container: ContainerEnumName, slot: i8, open: Option<&dyn WindowBehavior>) -> Option<SlotAddress> {
        let window = Window { open, offers: None, filtered: &[] };
        slot_address(&FullContainerName { container, dynamic_id: None }, slot, window)
    }

    #[test]
    fn the_cursor_is_always_addressable_but_window_inputs_only_in_their_window() {
        let ui = |address: Option<SlotAddress>| address.map(|address| (address.container, address.slot));
        assert_eq!(ui(address(ContainerEnumName::CursorContainer, 0, None)), Some((Container::Ui, 0)));
        assert_eq!(ui(address(ContainerEnumName::CursorContainer, 1, None)), None);
        assert_eq!(ui(address(ContainerEnumName::EnchantingInputContainer, 14, None)), None);
        assert_eq!(ui(address(ContainerEnumName::EnchantingInputContainer, 14, Some(&Plain))), None);
        assert_eq!(ui(address(ContainerEnumName::EnchantingInputContainer, 14, Some(&Inputs))), Some((Container::Ui, 14)));
        assert_eq!(ui(address(ContainerEnumName::EnchantingMaterialContainer, 0, Some(&Inputs))), Some((Container::Ui, 15)));
        assert_eq!(ui(address(ContainerEnumName::AnvilInputContainer, 1, Some(&Inputs))), None);
    }

    #[test]
    fn the_offhand_is_the_second_slot_of_its_container() {
        let offhand = |slot| address(ContainerEnumName::OffhandContainer, slot, None).map(|address| (address.container, address.slot));
        assert_eq!(offhand(1), Some((Container::Offhand, 0)));
        assert_eq!(offhand(0), None);
        assert_eq!(offhand(2), None);
    }

    #[test]
    fn the_crafting_grid_resolves_to_its_ui_slots_without_a_window() {
        let grid = |slot: i8, open: Option<&dyn WindowBehavior>| address(ContainerEnumName::CraftingInputContainer, slot, open).map(|address| (address.container, address.slot));
        assert_eq!(grid(28, None), Some((Container::Ui, 28)));
        assert_eq!(grid(31, None), Some((Container::Ui, 31)));
        assert_eq!(grid(32, None), None);
        assert_eq!(grid(28, Some(&Plain)), None);
    }

    #[test]
    fn the_large_grid_resolves_only_while_a_window_declares_it() {
        let grid = |slot: i8, open: Option<&dyn WindowBehavior>| address(ContainerEnumName::CraftingInputContainer, slot, open).map(|address| (address.container, address.slot));
        assert_eq!(grid(32, Some(&LargeGridWindow)), Some((Container::Ui, 32)));
        assert_eq!(grid(40, Some(&LargeGridWindow)), Some((Container::Ui, 40)));
        assert_eq!(grid(41, Some(&LargeGridWindow)), None);
        assert_eq!(grid(32, Some(&Plain)), None);
        assert!(LargeGridWindow.large_grid());
        assert!(!Inputs.large_grid() && !Plain.large_grid());
    }

    struct Plain;

    impl WindowBehavior for Plain {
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

        fn open(&self, _world: &mut bevy_ecs::prelude::World, _window: Entity) -> bool {
            true
        }

        fn is_valid(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> bool {
            true
        }

        fn inventory(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> Option<Inventory> {
            None
        }

        fn commit(&self, _world: &mut bevy_ecs::prelude::World, _window: Entity, _edited: Inventory) {}

        fn open_packets(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> Vec<BedrockProtocol> {
            Vec::new()
        }

        fn close_packets(&self, _world: &bevy_ecs::prelude::World, _window: Entity) -> Vec<BedrockProtocol> {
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
        let window = Window { open, offers: None, filtered };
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

    #[derive(Debug, PartialEq)]
    enum Sent {
        Slot { container: u32, slot: u32 },
        Content { container: u32 },
        Hotbar(u32),
        Response,
    }

    struct SyncFixture {
        harness: crate::inventory::window::test_support::Harness,
        viewer: Entity,
        sync: bevy_ecs::schedule::Schedule,
        results: bevy_ecs::schedule::Schedule,
    }

    fn sync_fixture() -> SyncFixture {
        use crate::inventory::window::test_support::{Harness, SPOT};
        use bevy_ecs::message::Messages;
        use bevy_ecs::schedule::Schedule;
        let mut harness = Harness::new(crate::block_edit::tests::flat_dimension, Default::default());
        harness.world.init_resource::<InventoryReplies>();
        harness.world.init_resource::<Messages<InventoryResolved>>();
        harness.world.init_resource::<Messages<WindowRefreshRequest>>();
        let viewer = harness.viewer_near(SPOT);
        let mut sync = Schedule::default();
        sync.add_systems(sync_player_inventories);
        let mut results = Schedule::default();
        results.add_systems(send_inventory_results);
        let mut fixture = SyncFixture { harness, viewer, sync, results };
        fixture.sent();
        fixture
    }

    impl SyncFixture {
        fn inventory(&mut self) -> bevy_ecs::prelude::Mut<'_, PlayerInventory> {
            self.harness.world.get_mut::<PlayerInventory>(self.viewer).unwrap()
        }

        fn sync(&mut self) -> Vec<Sent> {
            self.sync.run(&mut self.harness.world);
            self.sent()
        }

        fn sent(&mut self) -> Vec<Sent> {
            let mut session = self.harness.world.get_mut::<Session>(self.viewer).unwrap();
            let sent = session
                .queued()
                .iter()
                .filter_map(|packet| match packet {
                    BedrockProtocol::InventorySlotPacket(packet) => Some(Sent::Slot {
                        container: packet.container_id,
                        slot: packet.slot,
                    }),
                    BedrockProtocol::InventoryContentPacket(packet) => Some(Sent::Content { container: packet.inventory_id }),
                    BedrockProtocol::PlayerHotbarPacket(packet) => Some(Sent::Hotbar(packet.selected_slot)),
                    BedrockProtocol::ItemStackResponsePacket(_) => Some(Sent::Response),
                    _ => None,
                })
                .collect();
            session.take_outgoing();
            sent
        }
    }

    const MAIN: u32 = 0;

    #[test]
    fn a_direct_edit_of_the_inventory_reaches_its_owner() {
        let mut fixture = sync_fixture();
        let stick = stack(5, 3);
        fixture.inventory().main_mut().set(4, stick.clone());
        fixture.inventory().armor_mut().set(1, stick.clone());
        fixture.inventory().ui_mut().set(UI_CURSOR, stick);
        let sent = fixture.sync();
        assert_eq!(
            sent,
            vec![
                Sent::Slot { container: MAIN, slot: 4 },
                Sent::Slot {
                    container: ContainerID::ARMOR.0 as u32,
                    slot: 1
                },
                Sent::Slot {
                    container: ContainerID::ARMOR.0 as u32,
                    slot: 1
                },
                Sent::Slot {
                    container: ContainerID::PLAYER_ONLY_UI.0 as u32,
                    slot: UI_CURSOR as u32
                },
            ]
        );
        assert!(fixture.sync().is_empty());
    }

    #[test]
    fn a_worn_item_is_emptied_before_its_new_stack_id_is_sent() {
        let mut fixture = sync_fixture();
        fixture.inventory().armor_mut().set(1, stack(5, 1));
        let stack_id = fixture.inventory().armor().stack_id(1);
        fixture.sync.run(&mut fixture.harness.world);
        let session = fixture.harness.world.get::<Session>(fixture.viewer).unwrap();
        let counts: Vec<(u16, Option<i32>)> = session
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::InventorySlotPacket(packet) => Some((packet.item.stack_size, packet.item.net_id)),
                _ => None,
            })
            .collect();
        assert_eq!(counts, vec![(0, None), (1, Some(stack_id))]);
    }

    #[test]
    fn the_offhand_is_always_sent_as_whole_contents() {
        let mut fixture = sync_fixture();
        let content = || Sent::Content {
            container: ContainerID::OFFHAND.0 as u32,
        };
        let held = u32::from(fixture.inventory().held_slot());
        fixture.inventory().offhand_mut().set(0, stack(5, 1));
        let sent = fixture.sync();
        assert_eq!(sent.iter().filter(|sent| **sent == content()).count(), 2);
        assert_eq!(sent.last(), Some(&Sent::Hotbar(held)));
        fixture.inventory().offhand_mut().set(0, ItemStack::air());
        assert_eq!(fixture.sync().iter().filter(|sent| **sent == content()).count(), 1);
    }

    #[test]
    fn a_bulk_edit_sends_what_vanilla_sends_after_clear() {
        let mut fixture = sync_fixture();
        for slot in 0..MAIN_SIZE {
            fixture.inventory().main_mut().set(slot, stack(5, 1));
        }
        let held = fixture.inventory().held_slot();
        assert_eq!(
            fixture.sync(),
            vec![
                Sent::Content { container: MAIN },
                Sent::Content {
                    container: ContainerID::ARMOR.0 as u32
                },
                Sent::Content {
                    container: ContainerID::PLAYER_ONLY_UI.0 as u32
                },
                Sent::Content {
                    container: ContainerID::OFFHAND.0 as u32
                },
                Sent::Hotbar(u32::from(held)),
            ]
        );
    }

    #[test]
    fn an_unchanged_inventory_sends_nothing() {
        let mut fixture = sync_fixture();
        assert!(fixture.sync().is_empty());
        let _ = fixture.inventory();
        assert!(fixture.sync().is_empty());
        fixture.inventory().main_mut().set(2, ItemStack::air());
        assert!(fixture.sync().is_empty());
    }

    #[test]
    fn give_and_set_slot_send_exactly_once() {
        use crate::inventory::InventoryCommandsExt;
        use bevy_ecs::prelude::Commands;
        use bevy_ecs::system::RunSystemOnce;
        let mut fixture = sync_fixture();
        let viewer = fixture.viewer;
        fixture
            .harness
            .world
            .run_system_once(move |mut commands: Commands| {
                commands.entity(viewer).give(stack(5, 2)).set_slot(7, stack(6, 1));
            })
            .unwrap();
        let mut sent = fixture.sync();
        sent.sort_by_key(|packet| match packet {
            Sent::Slot { slot, .. } => *slot,
            _ => u32::MAX,
        });
        assert_eq!(sent, vec![Sent::Slot { container: MAIN, slot: 0 }, Sent::Slot { container: MAIN, slot: 7 }]);
        assert!(fixture.sync().is_empty());
    }

    #[test]
    fn a_server_side_hotbar_change_selects_the_slot() {
        let mut fixture = sync_fixture();
        fixture.inventory().set_held_slot(3);
        assert_eq!(fixture.sync(), vec![Sent::Hotbar(3)]);
    }

    #[test]
    fn a_response_carries_the_real_damage_of_the_stack() {
        let mut tool = stack(5, 1);
        tool.edit_data(|data| data.damage = 7);
        let info = slot_info(2, &tool, 9);
        assert_eq!((info.slot, info.amount, info.item_stack_net_id, info.durability_correction), (2, 1, Some(9), 7));
    }

    #[test]
    fn an_accepted_stack_request_is_not_echoed_back() {
        use crate::inventory::stack_request::Applied;
        use bevy_ecs::message::Messages;
        let mut fixture = sync_fixture();
        let (first, second) = (SlotAddress::new(Container::Main, 0), SlotAddress::new(Container::Main, 1));
        fixture.inventory().main_mut().set(0, stack(5, 4));
        fixture.sync();

        let (moved, remaining) = (stack(5, 3), stack(5, 1));
        {
            let mut inventory = fixture.inventory();
            inventory.main_mut().set(0, remaining.clone());
            inventory.main_mut().set(1, moved.clone());
        }
        let name = FullContainerName {
            container: ContainerEnumName::HotbarContainer,
            dynamic_id: None,
        };
        let tag = {
            let mut replies = fixture.harness.world.resource_mut::<InventoryReplies>();
            replies.register(
                fixture.viewer,
                PendingReply::Stack {
                    client_request_id: -1,
                    layout: vec![(first, name.clone(), 0), (second, name, 1)],
                },
            )
        };
        let (inventory, viewer) = (fixture.harness.world.get::<PlayerInventory>(fixture.viewer).unwrap(), fixture.viewer);
        let slots = vec![
            SlotSnapshot {
                address: first,
                stack: remaining,
                stack_id: inventory.main().stack_id(0),
            },
            SlotSnapshot {
                address: second,
                stack: moved,
                stack_id: inventory.main().stack_id(1),
            },
        ];
        fixture.harness.world.resource_mut::<Messages<InventoryResolved>>().write(InventoryResolved {
            entity: viewer,
            tag,
            outcome: InventoryOutcome::Applied(Applied {
                touched: vec![first, second],
                ..Applied::default()
            }),
            slots,
        });
        fixture.inventory().main_mut().set(9, stack(6, 1));

        fixture.results.run(&mut fixture.harness.world);
        assert_eq!(fixture.sent(), vec![Sent::Response]);
        assert_eq!(fixture.sync(), vec![Sent::Slot { container: MAIN, slot: 9 }]);
    }

    #[test]
    fn edits_during_a_loading_screen_are_sent_at_once() {
        let mut fixture = sync_fixture();
        let viewer = fixture.viewer;
        fixture.harness.world.entity_mut(viewer).insert(crate::world::chunks::net::ClientWorldState::loading_since(0));
        fixture.inventory().main_mut().set(4, stack(5, 3));
        fixture.inventory().set_held_slot(2);
        assert_eq!(fixture.sync(), vec![Sent::Slot { container: MAIN, slot: 4 }, Sent::Hotbar(2)]);
        assert!(fixture.sync().is_empty());
    }

    #[test]
    fn a_rejected_stack_request_gets_only_its_error_response() {
        use bevy_ecs::message::Messages;
        let mut fixture = sync_fixture();
        let tag = fixture.harness.world.resource_mut::<InventoryReplies>().register(
            fixture.viewer,
            PendingReply::Stack {
                client_request_id: -1,
                layout: Vec::new(),
            },
        );
        let viewer = fixture.viewer;
        fixture.harness.world.resource_mut::<Messages<InventoryResolved>>().write(InventoryResolved {
            entity: viewer,
            tag,
            outcome: InventoryOutcome::Rejected,
            slots: Vec::new(),
        });
        fixture.results.run(&mut fixture.harness.world);
        assert_eq!(fixture.sent(), vec![Sent::Response]);
    }

    #[test]
    fn a_slot_changed_and_changed_back_within_a_tick_is_still_sent() {
        let mut fixture = sync_fixture();
        fixture.inventory().main_mut().set(4, stack(5, 3));
        fixture.sync();
        fixture.inventory().main_mut().set(4, stack(6, 1));
        fixture.inventory().main_mut().set(4, stack(5, 3));
        assert_eq!(fixture.sync(), vec![Sent::Slot { container: MAIN, slot: 4 }]);
    }

    #[test]
    fn syncing_a_player_without_changes_leaves_the_inventory_untouched() {
        let mut fixture = sync_fixture();
        let changed_tick = |fixture: &SyncFixture| fixture.harness.world.entity(fixture.viewer).get_change_ticks::<PlayerInventory>().unwrap().changed.get();
        fixture.inventory().main_mut().set(4, stack(5, 3));
        let marked = changed_tick(&fixture);
        fixture.harness.world.increment_change_tick();
        assert_eq!(fixture.sync().len(), 1);
        assert_eq!(changed_tick(&fixture), marked);
        assert!(!fixture.inventory().bypass_change_detection().is_dirty());
        fixture.harness.world.increment_change_tick();
        assert!(fixture.sync().is_empty());
        assert_eq!(changed_tick(&fixture), marked);
    }
}
