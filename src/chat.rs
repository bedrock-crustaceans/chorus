use crate::network::handler::play::PlayerConnectionMessage;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Resource};
use bevy_ecs::schedule::SystemSet;
use std::collections::HashMap;
use tracing::info;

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

#[derive(Message, Clone, Debug)]
pub struct PlayerTextMessage {
    pub entity: Entity,
    pub text: String,
}

#[derive(Message, Clone, Debug)]
pub struct PlayerTranslatedMessage {
    pub entity: Entity,
    pub key: String,
    pub parameters: Vec<String>,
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

pub fn apply_chat(
    mut requests: MessageReader<ChatRequest>,
    mut vetoes: MessageReader<CancelChat>,
    mut edits: MessageReader<ChatEdit>,
    mut texts: MessageWriter<PlayerTextMessage>,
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
            if let Some(reason) = reason {
                texts.write(PlayerTextMessage {
                    entity: request.entity,
                    text: reason.clone(),
                });
            }
            continue;
        }

        let text = rewritten.get(&request.id).map_or(request.text.as_str(), |text| text.trim());
        if text.is_empty() {
            continue;
        }

        info!("<{}> {}", request.sender_name, text);

        chat_writer.write(PlayerChatMessage {
            id: request.id,
            entity: request.entity,
            sender_name: request.sender_name.clone(),
            sender_xuid: request.sender_xuid.clone(),
            message: text.to_string(),
        });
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
        app.configure_sets(
            crate::Tick,
            (ChatSet::Request, ChatSet::Resolve, ChatSet::Apply, ChatSet::Done).chain().in_set(crate::schedule::GameSet::Chat),
        )
        .add_systems(crate::Tick, (apply_chat.in_set(ChatSet::Apply), announce_join_quit.in_set(ChatSet::Done)));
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
