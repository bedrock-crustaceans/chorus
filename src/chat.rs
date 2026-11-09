use crate::network::BedrockProtocol;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::identity::PlayerIdentity;
use bedrock::protocol::ProtoVersionPackets;
use bedrock::protocol::v924::enums::TextPacketType;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Query, Resource};
use bevy_ecs::schedule::SystemSet;
use std::collections::HashMap;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChatId(pub u64);

#[derive(Resource, Default)]
pub struct ChatIds(u64);

impl ChatIds {
    pub fn allocate(&mut self) -> ChatId {
        self.0 += 1;
        ChatId(self.0)
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatSet {
    Request,
    Resolve,
    Apply,
    Done,
}

#[derive(Message, Clone, Debug)]
pub struct ChatRequest {
    pub id: ChatId,
    pub entity: Entity,
    pub sender_name: String,
    pub sender_xuid: String,
    pub text: String,
}

#[derive(Message, Clone, Debug)]
pub struct CancelChat {
    pub id: ChatId,
    pub reason: Option<String>,
}

#[derive(Message, Clone, Debug)]
pub struct ChatEdit {
    pub id: ChatId,
    pub text: String,
}

#[derive(Message)]
pub struct PlayerChatMessage {
    pub id: ChatId,
    pub entity: Entity,
    pub sender_name: String,
    pub sender_xuid: String,
    pub message: String,
}

pub fn exceeds_length(text: &str, max_length: usize) -> bool {
    text.chars().nth(max_length).is_some()
}

pub fn handle_text(entity: Entity, packet: &TextPacket, identity: &PlayerIdentity, session: &mut Session, max_length: usize, ids: &mut ChatIds, chat_writer: &mut MessageWriter<ChatRequest>) {
    let TextPacketType::Chat { message, .. } = &packet.message_type else {
        return;
    };

    let message = message.trim();
    if message.is_empty() {
        return;
    }

    if exceeds_length(message, max_length) {
        session.send(system_text(format!("§cMessage too long, the limit is {max_length} characters")));
        return;
    }

    chat_writer.write(ChatRequest {
        id: ids.allocate(),
        entity,
        sender_name: identity.name().to_string(),
        sender_xuid: identity.xuid().to_string(),
        text: message.to_string(),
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

pub fn apply_chat(
    mut requests: MessageReader<ChatRequest>,
    mut vetoes: MessageReader<CancelChat>,
    mut edits: MessageReader<ChatEdit>,
    mut sessions: Query<&mut Session>,
    mut chat_writer: MessageWriter<PlayerChatMessage>,
) {
    let mut vetoed: HashMap<ChatId, Option<String>> = HashMap::new();
    for veto in vetoes.read() {
        let reason = vetoed.entry(veto.id).or_default();
        if reason.is_none() {
            reason.clone_from(&veto.reason);
        }
    }

    let mut rewritten: HashMap<ChatId, String> = HashMap::new();
    let mut ordered: Vec<&ChatEdit> = edits.read().collect();
    ordered.sort_by_key(|edit| edit.id);
    for edit in ordered {
        rewritten.insert(edit.id, edit.text.clone());
    }

    for request in requests.read() {
        if let Some(reason) = vetoed.get(&request.id) {
            if let Some(reason) = reason
                && let Ok(mut session) = sessions.get_mut(request.entity)
            {
                session.send(system_text(reason.clone()));
            }
            continue;
        }

        let text = rewritten.get(&request.id).map_or(request.text.as_str(), |text| text.trim());
        if text.is_empty() {
            continue;
        }

        info!("<{}> {}", request.sender_name, text);

        for mut session in &mut sessions {
            if session.get_state() != SessionState::Play {
                continue;
            }

            session.send(BedrockProtocol::TextPacket(
                TextPacket {
                    localize: false,
                    message_type: TextPacketType::Chat {
                        player_name: request.sender_name.clone(),
                        message: text.to_string(),
                    },
                    sender_xuid: request.sender_xuid.clone(),
                    platform_id: String::new(),
                    filtered_message: None,
                }
                .into(),
            ));
        }

        chat_writer.write(PlayerChatMessage {
            id: request.id,
            entity: request.entity,
            sender_name: request.sender_name.clone(),
            sender_xuid: request.sender_xuid.clone(),
            message: text.to_string(),
        });
    }
}

pub fn translated_text(key: &str, parameters: Vec<String>) -> BedrockProtocol {
    BedrockProtocol::TextPacket(
        TextPacket {
            localize: true,
            message_type: TextPacketType::Translate {
                message: key.to_owned(),
                parameter_list: parameters,
            },
            sender_xuid: String::new(),
            platform_id: String::new(),
            filtered_message: None,
        }
        .into(),
    )
}

fn system_text(message: String) -> BedrockProtocol {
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
        app.configure_sets(
            crate::Tick,
            (ChatSet::Request, ChatSet::Resolve, ChatSet::Apply, ChatSet::Done).chain().in_set(crate::schedule::GameSet::Chat),
        )
        .add_systems(crate::Tick, (apply_chat.in_set(ChatSet::Apply), (announce_join_quit, broadcast_message).chain().in_set(ChatSet::Done)));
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
