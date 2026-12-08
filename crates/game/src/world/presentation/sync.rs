use crate::entity::components::transform::Transform;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use crate::world::chunks::net::ClientWorldState;
use crate::world::presentation::{Audience, LevelEventDataRequest, ParticleRequest, PlaySoundRequest, TitleDisplay, TitleRequest};
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v712::packets::{SetTitlePacket, TitleType};
use bedrock::protocol::v2193::packets::PlaySoundPosition;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Entity, Query};
use glam::Vec3;

type LevelEventGenericPacket = <BedrockProtocol as ProtoVersionPackets>::LevelEventGenericPacket;
type PlaySoundPacket = <BedrockProtocol as ProtoVersionPackets>::PlaySoundPacket;
type SpawnParticleEffectPacket = <BedrockProtocol as ProtoVersionPackets>::SpawnParticleEffectPacket;

const SOUND_POSITION_SCALE: f32 = 8.0;

type Listener = (Entity, &'static mut Session, &'static ChunkView, &'static Transform, &'static ClientWorldState);

fn send_to_audience(listeners: &mut Query<Listener>, audience: &Audience, origin: Vec3, packet: impl Fn(i32) -> BedrockProtocol) {
    for (entity, mut session, view, transform, state) in listeners.iter_mut() {
        if session.get_state() == SessionState::Play && audience.reaches(entity, view.dimension, transform.position, origin) {
            session.send(packet(state.network_dimension()));
        }
    }
}

pub fn send_sounds(mut reader: MessageReader<PlaySoundRequest>, mut listeners: Query<Listener>) {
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
                    start_delay_seconds: None,
                    attach_to_actor_runtime_id: None,
                }
                .into(),
            )
        });
    }
}

pub fn send_particles(mut reader: MessageReader<ParticleRequest>, mut listeners: Query<Listener>) {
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

fn title_packet(title_type: TitleType, text: &str, fade: (i32, i32, i32)) -> BedrockProtocol {
    BedrockProtocol::SetTitlePacket(
        SetTitlePacket {
            title_type,
            title_text: text.to_owned(),
            fade_in_time: fade.0,
            stay_time: fade.1,
            fade_out_time: fade.2,
            xuid: String::new(),
            platform_online_id: String::new(),
            filtered_title_text: text.to_owned(),
        }
        .into(),
    )
}

pub fn title_packets(display: &TitleDisplay) -> Vec<BedrockProtocol> {
    match display {
        TitleDisplay::Title(title) => {
            let mut packets = Vec::with_capacity(3);
            if let Some(fade) = title.fade {
                packets.push(title_packet(TitleType::Times, "", (fade.fade_in, fade.stay, fade.fade_out)));
            }
            if let Some(subtitle) = &title.subtitle {
                packets.push(title_packet(TitleType::Subtitle, subtitle, (0, 0, 0)));
            }
            packets.push(title_packet(TitleType::Title, &title.text, (0, 0, 0)));
            packets
        }
        TitleDisplay::ActionBar(text) => vec![title_packet(TitleType::Actionbar, text, (0, 0, 0))],
        TitleDisplay::Clear => vec![title_packet(TitleType::Clear, "", (0, 0, 0))],
    }
}

pub fn send_titles(mut reader: MessageReader<TitleRequest>, mut sessions: Query<&mut Session>) {
    for request in reader.read() {
        let Ok(mut session) = sessions.get_mut(request.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        for packet in title_packets(&request.display) {
            session.send(packet);
        }
    }
}

pub fn send_level_event_data(mut reader: MessageReader<LevelEventDataRequest>, mut sessions: Query<(&mut Session, &ChunkView)>) {
    for request in reader.read() {
        for (mut session, view) in &mut sessions {
            if session.get_state() != SessionState::Play || view.dimension != request.dimension {
                continue;
            }
            session.send(BedrockProtocol::LevelEventGenericPacket(
                LevelEventGenericPacket {
                    event_id: request.event.clone(),
                    event_data: request.data.clone(),
                }
                .into(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::presentation::Title;

    #[test]
    fn a_title_sends_times_then_subtitle_then_title() {
        let packets = title_packets(&TitleDisplay::Title(Title::new("Round 1").subtitle("Fight!").fade(10, 40, 10)));
        let kinds: Vec<_> = packets
            .iter()
            .map(|packet| match packet {
                BedrockProtocol::SetTitlePacket(packet) => (packet.title_type.clone() as i32, packet.title_text.clone(), packet.stay_time),
                _ => panic!("not a title packet"),
            })
            .collect();
        assert_eq!(kinds, vec![(5, String::new(), 40), (3, "Fight!".to_owned(), 0), (2, "Round 1".to_owned(), 0)]);
    }
}
