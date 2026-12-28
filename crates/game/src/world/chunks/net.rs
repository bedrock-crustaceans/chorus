use crate::core::config::NetworkConfig;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::generator::dimension::Dimension;
use crate::level::heightmap::{self, Heights, SubChunkHeights};
use crate::level::{DimensionAccess, Dimensions};
use crate::network::session::{NetworkLoad, Session};
use crate::player::chunk_view::ChunkView;
use crate::player::movement::AuthoritativeMovement;
use crate::player::{PLAYER_EYE_HEIGHT, PendingTeleport};
use crate::protocol::{BedrockProtocol, PacketReceived};
use crate::server::ServerState;
use crate::world::chunks::blob_cache::{ClientBlobCache, blob_id};
use crate::world::chunks::{ChunkPayload, ChunkPipeline, ChunkSendTask, DimensionSwitched, SharedPayload, ViewChanged};
use bedrock::protocol::v662::packets::NetworkChunkPublisherUpdatePacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::BlockPos;
use bedrock::protocol::v662::types::ChunkPos;
use bedrock::protocol::v662::types::SubChunkPosOffset;
use bedrock::protocol::v712::packets::ChangeDimensionPacket;
use bedrock::protocol::v712::packets::{ServerBoundLoadingScreenPacket, ServerBoundLoadingScreenPacketType};
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bedrock::protocol::v1001::packets::SubChunkRequestPacket;
use bedrock::protocol::v2168::types::SubChunkPos;
use bedrock::protocol::v2193::packets::HeightMapData;
use bedrock::protocol::v2193::packets::HeightMapDataType;
use bedrock::protocol::v2193::packets::SubChunkDataEntry;
use bedrock::protocol::v2193::packets::SubChunkPacket;
use bedrock::protocol::v2193::packets::SubChunkRequestResult;
use bedrock::protocol::v2225::packets::LevelChunkPacket;
use bedrock::protocol::v2259::enums::PlayerActionType;
use bedrock::protocol::v2259::packets::PlayerActionPacket;
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{In, SystemParam};
use chorus_core::schedule::{Budget, Scheduler, Wake};
use chorus_level::block_entity::{BlockEntityIndex, ClientNbt};
use chorus_level::chunk::Chunk;
use glam::Vec3;
use std::any::Any;
use std::cmp::Reverse;
use std::sync::{Arc, OnceLock};
use tracing::debug;

const NO_BORDER_BLOCKS: u8 = 0;
const MAX_SUB_CHUNKS_PER_REQUEST: usize = 256;

type HeightMap = (HeightMapDataType, Option<HeightMapData>);

pub struct VanillaChunkPayload {
    source: Arc<Chunk>,
    sub_chunk_count: u32,
    sub_chunk_limit: u16,
    blobs: Vec<(u64, Arc<[u8]>)>,
    border_and_block_entities: Vec<u8>,
    full: OnceLock<Vec<u8>>,
}

impl VanillaChunkPayload {
    fn new(chunk: Arc<Chunk>) -> Self {
        let mut blobs: Vec<Vec<u8>> = chunk
            .sub_chunks()
            .iter()
            .enumerate()
            .map(|(i, sub_chunk)| sub_chunk.serialize_network(chunk.min_sub_chunk_y().wrapping_add(i as i8)))
            .collect();
        let mut biomes = Vec::new();
        for sub_chunk in chunk.sub_chunks() {
            sub_chunk.write_biomes(&mut biomes);
        }
        blobs.push(biomes);

        let mut border_and_block_entities = vec![NO_BORDER_BLOCKS];
        border_and_block_entities.extend(chunk.serialize_block_entities(None));

        Self {
            sub_chunk_count: chunk.sub_chunk_count() as u32,
            sub_chunk_limit: chunk.highest_non_air_sub_chunk_y() as u16,
            blobs: blobs.into_iter().map(|blob| (blob_id(&blob), Arc::from(blob))).collect(),
            border_and_block_entities,
            full: OnceLock::new(),
            source: chunk,
        }
    }

    fn len(&self) -> usize {
        self.blobs.iter().map(|(_, blob)| blob.len()).sum::<usize>() + self.border_and_block_entities.len()
    }

    fn full(&self) -> &[u8] {
        self.full.get_or_init(|| {
            let mut data = Vec::with_capacity(self.len());
            for (_, blob) in &self.blobs {
                data.extend_from_slice(blob);
            }
            data.extend_from_slice(&self.border_and_block_entities);
            data
        })
    }

    fn packet(&self, position: ChunkPos, dimension_id: i32, sub_chunk_requests: bool, cache: Option<&mut ClientBlobCache>, block_entities: &[u8]) -> LevelChunkPacket<BedrockProtocol> {
        let (cache_blobs, mut serialized_chunk_data) = match cache.filter(|cache| cache.has_room(self.blobs.len())) {
            Some(cache) => {
                cache.track(&self.blobs);
                (self.blobs.iter().map(|(id, _)| *id).collect(), self.border_and_block_entities.clone())
            }
            None if sub_chunk_requests => (Vec::new(), self.border_and_block_entities.clone()),
            None => (Vec::new(), self.full().to_vec()),
        };
        serialized_chunk_data.extend_from_slice(block_entities);

        LevelChunkPacket {
            chunk_position: position,
            dimension_id,
            sub_chunk_count: if sub_chunk_requests { 0 } else { self.sub_chunk_count },
            client_request_sub_chunk_limit: sub_chunk_requests.then_some(self.sub_chunk_limit as i32),
            cache_enabled: !cache_blobs.is_empty(),
            cache_blobs,
            serialized_chunk_data,
            is_client_biome_update: false,
        }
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
    Arc::new(VanillaChunkPayload::new(chunk))
}

const LOADING_SCREEN_TIMEOUT_TICKS: i64 = 200;

#[derive(Component, Default)]
pub struct ClientWorldState {
    network_dimension: i32,
    loading_screens: i32,
    open_loading_screen: Option<(i32, i64)>,
    finished: bool,
}

impl ClientWorldState {
    pub fn network_dimension(&self) -> i32 {
        self.network_dimension
    }

    pub fn is_loading(&self, tick: i64) -> bool {
        self.open_loading_screen.is_some_and(|(_, opened)| tick - opened < LOADING_SCREEN_TIMEOUT_TICKS)
    }

    #[cfg(test)]
    pub(crate) fn loading_since(tick: i64) -> Self {
        Self {
            open_loading_screen: Some((1, tick)),
            ..Self::default()
        }
    }

    pub fn take_finished(&mut self, tick: i64) -> bool {
        if self.open_loading_screen.is_some() && !self.is_loading(tick) {
            self.open_loading_screen = None;
            self.finished = true;
        }
        std::mem::take(&mut self.finished)
    }
}

pub fn handle_loading_screens(mut reader: MessageReader<PacketReceived<ServerBoundLoadingScreenPacket>>, mut states: Query<&mut ClientWorldState>) {
    for message in reader.read() {
        if !matches!(message.packet.packet_type, ServerBoundLoadingScreenPacketType::EndLoadingScreen) {
            continue;
        }
        let Ok(mut state) = states.get_mut(message.entity) else { continue };
        if state.open_loading_screen.is_some_and(|(id, _)| message.packet.loading_screen_id.is_none_or(|ended| ended >= id)) {
            state.open_loading_screen = None;
            state.finished = true;
        }
    }
}

#[derive(Component, Default)]
pub struct ChunkDelivery {
    tick: i64,
    sent_this_tick: usize,
    sub_chunk_requests: Vec<SubChunkRequest>,
}

impl ChunkDelivery {
    fn left_this_tick(&mut self, tick: i64, budget: usize) -> usize {
        if self.tick != tick {
            self.tick = tick;
            self.sent_this_tick = 0;
        }
        budget.saturating_sub(self.sent_this_tick)
    }
}

struct SubChunkRequest {
    dimension: DimensionId,
    dimension_type: i32,
    center: (i32, i32, i32),
    offsets: Vec<SubChunkPosOffset>,
}

impl SubChunkRequest {
    fn column(&self) -> (i32, i32) {
        (self.center.0, self.center.2)
    }
}

pub fn track_world_state(trigger: On<Add<ChunkView>>, views: Query<&ChunkView>, level: Option<Dimensions>, mut commands: Commands) {
    let network_dimension = views.get(trigger.entity).map_or(0, |view| {
        level
            .as_ref()
            .map(|level| level as &dyn DimensionAccess)
            .and_then(|level| level.network_id(view.dimension))
            .unwrap_or(view.dimension.0)
    });
    commands.entity(trigger.entity).insert((
        ClientWorldState {
            network_dimension,
            ..ClientWorldState::default()
        },
        ChunkDelivery::default(),
    ));
}

fn send_change_dimension(session: &mut Session, feet: Vec3, state: &mut ClientWorldState, network_id: i32, tick: i64) {
    state.loading_screens += 1;
    state.open_loading_screen = Some((state.loading_screens, tick));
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

fn feet(transform: &Transform, movement: Option<&AuthoritativeMovement>) -> Vec3 {
    let eye_height = movement.map_or(PLAYER_EYE_HEIGHT, |movement| movement.state.dimensions.eye_height);
    transform.position - Vec3::Y * eye_height
}

fn enter_dimension(session: &mut Session, feet: Vec3, state: &mut ClientWorldState, actor: &ActorId, network_id: i32, tick: i64) {
    state.network_dimension = network_id;
    send_change_dimension(session, feet, state, network_id, tick);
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

fn entry_network_id(level: &dyn DimensionAccess, world: DimensionId, current: i32) -> Option<i32> {
    match level.network_ids(world) {
        Some(ids) => ids.iter().copied().find(|id| *id != current),
        None => Some(world.0).filter(|id| *id != current),
    }
}

pub fn send_dimension_switches(
    server: Res<ServerState>,
    level: Dimensions,
    mut reader: MessageReader<DimensionSwitched>,
    mut players: Query<(&mut Session, &Transform, Option<&AuthoritativeMovement>, &ActorId, &mut ClientWorldState, Option<&mut PendingTeleport>)>,
) {
    let tick = server.tick();
    for message in reader.read() {
        let Ok((mut session, transform, movement, actor, mut state, pending)) = players.get_mut(message.entity) else {
            continue;
        };
        let Some(network_id) = entry_network_id(&level, message.world, state.network_dimension) else {
            continue;
        };
        if let Some(mut pending) = pending {
            pending.clear();
        }
        enter_dimension(&mut session, feet(transform, movement), &mut state, actor, network_id, tick);
    }
}

pub fn send_view_updates(mut reader: MessageReader<ViewChanged>, mut players: Query<(&mut Session, &Transform, &ChunkView)>) {
    for message in reader.read() {
        if let Ok((mut session, transform, view)) = players.get_mut(message.entity) {
            send_publisher_update(&mut session, transform.position, view.radius, view.sent.iter());
        }
    }
}

fn send_publisher_update<'a>(session: &mut Session, position: Vec3, radius: i32, built: impl Iterator<Item = &'a (i32, i32)>) {
    session.send(BedrockProtocol::NetworkChunkPublisherUpdatePacket(
        NetworkChunkPublisherUpdatePacket {
            new_view_position: BlockPos {
                x: position.x.floor() as i32,
                y: position.y.floor() as i32,
                z: position.z.floor() as i32,
            },
            new_view_radius: (radius as u32) << 4,
            server_built_chunks: built.map(|&(x, z)| ChunkPos { x, z }).collect(),
        }
        .into(),
    ));
}

fn chunk_budget(load: NetworkLoad, active_players: usize) -> usize {
    let budget = match load {
        NetworkLoad::Unrestricted => 40,
        NetworkLoad::Low => 20,
        NetworkLoad::Medium => 8,
        NetworkLoad::High => return 0,
    };
    (budget / active_players.max(1)).max(1)
}

fn chunk_column(position: Vec3) -> (i32, i32) {
    (position.x.floor() as i32 >> 4, position.z.floor() as i32 >> 4)
}

#[derive(SystemParam)]
pub struct ClientBlockEntities<'w, 's> {
    indices: Query<'w, 's, &'static BlockEntityIndex>,
    client: Query<'w, 's, &'static ClientNbt>,
}

impl ClientBlockEntities<'_, '_> {
    pub fn bytes(&self, dimension: Option<Entity>, chunk: (i32, i32), sub_y: Option<i8>) -> Vec<u8> {
        let mut bytes = Vec::new();
        let Some(index) = dimension.and_then(|dimension| self.indices.get(dimension).ok()) else {
            return bytes;
        };
        for (pos, entity) in index.in_chunk(chunk) {
            if sub_y.is_none_or(|sub_y| pos.y >> 4 == i32::from(sub_y))
                && let Ok(client) = self.client.get(entity)
            {
                bytes.extend_from_slice(client.bytes());
            }
        }
        bytes
    }
}

pub fn transmit_pending_chunks(
    _budget: In<Budget>,
    network: Res<NetworkConfig>,
    server: Res<ServerState>,
    level: Dimensions,
    block_entities: ClientBlockEntities,
    mut pipeline: ResMut<ChunkPipeline>,
    mut players: Query<(&mut Session, &Transform, &mut ChunkView, Option<&mut ClientBlobCache>, &mut ChunkDelivery, &ClientWorldState)>,
) -> Wake {
    pipeline.collect();
    let config = &network.chunks;
    let active_players = players.iter().count();

    for (mut session, transform, mut view, cache, mut delivery, state) in players.iter_mut() {
        let Some(dimension) = level.dimension(view.dimension) else {
            continue;
        };
        let mut cache = cache.filter(|_| config.cache);
        let budget = delivery.left_this_tick(server.tick(), chunk_budget(session.network_load(), active_players));

        order_sub_chunk_requests(&mut delivery.sub_chunk_requests, &view, chunk_column(transform.position));
        let dimension_entity = level.entity(view.dimension);
        let entity_bytes = |chunk: (i32, i32), sub_y: Option<i8>| block_entities.bytes(dimension_entity, chunk, sub_y);
        let released = release_sub_chunks(&mut session, dimension, cache.as_deref_mut(), &mut delivery.sub_chunk_requests, config.cache, budget, &entity_bytes);

        let network_dimension = state.network_dimension;
        let mut sent = Vec::new();
        for (x, z) in pipeline.plan_delivery(&view, dimension, budget - released) {
            let Some(shared) = pipeline.payload((view.dimension, x, z), session.palette_version()) else {
                debug!("chunk {},{} planned for delivery has no payload: dimension={} session={:?}", x, z, view.dimension, session.id);
                continue;
            };
            let Some(payload) = shared.as_any().downcast_ref::<VanillaChunkPayload>() else {
                debug!("chunk {},{} payload is not a vanilla payload: dimension={}", x, z, view.dimension);
                continue;
            };
            let packet = payload.packet(ChunkPos { x, z }, network_dimension, config.subchunks, cache.as_deref_mut(), &entity_bytes((x, z), None));
            session.send(BedrockProtocol::LevelChunkPacket(packet.into()));
            sent.push((x, z));
        }

        delivery.sent_this_tick += released + sent.len();
        if !sent.is_empty() {
            view.commit_sent(&sent);
            send_publisher_update(&mut session, transform.position, view.radius, sent.iter());
        }
    }

    Wake::Done
}

pub fn handle_sub_chunk_request(
    mut reader: MessageReader<PacketReceived<SubChunkRequestPacket<BedrockProtocol>>>,
    mut query: Query<(&ChunkView, &mut ChunkDelivery)>,
    network: Res<NetworkConfig>,
    mut scheduler: ResMut<Scheduler>,
) {
    for ev in reader.read() {
        let packet = &ev.packet;

        if !network.chunks.subchunks {
            debug!("sub chunk request dropped: player={:?} sub chunk delivery is disabled", ev.entity);
            continue;
        }

        let Ok((view, mut delivery)) = query.get_mut(ev.entity) else {
            debug!("sub chunk request dropped: player={:?} has no view", ev.entity);
            continue;
        };

        if packet.sub_chunk_pos_offsets.len() > MAX_SUB_CHUNKS_PER_REQUEST {
            debug!(
                "sub chunk request truncated: player={:?} center={:?} requested={}",
                ev.entity,
                packet.center_pos,
                packet.sub_chunk_pos_offsets.len()
            );
        }

        delivery.sub_chunk_requests.push(SubChunkRequest {
            dimension: view.dimension,
            dimension_type: packet.dimension_type,
            center: packet.center_pos,
            offsets: packet.sub_chunk_pos_offsets.iter().take(MAX_SUB_CHUNKS_PER_REQUEST).cloned().collect(),
        });
        scheduler.wake::<ChunkSendTask>();
    }
}

fn order_sub_chunk_requests(requests: &mut Vec<SubChunkRequest>, view: &ChunkView, player: (i32, i32)) {
    requests.retain(|request| request.dimension == view.dimension && view.sent.contains(&request.column()));
    requests.sort_by_key(|request| {
        let (x, z) = request.column();
        Reverse((x - player.0).pow(2) + (z - player.1).pow(2))
    });
}

type EntityBytes<'a> = &'a dyn Fn((i32, i32), Option<i8>) -> Vec<u8>;

fn release_sub_chunks(
    session: &mut Session,
    dimension: &Dimension,
    mut cache: Option<&mut ClientBlobCache>,
    requests: &mut Vec<SubChunkRequest>,
    cache_enabled: bool,
    budget: usize,
    entity_bytes: EntityBytes,
) -> usize {
    let mut released = 0;
    while released < budget
        && let Some(request) = requests.pop()
    {
        session.send(BedrockProtocol::SubChunkPacket(
            SubChunkPacket {
                cache_enabled,
                dimension_type: request.dimension_type,
                center_pos: SubChunkPos {
                    x: request.center.0,
                    y: request.center.1,
                    z: request.center.2,
                },
                sub_chunk_data: sub_chunk_entries(&request, dimension, cache.as_deref_mut(), entity_bytes),
            }
            .into(),
        ));
        released += 1;
    }
    released
}

fn sub_chunk_entries(request: &SubChunkRequest, dimension: &Dimension, mut cache: Option<&mut ClientBlobCache>, entity_bytes: EntityBytes) -> Vec<SubChunkDataEntry<BedrockProtocol>> {
    let entries: Vec<_> = request
        .offsets
        .iter()
        .map(|offset| sub_chunk_entry(request.center, offset, dimension, cache.as_deref_mut(), entity_bytes))
        .collect();

    let refused = entries
        .iter()
        .filter(|entry| !matches!(entry.sub_chunk_request_result, SubChunkRequestResult::Success | SubChunkRequestResult::SuccessAllAir))
        .count();
    if refused > 0 {
        debug!("sub chunk request: center={:?} answered={} refused={}", request.center, entries.len(), refused);
    }
    entries
}

fn sub_chunk_entry(center: (i32, i32, i32), offset: &SubChunkPosOffset, dimension: &Dimension, cache: Option<&mut ClientBlobCache>, entity_bytes: EntityBytes) -> SubChunkDataEntry<BedrockProtocol> {
    let (result, data, ((height_map_type, height_map), (render_height_map_type, render_height_map))) = look_up_sub_chunk(center, offset, dimension, entity_bytes);
    let (blob_id, serialized_sub_chunk) = match (data, cache) {
        (Some(data), Some(cache)) => {
            let id = blob_id(&data);
            cache.track(&[(id, Arc::from(data))]);
            (Some(id), None)
        }
        (data, _) => (None, data),
    };

    SubChunkDataEntry {
        sub_chunk_pos_offset: offset.clone(),
        sub_chunk_request_result: result,
        serialized_sub_chunk,
        height_map_data_type: height_map_type,
        height_map_data: height_map,
        render_height_map_data_type: render_height_map_type,
        render_height_map_data: render_height_map,
        blob_id,
    }
}

fn look_up_sub_chunk(center: (i32, i32, i32), offset: &SubChunkPosOffset, dimension: &Dimension, entity_bytes: EntityBytes) -> (SubChunkRequestResult, Option<Vec<u8>>, (HeightMap, HeightMap)) {
    let no_height_map = || ((HeightMapDataType::NoData, None), (HeightMapDataType::NoData, None));
    let Some((x, y, z)) = resolve_sub_chunk_position(center, (offset.offset_x as i32, offset.offset_y as i32, offset.offset_z as i32)) else {
        return (SubChunkRequestResult::IndexOutOfBounds, None, no_height_map());
    };
    let Some(chunk) = dimension.get_chunk(x, z) else {
        return (SubChunkRequestResult::LevelChunkDoesntExist, None, no_height_map());
    };
    let Some(sub_chunk) = chunk.get_sub_chunk(y) else {
        return (SubChunkRequestResult::IndexOutOfBounds, None, no_height_map());
    };

    let heights = dimension.light_table().map(|table| chunk.heights(table));
    let height_map = sub_chunk_height_maps(heights.as_ref(), chunk.min_y(), y);
    if sub_chunk.is_all_air() {
        return (SubChunkRequestResult::SuccessAllAir, None, height_map);
    }

    let mut data = sub_chunk.serialize_network(y);
    data.extend(chunk.serialize_block_entities(Some(y)));
    data.extend(entity_bytes((x, z), Some(y)));
    (SubChunkRequestResult::Success, Some(data), height_map)
}

fn resolve_sub_chunk_position(center: (i32, i32, i32), offset: (i32, i32, i32)) -> Option<(i32, i8, i32)> {
    let x = center.0.checked_add(offset.0)?;
    let y = i8::try_from(center.1.checked_add(offset.1)?).ok()?;
    let z = center.2.checked_add(offset.2)?;
    Some((x, y, z))
}

fn sub_chunk_height_maps(heights: Option<&(Heights, Heights)>, min_y: i32, sub_y: i8) -> (HeightMap, HeightMap) {
    let Some((light, render)) = heights else {
        return ((HeightMapDataType::NoData, None), (HeightMapDataType::NoData, None));
    };
    let height_map = sub_chunk_height_map(Some(light), min_y, sub_y);
    let render_height_map = sub_chunk_height_map(Some(render), min_y, sub_y);
    let copied = match (&height_map.1, &render_height_map.1) {
        (Some(light), Some(render)) => light.runs == render.runs,
        _ => false,
    };
    if height_map.0 == HeightMapDataType::HasData && render_height_map.0 == HeightMapDataType::HasData && copied {
        return (height_map, (HeightMapDataType::Copied, None));
    }
    (height_map, render_height_map)
}

fn sub_chunk_height_map(heights: Option<&Heights>, min_y: i32, sub_y: i8) -> HeightMap {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{DefaultLevel, InLevel, Level};
    use crate::network::session::state::SessionState;

    fn small_chunk() -> Arc<Chunk> {
        Arc::new(Chunk::new(0, 0, -4, 24, 0, 1))
    }

    #[test]
    fn building_a_payload_twice_gives_the_same_bytes() {
        let chunk = small_chunk();
        let first = VanillaChunkPayload::new(chunk.clone());
        let second = VanillaChunkPayload::new(chunk);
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
            blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
            let table = crate::level::light::LightTable::from_registry(&blocks);
            let air = blocks.air();
            let stone = blocks.get_block_id("minecraft:stone").unwrap();
            let mut chunk = Chunk::new(0, 0, -4, 24, air.raw(), 1);
            for x in 0..16 {
                for z in 0..16 {
                    for y in -64..top {
                        chunk.set_block(x, y, z, 0, stone.raw());
                    }
                }
            }
            Self { blocks, table, chunk }
        }

        fn set(&mut self, x: u8, y: i32, z: u8, identifier: &str) {
            let id = self.blocks.get_block_id(identifier).unwrap();
            self.chunk.set_block(x, y, z, 0, id.raw());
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
        assert!(data.unwrap().runs.iter().flatten().all(|value| *value == 4));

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
        assert_eq!(runs[5][3], 5);
        assert_eq!(runs[5][4], -1);
        assert_eq!(column.sub_chunk(0).1.unwrap().runs[5][3], 16);

        column.set(3, 20, 5, "minecraft:air");
        column.set(3, 3, 5, "minecraft:air");
        assert_eq!(column.sub_chunk(1).0, HeightMapDataType::AllTooLow);
        assert_eq!(column.sub_chunk(0).1.unwrap().runs[5][3], 3);
    }

    fn sub_chunk_request(dimension: i32, x: i32, z: i32) -> SubChunkRequest {
        SubChunkRequest {
            dimension: DimensionId(dimension),
            dimension_type: 0,
            center: (x, 0, z),
            offsets: Vec::new(),
        }
    }

    #[test]
    fn sub_chunk_requests_go_nearest_first_and_drop_what_left_the_view() {
        let view = ChunkView {
            dimension: DimensionId(3),
            sent: [(0, 0), (1, 0), (5, 5), (-2, 0)].into_iter().collect(),
            ..ChunkView::default()
        };
        let mut requests = vec![
            sub_chunk_request(3, 5, 5),
            sub_chunk_request(3, 1, 0),
            sub_chunk_request(0, 0, 0),
            sub_chunk_request(3, 9, 9),
            sub_chunk_request(3, -2, 0),
            sub_chunk_request(3, 0, 0),
        ];
        order_sub_chunk_requests(&mut requests, &view, (0, 0));
        let released: Vec<(i32, i32)> = requests.iter().rev().map(SubChunkRequest::column).collect();
        assert_eq!(released, vec![(0, 0), (1, 0), (-2, 0), (5, 5)]);
    }

    #[test]
    fn the_chunk_budget_follows_the_network_load() {
        assert_eq!(chunk_budget(NetworkLoad::Unrestricted, 1), 40);
        assert_eq!(chunk_budget(NetworkLoad::Low, 1), 20);
        assert_eq!(chunk_budget(NetworkLoad::Medium, 1), 8);
        assert_eq!(chunk_budget(NetworkLoad::High, 1), 0);
    }

    #[test]
    fn the_chunk_budget_is_shared_between_players_and_never_below_one() {
        assert_eq!(chunk_budget(NetworkLoad::Low, 0), 20);
        assert_eq!(chunk_budget(NetworkLoad::Low, 4), 5);
        assert_eq!(chunk_budget(NetworkLoad::Unrestricted, 3), 13);
        assert_eq!(chunk_budget(NetworkLoad::Medium, 9), 1);
        assert_eq!(chunk_budget(NetworkLoad::Low, 100), 1);
        assert_eq!(chunk_budget(NetworkLoad::High, 100), 0);
    }

    #[test]
    fn the_budget_is_spent_once_per_tick() {
        let mut delivery = ChunkDelivery::default();
        assert_eq!(delivery.left_this_tick(1, 20), 20);
        delivery.sent_this_tick += 15;
        assert_eq!(delivery.left_this_tick(1, 20), 5);
        delivery.sent_this_tick += 5;
        assert_eq!(delivery.left_this_tick(1, 20), 0);
        assert_eq!(delivery.left_this_tick(2, 20), 20);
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

    fn playing_app() -> (bevy_app::App, Entity) {
        use bevy_ecs::system::RunSystemOnce;
        let (mut app, player) = joining_app();
        app.world_mut()
            .run_system_once(|mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
                for mut session in &mut sessions {
                    session.set_state(SessionState::Play, &mut writer);
                }
            })
            .unwrap();
        app.world_mut().get_mut::<Session>(player).unwrap().take_outgoing();
        (app, player)
    }

    const ALTERNATING: DimensionId = DimensionId(1000);

    fn switch(app: &mut bevy_app::App, player: Entity, world: DimensionId) {
        use bevy_ecs::system::RunSystemOnce;
        app.world_mut().write_message(DimensionSwitched { entity: player, world });
        app.world_mut().run_system_once(send_dimension_switches).unwrap();
    }

    fn joining_app() -> (bevy_app::App, Entity) {
        let mut app = bevy_app::App::new();
        let mut blocks = crate::block::block_registry::BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let level = Level::in_memory("switching", 0);
        let instance = level.derive("alternating", None).0;
        let generator = crate::level::generator::stock::void::VoidGenerator {
            biome: 1,
            air_id: blocks.air().raw(),
            min_sub_chunk_y: -4,
            sub_chunk_count: 24,
        };
        let world = app.world_mut();
        let level = world.spawn(level).id();
        world.insert_resource(DefaultLevel(level));
        let instance = world.spawn(instance).id();
        world.spawn((
            Dimension::new(crate::level::dimension_type::DimensionType::Overworld, generator)
                .with_network_ids([1000, 1001])
                .with_world_id(ALTERNATING),
            InLevel(instance),
        ));
        app.insert_resource(ServerState::new())
            .insert_resource(blocks)
            .add_message::<DimensionSwitched>()
            .add_message::<crate::network::session::state::SessionStateChanged>();
        let session = Session::new(
            Entity::PLACEHOLDER,
            crate::network::transport::SessionId {
                transport: "test",
                key: Arc::from("switching"),
                encryption: false,
            },
            crate::network::session::login::LoginConfig {
                options: bedrock::network::login::LoginOptions::default(),
                settings: bedrock::network::login::NetworkSettings::default(),
                encryption: false,
            },
            &crate::core::config::NetworkLimitsConfig::default(),
        );
        let player = app
            .world_mut()
            .spawn((session, ActorId { unique_id: 1, runtime_id: 1 }, Transform::at(Vec3::new(8.0, 65.62, 8.0)), ClientWorldState::default()))
            .id();
        (app, player)
    }

    #[test]
    fn a_switch_before_the_client_spawned_needs_no_dimension_change() {
        let (mut app, player) = joining_app();
        app.world_mut().get_mut::<Session>(player).unwrap().take_outgoing();
        switch(&mut app, player, DimensionId(0));
        let state = app.world().get::<ClientWorldState>(player).unwrap();
        assert_eq!((state.network_dimension, state.loading_screens), (0, 0));
        assert!(app.world().get::<Session>(player).unwrap().queued().is_empty());
    }

    #[test]
    fn a_switch_to_the_same_network_id_sends_nothing_and_opens_no_loading_screen() {
        let (mut app, player) = playing_app();
        switch(&mut app, player, DimensionId(0));
        let state = app.world().get::<ClientWorldState>(player).unwrap();
        assert_eq!((state.network_dimension, state.loading_screens), (0, 0));
        assert!(!state.is_loading(0));
        assert!(app.world().get::<Session>(player).unwrap().queued().is_empty());
    }

    #[test]
    fn a_switch_to_another_network_id_changes_dimension_and_opens_a_loading_screen() {
        let (mut app, player) = playing_app();
        switch(&mut app, player, ALTERNATING);
        let state = app.world().get::<ClientWorldState>(player).unwrap();
        assert_eq!((state.network_dimension, state.loading_screens), (1000, 1));
        assert!(state.is_loading(0));
        assert!(!app.world().get::<Session>(player).unwrap().queued().is_empty());
    }

    fn pending_teleport(app: &mut bevy_app::App, player: Entity) {
        let mut pending = PendingTeleport::default();
        pending.announce(Vec3::new(8.0, 65.62, 8.0), glam::Vec2::ZERO);
        app.world_mut().entity_mut(player).insert(pending);
    }

    #[test]
    fn a_switch_to_another_network_id_supersedes_a_pending_teleport() {
        let (mut app, player) = playing_app();
        pending_teleport(&mut app, player);
        switch(&mut app, player, ALTERNATING);
        let mut pending = app.world_mut().get_mut::<PendingTeleport>(player).unwrap();
        assert!(!pending.is_pending());
        assert_eq!(pending.drain_outgoing().count(), 0);
        assert!(pending.admits(false));
        assert!(!pending.take_resend());
    }

    #[test]
    fn a_switch_that_sends_no_dimension_change_keeps_a_pending_teleport() {
        let (mut app, player) = playing_app();
        pending_teleport(&mut app, player);
        switch(&mut app, player, DimensionId(0));
        assert!(app.world().get::<PendingTeleport>(player).unwrap().is_pending());
    }

    #[test]
    fn a_world_with_several_network_ids_is_entered_under_one_the_client_is_not_in() {
        let (mut app, player) = playing_app();
        app.world_mut().get_mut::<ClientWorldState>(player).unwrap().network_dimension = 1000;
        switch(&mut app, player, ALTERNATING);
        let state = app.world().get::<ClientWorldState>(player).unwrap();
        assert_eq!((state.network_dimension, state.loading_screens), (1001, 1));
    }
}
