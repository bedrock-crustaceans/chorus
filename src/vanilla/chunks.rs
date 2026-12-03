use crate::core::config::NetworkConfig;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::heightmap::{self, Heights, SubChunkHeights};
use crate::level::level::Level;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::session::Session;
use crate::player::PLAYER_EYE_HEIGHT;
use crate::player::chunk_view::ChunkView;
use crate::server_auth::movement::AuthoritativeMovement;
use crate::vanilla::blob_cache::{ClientBlobCache, blob_id};
use crate::world::chunks::{ChunkPayload, ChunkPipeline, DimensionSwitchMessage, SharedPayload, ViewChangedMessage, chunk_allowance};
use bedrock::protocol::v662::enums::{PlayStatus, PlayerActionType};
use bedrock::protocol::v662::packets::{NetworkChunkPublisherUpdatePacket, PlayerActionPacket};
use bedrock::protocol::v662::types::{ActorRuntimeID, BlockPos, ChunkPos};
use bedrock::protocol::v712::packets::ChangeDimensionPacket;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v2168::types::SubChunkPos;
use bedrock::protocol::v2193::packets::{HeightMapData, HeightMapDataType, SubChunkDataEntry, SubChunkPacket, SubChunkRequestResult};
use bedrock::protocol::v2225::packets::LevelChunkPacket;
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::*;
use bevy_ecs::system::In;
use chorus_core::schedule::{Budget, Wake};
use chorus_level::chunk::Chunk;
use glam::Vec3;
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use tracing::debug;

pub struct VanillaChunkPayload {
    source: Arc<Chunk>,
    sub_chunk_count: u32,
    sub_chunk_limit: u16,
    // every sub chunk, then all biomes, each with its id; this is what a caching client gets by id
    blobs: Vec<(u64, Arc<[u8]>)>,
    // border blocks and block entities, never cached
    tail: Vec<u8>,
    // the whole thing glued back together, only built once some client without the cache needs it
    full: OnceLock<Vec<u8>>,
}

impl VanillaChunkPayload {
    fn len(&self) -> usize {
        self.blobs.iter().map(|(_, blob)| blob.len()).sum::<usize>() + self.tail.len()
    }

    fn full(&self) -> &[u8] {
        self.full.get_or_init(|| {
            let mut data = Vec::with_capacity(self.len());
            for (_, blob) in &self.blobs {
                data.extend_from_slice(blob);
            }
            data.extend_from_slice(&self.tail);
            data
        })
    }
}

impl ChunkPayload for VanillaChunkPayload {
    fn source(&self) -> &Arc<Chunk> {
        &self.source
    }

    fn byte_len(&self) -> usize {
        self.len()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

pub fn build_payload(chunk: Arc<Chunk>) -> SharedPayload {
    Arc::new(build_vanilla_payload(chunk))
}

fn build_vanilla_payload(chunk: Arc<Chunk>) -> VanillaChunkPayload {
    let mut blobs: Vec<Vec<u8>> = chunk
        .sub_chunks()
        .iter()
        .enumerate()
        .map(|(i, sub_chunk)| sub_chunk.serialize_network(chunk.min_sub_chunk_y().wrapping_add(i as i8)))
        .collect();
    blobs.push(chunk.sub_chunks().iter().flat_map(|sub_chunk| sub_chunk.serialize_biomes()).collect());

    let mut tail = vec![0u8]; // border blocks
    tail.extend(chunk.serialize_block_entities(None));

    VanillaChunkPayload {
        sub_chunk_count: chunk.sub_chunk_count() as u32,
        sub_chunk_limit: chunk.highest_non_air_sub_chunk_y() as u16,
        blobs: blobs.into_iter().map(|blob| (blob_id(&blob), Arc::from(blob))).collect(),
        tail,
        full: OnceLock::new(),
        source: chunk,
    }
}

#[derive(Component, Default)]
pub struct ClientWorldState {
    network_dimension: i32,
    loading_screens: i32,
}

pub fn track_world_state(trigger: On<Add<ChunkView>>, mut commands: Commands) {
    commands.entity(trigger.entity).insert(ClientWorldState::default());
}

fn detour_dimension(network_id: i32) -> i32 {
    (network_id + 1) % 3
}

fn send_change_dimension(session: &mut Session, feet: Vec3, state: &mut ClientWorldState, network_id: i32) {
    state.loading_screens += 1;
    session.send(BedrockProtocol::ChangeDimensionPacket(
        ChangeDimensionPacket {
            dimension_id: network_id,
            position: (feet.x, feet.y, feet.z),
            respawn: false,
            loading_screen_id: Some(state.loading_screens),
        }
        .into(),
    ));
}

pub fn send_dimension_switches(mut reader: MessageReader<DimensionSwitchMessage>, mut players: Query<(&mut Session, &Transform, Option<&AuthoritativeMovement>, &ActorId, &mut ClientWorldState)>) {
    for message in reader.read() {
        let Ok((mut session, transform, movement, actor, mut state)) = players.get_mut(message.entity) else {
            continue;
        };
        let eye_height = movement.map_or(PLAYER_EYE_HEIGHT, |movement| movement.state.dimensions.eye_height);
        let feet = transform.position - Vec3::Y * eye_height;
        if state.network_dimension == message.network_id {
            send_change_dimension(&mut session, feet, &mut state, detour_dimension(message.network_id));
        }
        state.network_dimension = message.network_id;
        send_change_dimension(&mut session, feet, &mut state, message.network_id);
        session.send_play_status(PlayStatus::PlayerSpawn, false);

        let origin = || NetworkBlockPosition { x: 0, y: 0, z: 0 };
        session.send(BedrockProtocol::PlayerActionPacket(
            PlayerActionPacket {
                player_runtime_id: ActorRuntimeID(actor.runtime_id),
                action: PlayerActionType::ChangeDimensionAck,
                block_position: origin(),
                result_pos: origin(),
                face: 0,
            }
            .into(),
        ));
    }
}

pub fn send_view_updates(mut reader: MessageReader<ViewChangedMessage>, mut players: Query<(&mut Session, &Transform, &ChunkView)>) {
    for message in reader.read() {
        if let Ok((mut session, transform, view)) = players.get_mut(message.entity) {
            send_publisher_update(&mut session, transform, view.radius, view.sent.iter());
        }
    }
}

fn send_publisher_update<'a>(session: &mut Session, transform: &Transform, radius: i32, built: impl Iterator<Item = &'a (i32, i32)>) {
    session.send(BedrockProtocol::NetworkChunkPublisherUpdatePacket(
        NetworkChunkPublisherUpdatePacket {
            new_view_position: BlockPos {
                x: transform.position.x.floor() as i32,
                y: transform.position.y.floor() as i32,
                z: transform.position.z.floor() as i32,
            },
            new_view_radius: (radius as u32) << 4,
            server_built_chunks: built.map(|&(x, z)| ChunkPos { x, z }).collect(),
        }
        .into(),
    ));
}

pub fn transmit_pending_chunks(
    _budget: In<Budget>,
    network: Res<NetworkConfig>,
    mut query: Query<(&mut Session, &Transform, &mut ChunkView, Option<&mut ClientBlobCache>)>,
    level: Res<Level>,
    mut pipeline: ResMut<ChunkPipeline>,
    mut average_chunk_bytes: Local<usize>,
) -> Wake {
    pipeline.collect();
    let mut selections: Vec<Vec<(i32, i32)>> = Vec::new();
    for (session, _, view, _) in query.iter() {
        let Some(dimension) = level.dimension(view.dimension) else {
            selections.push(Vec::new());
            continue;
        };
        let limit = chunk_allowance(session.send_capacity(), *average_chunk_bytes);
        selections.push(pipeline.plan_delivery(view, dimension, limit));
    }

    let chunks = &network.chunks;
    let mut sent_keys: HashSet<(i32, i32, i32)> = HashSet::new();
    for ((mut session, transform, mut view, mut cache), selection) in query.iter_mut().zip(selections) {
        let dimension_id = view.dimension;
        let mut sent: Vec<(i32, i32)> = Vec::new();

        for (x, z) in selection {
            let Some(shared) = pipeline.payload(&(dimension_id, x, z)) else {
                debug!("chunk {},{} planned for delivery has no payload: dimension={} session={:?}", x, z, dimension_id, session.id);
                continue;
            };
            let Some(payload) = shared.as_any().downcast_ref::<VanillaChunkPayload>() else {
                debug!("chunk {},{} payload is not a vanilla payload: dimension={}", x, z, dimension_id);
                continue;
            };

            let cached = if chunks.cache { cache.as_mut().filter(|cache| cache.has_room(payload.blobs.len())) } else { None };

            let (cache_blobs, serialized_chunk_data) = match cached {
                Some(cache) => {
                    cache.track(&payload.blobs);
                    (payload.blobs.iter().map(|(id, _)| *id).collect(), payload.tail.clone())
                }
                None => (vec![], if chunks.subchunks { payload.tail.clone() } else { payload.full().to_vec() }),
            };

            session.send(BedrockProtocol::LevelChunkPacket(
                LevelChunkPacket {
                    chunk_position: ChunkPos { x, z },
                    dimension_id: level.network_id(view.dimension).unwrap_or(view.dimension),
                    sub_chunk_count: if chunks.subchunks { 0 } else { payload.sub_chunk_count },
                    client_request_sub_chunk_limit: chunks.subchunks.then_some(payload.sub_chunk_limit as i32),
                    cache_enabled: !cache_blobs.is_empty(),
                    cache_blobs,
                    serialized_chunk_data,
                    is_client_biome_update: false,
                }
                .into(),
            ));

            sent.push((x, z));
            sent_keys.insert((dimension_id, x, z));
        }

        if sent.is_empty() {
            continue;
        }

        view.commit_sent(&sent);
        send_publisher_update(&mut session, transform, view.radius, sent.iter());
    }

    if !sent_keys.is_empty() {
        let total_bytes: usize = sent_keys.iter().filter_map(|key| pipeline.payload(key)).map(|payload| payload.byte_len()).sum();
        *average_chunk_bytes = total_bytes / sent_keys.len();
    }

    Wake::Done
}

const MAX_SUB_CHUNKS_PER_REQUEST: usize = 256;

fn sub_chunk_height_map(heights: Option<&Heights>, min_y: i32, sub_y: i8) -> (HeightMapDataType, Option<HeightMapData>) {
    let Some(heights) = heights else {
        return (HeightMapDataType::NoData, None);
    };
    match heightmap::for_sub_chunk(heights, min_y, sub_y) {
        SubChunkHeights::TooHigh => (HeightMapDataType::AllTooHigh, None),
        SubChunkHeights::TooLow => (HeightMapDataType::AllTooLow, None),
        SubChunkHeights::Data(values) => {
            let mut runs = [[0i8; HeightMapData::RUN_LENGTH]; HeightMapData::RUN_COUNT];
            for (run, row) in runs.iter_mut().zip(values.as_chunks::<{ HeightMapData::RUN_LENGTH }>().0) {
                *run = *row;
            }
            (HeightMapDataType::HasData, Some(HeightMapData { runs }))
        }
    }
}

fn resolve_sub_chunk_position(center: (i32, i32, i32), offset: (i32, i32, i32)) -> Option<(i32, i8, i32)> {
    let x = center.0.checked_add(offset.0)?;
    let y = i8::try_from(center.1.checked_add(offset.1)?).ok()?;
    let z = center.2.checked_add(offset.2)?;
    Some((x, y, z))
}

pub fn handle_sub_chunk_request(
    mut reader: MessageReader<PacketReceivedMessage>,
    mut query: Query<(&mut Session, Option<&mut ClientBlobCache>, &ChunkView)>,
    level: Res<Level>,
    network: Res<NetworkConfig>,
) {
    let chunks = &network.chunks;
    let (blobs_enabled, subchunks_enabled) = (chunks.cache, chunks.subchunks);

    for ev in reader.read() {
        let BedrockProtocol::SubChunkRequestPacket(packet) = &ev.packet else {
            continue;
        };

        if !subchunks_enabled {
            debug!("sub chunk request dropped: player={:?} sub chunk delivery is disabled", ev.entity);
            continue;
        }

        let Ok((mut session, mut cache, view)) = query.get_mut(ev.entity) else {
            debug!("sub chunk request dropped: player={:?} has no session or view", ev.entity);
            continue;
        };

        let Some(dim) = level.dimension(view.dimension) else {
            debug!("sub chunk request dropped: player={:?} dimension {} is not loaded", ev.entity, view.dimension);
            continue;
        };

        let mut entries = Vec::with_capacity(packet.sub_chunk_pos_offsets.len().min(MAX_SUB_CHUNKS_PER_REQUEST));
        let mut column_heights: HashMap<(i32, i32), Option<Heights>> = HashMap::new();

        for offset in packet.sub_chunk_pos_offsets.iter().take(MAX_SUB_CHUNKS_PER_REQUEST) {
            let mut height_map = (HeightMapDataType::NoData, None);
            let (result, raw_data) = match resolve_sub_chunk_position(packet.center_pos, (offset.offset_x as i32, offset.offset_y as i32, offset.offset_z as i32)) {
                None => (SubChunkRequestResult::IndexOutOfBounds, None),
                Some((cx, cy, cz)) => match dim.get_chunk(cx, cz) {
                    None => (SubChunkRequestResult::LevelChunkDoesntExist, None),
                    Some(chunk) => {
                        let heights = column_heights.entry((cx, cz)).or_insert_with(|| dim.light_table().map(|table| heightmap::compute(chunk, table)));
                        let sub_chunk = chunk.get_sub_chunk(cy);
                        if sub_chunk.is_some() {
                            height_map = sub_chunk_height_map(heights.as_ref(), chunk.min_y(), cy);
                        }
                        match sub_chunk {
                            None => (SubChunkRequestResult::IndexOutOfBounds, None),
                            Some(sc) if sc.is_all_air() => (SubChunkRequestResult::SuccessAllAir, None),
                            Some(sc) => {
                                let mut data = sc.serialize_network(cy);
                                data.extend(chunk.serialize_block_entities(Some(cy)));
                                (SubChunkRequestResult::Success, Some(data))
                            }
                        }
                    }
                },
            };

            let use_blobs = blobs_enabled && cache.is_some() && raw_data.is_some();
            let (blob_id, serialized_sub_chunk) = if use_blobs {
                let data = raw_data.as_ref().unwrap();
                let id = blob_id(data);

                if let Some(cache) = cache.as_deref_mut() {
                    cache.track(&[(id, Arc::from(data.clone()))]);
                }
                (Some(id), None)
            } else {
                (None, raw_data)
            };

            entries.push(SubChunkDataEntry {
                sub_chunk_pos_offset: offset.clone(),
                sub_chunk_request_result: result,
                serialized_sub_chunk,
                height_map_data_type: height_map.0.clone(),
                height_map_data: height_map.1.clone(),
                render_height_map_data_type: height_map.0,
                render_height_map_data: height_map.1,
                blob_id,
            });
        }

        let refused = entries
            .iter()
            .filter(|entry| !matches!(entry.sub_chunk_request_result, SubChunkRequestResult::Success | SubChunkRequestResult::SuccessAllAir))
            .count();
        if refused > 0 || packet.sub_chunk_pos_offsets.len() > MAX_SUB_CHUNKS_PER_REQUEST {
            debug!(
                "sub chunk request: player={:?} center={:?} requested={} answered={} refused={}",
                ev.entity,
                packet.center_pos,
                packet.sub_chunk_pos_offsets.len(),
                entries.len(),
                refused
            );
        }

        session.send(BedrockProtocol::SubChunkPacket(
            SubChunkPacket {
                cache_enabled: blobs_enabled,
                dimension_type: packet.dimension_type,
                center_pos: SubChunkPos {
                    x: packet.center_pos.0,
                    y: packet.center_pos.1,
                    z: packet.center_pos.2,
                },
                sub_chunk_data: entries,
            }
            .into(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_chunk() -> Arc<Chunk> {
        Arc::new(Chunk::new(0, 0, -4, 24, 0, 1))
    }

    #[test]
    fn a_payload_built_from_the_same_chunk_matches_a_direct_build() {
        let chunk = small_chunk();
        let first = build_vanilla_payload(chunk.clone());
        let second = build_vanilla_payload(chunk);
        assert_eq!(first.len(), second.len());
        assert_eq!(first.full(), second.full());
        assert_eq!(first.sub_chunk_count, second.sub_chunk_count);
    }

    #[test]
    fn the_shared_payload_hands_back_the_vanilla_type_and_its_size() {
        let shared = build_payload(small_chunk());
        let payload = shared.as_any().downcast_ref::<VanillaChunkPayload>().expect("a vanilla payload");
        assert_eq!(shared.byte_len(), payload.len());
        assert!(shared.byte_len() > 0);
    }

    struct Column {
        blocks: crate::block::block_registry::BlockRegistry,
        table: crate::level::light::LightTable,
        chunk: Chunk,
    }

    impl Column {
        fn with_ground(top: i32) -> Self {
            let mut blocks = crate::block::block_registry::BlockRegistry::new();
            blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
            let table = crate::level::light::LightTable::from_registry(&blocks);
            let air = blocks.air();
            let stone = blocks.get_block_id("minecraft:stone").unwrap();
            let mut chunk = Chunk::new(0, 0, -4, 24, air, 1);
            for x in 0..16 {
                for z in 0..16 {
                    for y in -64..top {
                        chunk.set_block(x, y, z, 0, stone);
                    }
                }
            }
            Self { blocks, table, chunk }
        }

        fn set(&mut self, x: u8, y: i32, z: u8, identifier: &str) {
            let id = self.blocks.get_block_id(identifier).unwrap();
            self.chunk.set_block(x, y, z, 0, id);
        }

        fn sub_chunk(&self, sub_y: i8) -> (HeightMapDataType, Option<HeightMapData>) {
            sub_chunk_height_map(Some(&heightmap::compute(&self.chunk, &self.table)), self.chunk.min_y(), sub_y)
        }
    }

    #[test]
    fn sub_chunk_heightmaps_mark_the_ground_and_the_sub_chunks_above_and_below_it() {
        let column = Column::with_ground(4);
        let (kind, data) = column.sub_chunk(0);
        assert_eq!(kind, HeightMapDataType::HasData);
        assert!(data.unwrap().runs.iter().flatten().all(|value| *value == 3));

        let (above, data) = column.sub_chunk(1);
        assert_eq!(above, HeightMapDataType::AllTooLow);
        assert!(data.is_none());

        let (below, data) = column.sub_chunk(-1);
        assert_eq!(below, HeightMapDataType::AllTooHigh);
        assert!(data.is_none());

        let (missing, data) = sub_chunk_height_map(None, -64, 0);
        assert_eq!(missing, HeightMapDataType::NoData);
        assert!(data.is_none());
    }

    #[test]
    fn sub_chunk_heightmaps_follow_block_edits() {
        let mut column = Column::with_ground(4);
        column.set(3, 20, 5, "minecraft:stone");
        let (kind, data) = column.sub_chunk(1);
        assert_eq!(kind, HeightMapDataType::HasData);
        let runs = data.unwrap().runs;
        assert_eq!(runs[5][3], 4);
        assert_eq!(runs[5][4], -1);
        assert_eq!(column.sub_chunk(0).1.unwrap().runs[5][3], 15);

        column.set(3, 20, 5, "minecraft:air");
        column.set(3, 3, 5, "minecraft:air");
        assert_eq!(column.sub_chunk(1).0, HeightMapDataType::AllTooLow);
        assert_eq!(column.sub_chunk(0).1.unwrap().runs[5][3], 2);
    }

    #[test]
    fn resolves_in_range_positions() {
        assert_eq!(resolve_sub_chunk_position((10, 0, -3), (1, -4, 2)), Some((11, -4, -1)));
    }

    #[test]
    fn rejects_overflow_and_out_of_range_y() {
        assert_eq!(resolve_sub_chunk_position((i32::MAX, 0, 0), (1, 0, 0)), None);
        assert_eq!(resolve_sub_chunk_position((0, 0, i32::MIN), (0, 0, -1)), None);
        assert_eq!(resolve_sub_chunk_position((0, 256, 0), (0, 0, 0)), None);
        assert_eq!(resolve_sub_chunk_position((0, 100, 0), (0, 100, 0)), None);
    }
}
