use crate::entity::components::actor_id::ActorId;
use crate::level::Level;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::server_auth::inventory::{EnderChest, PlayerInventory};
use crate::vanilla::inventory::send_grid;
use crate::world::block_entity::ActiveBlockEntities;
use crate::world::container::BlockEntityChangedMessage;
use crate::world::window::{BlockEventMessage, CraftingGridChangedMessage, WindowBehaviors, WindowForceClosedMessage, WindowOpenedMessage, WindowRefreshMessage, WindowTarget, window_inventory};
use crate::world::workbench::WorkbenchOpenedMessage;
use bedrock::protocol::v662::packets::{BlockActorDataPacket, BlockEventPacket, ContainerOpenPacket};
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2225::enums::ContainerType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Query, Res};
use glam::IVec3;
use std::collections::HashMap;

fn block_position(position: IVec3) -> NetworkBlockPosition {
    NetworkBlockPosition {
        x: position.x,
        y: position.y,
        z: position.z,
    }
}

pub fn send_window_opened(
    mut reader: MessageReader<WindowOpenedMessage>,
    windows: Res<WindowBehaviors>,
    store: Res<ActiveBlockEntities>,
    mut players: Query<(&mut Session, &ActorId, Option<&EnderChest>)>,
) {
    for message in reader.read() {
        let Ok((mut session, actor, ender)) = players.get_mut(message.entity) else {
            continue;
        };
        let open = message.open;
        let Some(behavior) = windows.get(open.kind) else {
            continue;
        };
        let Some(inventory) = window_inventory(&open.source, &store, ender.map(|chest| &chest.0)) else {
            continue;
        };
        let anchor = open.key();
        session.send(BedrockProtocol::ContainerOpenPacket(
            ContainerOpenPacket {
                container_id: open.window,
                container_type: behavior.container_type(),
                position: block_position(anchor.position),
                target_actor_id: ActorUniqueID(actor.unique_id),
            }
            .into(),
        ));
        for packet in behavior.slot_packets(open.window, &inventory) {
            session.send(packet);
        }
        if let Some(state) = store.state_of(&anchor) {
            for packet in behavior.data_packets(open.window, state) {
                session.send(packet);
            }
        }
    }
}

pub fn send_workbench_opened(mut reader: MessageReader<WorkbenchOpenedMessage>, mut players: Query<(&mut Session, &ActorId)>) {
    for message in reader.read() {
        let Ok((mut session, actor)) = players.get_mut(message.entity) else {
            continue;
        };
        session.send(BedrockProtocol::ContainerOpenPacket(
            ContainerOpenPacket {
                container_id: message.open.window,
                container_type: ContainerType::Workbench,
                position: block_position(message.open.position),
                target_actor_id: ActorUniqueID(actor.unique_id),
            }
            .into(),
        ));
    }
}

pub fn send_forced_closes(mut reader: MessageReader<WindowForceClosedMessage>, windows: Res<WindowBehaviors>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        let Ok(mut session) = sessions.get_mut(message.entity) else {
            continue;
        };
        let (container_id, container_type) = match message.target {
            WindowTarget::Window(open) => {
                let Some(behavior) = windows.get(open.kind) else {
                    continue;
                };
                (open.window, behavior.container_type())
            }
            WindowTarget::Workbench(open) => (open.window, ContainerType::Workbench),
        };
        session.send(BedrockProtocol::ContainerClosePacket(
            ContainerClosePacket {
                container_id,
                container_type,
                server_initiated_close: true,
            }
            .into(),
        ));
    }
}

pub fn send_window_refreshes(mut reader: MessageReader<WindowRefreshMessage>, windows: Res<WindowBehaviors>, store: Res<ActiveBlockEntities>, mut sessions: Query<&mut Session>) {
    for refresh in reader.read() {
        let (Some(behavior), Ok(mut session)) = (windows.get(refresh.open.kind), sessions.get_mut(refresh.viewer)) else {
            continue;
        };
        if refresh.slots
            && let Some(inventory) = window_inventory(&refresh.open.source, &store, None)
        {
            for packet in behavior.slot_packets(refresh.open.window, &inventory) {
                session.send(packet);
            }
        }
        if refresh.progress
            && let Some(state) = store.state_of(&refresh.key)
        {
            for packet in behavior.data_packets(refresh.open.window, state) {
                session.send(packet);
            }
        }
    }
}

pub fn send_grid_changes(mut reader: MessageReader<CraftingGridChangedMessage>, mut players: Query<(&mut Session, &PlayerInventory)>) {
    for change in reader.read() {
        if let Ok((mut session, inventory)) = players.get_mut(change.entity) {
            send_grid(&mut session, inventory, change.workbench);
        }
    }
}

pub fn send_block_events(mut reader: MessageReader<BlockEventMessage>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for message in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != message.dimension_id {
                continue;
            }

            session.send(BedrockProtocol::BlockEventPacket(
                BlockEventPacket {
                    block_position: block_position(message.position),
                    event_type: message.event_type,
                    event_value: message.value,
                }
                .into(),
            ));
        }
    }
}

pub fn send_block_entity_data(mut reader: MessageReader<BlockEntityChangedMessage>, level: Res<Level>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for message in reader.read() {
        let position = message.position;
        let Some(nbtx::Value::Compound(tag)) = level.get_block_entity(message.dimension_id, position.x, position.y, position.z) else {
            continue;
        };
        let actor_data_tags: HashMap<String, nbtx::Value> = tag
            .iter()
            .filter(|(key, _)| key.as_slice() != "Items".as_bytes())
            .map(|(key, value)| (String::from_utf8_lossy(key).into_owned(), value.clone()))
            .collect();

        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != message.dimension_id {
                continue;
            }
            session.send(BedrockProtocol::BlockActorDataPacket(
                BlockActorDataPacket {
                    block_position: block_position(position),
                    actor_data_tags: actor_data_tags.clone(),
                }
                .into(),
            ));
        }
    }
}
