pub mod net;

use crate::network::handler::play::PlayerConnectionChanged;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Resource};
use bevy_ecs::schedule::SystemSet;
use std::collections::HashMap;
use tracing::info;

#[derive(Message)]
pub struct BroadcastRequest {
    pub message: String,
    pub parameters: Vec<String>,
}

impl BroadcastRequest {
    pub fn translate(message: impl Into<String>, parameters: Vec<String>) -> Self {
        Self { message: message.into(), parameters }
    }
}

#[derive(Message, Clone, Debug)]
pub struct AnnouncementRequest {
    pub sender_name: String,
    pub sender_xuid: String,
    pub text: String,
}

#[derive(Message, Clone, Debug)]
pub struct PlayerTextRequest {
    pub entity: Entity,
    pub text: String,
}

#[derive(Message, Clone, Debug)]
pub struct PlayerRawTextRequest {
    pub entity: Entity,
    pub rawtext: serde_json::Value,
}

#[derive(Message, Clone, Debug)]
pub struct PlayerTranslatedRequest {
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

/// Writes join and quit announcements as [`BroadcastRequest`]s, in [`ChatStage::Done`]. Broadcasters run after it.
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
pub struct PlayerChatted {
    pub id: ChatId,
    pub entity: Entity,
    pub sender_name: String,
    pub sender_xuid: String,
    pub message: String,
}

pub fn exceeds_length(text: &str, max_length: usize) -> bool {
    text.chars().nth(max_length).is_some()
}

pub(crate) const CHAT_BYPASS: &str = "chorus.chat.bypass";
pub(crate) const CHAT_NOTICE: &str = "Please slow down and avoid repeating messages.";

pub(crate) fn valid_line(text: &str, limit: usize) -> bool {
    !exceeds_length(text, limit) && !text.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

pub fn apply_chat(
    mut requests: MessageReader<ChatRequest>,
    mut vetoes: MessageReader<CancelChat>,
    mut edits: MessageReader<ChatEdit>,
    mut texts: MessageWriter<PlayerTextRequest>,
    mut chat_writer: MessageWriter<PlayerChatted>,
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
                texts.write(PlayerTextRequest {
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

        chat_writer.write(PlayerChatted {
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

pub fn announce_join_quit(mut reader: MessageReader<PlayerConnectionChanged>, announcements: bevy_ecs::prelude::Res<ConnectionAnnouncements>, mut broadcast_writer: MessageWriter<BroadcastRequest>) {
    for ev in reader.read() {
        let (key, name) = match ev {
            PlayerConnectionChanged::Joined { name, .. } if announcements.join => ("§e%multiplayer.player.joined", name),
            PlayerConnectionChanged::Quit { name, .. } if announcements.quit => ("§e%multiplayer.player.left", name),
            PlayerConnectionChanged::Joined { .. } | PlayerConnectionChanged::Quit { .. } => continue,
            PlayerConnectionChanged::PreLogin { .. } | PlayerConnectionChanged::Login { .. } => continue,
        };
        broadcast_writer.write(BroadcastRequest::translate(key, vec![name.clone()]));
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
            .add_message::<PlayerChatted>()
            .add_message::<BroadcastRequest>()
            .add_message::<AnnouncementRequest>()
            .add_message::<PlayerTextRequest>()
            .add_message::<PlayerTranslatedRequest>()
            .add_message::<PlayerRawTextRequest>()
            .configure_sets(
                crate::schedule::Players,
                (ChatStage::Request, ChatStage::Resolve, ChatStage::Apply, ChatStage::Done)
                    .chain()
                    .in_set(crate::schedule::PlayerStage::Request),
            )
            .add_systems(
                crate::schedule::Players,
                (
                    review_chat.run_if(bevy_ecs::schedule::common_conditions::on_message::<ChatRequest>).in_set(ChatStage::Resolve),
                    apply_chat.in_set(ChatStage::Apply),
                    announce_join_quit.in_set(ChatStage::Done).in_set(AnnouncementSystems),
                ),
            )
            .add_systems(
                crate::schedule::Players,
                (
                    net::broadcast_chat,
                    net::broadcast_announcements,
                    net::send_player_text,
                    net::send_player_translated,
                    net::send_player_raw_text,
                )
                    .in_set(ChatStage::Done),
            )
            .add_systems(crate::schedule::Players, net::broadcast_message.in_set(ChatStage::Done).after(AnnouncementSystems));
    }
}

pub trait ChatCommandsExt {
    fn send_message(&mut self, text: impl Into<String>) -> &mut Self;
    fn send_translated(&mut self, key: impl Into<String>, parameters: Vec<String>) -> &mut Self;
}

impl ChatCommandsExt for bevy_ecs::prelude::EntityCommands<'_> {
    fn send_message(&mut self, text: impl Into<String>) -> &mut Self {
        let text = text.into();
        self.queue(move |entity: bevy_ecs::prelude::EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(PlayerTextRequest { entity: id, text });
        })
    }

    fn send_translated(&mut self, key: impl Into<String>, parameters: Vec<String>) -> &mut Self {
        let key = key.into();
        self.queue(move |entity: bevy_ecs::prelude::EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(PlayerTranslatedRequest { entity: id, key, parameters });
        })
    }
}

#[derive(bevy_ecs::system::SystemParam)]
pub struct Chat<'w, 's> {
    players: bevy_ecs::prelude::Query<'w, 's, Entity, bevy_ecs::prelude::With<crate::player::Player>>,
    text: MessageWriter<'w, PlayerTextRequest>,
    translated: MessageWriter<'w, PlayerTranslatedRequest>,
    broadcasts: MessageWriter<'w, BroadcastRequest>,
}

impl Chat<'_, '_> {
    pub fn send(&mut self, player: Entity, text: impl Into<String>) {
        self.text.write(PlayerTextRequest { entity: player, text: text.into() });
    }

    pub fn send_translated(&mut self, player: Entity, key: impl Into<String>, parameters: Vec<String>) {
        self.translated.write(PlayerTranslatedRequest {
            entity: player,
            key: key.into(),
            parameters,
        });
    }

    pub fn broadcast(&mut self, text: impl Into<String>) {
        let text = text.into();
        for player in &self.players {
            self.text.write(PlayerTextRequest { entity: player, text: text.clone() });
        }
    }

    pub fn broadcast_translated(&mut self, key: impl Into<String>, parameters: Vec<String>) {
        self.broadcasts.write(BroadcastRequest::translate(key, parameters));
    }
}

impl crate::request::Request for ChatRequest {
    type Cancel = CancelChat;

    fn cancel(&self, reason: Option<String>) -> CancelChat {
        CancelChat { id: self.id, reason }
    }
}

#[derive(bevy_ecs::prelude::EntityEvent, Clone, Debug)]
pub struct ChatAttempt {
    #[event_target]
    pub entity: Entity,
    pub id: ChatId,
    pub text: String,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(ChatAttempt);

pub fn review_chat(world: &mut bevy_ecs::prelude::World, mut cursor: bevy_ecs::prelude::Local<bevy_ecs::message::MessageCursor<ChatRequest>>) {
    let requests: Vec<ChatRequest> = cursor.read(world.resource::<bevy_ecs::message::Messages<ChatRequest>>()).cloned().collect();
    for request in requests {
        let mut attempt = ChatAttempt {
            entity: request.entity,
            id: request.id,
            text: request.text,
            cancelled: None,
        };
        world.trigger_ref(&mut attempt);
        if let Some(reason) = attempt.cancelled {
            world.write_message(CancelChat { id: request.id, reason });
        }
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
        world.init_resource::<Messages<PlayerConnectionChanged>>();
        world.init_resource::<Messages<BroadcastRequest>>();
        let entity = Entity::PLACEHOLDER;
        world.write_message(PlayerConnectionChanged::Joined { entity, name: "Steve".into() });
        world.write_message(PlayerConnectionChanged::Quit { entity, name: "Steve".into() });
        world.run_system_once(announce_join_quit).expect("system runs");
        world.resource::<Messages<BroadcastRequest>>().len()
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
