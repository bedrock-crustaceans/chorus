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

/// Writes join and quit announcements as [`BroadcastMessage`]s, in [`ChatStage::Done`]. Broadcasters run after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AnnouncementSystems;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatStage {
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

#[derive(bevy_ecs::prelude::Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionAnnouncements {
    pub join: bool,
    pub quit: bool,
}

impl Default for ConnectionAnnouncements {
    fn default() -> Self {
        Self { join: true, quit: true }
    }
}

impl ConnectionAnnouncements {
    pub fn silent() -> Self {
        Self { join: false, quit: false }
    }

    pub fn all(announce: bool) -> Self {
        Self { join: announce, quit: announce }
    }
}

pub fn announce_join_quit(mut reader: MessageReader<PlayerConnectionMessage>, announcements: bevy_ecs::prelude::Res<ConnectionAnnouncements>, mut broadcast_writer: MessageWriter<BroadcastMessage>) {
    for ev in reader.read() {
        let (key, name) = match ev {
            PlayerConnectionMessage::Joined { name, .. } if announcements.join => ("§e%multiplayer.player.joined", name),
            PlayerConnectionMessage::Quit { name, .. } if announcements.quit => ("§e%multiplayer.player.left", name),
            PlayerConnectionMessage::Joined { .. } | PlayerConnectionMessage::Quit { .. } => continue,
            PlayerConnectionMessage::PreLogin { .. } | PlayerConnectionMessage::Login { .. } => continue,
        };
        broadcast_writer.write(BroadcastMessage::translate(key, vec![name.clone()]));
    }
}

/// Chat pipeline (`ChatStage`) and join and quit announcements. `announce_connections` sets the initial
/// [`ConnectionAnnouncements`], which stays changeable at runtime.
pub struct ChatPlugin {
    pub announce_connections: bool,
}

impl Default for ChatPlugin {
    fn default() -> Self {
        Self { announce_connections: true }
    }
}

impl bevy_app::Plugin for ChatPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        use bevy_ecs::schedule::IntoScheduleConfigs;
        app.insert_resource(ConnectionAnnouncements::all(self.announce_connections))
            .init_resource::<ChatIds>()
            .add_message::<ChatRequest>()
            .add_message::<CancelChat>()
            .add_message::<ChatEdit>()
            .add_message::<PlayerChatMessage>()
            .add_message::<BroadcastMessage>()
            .add_message::<PlayerTextMessage>()
            .add_message::<PlayerTranslatedMessage>()
            .configure_sets(
                crate::schedule::Players,
                (ChatStage::Request, ChatStage::Resolve, ChatStage::Apply, ChatStage::Done)
                    .chain()
                    .in_set(crate::schedule::PlayerStage::Request),
            )
            .add_systems(
                crate::schedule::Players,
                (apply_chat.in_set(ChatStage::Apply), announce_join_quit.in_set(ChatStage::Done).in_set(AnnouncementSystems)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::{Entity, World};
    use bevy_ecs::system::RunSystemOnce;

    fn announced(announcements: ConnectionAnnouncements) -> usize {
        let mut world = World::new();
        world.insert_resource(announcements);
        world.init_resource::<Messages<PlayerConnectionMessage>>();
        world.init_resource::<Messages<BroadcastMessage>>();
        let entity = Entity::PLACEHOLDER;
        world.write_message(PlayerConnectionMessage::Joined { entity, name: "Steve".into() });
        world.write_message(PlayerConnectionMessage::Quit { entity, name: "Steve".into() });
        world.run_system_once(announce_join_quit).expect("system runs");
        world.resource::<Messages<BroadcastMessage>>().len()
    }

    #[test]
    fn join_and_quit_lines_follow_the_announcement_switches() {
        assert_eq!(announced(ConnectionAnnouncements::default()), 2);
        assert_eq!(announced(ConnectionAnnouncements::silent()), 0);
        assert_eq!(announced(ConnectionAnnouncements { join: true, quit: false }), 1);
    }

    #[test]
    fn length_counts_characters_not_bytes() {
        assert!(!exceeds_length("abc", 3));
        assert!(exceeds_length("abcd", 3));
        assert!(!exceeds_length("ééé", 3));
        assert!(exceeds_length("éééé", 3));
        assert!(!exceeds_length("", 0));
    }
}
