use crate::chat::{AnnouncementRequest, BroadcastRequest, ChatIds, ChatRequest, PlayerChatted, PlayerRawTextRequest, PlayerTextRequest, PlayerTranslatedRequest, exceeds_length};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::identity::PlayerIdentity;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use bedrock::protocol::v2259::enums::TextPacketType;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Query};

type TextPacket = <BedrockProtocol as ProtoVersionPackets>::TextPacket;

pub fn handle_text(entity: Entity, packet: &TextPacket, identity: &PlayerIdentity, session: &mut Session, max_length: usize, ids: &mut ChatIds, chat_writer: &mut MessageWriter<ChatRequest>) {
    let TextPacketType::Chat { message, .. } = &packet.message_type else {
        return;
    };

    if exceeds_length(message, max_length) {
        session.send(system_text(format!("§cMessage too long, the limit is {max_length} characters")));
        return;
    }

    if !super::valid_line(message, max_length) || message.trim().is_empty() {
        return;
    }
    let message = message.trim();
    chat_writer.write(ChatRequest {
        id: ids.allocate(),
        entity,
        sender_name: identity.name().to_string(),
        sender_xuid: identity.xuid().to_string(),
        text: message.to_string(),
    });
}

pub fn translated_text(key: &str, parameters: Vec<String>) -> BedrockProtocol {
    BedrockProtocol::TextPacket(
        TextPacket {
            localize: true,
            message_type: TextPacketType::Translate {
                message: key.to_owned(),
                parameter_list: parameters,
                queue: false,
            },
            sender_xuid: String::new(),
            platform_id: String::new(),
            filtered_message: None,
        }
        .into(),
    )
}

pub fn raw_text(rawtext: &serde_json::Value) -> BedrockProtocol {
    BedrockProtocol::TextPacket(
        TextPacket {
            localize: false,
            message_type: TextPacketType::TextObject(rawtext.to_string()),
            sender_xuid: String::new(),
            platform_id: String::new(),
            filtered_message: None,
        }
        .into(),
    )
}

pub fn system_text(message: String) -> BedrockProtocol {
    BedrockProtocol::TextPacket(
        TextPacket {
            localize: false,
            message_type: TextPacketType::SystemMessage(message),
            sender_xuid: String::new(),
            platform_id: String::new(),
            filtered_message: None,
        }
        .into(),
    )
}

pub fn broadcast_message(mut reader: MessageReader<BroadcastRequest>, mut sessions: Query<&mut Session>) {
    for msg in reader.read() {
        let packet = translated_text(&msg.message, msg.parameters.clone());
        for mut session in &mut sessions {
            if session.get_state() == SessionState::Play {
                session.send(packet.clone());
            }
        }
    }
}

pub fn broadcast_chat(mut reader: MessageReader<PlayerChatted>, mut sessions: Query<&mut Session>) {
    for msg in reader.read() {
        for mut session in &mut sessions {
            if session.get_state() != SessionState::Play {
                continue;
            }

            session.send(BedrockProtocol::TextPacket(
                TextPacket {
                    localize: false,
                    message_type: TextPacketType::Chat {
                        player_name: msg.sender_name.clone(),
                        message: msg.message.clone(),
                    },
                    sender_xuid: msg.sender_xuid.clone(),
                    platform_id: String::new(),
                    filtered_message: None,
                }
                .into(),
            ));
        }
    }
}

pub fn announcement(request: &AnnouncementRequest) -> BedrockProtocol {
    BedrockProtocol::TextPacket(
        TextPacket {
            localize: false,
            message_type: TextPacketType::Announcement {
                player_name: request.sender_name.clone(),
                message: request.text.clone(),
            },
            sender_xuid: request.sender_xuid.clone(),
            platform_id: String::new(),
            filtered_message: None,
        }
        .into(),
    )
}

pub fn broadcast_announcements(mut reader: MessageReader<AnnouncementRequest>, mut sessions: Query<&mut Session>) {
    for request in reader.read() {
        let packet = announcement(request);
        for mut session in &mut sessions {
            if session.get_state() == SessionState::Play {
                session.send(packet.clone());
            }
        }
    }
}

pub fn send_player_text(mut reader: MessageReader<PlayerTextRequest>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        let Ok(mut session) = sessions.get_mut(message.entity) else {
            continue;
        };
        session.send(system_text(message.text.clone()));
    }
}

pub fn send_player_raw_text(mut reader: MessageReader<PlayerRawTextRequest>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        if let Ok(mut session) = sessions.get_mut(message.entity) {
            session.send(raw_text(&message.rawtext));
        }
    }
}

pub fn send_player_translated(mut reader: MessageReader<PlayerTranslatedRequest>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        let Ok(mut session) = sessions.get_mut(message.entity) else {
            continue;
        };
        session.send(translated_text(&message.key, message.parameters.clone()));
    }
}
