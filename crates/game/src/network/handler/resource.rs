use crate::network::session::Session;
use crate::network::session::state::{SessionState, SessionStateChanged};
use crate::protocol::{BedrockProtocol, PacketReceived, in_arrival_order};
use crate::resource::PackConfig;
use crate::resource::ResourcePacks;
use crate::resource::resource_pack::PackKind;
use bedrock::protocol::v662::enums::PackType;
use bedrock::protocol::v662::packets::ResourcePackChunkDataPacket;
use bedrock::protocol::v662::packets::ResourcePackChunkRequestPacket;
use bedrock::protocol::v662::packets::ResourcePackDataInfoPacket;
use bedrock::protocol::v662::types::BaseGameVersion;
use bedrock::protocol::v662::types::Experiments;
use bedrock::protocol::v2168::packets::ResourcePackClientResponsePacket;
use bedrock::protocol::v2168::packets::ResourcePackEntry;
use bedrock::protocol::v2168::packets::ResourcePacksInfoPacket;
use bedrock::protocol::v2259::packets::PackEntry;
use bedrock::protocol::v2259::packets::ResourcePackStackPacket;
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::prelude::{Entity, Local, MessageWriter, ParamSet, Query, Res};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use tracing::warn;

/// Gap between two chunks sent to one client. Clients after 1.26.30 can fail the download when
/// chunks arrive too fast, so this matches gophertunnel's default pacing.
const CHUNK_SEND_DELAY: Duration = Duration::from_millis(200);

/// A session's pack download: packs still to announce, and chunk requests still to answer.
#[derive(Default)]
pub struct PackDownload {
    /// Packs the client asked for that have not been announced yet. Packs go one at a time, the
    /// next one announced after the last chunk of the current one.
    queued: VecDeque<String>,
    /// Chunk requests (pack name, chunk index) in the order the client sent them.
    requests: VecDeque<(String, u32)>,
    next_send: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourcePackResponseKind {
    Cancelled,
    Downloading,
    DownloadingFinished,
    StackFinished,
}

#[derive(Message, Clone, Debug)]
pub struct ResourcePackResponded {
    pub entity: Entity,
    pub response: ResourcePackResponseKind,
}

enum PackPacket<'a> {
    ChunkRequest(&'a ResourcePackChunkRequestPacket),
    Response(&'a ResourcePackClientResponsePacket),
}

pub fn handle_resource(
    packs: Res<PackConfig>,
    resource_packs: Res<ResourcePacks>,
    mut chunk_requests: MessageReader<PacketReceived<ResourcePackChunkRequestPacket>>,
    mut responses: MessageReader<PacketReceived<ResourcePackClientResponsePacket>>,
    mut state_message_set: ParamSet<(MessageReader<SessionStateChanged>, MessageWriter<SessionStateChanged>)>,
    mut response_writer: MessageWriter<ResourcePackResponded>,
    mut sessions: Query<&mut Session>,
    mut downloads: Local<HashMap<Entity, PackDownload>>,
) {
    for ev in state_message_set.p0().read() {
        if ev.to != SessionState::Resource {
            continue;
        };

        let Ok(mut session) = sessions.get_mut(ev.entity) else {
            continue;
        };

        let entries: Vec<ResourcePackEntry> = resource_packs
            .packs()
            .iter()
            .map(|pack| ResourcePackEntry {
                id: pack.uuid,
                version: pack.version.clone(),
                size: pack.size(),
                content_key: String::new(),
                sub_pack_name: String::new(),
                content_identity: String::new(),
                has_scripts: pack.has_scripts,
                is_addon: false,
                is_ray_tracing_capable: false,
                cdn_url: String::new(),
            })
            .collect();

        session.send(BedrockProtocol::ResourcePacksInfoPacket(
            ResourcePacksInfoPacket {
                resource_pack_required: packs.force_accept,
                has_addon_packs: false,
                has_scripts: entries.iter().any(|e| e.has_scripts),
                force_disable_vibrant_visuals: packs.force_disable_vibrant_visuals,
                world_template_uuid: Default::default(),
                world_template_version: String::new(),
                resource_packs: entries,
            }
            .into(),
        ));
    }

    let received: Vec<(u64, (Entity, PackPacket))> = chunk_requests
        .read()
        .map(|ev| (ev.sequence, (ev.entity, PackPacket::ChunkRequest(&ev.packet))))
        .chain(responses.read().map(|ev| (ev.sequence, (ev.entity, PackPacket::Response(&ev.packet)))))
        .collect();
    for (entity, packet) in in_arrival_order(received) {
        let Ok(mut session) = sessions.get_mut(entity) else {
            continue;
        };
        if session.is_closed() || session.get_state() != SessionState::Resource {
            continue;
        }

        match packet {
            PackPacket::ChunkRequest(packet) => {
                downloads.entry(entity).or_default().requests.push_back((packet.resource_name.clone(), packet.chunk));
            }
            PackPacket::Response(packet) => {
                handle_client_response(entity, &packs, &mut session, &resource_packs, packet, &mut downloads, &mut state_message_set.p1(), &mut response_writer);
            }
        }
    }

    send_chunks(&mut downloads, &mut sessions, &resource_packs);
}

/// Answers at most one chunk request per session every [`CHUNK_SEND_DELAY`], and announces the
/// next queued pack once the current one's last chunk is out.
fn send_chunks(downloads: &mut HashMap<Entity, PackDownload>, sessions: &mut Query<&mut Session>, resource_packs: &ResourcePacks) {
    let now = Instant::now();

    downloads.retain(|&entity, download| {
        let Ok(mut session) = sessions.get_mut(entity) else {
            return false;
        };
        if session.is_closed() || session.get_state() != SessionState::Resource {
            return false;
        }
        if download.next_send.is_some_and(|at| now < at) {
            return true;
        }
        let Some((resource_name, chunk_id)) = download.requests.pop_front() else {
            return true;
        };

        if let Some(last_chunk) = send_chunk(&mut session, resource_packs, &resource_name, chunk_id) {
            download.next_send = Some(now + CHUNK_SEND_DELAY);
            if last_chunk {
                announce_next(&mut session, resource_packs, download);
            }
        }
        true
    });
}

/// Sends the next queued pack's size, chunk layout and hash, which the client needs before it
/// requests that pack's chunks. Unknown packs are skipped.
fn announce_next(session: &mut Session, resource_packs: &ResourcePacks, download: &mut PackDownload) {
    let pack = loop {
        let Some(pack_id) = download.queued.pop_front() else {
            return;
        };
        match resource_packs.get(&pack_id) {
            Some(pack) => break pack,
            None => warn!("client requested unknown pack {pack_id}"),
        }
    };

    session.send(BedrockProtocol::ResourcePackDataInfoPacket(
        ResourcePackDataInfoPacket {
            resource_name: pack.pack_id(),
            chunk_size: crate::resource::resource_pack::CHUNK_SIZE as u32,
            chunk_amount: pack.chunk_count(),
            file_size: pack.size(),
            file_hash: pack.hash.clone(),
            is_premium: false,
            pack_type: match pack.kind {
                PackKind::WorldTemplate => PackType::WorldTemplate,
                PackKind::Addon => PackType::Addon,
                PackKind::Behavior => PackType::Behavior,
                PackKind::Resources => PackType::Resources,
                PackKind::Skins => PackType::Skins,
            },
        }
        .into(),
    ));
}

/// Sends one chunk, returning whether it was the pack's last, or `None` if the request was invalid.
fn send_chunk(session: &mut Session, resource_packs: &ResourcePacks, resource_name: &str, chunk_id: u32) -> Option<bool> {
    let Some(pack) = resource_packs.get(resource_name) else {
        warn!("chunk request for unknown pack {resource_name}");
        return None;
    };

    if chunk_id >= pack.chunk_count() {
        warn!(count = pack.chunk_count(), "chunk {chunk_id} out of range for pack {resource_name}");
        return None;
    }

    let byte_offset = chunk_id as u64 * crate::resource::resource_pack::CHUNK_SIZE;
    let chunk_data = pack.get_chunk(chunk_id).to_vec();

    session.send(BedrockProtocol::ResourcePackChunkDataPacket(
        ResourcePackChunkDataPacket {
            resource_name: resource_name.to_string(),
            chunk_id,
            byte_offset,
            chunk_data,
        }
        .into(),
    ));

    Some(chunk_id + 1 == pack.chunk_count())
}

fn handle_client_response(
    entity: Entity,
    packs: &PackConfig,
    session: &mut Session,
    resource_packs: &ResourcePacks,
    packet: &ResourcePackClientResponsePacket,
    downloads: &mut HashMap<Entity, PackDownload>,
    state_writer: &mut MessageWriter<SessionStateChanged>,
    response_writer: &mut MessageWriter<ResourcePackResponded>,
) {
    match packet {
        ResourcePackClientResponsePacket::Cancel => {
            response_writer.write(ResourcePackResponded {
                entity,
                response: ResourcePackResponseKind::Cancelled,
            });

            downloads.remove(&entity);
            session.close(Some("disconnectionScreen.noReason"));
        }
        ResourcePackClientResponsePacket::Downloading(pack_ids) => {
            // The client only requests chunks after it has been told a pack's size and hash.
            // Packs are announced one at a time, like gophertunnel does.
            let download = downloads.entry(entity).or_default();
            download.queued.extend(pack_ids.iter().cloned());
            announce_next(session, resource_packs, download);

            response_writer.write(ResourcePackResponded {
                entity,
                response: ResourcePackResponseKind::Downloading,
            });
        }
        ResourcePackClientResponsePacket::DownloadingFinished => {
            response_writer.write(ResourcePackResponded {
                entity,
                response: ResourcePackResponseKind::DownloadingFinished,
            });
            downloads.remove(&entity);

            let addon_list: Vec<PackEntry> = resource_packs
                .packs()
                .iter()
                .map(|pack| PackEntry {
                    id: pack.uuid.to_string(),
                    version: pack.version.clone(),
                    sub_pack_name: String::new(),
                })
                .collect();

            session.send(BedrockProtocol::ResourcePackStackPacket(
                ResourcePackStackPacket {
                    texture_pack_required: packs.force_accept,
                    addon_list,
                    base_game_version: BaseGameVersion("*".to_string()),
                    experiments: Experiments {
                        experiments: vec![],
                        ever_toggled: false,
                    },
                    editor_pack_types: 0,
                }
                .into(),
            ));
        }
        ResourcePackClientResponsePacket::ResourcePackStackFinished => {
            response_writer.write(ResourcePackResponded {
                entity,
                response: ResourcePackResponseKind::StackFinished,
            });

            session.set_state(SessionState::Setup, state_writer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use chorus_core::config::NetworkLimitsConfig;

    fn world() -> World {
        let mut world = World::new();
        world.init_resource::<PackConfig>();
        world.init_resource::<ResourcePacks>();
        world.init_resource::<Messages<SessionStateChanged>>();
        world.init_resource::<Messages<ResourcePackResponded>>();
        world.init_resource::<Messages<PacketReceived<ResourcePackChunkRequestPacket>>>();
        world.init_resource::<Messages<PacketReceived<ResourcePackClientResponsePacket>>>();
        world
    }

    fn session_in(world: &mut World, state: SessionState) -> Entity {
        let entity = world.spawn_empty().id();
        let session = Session::new(
            entity,
            crate::network::transport::SessionId {
                transport: "test",
                key: std::sync::Arc::from("player"),
                encryption: false,
            },
            crate::network::session::login::LoginConfig {
                options: bedrock::network::login::LoginOptions::default(),
                settings: bedrock::network::login::NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        world.entity_mut(entity).insert(session);
        world
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                sessions.get_mut(entity).unwrap().set_state(state.clone(), &mut writer);
            })
            .unwrap();
        world.resource_mut::<Messages<SessionStateChanged>>().clear();
        entity
    }

    fn respond(world: &mut World, entity: Entity, packet: ResourcePackClientResponsePacket) -> SessionState {
        world.write_message(PacketReceived { entity, sequence: 1, packet });
        world.run_system_once(handle_resource).unwrap();
        world.get::<Session>(entity).unwrap().get_state()
    }

    #[test]
    fn a_finished_pack_stack_starts_the_setup() {
        let mut world = world();
        let entity = session_in(&mut world, SessionState::Resource);
        assert_eq!(respond(&mut world, entity, ResourcePackClientResponsePacket::ResourcePackStackFinished), SessionState::Setup);
    }

    #[test]
    fn a_player_in_the_game_cannot_return_to_the_setup() {
        let mut world = world();
        let entity = session_in(&mut world, SessionState::Play);
        assert_eq!(respond(&mut world, entity, ResourcePackClientResponsePacket::ResourcePackStackFinished), SessionState::Play);
        assert!(world.resource::<Messages<SessionStateChanged>>().is_empty());
        assert!(world.resource::<Messages<ResourcePackResponded>>().is_empty());
    }

    #[test]
    fn sessions_that_have_not_logged_in_or_are_closed_cannot_reach_the_setup() {
        let mut world = world();
        let new = session_in(&mut world, SessionState::Negotiating);
        assert_eq!(respond(&mut world, new, ResourcePackClientResponsePacket::ResourcePackStackFinished), SessionState::Negotiating);
        let closed = session_in(&mut world, SessionState::Resource);
        world.get_mut::<Session>(closed).unwrap().close(None);
        assert_eq!(respond(&mut world, closed, ResourcePackClientResponsePacket::ResourcePackStackFinished), SessionState::Resource);
    }
}
