use crate::entity::components::transform::Transform;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::chunk_view::ChunkView;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use crate::world::chunks::net::ClientWorldState;
use crate::world::presentation::{Audience, HudElement, HudRequest, HudVisibility, LevelEventDataRequest, ParticleRequest, PlaySoundRequest, TitleDisplay, TitleRequest, Toast, ToastRequest};
use bedrock::protocol::v662::packets::{SetHudPacket, ToastRequestPacket};
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v712::packets::{SetTitlePacket, TitleType};
use bedrock::protocol::v786::enums::{HudElement as ProtocolHudElement, HudVisibility as ProtocolHudVisibility};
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
        TitleDisplay::Subtitle(text) => vec![title_packet(TitleType::Subtitle, text, (0, 0, 0))],
        TitleDisplay::ActionBar(text) => vec![title_packet(TitleType::Actionbar, text, (0, 0, 0))],
        TitleDisplay::Times(fade) => vec![title_packet(TitleType::Times, "", (fade.fade_in, fade.stay, fade.fade_out))],
        TitleDisplay::Clear => vec![title_packet(TitleType::Clear, "", (0, 0, 0))],
        TitleDisplay::Reset => vec![title_packet(TitleType::Reset, "", (0, 0, 0))],
    }
}

pub fn send_titles(mut reader: MessageReader<TitleRequest>, mut sessions: Query<&mut Session>) {
    for request in reader.read() {
        let Ok(mut session) = sessions.get_mut(request.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        for packet in title_packets(&request.display) {
            session.send(packet);
        }
    }
}

pub fn toast_packet(toast: &Toast) -> BedrockProtocol {
    BedrockProtocol::ToastRequestPacket(
        ToastRequestPacket {
            title: toast.title.clone(),
            content: toast.content.clone(),
        }
        .into(),
    )
}

pub fn send_toasts(mut reader: MessageReader<ToastRequest>, mut sessions: Query<&mut Session>) {
    for request in reader.read() {
        let Ok(mut session) = sessions.get_mut(request.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        session.send(toast_packet(&request.toast));
    }
}

fn protocol_hud_element(element: HudElement) -> ProtocolHudElement {
    match element {
        HudElement::PaperDoll => ProtocolHudElement::PaperDoll,
        HudElement::Armor => ProtocolHudElement::Armor,
        HudElement::ToolTips => ProtocolHudElement::ToolTips,
        HudElement::TouchControls => ProtocolHudElement::TouchControls,
        HudElement::Crosshair => ProtocolHudElement::Crosshair,
        HudElement::HotBar => ProtocolHudElement::HotBar,
        HudElement::Health => ProtocolHudElement::Health,
        HudElement::ProgressBar => ProtocolHudElement::ProgressBar,
        HudElement::Hunger => ProtocolHudElement::Hunger,
        HudElement::AirBubbles => ProtocolHudElement::AirBubbles,
        HudElement::HorseHealth => ProtocolHudElement::HorseHealth,
        HudElement::StatusEffects => ProtocolHudElement::StatusEffects,
        HudElement::ItemText => ProtocolHudElement::ItemText,
    }
}

pub fn hud_packet(elements: &[HudElement], visibility: HudVisibility) -> BedrockProtocol {
    BedrockProtocol::SetHudPacket(
        SetHudPacket {
            hud_elements_list: elements.iter().copied().map(protocol_hud_element).collect(),
            hud_visibility: match visibility {
                HudVisibility::Hide => ProtocolHudVisibility::Hide,
                HudVisibility::Reset => ProtocolHudVisibility::Reset,
            },
        }
        .into(),
    )
}

pub fn send_hud(mut reader: MessageReader<HudRequest>, mut sessions: Query<&mut Session>) {
    for request in reader.read() {
        if request.elements.is_empty() {
            continue;
        }
        let Ok(mut session) = sessions.get_mut(request.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        session.send(hud_packet(&request.elements, request.visibility));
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
    use crate::core::config::NetworkLimitsConfig;
    use crate::network::session::login::LoginConfig;
    use crate::network::session::state::SessionStateChanged;
    use crate::network::transport::SessionId;
    use crate::world::presentation::{Title, TitleFade};
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bedrock::protocol::codec::ProtoCodec;
    use bevy_ecs::message::{MessageWriter, Messages};
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use std::io::Cursor;
    use std::sync::Arc;

    fn test_session(world: &mut World, state: SessionState) -> Entity {
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from("1"),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        let entity = world.spawn(session).id();
        world
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                sessions.get_mut(entity).unwrap().set_state(state.clone(), &mut writer);
            })
            .unwrap();
        entity
    }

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

    #[test]
    fn subtitle_times_clear_and_reset_map_to_their_title_types() {
        let cases = [
            (TitleDisplay::Subtitle("Sub".into()), TitleType::Subtitle as i32, "Sub", (0, 0, 0)),
            (TitleDisplay::ActionBar("Bar".into()), TitleType::Actionbar as i32, "Bar", (0, 0, 0)),
            (TitleDisplay::Times(TitleFade { fade_in: 5, stay: 20, fade_out: 10 }), TitleType::Times as i32, "", (5, 20, 10)),
            (TitleDisplay::Clear, TitleType::Clear as i32, "", (0, 0, 0)),
            (TitleDisplay::Reset, TitleType::Reset as i32, "", (0, 0, 0)),
        ];
        for (display, expected_type, expected_text, expected_fade) in cases {
            let packets = title_packets(&display);
            assert_eq!(packets.len(), 1);
            let BedrockProtocol::SetTitlePacket(packet) = &packets[0] else {
                panic!("not a title packet");
            };
            assert_eq!(packet.title_type.clone() as i32, expected_type);
            assert_eq!(packet.title_text, expected_text);
            assert_eq!((packet.fade_in_time, packet.stay_time, packet.fade_out_time), expected_fade);
        }
    }

    #[test]
    fn toasts_and_hud_packets_round_trip_and_deliver_only_in_play() {
        let mut world = World::new();
        world.init_resource::<Messages<SessionStateChanged>>();
        world.init_resource::<Messages<ToastRequest>>();
        world.init_resource::<Messages<HudRequest>>();

        let playing = test_session(&mut world, SessionState::Play);
        let negotiating = test_session(&mut world, SessionState::Negotiating);

        world.write_message(ToastRequest::new(playing, Toast::new("Welcome", "Hello world")));
        world.write_message(ToastRequest::new(negotiating, Toast::new("Ignored", "Not playing")));
        world.write_message(HudRequest::hide(playing, [HudElement::HotBar, HudElement::Health, HudElement::ItemText]));
        world.write_message(HudRequest::reset(playing, HudElement::ALL));
        world.write_message(HudRequest::hide(playing, []));
        world.write_message(HudRequest::hide(negotiating, [HudElement::Crosshair]));

        world.run_system_once(send_toasts).unwrap();
        world.run_system_once(send_hud).unwrap();

        assert!(world.get::<Session>(negotiating).unwrap().queued().is_empty());

        let queued = world.get::<Session>(playing).unwrap().queued();
        assert_eq!(queued.len(), 3);

        let BedrockProtocol::ToastRequestPacket(toast) = &queued[0] else {
            panic!("expected toast packet");
        };
        let mut bytes = Vec::new();
        toast.serialize(&mut bytes).unwrap();
        let decoded_toast = ToastRequestPacket::deserialize(&mut Cursor::new(&bytes)).unwrap();
        assert_eq!(decoded_toast.title, "Welcome");
        assert_eq!(decoded_toast.content, "Hello world");

        let BedrockProtocol::SetHudPacket(hide) = &queued[1] else {
            panic!("expected hide hud packet");
        };
        let mut bytes = Vec::new();
        hide.serialize(&mut bytes).unwrap();
        let decoded_hide = SetHudPacket::<BedrockProtocol>::deserialize(&mut Cursor::new(&bytes)).unwrap();
        assert_eq!(decoded_hide.hud_elements_list.len(), 3);
        assert!(matches!(decoded_hide.hud_visibility, ProtocolHudVisibility::Hide));

        let BedrockProtocol::SetHudPacket(reset) = &queued[2] else {
            panic!("expected reset hud packet");
        };
        assert_eq!(reset.hud_elements_list.len(), HudElement::ALL.len());
        assert!(matches!(reset.hud_visibility, ProtocolHudVisibility::Reset));
    }
}
