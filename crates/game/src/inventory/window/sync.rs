use crate::inventory::PlayerInventory;
use crate::inventory::block_window::block_position;
use crate::inventory::net::send_grid;
use crate::inventory::window::{
    BlockEventRequest, CraftingGridChanged, OpenWindows, Window, WindowBehavior, WindowBehaviors, WindowCloseCause, WindowClosed, WindowOpened, WindowRefreshRequest, behavior_of, large_grid_of,
    read_messages, window_behavior,
};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::BlockActorDataPacket;
use bedrock::protocol::v662::packets::BlockEventPacket;
use bevy_ecs::message::{MessageCursor, MessageReader};
use bevy_ecs::prelude::{Changed, Entity, Local, Query, Res, World};
use chorus_level::Dimension;
use chorus_level::block_entity::{BlockEntity, BlockEntityOf, ClientNbt};
use glam::IVec3;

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

pub fn block_actor_data_packet(position: IVec3, client: &ClientNbt) -> Option<BedrockProtocol> {
    let Ok(nbtx::Value::Compound(tag)) = nbtx::from_varint_bytes::<nbtx::Value>(&mut client.bytes()) else {
        return None;
    };
    Some(BedrockProtocol::BlockActorDataPacket(
        BlockActorDataPacket {
            block_position: block_position(position),
            actor_data_tags: tag.into_iter().map(|(key, value)| (String::from_utf8_lossy(&key).into_owned(), value)).collect(),
        }
        .into(),
    ))
}

pub fn send_changed_block_entities(changed: Query<(&BlockEntity, &BlockEntityOf, &ClientNbt), Changed<ClientNbt>>, dimensions: Query<&Dimension>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for (at, of, client) in &changed {
        let Ok(dimension) = dimensions.get(of.0) else { continue };
        let Some(packet) = block_actor_data_packet(at.pos, client) else { continue };
        let chunk = (at.pos.x >> 4, at.pos.z >> 4);
        for (mut session, view) in &mut sessions {
            if session.get_state() == SessionState::Play && view.dimension == dimension.id() && view.sent.contains(&chunk) {
                session.send(packet.clone());
            }
        }
    }
}
