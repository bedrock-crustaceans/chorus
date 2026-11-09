use crate::network::BedrockProtocol;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::identity::PlayerIdentity;
use bedrock::protocol::ProtoVersionPackets;
use bedrock::protocol::v924::enums::TextPacketType;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Query};
use tracing::info;

type TextPacket = <BedrockProtocol as ProtoVersionPackets>::TextPacket;

/// A system message shown to every player in game, the equivalent of PocketMine's
/// Server::broadcastMessage. The client resolves any `%key` in the message against its own
/// language files and fills the parameters in, so the text stays in the player's language.
#[derive(Message)]
pub struct BroadcastMessage {
    pub message: String,
    pub parameters: Vec<String>,
}

impl BroadcastMessage {
    pub fn translate(message: impl Into<String>, parameters: Vec<String>) -> Self {
        Self { message: message.into(), parameters }
    }
}

#[derive(Message)]
pub struct PlayerChatMessage {
    pub entity: Entity,
    pub sender_name: String,
    pub sender_xuid: String,
    pub message: String,
}

pub fn exceeds_length(text: &str, max_length: usize) -> bool {
    text.chars().nth(max_length).is_some()
}

pub fn handle_text(entity: Entity, packet: &TextPacket, identity: &PlayerIdentity, session: &mut Session, max_length: usize, chat_writer: &mut MessageWriter<PlayerChatMessage>) {
    let TextPacketType::Chat { message, .. } = &packet.message_type else {
        return;
    };

    let message = message.trim();
    if message.is_empty() {
        return;
    }

    if exceeds_length(message, max_length) {
        session.send(BedrockProtocol::TextPacket(
            TextPacket {
                localize: false,
                message_type: TextPacketType::SystemMessage(format!("§cMessage too long, the limit is {max_length} characters")),
                sender_xuid: String::new(),
                platform_id: String::new(),
                filtered_message: None,
            }
            .into(),
        ));
        return;
    }

    info!("<{}> {}", identity.name(), message);

    chat_writer.write(PlayerChatMessage {
        entity,
        sender_name: identity.name().to_string(),
        sender_xuid: identity.xuid().to_string(),
        message: message.to_string(),
    });
}

pub fn broadcast_message(mut reader: MessageReader<BroadcastMessage>, mut sessions: Query<&mut Session>) {
    for msg in reader.read() {
        for mut session in &mut sessions {
            if session.get_state() != SessionState::Play {
                continue;
            }

            session.send(BedrockProtocol::TextPacket(
                TextPacket {
                    localize: true,
                    message_type: TextPacketType::Translate {
                        message: msg.message.clone(),
                        parameter_list: msg.parameters.clone(),
                    },
                    sender_xuid: String::new(),
                    platform_id: String::new(),
                    filtered_message: None,
                }
                .into(),
            ));
        }
    }
}

pub fn broadcast_chat(mut reader: MessageReader<PlayerChatMessage>, mut sessions: Query<&mut Session>) {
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

pub fn announce_join_quit(mut reader: MessageReader<PlayerConnectionMessage>, mut broadcast_writer: MessageWriter<BroadcastMessage>) {
    for ev in reader.read() {
        let (key, name) = match ev {
            PlayerConnectionMessage::Joined { name, .. } => ("§e%multiplayer.player.joined", name),
            PlayerConnectionMessage::Quit { name, .. } => ("§e%multiplayer.player.left", name),
            PlayerConnectionMessage::PreLogin { .. } | PlayerConnectionMessage::Login { .. } => continue,
        };
        broadcast_writer.write(BroadcastMessage::translate(key, vec![name.clone()]));
    }
}

pub struct ChatPlugin;

impl bevy_app::Plugin for ChatPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        use bevy_ecs::schedule::IntoScheduleConfigs;
        app.add_systems(crate::Tick, (broadcast_chat, announce_join_quit, broadcast_message).chain().in_set(crate::schedule::GameSet::Chat));
    }
}

#[cfg(test)]
mod tests {
    use super::exceeds_length;

    #[test]
    fn length_counts_characters_not_bytes() {
        assert!(!exceeds_length("abc", 3));
        assert!(exceeds_length("abcd", 3));
        assert!(!exceeds_length("ééé", 3));
        assert!(exceeds_length("éééé", 3));
        assert!(!exceeds_length("", 0));
    }
}
