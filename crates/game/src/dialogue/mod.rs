pub mod decode;
pub mod sync;

use crate::entity::components::actor_id::ActorId;
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use bedrock::protocol::v662::packets::NpcRequestPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::prelude::{Commands, Component, Entity, EntityCommands, EntityEvent, EntityWorldMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use std::any::Any;
use std::sync::Arc;

pub const MAX_DIALOGUE_BUTTONS: usize = 6;

pub type DialogueContext = Arc<dyn Any + Send + Sync>;

pub type DialogueResponder = fn(&mut Commands, Entity, Entity, &DialogueResponse, &DialogueContext);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcDialogue {
    pub title: String,
    pub body: String,
    pub scene_name: Option<String>,
    pub buttons: Vec<String>,
}

impl NpcDialogue {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            scene_name: None,
            buttons: Vec::new(),
        }
    }

    pub fn scene_name(mut self, scene_name: impl Into<String>) -> Self {
        self.scene_name = Some(scene_name.into());
        self
    }

    pub fn button(mut self, label: impl Into<String>) -> Self {
        if self.buttons.len() < MAX_DIALOGUE_BUTTONS {
            self.buttons.push(label.into());
        }
        self
    }

    pub fn buttons<I, S>(mut self, labels: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for label in labels {
            if self.buttons.len() >= MAX_DIALOGUE_BUTTONS {
                break;
            }
            self.buttons.push(label.into());
        }
        self
    }

    pub fn button_count(&self) -> usize {
        self.buttons.len().min(MAX_DIALOGUE_BUTTONS)
    }

    pub fn action_json(&self) -> String {
        let entries: Vec<serde_json::Value> = self
            .buttons
            .iter()
            .take(MAX_DIALOGUE_BUTTONS)
            .map(|label| {
                serde_json::json!({
                    "button_name": label,
                    "data": serde_json::Value::Null,
                    "mode": 0,
                    "text": "",
                    "type": 1,
                })
            })
            .collect();
        serde_json::Value::Array(entries).to_string()
    }
}

pub struct ActiveDialogue {
    pub npc: Entity,
    pub npc_unique_id: i64,
    pub npc_runtime_id: u64,
    pub scene_name: String,
    pub button_count: usize,
    pub context: DialogueContext,
    pub responder: Option<DialogueResponder>,
}

impl ActiveDialogue {
    fn respond(self, entity: Entity, response: DialogueResponse) -> DialogueResponded {
        DialogueResponded {
            entity,
            npc: self.npc,
            response,
            context: self.context,
            responder: self.responder,
        }
    }
}

struct DialogueWindow {
    npc_unique_id: i64,
    npc_runtime_id: u64,
    scene_name: String,
    closes_in: Option<u32>,
}

/// Vanilla gives a button this long to open the next dialogue before it closes the window.
const CLOSE_DELAY_TICKS: u32 = 5;

/// The client locks the window after a button click and waits for the server to close or replace it,
/// so `window` outlives `active`.
#[derive(Component, Default)]
pub struct PendingDialogue {
    next_scene: u64,
    active: Option<ActiveDialogue>,
    window: Option<DialogueWindow>,
}

impl PendingDialogue {
    pub fn open_with(&mut self, npc: Entity, npc_id: &ActorId, dialogue: &NpcDialogue, context: DialogueContext, responder: Option<DialogueResponder>) -> (String, String) {
        let scene_name = match &dialogue.scene_name {
            Some(name) if !name.is_empty() => name.clone(),
            _ => {
                let id = self.next_scene;
                self.next_scene = self.next_scene.wrapping_add(1);
                format!("dialogue_{id}")
            }
        };
        let action_json = dialogue.action_json();
        self.window = Some(DialogueWindow {
            npc_unique_id: npc_id.unique_id,
            npc_runtime_id: npc_id.runtime_id,
            scene_name: scene_name.clone(),
            closes_in: None,
        });
        self.active = Some(ActiveDialogue {
            npc,
            npc_unique_id: npc_id.unique_id,
            npc_runtime_id: npc_id.runtime_id,
            scene_name: scene_name.clone(),
            button_count: dialogue.button_count(),
            context,
            responder,
        });
        (scene_name, action_json)
    }

    pub fn active(&self) -> Option<&ActiveDialogue> {
        self.active.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.active.is_some()
    }

    pub fn take(&mut self) -> Option<ActiveDialogue> {
        self.active.take()
    }

    fn take_answered(&mut self) -> Option<ActiveDialogue> {
        if let Some(window) = &mut self.window {
            window.closes_in = Some(CLOSE_DELAY_TICKS);
        }
        self.active.take()
    }

    fn is_closing(&self) -> bool {
        self.window.as_ref().is_some_and(|window| window.closes_in.is_some())
    }

    fn tick_closing(&mut self) -> Option<DialogueWindow> {
        let ticks = self.window.as_mut()?.closes_in.as_mut()?;
        if *ticks == 0 {
            return self.close_window();
        }
        *ticks -= 1;
        None
    }

    pub fn take_matching(&mut self, npc_runtime_id: u64, scene_name: &str) -> Option<ActiveDialogue> {
        self.window
            .take_if(|window| window.npc_runtime_id == npc_runtime_id && window.scene_name == scene_name)
            .and_then(|_| self.active.take())
    }

    fn close_window(&mut self) -> Option<DialogueWindow> {
        self.active = None;
        self.window.take()
    }
}

#[derive(Message)]
pub struct OpenDialogueRequest {
    pub entity: Entity,
    pub npc: Entity,
    pub dialogue: NpcDialogue,
    pub context: DialogueContext,
    pub responder: Option<DialogueResponder>,
}

impl OpenDialogueRequest {
    pub fn new(entity: Entity, npc: Entity, dialogue: NpcDialogue, context: impl Any + Send + Sync) -> Self {
        Self {
            entity,
            npc,
            dialogue,
            context: Arc::new(context),
            responder: None,
        }
    }

    pub fn typed<C: Clone + Send + Sync + 'static>(entity: Entity, npc: Entity, dialogue: NpcDialogue, context: C) -> Self {
        Self {
            responder: Some(respond::<C>),
            ..Self::new(entity, npc, dialogue, context)
        }
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct CloseDialogueRequest {
    pub entity: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogueResponse {
    Button(usize),
    Closed,
}

#[derive(Message, Clone)]
pub struct DialogueResponded {
    pub entity: Entity,
    pub npc: Entity,
    pub response: DialogueResponse,
    pub context: DialogueContext,
    pub responder: Option<DialogueResponder>,
}

impl DialogueResponded {
    pub fn context<C: Any>(&self) -> Option<&C> {
        self.context.downcast_ref()
    }
}

#[derive(EntityEvent, Clone, Debug)]
pub struct DialogueSubmitted<C: Clone + Send + Sync + 'static> {
    #[event_target]
    pub entity: Entity,
    pub npc: Entity,
    pub context: C,
    pub button: usize,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct DialogueClosed<C: Clone + Send + Sync + 'static> {
    #[event_target]
    pub entity: Entity,
    pub npc: Entity,
    pub context: C,
}

fn respond<C: Clone + Send + Sync + 'static>(commands: &mut Commands, entity: Entity, npc: Entity, response: &DialogueResponse, context: &DialogueContext) {
    let Some(context) = context.downcast_ref::<C>().cloned() else {
        return;
    };
    match *response {
        DialogueResponse::Button(button) => commands.trigger(DialogueSubmitted { entity, npc, context, button }),
        DialogueResponse::Closed => commands.trigger(DialogueClosed { entity, npc, context }),
    }
}

pub fn trigger_dialogue_events(mut responses: MessageReader<DialogueResponded>, mut commands: Commands) {
    for response in responses.read() {
        if let Some(responder) = response.responder {
            responder(&mut commands, response.entity, response.npc, &response.response, &response.context);
        }
    }
}

pub trait DialogueCommandsExt {
    fn open_dialogue<C: Clone + Send + Sync + 'static>(&mut self, npc: Entity, context: C, dialogue: NpcDialogue) -> &mut Self;
    fn close_dialogue(&mut self) -> &mut Self;
}

impl DialogueCommandsExt for EntityCommands<'_> {
    fn open_dialogue<C: Clone + Send + Sync + 'static>(&mut self, npc: Entity, context: C, dialogue: NpcDialogue) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(OpenDialogueRequest::typed(id, npc, dialogue, context));
        })
    }

    fn close_dialogue(&mut self) -> &mut Self {
        self.queue(|entity: EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(CloseDialogueRequest { entity: id });
        })
    }
}

pub struct DialoguePlugin;

impl Plugin for DialoguePlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, PendingDialogue>();
        app.route_packet::<NpcRequestPacket<BedrockProtocol>>()
            .add_message::<OpenDialogueRequest>()
            .add_message::<CloseDialogueRequest>()
            .add_message::<DialogueResponded>()
            .add_systems(crate::schedule::Receive, decode::decode_npc_requests.in_set(crate::schedule::ReceiveStage::Decode))
            .add_systems(crate::schedule::Players, trigger_dialogue_events.in_set(crate::schedule::PlayerStage::Request))
            .add_systems(
                crate::schedule::Finish,
                (sync::send_open_dialogues, sync::send_close_dialogues, sync::close_answered_dialogues)
                    .chain()
                    .in_set(crate::schedule::FinishStage::Send),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::NetworkLimitsConfig;
    use crate::network::handler::RawPacketReceived;
    use crate::network::session::state::{SessionState, SessionStateChanged};
    use crate::network::session::{LoginConfig, Session};
    use crate::network::transport::SessionId;
    use crate::protocol::routing::packet_router;
    use crate::schedule::{Receive, ReceiveStage, Tick, TickPlugin};
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bedrock::protocol::codec::ProtoCodec;
    use bedrock::protocol::v662::packets::{NpcDialogueActionType, NpcDialoguePacket, RequestType};
    use bedrock::protocol::v662::types::ActorRuntimeID;
    use bevy_ecs::message::MessageWriter;
    use bevy_ecs::prelude::{On, Query, ResMut, Resource};
    use bevy_ecs::system::RunSystemOnce;
    use std::io::Cursor;

    #[derive(Clone, Debug, PartialEq)]
    struct GuideMenu(&'static str);

    fn dialogue_app() -> App {
        let mut app = App::new();
        app.add_plugins((TickPlugin, DialoguePlugin)).add_message::<RawPacketReceived>().add_message::<SessionStateChanged>();
        let router = packet_router(app.world_mut());
        app.add_systems(Receive, router.in_set(ReceiveStage::Start));
        app
    }

    fn spawn_player(app: &mut App) -> Entity {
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
        let entity = app.world_mut().spawn((session, PendingDialogue::default())).id();
        app.world_mut()
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
            })
            .unwrap();
        entity
    }

    fn spawn_npc(app: &mut App, unique_id: i64, runtime_id: u64) -> Entity {
        app.world_mut().spawn(ActorId { unique_id, runtime_id }).id()
    }

    #[test]
    fn dialogue_caps_buttons_at_six_and_builds_valid_action_json() {
        let dialogue = NpcDialogue::new("Guide", "Pick one").buttons(["A", "B", "C", "D", "E", "F", "G"]);
        assert_eq!(dialogue.button_count(), MAX_DIALOGUE_BUTTONS);
        let parsed: serde_json::Value = serde_json::from_str(&dialogue.action_json()).unwrap();
        let array = parsed.as_array().unwrap();
        assert_eq!(array.len(), MAX_DIALOGUE_BUTTONS);
        assert_eq!(array[0]["button_name"], "A");
        assert_eq!(array[5]["button_name"], "F");
        assert_eq!(array[0]["mode"], 0);
        assert_eq!(array[0]["type"], 1);
    }

    #[test]
    fn opening_and_answering_a_dialogue_fires_typed_events_and_validates_button_and_npc() {
        #[derive(Resource, Default)]
        struct Log {
            submitted: Vec<(Entity, Entity, GuideMenu, usize)>,
            closed: Vec<(Entity, Entity, GuideMenu)>,
        }

        let mut app = dialogue_app();
        app.init_resource::<Log>();
        app.add_observer(|ev: On<DialogueSubmitted<GuideMenu>>, mut log: ResMut<Log>| {
            log.submitted.push((ev.entity, ev.npc, ev.context.clone(), ev.button));
        });
        app.add_observer(|ev: On<DialogueClosed<GuideMenu>>, mut log: ResMut<Log>| {
            log.closed.push((ev.entity, ev.npc, ev.context.clone()));
        });

        let player = spawn_player(&mut app);
        let npc = spawn_npc(&mut app, 42, 7);

        app.world_mut().write_message(OpenDialogueRequest::typed(
            player,
            npc,
            NpcDialogue::new("Guide", "Hello!").scene_name("welcome").buttons(["Quest", "Leave"]),
            GuideMenu("intro"),
        ));
        app.world_mut().run_schedule(Tick);

        let queued = app.world().get::<Session>(player).unwrap().queued();
        assert_eq!(queued.len(), 2);
        assert!(matches!(queued[0], BedrockProtocol::SetActorDataPacket(_)));
        let BedrockProtocol::NpcDialoguePacket(open) = &queued[1] else {
            panic!("expected npc dialogue open packet");
        };
        assert_eq!(open.npc_raw_id, 42);
        assert!(matches!(open.npc_dialogue_action_type, NpcDialogueActionType::Open));
        assert_eq!(open.scene_name, "welcome");
        assert_eq!(open.npc_name, "Guide");
        assert_eq!(open.dialogue, "Hello!");
        app.world_mut().get_mut::<Session>(player).unwrap().take_outgoing();

        // Wrong NPC runtime ID, wrong scene name, and out-of-range button are ignored without closing the dialogue.
        for bad in [
            NpcRequestPacket {
                npc_runtime_id: ActorRuntimeID(999),
                request_type: RequestType::ExecuteAction,
                actions: String::new(),
                action_index: 0,
                scene_name: "welcome".into(),
            },
            NpcRequestPacket {
                npc_runtime_id: ActorRuntimeID(7),
                request_type: RequestType::ExecuteAction,
                actions: String::new(),
                action_index: 0,
                scene_name: "other".into(),
            },
            NpcRequestPacket {
                npc_runtime_id: ActorRuntimeID(7),
                request_type: RequestType::ExecuteAction,
                actions: String::new(),
                action_index: 2,
                scene_name: "welcome".into(),
            },
            NpcRequestPacket {
                npc_runtime_id: ActorRuntimeID(7),
                request_type: RequestType::ExecuteAction,
                actions: String::new(),
                action_index: -1,
                scene_name: "welcome".into(),
            },
            NpcRequestPacket {
                npc_runtime_id: ActorRuntimeID(7),
                request_type: RequestType::ExecuteOpeningCommands,
                actions: String::new(),
                action_index: 0,
                scene_name: "welcome".into(),
            },
        ] {
            app.world_mut().write_message(RawPacketReceived {
                entity: player,
                packet: BedrockProtocol::NpcRequestPacket(bad.into()),
            });
        }
        app.world_mut().run_schedule(Tick);
        assert!(app.world().get::<PendingDialogue>(player).unwrap().is_open());
        assert!(app.world().resource::<Log>().submitted.is_empty());

        // Valid button press clears pending and fires DialogueSubmitted.
        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::NpcRequestPacket(
                NpcRequestPacket {
                    npc_runtime_id: ActorRuntimeID(7),
                    request_type: RequestType::ExecuteAction,
                    actions: String::new(),
                    action_index: 1,
                    scene_name: "welcome".into(),
                }
                .into(),
            ),
        });
        app.world_mut().run_schedule(Tick);
        assert!(!app.world().get::<PendingDialogue>(player).unwrap().is_open());
        assert_eq!(app.world().resource::<Log>().submitted, vec![(player, npc, GuideMenu("intro"), 1)]);

        // Re-open with auto-generated scene name and close from the client.
        app.world_mut()
            .write_message(OpenDialogueRequest::typed(player, npc, NpcDialogue::new("Guide", "Again"), GuideMenu("second")));
        app.world_mut().run_schedule(Tick);
        let auto_scene = app.world().get::<PendingDialogue>(player).unwrap().active().unwrap().scene_name.clone();
        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::NpcRequestPacket(
                NpcRequestPacket {
                    npc_runtime_id: ActorRuntimeID(7),
                    request_type: RequestType::ExecuteClosingCommands,
                    actions: String::new(),
                    action_index: 0,
                    scene_name: auto_scene,
                }
                .into(),
            ),
        });
        app.world_mut().run_schedule(Tick);
        assert!(!app.world().get::<PendingDialogue>(player).unwrap().is_open());
        assert_eq!(app.world().resource::<Log>().closed, vec![(player, npc, GuideMenu("second"))]);
    }

    #[test]
    fn closing_from_server_sends_close_packet_and_clears_pending() {
        let mut app = dialogue_app();
        let player = spawn_player(&mut app);
        let npc = spawn_npc(&mut app, 100, 12);

        app.world_mut()
            .write_message(OpenDialogueRequest::new(player, npc, NpcDialogue::new("Merchant", "Buy?").scene_name("shop"), ()));
        app.world_mut().run_schedule(Tick);
        app.world_mut().get_mut::<Session>(player).unwrap().take_outgoing();

        app.world_mut().write_message(CloseDialogueRequest { entity: player });
        app.world_mut().run_schedule(Tick);
        assert!(!app.world().get::<PendingDialogue>(player).unwrap().is_open());

        let queued = app.world().get::<Session>(player).unwrap().queued();
        assert_eq!(queued.len(), 1);
        let BedrockProtocol::NpcDialoguePacket(close) = &queued[0] else {
            panic!("expected close packet");
        };
        assert_eq!(close.npc_raw_id, 100);
        assert!(matches!(close.npc_dialogue_action_type, NpcDialogueActionType::Close));
        assert_eq!(close.scene_name, "shop");

        // Round-trip both packets through the bedrock codec.
        let mut bytes = Vec::new();
        close.serialize(&mut bytes).unwrap();
        let decoded = NpcDialoguePacket::deserialize(&mut Cursor::new(&bytes)).unwrap();
        assert_eq!(decoded.npc_raw_id, 100);
        assert_eq!(decoded.scene_name, "shop");
        assert!(matches!(decoded.npc_dialogue_action_type, NpcDialogueActionType::Close));
    }

    #[test]
    fn opening_another_dialogue_closes_the_first() {
        #[derive(Resource, Default)]
        struct Closed(Vec<(Entity, GuideMenu)>);

        let mut app = dialogue_app();
        app.init_resource::<Closed>();
        app.add_observer(|ev: On<DialogueClosed<GuideMenu>>, mut closed: ResMut<Closed>| closed.0.push((ev.npc, ev.context.clone())));
        let player = spawn_player(&mut app);
        let guide = spawn_npc(&mut app, 1, 1);
        let merchant = spawn_npc(&mut app, 2, 2);

        for (npc, menu) in [(guide, "first"), (merchant, "second")] {
            app.world_mut()
                .write_message(OpenDialogueRequest::typed(player, npc, NpcDialogue::new("Title", "Body"), GuideMenu(menu)));
            app.world_mut().run_schedule(Tick);
        }
        app.world_mut().run_schedule(Tick);

        assert_eq!(app.world().resource::<Closed>().0, vec![(guide, GuideMenu("first"))]);
        assert_eq!(app.world().get::<PendingDialogue>(player).unwrap().active().unwrap().npc, merchant);
    }

    fn click_shop_button(app: &mut App) -> (Entity, Entity) {
        let player = spawn_player(app);
        let npc = spawn_npc(app, 100, 12);
        app.world_mut()
            .write_message(OpenDialogueRequest::new(player, npc, NpcDialogue::new("Merchant", "Buy?").scene_name("shop").button("Yes"), ()));
        app.world_mut().run_schedule(Tick);
        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::NpcRequestPacket(
                NpcRequestPacket {
                    npc_runtime_id: ActorRuntimeID(12),
                    request_type: RequestType::ExecuteAction,
                    actions: String::new(),
                    action_index: 0,
                    scene_name: "shop".into(),
                }
                .into(),
            ),
        });
        app.world_mut().run_schedule(Tick);
        assert!(!app.world().get::<PendingDialogue>(player).unwrap().is_open());
        app.world_mut().get_mut::<Session>(player).unwrap().take_outgoing();
        (player, npc)
    }

    fn run_ticks(app: &mut App, ticks: u32) {
        for _ in 0..ticks {
            app.world_mut().run_schedule(Tick);
        }
    }

    #[test]
    fn a_clicked_window_closes_by_itself_after_the_delay() {
        let mut app = dialogue_app();
        let (player, _) = click_shop_button(&mut app);
        run_ticks(&mut app, CLOSE_DELAY_TICKS - 1);
        assert!(app.world().get::<Session>(player).unwrap().queued().is_empty());
        run_ticks(&mut app, 10);
        let [BedrockProtocol::NpcDialoguePacket(close)] = app.world().get::<Session>(player).unwrap().queued() else {
            panic!("expected exactly one close packet");
        };
        assert_eq!((close.npc_raw_id, close.scene_name.as_str()), (100, "shop"));
        assert!(matches!(close.npc_dialogue_action_type, NpcDialogueActionType::Close));
    }

    #[test]
    fn a_dialogue_opened_by_the_click_stays_open() {
        let mut app = dialogue_app();
        let (player, npc) = click_shop_button(&mut app);
        app.world_mut()
            .write_message(OpenDialogueRequest::new(player, npc, NpcDialogue::new("Merchant", "Sure?").button("Yes"), ()));
        run_ticks(&mut app, 20);
        assert!(app.world().get::<PendingDialogue>(player).unwrap().is_open());
        let session = app.world().get::<Session>(player).unwrap();
        let closed = |packet: &BedrockProtocol| matches!(packet, BedrockProtocol::NpcDialoguePacket(packet) if matches!(packet.npc_dialogue_action_type, NpcDialogueActionType::Close));
        assert!(!session.queued().iter().any(closed));
    }

    #[test]
    fn the_server_can_close_the_window_after_a_button_click() {
        let mut app = dialogue_app();
        let (player, _) = click_shop_button(&mut app);

        for _ in 0..10 {
            app.world_mut().write_message(CloseDialogueRequest { entity: player });
            app.world_mut().run_schedule(Tick);
        }

        let [BedrockProtocol::NpcDialoguePacket(close)] = app.world().get::<Session>(player).unwrap().queued() else {
            panic!("expected exactly one close packet");
        };
        assert_eq!(close.npc_raw_id, 100);
        assert_eq!(close.scene_name, "shop");
        assert!(matches!(close.npc_dialogue_action_type, NpcDialogueActionType::Close));
    }
}
