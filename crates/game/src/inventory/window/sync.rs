use crate::inventory::container::BlockEntityChanged;
use crate::inventory::net::send_grid;
use crate::inventory::window::{BlockEventRequest, CraftingGridChanged, WindowBehaviors, WindowForceClosed, WindowOpened, WindowRefreshRequest, WindowTarget, window_inventory};
use crate::inventory::{EnderChest, PlayerInventory, WindowScratch};
use crate::level::{DimensionId, Level};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::protocol::BedrockProtocol;
use crate::world::block_entity::ActiveBlockEntities;
use crate::world::workbench::WorkbenchOpened;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::BlockActorDataPacket;
use bedrock::protocol::v662::packets::BlockEventPacket;
use bedrock::protocol::v662::packets::ContainerOpenPacket;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v685::packets::ContainerClosePacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2259::enums::ContainerType;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Query, Res};
use glam::IVec3;
use std::collections::HashMap;

const BLOCK_CONTAINER_ACTOR: i64 = -1;

fn block_container_open(container_id: ContainerID, container_type: ContainerType, position: IVec3) -> BedrockProtocol {
    BedrockProtocol::ContainerOpenPacket(
        ContainerOpenPacket {
            container_id,
            container_type,
            position: block_position(position),
            target_actor_id: ActorUniqueID(BLOCK_CONTAINER_ACTOR),
        }
        .into(),
    )
}

fn block_position(position: IVec3) -> NetworkBlockPosition {
    NetworkBlockPosition {
        x: position.x,
        y: position.y,
        z: position.z,
    }
}

pub fn send_window_opened(
    mut reader: MessageReader<WindowOpened>,
    windows: Res<WindowBehaviors>,
    store: Res<ActiveBlockEntities>,
    mut players: Query<(&mut Session, Option<&EnderChest>, Option<&WindowScratch>)>,
) {
    for message in reader.read() {
        let Ok((mut session, ender, scratch)) = players.get_mut(message.entity) else {
            continue;
        };
        let open = message.open;
        let Some(behavior) = windows.get(open.kind) else {
            continue;
        };
        let Some(inventory) = window_inventory(&open.source, &store, open.source.personal(ender.map(|chest| &chest.0), scratch.map(|scratch| &scratch.0))) else {
            continue;
        };
        let anchor = open.key();
        session.send(block_container_open(open.window, behavior.container_type(), anchor.position));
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

pub fn send_workbench_opened(mut reader: MessageReader<WorkbenchOpened>, mut players: Query<&mut Session>) {
    for message in reader.read() {
        let Ok(mut session) = players.get_mut(message.entity) else {
            continue;
        };
        session.send(block_container_open(message.open.window, ContainerType::Workbench, message.open.position));
    }
}

pub fn send_forced_closes(mut reader: MessageReader<WindowForceClosed>, windows: Res<WindowBehaviors>, mut sessions: Query<&mut Session>) {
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

pub fn send_window_refreshes(mut reader: MessageReader<WindowRefreshRequest>, windows: Res<WindowBehaviors>, store: Res<ActiveBlockEntities>, mut sessions: Query<&mut Session>) {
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

pub fn send_grid_changes(mut reader: MessageReader<CraftingGridChanged>, mut players: Query<(&mut Session, &PlayerInventory)>) {
    for change in reader.read() {
        if let Ok((mut session, inventory)) = players.get_mut(change.entity) {
            send_grid(&mut session, inventory, change.workbench);
        }
    }
}

pub fn send_block_events(mut reader: MessageReader<BlockEventRequest>, mut sessions: Query<(&mut Session, &ChunkView)>) {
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

pub fn block_actor_data_packet(level: &Level, dimension: DimensionId, position: IVec3) -> Option<BedrockProtocol> {
    let Some(nbtx::Value::Compound(tag)) = level.get_block_entity(dimension, position.into()) else {
        return None;
    };
    let actor_data_tags: HashMap<String, nbtx::Value> = tag
        .iter()
        .filter(|(key, _)| key.as_slice() != "Items".as_bytes())
        .map(|(key, value)| (String::from_utf8_lossy(key).into_owned(), value.clone()))
        .collect();
    Some(BedrockProtocol::BlockActorDataPacket(
        BlockActorDataPacket {
            block_position: block_position(position),
            actor_data_tags,
        }
        .into(),
    ))
}

pub fn send_block_entity_data(mut reader: MessageReader<BlockEntityChanged>, level: Res<Level>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for message in reader.read() {
        let Some(packet) = block_actor_data_packet(&level, message.dimension_id, message.position) else {
            continue;
        };
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != message.dimension_id {
                continue;
            }
            session.send(packet.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_containers_open_without_a_target_actor() {
        for container_type in [
            ContainerType::Container,
            ContainerType::Dispenser,
            ContainerType::Dropper,
            ContainerType::Hopper,
            ContainerType::Workbench,
        ] {
            let BedrockProtocol::ContainerOpenPacket(packet) = block_container_open(ContainerID::FIRST, container_type, IVec3::new(1, 2, 3)) else {
                panic!("expected a container open packet");
            };
            assert_eq!(packet.target_actor_id.0, -1);
            assert_eq!((packet.position.x, packet.position.y, packet.position.z), (1, 2, 3));
        }
    }
}
