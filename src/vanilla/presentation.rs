use crate::entity::components::transform::Transform;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::world::presentation::{Audience, ParticleMessage, PlaySoundMessage};
use bedrock::protocol::ProtoVersionPackets;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v2193::packets::PlaySoundPosition;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Entity, Query};
use glam::Vec3;

type PlaySoundPacket = <BedrockProtocol as ProtoVersionPackets>::PlaySoundPacket;
type SpawnParticleEffectPacket = <BedrockProtocol as ProtoVersionPackets>::SpawnParticleEffectPacket;

const SOUND_POSITION_SCALE: f32 = 8.0;

type Listener = (Entity, &'static mut Session, &'static ChunkView, &'static Transform);

fn send_to_audience(listeners: &mut Query<Listener>, audience: &Audience, origin: Vec3, packet: impl Fn(i32) -> BedrockProtocol) {
    for (entity, mut session, view, transform) in listeners.iter_mut() {
        if session.get_state() == SessionState::Play && audience.reaches(entity, view.dimension, transform.position, origin) {
            session.send(packet(view.dimension));
        }
    }
}

pub fn send_sounds(mut reader: MessageReader<PlaySoundMessage>, mut listeners: Query<Listener>) {
    for sound in reader.read() {
        let scaled = (sound.position * SOUND_POSITION_SCALE).as_ivec3();
        send_to_audience(&mut listeners, &sound.audience, sound.position, |_| {
            BedrockProtocol::PlaySoundPacket(
                PlaySoundPacket {
                    name: sound.name.clone(),
                    position: PlaySoundPosition::from_raw_x8(scaled.x, scaled.y, scaled.z),
                    volume: sound.volume,
                    pitch: sound.pitch,
                    loop_count: 0,
                    bypass_listener_range_check: false,
                    server_sound_handle: None,
                    playback_position_seconds: None,
                }
                .into(),
            )
        });
    }
}

pub fn send_particles(mut reader: MessageReader<ParticleMessage>, mut listeners: Query<Listener>) {
    for particle in reader.read() {
        let position = particle.position;
        send_to_audience(&mut listeners, &particle.audience, position, |dimension| {
            BedrockProtocol::SpawnParticleEffectPacket(
                SpawnParticleEffectPacket {
                    dimension_id: dimension as i8,
                    actor_id: ActorUniqueID(-1),
                    position: (position.x, position.y, position.z),
                    effect_name: particle.effect.clone(),
                    molang_variables: None,
                }
                .into(),
            )
        });
    }
}
