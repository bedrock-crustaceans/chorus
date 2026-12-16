use crate::inventory::PlayerInventory;
use crate::inventory::block_window::block_position;
use crate::inventory::container::BlockEntityChanged;
use crate::inventory::net::send_grid;
use crate::inventory::window::{
    BlockEventRequest, CraftingGridChanged, OpenWindows, Window, WindowBehavior, WindowBehaviors, WindowCloseCause, WindowClosed, WindowOpened, WindowRefreshRequest, behavior_of, large_grid_of,
    read_messages, window_behavior,
};
use crate::level::{DimensionAccess, DimensionId, Dimensions};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::BlockActorDataPacket;
use bedrock::protocol::v662::packets::BlockEventPacket;
use bevy_ecs::message::{MessageCursor, MessageReader};
use bevy_ecs::prelude::{Entity, Local, Query, Res, World};
use glam::IVec3;
use std::collections::HashMap;

pub(crate) fn send_packets(world: &mut World, viewer: Entity, packets: Vec<BedrockProtocol>) {
    let Some(mut session) = world.get_mut::<Session>(viewer) else {
        return;
    };
    for packet in packets {
        session.send(packet);
    }
}

fn content_packets(world: &World, behavior: &dyn WindowBehavior, viewer: Entity, window: Entity, id: ContainerID) -> Option<Vec<BedrockProtocol>> {
    let inventory = behavior.inventory(world, window)?;
    let ui = world.get::<PlayerInventory>(viewer)?.ui();
    Some(behavior.slot_packets(id, &inventory).into_iter().chain(behavior.ui_packets(id, ui)).collect())
}

pub fn send_window_opened(world: &mut World, mut cursor: Local<MessageCursor<WindowOpened>>) {
    for message in read_messages(world, &mut cursor) {
        let Some(behavior) = behavior_of(world, &message.kind) else {
            continue;
        };
        let Some(content) = content_packets(world, &*behavior, message.viewer, message.window, message.id) else {
            continue;
        };
        let packets = behavior
            .open_packets(world, message.window)
            .into_iter()
            .chain(content)
            .chain(behavior.data_packets(world, message.window))
            .collect();
        send_packets(world, message.viewer, packets);
    }
}

pub fn send_forced_closes(world: &mut World, mut cursor: Local<MessageCursor<WindowClosed>>) {
    for message in read_messages(world, &mut cursor) {
        if matches!(message.cause, WindowCloseCause::Player | WindowCloseCause::Disconnected) {
            continue;
        }
        let Some(behavior) = behavior_of(world, &message.kind) else {
            continue;
        };
        let packets = behavior.close_packets(world, message.window);
        send_packets(world, message.viewer, packets);
    }
}

pub fn send_window_refreshes(world: &mut World, mut cursor: Local<MessageCursor<WindowRefreshRequest>>) {
    for refresh in read_messages(world, &mut cursor) {
        let (Some(behavior), Some(&Window { id, .. })) = (window_behavior(world, refresh.window), world.get::<Window>(refresh.window)) else {
            continue;
        };
        let mut packets = Vec::new();
        if refresh.slots {
            packets.extend(content_packets(world, &*behavior, refresh.viewer, refresh.window, id).into_iter().flatten());
        }
        if refresh.progress {
            packets.extend(behavior.data_packets(world, refresh.window));
        }
        send_packets(world, refresh.viewer, packets);
    }
}

pub fn send_grid_changes(
    mut reader: MessageReader<CraftingGridChanged>,
    windows: Res<WindowBehaviors>,
    open: Query<&Window>,
    mut players: Query<(&mut Session, &PlayerInventory, Option<&OpenWindows>)>,
) {
    for change in reader.read() {
        if let Ok((mut session, inventory, viewer_windows)) = players.get_mut(change.entity) {
            send_grid(&mut session, inventory, large_grid_of(&windows, &open, viewer_windows));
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

pub fn block_actor_data_packet(level: &dyn DimensionAccess, dimension: DimensionId, position: IVec3) -> Option<BedrockProtocol> {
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

pub fn send_block_entity_data(mut reader: MessageReader<BlockEntityChanged>, level: Dimensions, mut sessions: Query<(&mut Session, &ChunkView)>) {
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
