pub mod decode;
pub mod sync;

use crate::protocol::PacketRoutingAppExt;
pub use bedrock::form::elements::button::{Button, ButtonImage};
pub use bedrock::form::elements::{Element, dropdown::Dropdown, input::Input, label::Label, slider::Slider, step_slider::StepSlider, toggle::Toggle};
pub use bedrock::form::forms::{Form, custom::CustomForm, modal::ModalForm, simple::SimpleForm};
use bedrock::protocol::v662::packets::ServerSettingsRequestPacket;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageCursor, MessageReader, Messages};
use bevy_ecs::prelude::{Commands, Component, Entity, EntityCommands, EntityEvent, EntityWorldMut, Local, World};
use bevy_ecs::schedule::IntoScheduleConfigs;
use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

pub type FormContext = Arc<dyn Any + Send + Sync>;

pub type FormResponder = fn(&mut Commands, Entity, &FormResponse, &FormContext);

#[derive(Clone, Debug, PartialEq)]
pub struct ServerSettingsForm {
    pub form: CustomForm,
    pub icon: Option<ButtonImage>,
}

impl ServerSettingsForm {
    pub fn new(form: CustomForm) -> Self {
        Self { form, icon: None }
    }

    pub fn with_icon(mut self, icon: ButtonImage) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn to_json(&self) -> Option<String> {
        let json = bedrock::form::facet::to_string(&Form::Custom(self.form.clone())).ok()?;
        let Some(icon) = &self.icon else {
            return Some(json);
        };
        let icon = facet_json::to_string(icon).ok()?;
        let mut value: serde_json::Value = serde_json::from_str(&json).ok()?;
        let icon: serde_json::Value = serde_json::from_str(&icon).ok()?;
        value.as_object_mut()?.insert("icon".to_owned(), icon);
        serde_json::to_string(&value).ok()
    }
}

impl From<CustomForm> for ServerSettingsForm {
    fn from(form: CustomForm) -> Self {
        Self::new(form)
    }
}

#[derive(Component, Default)]
pub struct PendingForms {
    next_id: u32,
    pending: HashMap<u32, (FormContext, Option<FormResponder>)>,
    server_settings: Option<u32>,
}

impl PendingForms {
    pub fn open(&mut self, form: &Form, context: FormContext) -> Option<(u32, String)> {
        self.open_with(form, context, None)
    }

    pub fn open_with(&mut self, form: &Form, context: FormContext, responder: Option<FormResponder>) -> Option<(u32, String)> {
        let json = bedrock::form::facet::to_string(form).ok()?;
        let id = self.allocate_id();
        if self.server_settings == Some(id) {
            self.server_settings = None;
        }
        self.pending.insert(id, (context, responder));
        Some((id, json))
    }

    pub fn open_server_settings(&mut self, form: &ServerSettingsForm, context: FormContext) -> Option<(u32, String)> {
        self.open_server_settings_with(form, context, None)
    }

    pub fn open_server_settings_with(&mut self, form: &ServerSettingsForm, context: FormContext, responder: Option<FormResponder>) -> Option<(u32, String)> {
        let json = form.to_json()?;
        if let Some(previous) = self.server_settings.take() {
            self.pending.remove(&previous);
        }
        let id = self.allocate_id();
        self.pending.insert(id, (context, responder));
        self.server_settings = Some(id);
        Some((id, json))
    }

    fn allocate_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    pub fn take(&mut self, id: u32) -> Option<FormContext> {
        self.take_with(id).map(|(context, _)| context)
    }

    pub fn take_with(&mut self, id: u32) -> Option<(FormContext, Option<FormResponder>)> {
        if self.server_settings == Some(id) {
            self.server_settings = None;
        }
        self.pending.remove(&id)
    }

    pub fn is_waiting_for<C: Any>(&self) -> bool {
        self.pending.values().any(|(context, _)| context.is::<C>())
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[derive(Message)]
pub struct OpenFormRequest {
    pub entity: Entity,
    pub form: Form,
    pub context: FormContext,
    pub responder: Option<FormResponder>,
}

impl OpenFormRequest {
    pub fn new(entity: Entity, form: Form, context: impl Any + Send + Sync) -> Self {
        Self {
            entity,
            form,
            context: Arc::new(context),
            responder: None,
        }
    }

    pub fn typed<C: Clone + Send + Sync + 'static>(entity: Entity, form: Form, context: C) -> Self {
        Self {
            responder: Some(respond::<C>),
            ..Self::new(entity, form, context)
        }
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct ServerSettingsRequest {
    pub entity: Entity,
}

#[derive(Message)]
pub struct ServerSettingsResponse {
    pub entity: Entity,
    pub form: ServerSettingsForm,
    pub context: FormContext,
    pub responder: Option<FormResponder>,
}

impl ServerSettingsResponse {
    pub fn new(entity: Entity, form: impl Into<ServerSettingsForm>, context: impl Any + Send + Sync) -> Self {
        Self {
            entity,
            form: form.into(),
            context: Arc::new(context),
            responder: None,
        }
    }

    pub fn typed<C: Clone + Send + Sync + 'static>(entity: Entity, form: impl Into<ServerSettingsForm>, context: C) -> Self {
        Self {
            responder: Some(respond::<C>),
            ..Self::new(entity, form, context)
        }
    }
}

/// Triggered on a player entity when their client asks for the server settings form.
/// Observers supply a custom form with [`Self::respond`]; without one the server sends nothing.
#[derive(EntityEvent)]
pub struct ServerSettingsRequested {
    #[event_target]
    pub entity: Entity,
    response: Option<ServerSettingsResponse>,
}

impl ServerSettingsRequested {
    pub fn new(entity: Entity) -> Self {
        Self { entity, response: None }
    }

    pub fn respond<C: Clone + Send + Sync + 'static>(&mut self, context: C, form: impl Into<ServerSettingsForm>) {
        self.response = Some(ServerSettingsResponse::typed(self.entity, form, context));
    }

    pub fn respond_untyped(&mut self, context: impl Any + Send + Sync, form: impl Into<ServerSettingsForm>) {
        self.response = Some(ServerSettingsResponse::new(self.entity, form, context));
    }

    pub fn is_answered(&self) -> bool {
        self.response.is_some()
    }

    pub fn clear(&mut self) {
        self.response = None;
    }
}

pub fn resolve_server_settings(world: &mut World, mut cursor: Local<MessageCursor<ServerSettingsRequest>>) {
    let requests: Vec<ServerSettingsRequest> = cursor.read(world.resource::<Messages<ServerSettingsRequest>>()).copied().collect();
    for request in requests {
        if world.get_entity(request.entity).is_err() {
            continue;
        }
        let mut event = ServerSettingsRequested::new(request.entity);
        world.trigger_ref(&mut event);
        if let Some(response) = event.response {
            world.write_message(response);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormCloseReason {
    ByPlayer,
    Busy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormResponse {
    Submitted(String),
    Closed(FormCloseReason),
}

impl FormResponse {
    fn submitted(&self) -> Option<serde_json::Value> {
        match self {
            Self::Submitted(json) => serde_json::from_str(json).ok(),
            Self::Closed(_) => None,
        }
    }

    pub fn button(&self) -> Option<usize> {
        self.submitted()?.as_u64().map(|index| index as usize)
    }

    pub fn accepted(&self) -> Option<bool> {
        self.submitted()?.as_bool()
    }

    pub fn values(&self) -> Option<Vec<serde_json::Value>> {
        match self.submitted()? {
            serde_json::Value::Array(values) => Some(values),
            _ => None,
        }
    }
}

#[derive(Message, Clone)]
pub struct FormResponded {
    pub entity: Entity,
    pub form_id: u32,
    pub response: FormResponse,
    pub context: FormContext,
    pub responder: Option<FormResponder>,
}

impl FormResponded {
    pub fn context<C: Any>(&self) -> Option<&C> {
        self.context.downcast_ref()
    }
}

#[derive(EntityEvent, Clone, Debug)]
pub struct FormSubmitted<C: Clone + Send + Sync + 'static> {
    #[event_target]
    pub entity: Entity,
    pub context: C,
    pub response: FormResponse,
}

impl<C: Clone + Send + Sync + 'static> FormSubmitted<C> {
    pub fn context(&self) -> &C {
        &self.context
    }

    pub fn response(&self) -> &FormResponse {
        &self.response
    }
}

#[derive(EntityEvent, Clone, Debug)]
pub struct FormClosed<C: Clone + Send + Sync + 'static> {
    #[event_target]
    pub entity: Entity,
    pub context: C,
    pub reason: FormCloseReason,
}

fn respond<C: Clone + Send + Sync + 'static>(commands: &mut Commands, entity: Entity, response: &FormResponse, context: &FormContext) {
    let Some(context) = context.downcast_ref::<C>().cloned() else {
        return;
    };
    match response {
        FormResponse::Closed(reason) => commands.trigger(FormClosed { entity, context, reason: *reason }),
        FormResponse::Submitted(_) => commands.trigger(FormSubmitted {
            entity,
            context,
            response: response.clone(),
        }),
    }
}

pub fn trigger_form_events(mut responses: MessageReader<FormResponded>, mut commands: Commands) {
    for response in responses.read() {
        if let Some(responder) = response.responder {
            responder(&mut commands, response.entity, &response.response, &response.context);
        }
    }
}

pub trait FormCommandsExt {
    fn open_form<C: Clone + Send + Sync + 'static>(&mut self, context: C, form: Form) -> &mut Self;
}

impl FormCommandsExt for EntityCommands<'_> {
    fn open_form<C: Clone + Send + Sync + 'static>(&mut self, context: C, form: Form) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(OpenFormRequest::typed(id, form, context));
        })
    }
}

pub struct FormPlugin;

impl Plugin for FormPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, PendingForms>();
        app.route_packet::<ServerSettingsRequestPacket>()
            .add_message::<OpenFormRequest>()
            .add_message::<FormResponded>()
            .add_message::<ServerSettingsRequest>()
            .add_message::<ServerSettingsResponse>()
            .add_systems(crate::schedule::Receive, decode::decode_server_settings_requests.in_set(crate::schedule::ReceiveStage::Decode))
            .add_systems(
                crate::schedule::Players,
                (
                    trigger_form_events,
                    resolve_server_settings.run_if(bevy_ecs::schedule::common_conditions::on_message::<ServerSettingsRequest>),
                )
                    .chain()
                    .in_set(crate::schedule::PlayerStage::Request),
            )
            .add_systems(
                crate::schedule::Finish,
                (sync::send_form_requests, sync::send_server_settings).chain().in_set(crate::schedule::FinishStage::Send),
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
    use crate::protocol::BedrockProtocol;
    use crate::protocol::routing::packet_router;
    use crate::schedule::{Receive, ReceiveStage, Tick, TickPlugin};
    use bedrock::form::forms::simple::SimpleForm;
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bedrock::protocol::v662::enums::ModalFormCancelReason;
    use bedrock::protocol::v662::packets::{ModalFormResponsePacket, ServerSettingsResponsePacket};
    use bevy_ecs::message::MessageWriter;
    use bevy_ecs::prelude::{On, Query, ResMut, Resource};
    use bevy_ecs::system::RunSystemOnce;

    #[derive(Debug, PartialEq)]
    struct Shop(u32);

    #[derive(Clone, Debug, PartialEq)]
    struct SettingsContext(&'static str);

    fn form() -> Form {
        Form::Simple(SimpleForm {
            title: "Shop".to_owned(),
            body: String::new(),
            buttons: Vec::new(),
        })
    }

    fn custom_form(title: &str, default: bool) -> CustomForm {
        CustomForm {
            title: title.to_owned(),
            elements: vec![Element::Toggle(Toggle { text: "Music".to_owned(), default })],
        }
    }

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins((TickPlugin, FormPlugin)).add_message::<RawPacketReceived>().add_message::<SessionStateChanged>();
        let router = packet_router(app.world_mut());
        app.add_systems(Receive, router.in_set(ReceiveStage::Start));
        app
    }

    fn spawn_session(app: &mut App, key: &str, state: SessionState) -> Entity {
        let entity = app.world_mut().spawn(PendingForms::default()).id();
        let session = Session::new(
            entity,
            SessionId {
                transport: "test",
                key: Arc::from(key),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        app.world_mut().entity_mut(entity).insert(session);
        if state != SessionState::Negotiating {
            app.world_mut()
                .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(state.clone(), &mut writer);
                })
                .unwrap();
        }
        entity
    }

    fn sent_settings(app: &App, entity: Entity) -> Vec<(u32, String)> {
        app.world()
            .get::<Session>(entity)
            .unwrap()
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::ServerSettingsResponsePacket(packet) => Some((packet.form_id, packet.form_ui_json.clone())),
                _ => None,
            })
            .collect()
    }

    fn run_tick(app: &mut App) {
        app.world_mut().run_schedule(Tick);
    }

    #[test]
    fn a_response_claims_its_form_and_context_once() {
        let mut forms = PendingForms::default();
        let (first, _) = forms.open(&form(), Arc::new(Shop(3))).unwrap();
        let (second, _) = forms.open(&form(), Arc::new("other")).unwrap();
        assert_ne!(first, second);
        assert!(forms.is_waiting_for::<Shop>());

        let context = forms.take(first).unwrap();
        assert_eq!(context.downcast_ref::<Shop>(), Some(&Shop(3)));
        assert!(forms.take(first).is_none());
        assert!(!forms.is_waiting_for::<Shop>());
        assert_eq!(forms.len(), 1);
    }

    #[test]
    fn a_typed_form_answers_with_its_own_event() {
        #[derive(Clone, Debug, PartialEq)]
        enum Menu {
            Main,
        }
        #[derive(Resource, Default)]
        struct Seen(Vec<String>);

        let mut world = World::new();
        world.init_resource::<Seen>();
        world.init_resource::<Messages<FormResponded>>();
        world.add_observer(|ev: On<FormSubmitted<Menu>>, mut seen: ResMut<Seen>| seen.0.push(format!("{:?} {:?}", ev.context(), ev.response().button())));
        world.add_observer(|ev: On<FormClosed<Menu>>, mut seen: ResMut<Seen>| seen.0.push(format!("closed {:?}", ev.reason)));
        let player = world.spawn_empty().id();

        let mut forms = PendingForms::default();
        let message = OpenFormRequest::typed(player, form(), Menu::Main);
        let (submitted, _) = forms.open_with(&message.form, message.context.clone(), message.responder).unwrap();
        let (closed, _) = forms.open_with(&message.form, message.context, message.responder).unwrap();
        for (id, response) in [(submitted, FormResponse::Submitted("0".into())), (closed, FormResponse::Closed(FormCloseReason::Busy))] {
            let (context, responder) = forms.take_with(id).unwrap();
            world.write_message(FormResponded {
                entity: player,
                form_id: id,
                response,
                context,
                responder,
            });
        }
        world.run_system_once(trigger_form_events).unwrap();
        assert_eq!(world.resource::<Seen>().0, vec!["Main Some(0)".to_owned(), "closed Busy".to_owned()]);
    }

    #[test]
    fn responses_decode_buttons_toggles_and_custom_values() {
        assert_eq!(FormResponse::Submitted("2\n".into()).button(), Some(2));
        assert_eq!(FormResponse::Submitted("true".into()).accepted(), Some(true));
        assert_eq!(
            FormResponse::Submitted(r#"["name",4,false]"#.into()).values(),
            Some(vec![serde_json::json!("name"), serde_json::json!(4), serde_json::json!(false)])
        );
        assert_eq!(FormResponse::Closed(FormCloseReason::ByPlayer).button(), None);
        assert_eq!(FormResponse::Submitted("null".into()).button(), None);
    }

    #[test]
    fn server_settings_form_serializes_with_and_without_icon_and_rejects_non_finite_sliders() {
        let plain = ServerSettingsForm::from(custom_form("Settings", true));
        let plain_json: serde_json::Value = serde_json::from_str(&plain.to_json().unwrap()).unwrap();
        assert_eq!(plain_json["type"], "custom_form");
        assert_eq!(plain_json["title"], "Settings");
        assert!(plain_json.get("icon").is_none());

        let with_icon = plain.with_icon(ButtonImage::Path("textures/ui/icon_setting".into()));
        let icon_json: serde_json::Value = serde_json::from_str(&with_icon.to_json().unwrap()).unwrap();
        assert_eq!(icon_json["type"], "custom_form");
        assert_eq!(icon_json["icon"]["type"], "path");
        assert_eq!(icon_json["icon"]["data"], "textures/ui/icon_setting");

        let invalid = ServerSettingsForm::from(CustomForm {
            title: "Bad".into(),
            elements: vec![Element::Slider(Slider {
                text: "Volume".into(),
                min: f64::NAN,
                max: 1.0,
                step_size: 0.1,
                default: 0.5,
            })],
        });
        assert!(invalid.to_json().is_none());
    }

    #[test]
    fn repeated_server_settings_replace_only_the_previous_settings_form() {
        let mut forms = PendingForms::default();
        let (normal_id, _) = forms.open(&form(), Arc::new(Shop(1))).unwrap();
        let settings = ServerSettingsForm::from(custom_form("Settings", true));

        let (first_settings, _) = forms.open_server_settings(&settings, Arc::new(SettingsContext("first"))).unwrap();
        let (second_settings, _) = forms.open_server_settings(&settings, Arc::new(SettingsContext("second"))).unwrap();

        assert_ne!(normal_id, first_settings);
        assert_ne!(first_settings, second_settings);
        assert_eq!(forms.len(), 2);
        assert!(forms.take(first_settings).is_none());

        let settings_ctx = forms.take(second_settings).unwrap();
        assert_eq!(settings_ctx.downcast_ref::<SettingsContext>(), Some(&SettingsContext("second")));

        let normal_ctx = forms.take(normal_id).unwrap();
        assert_eq!(normal_ctx.downcast_ref::<Shop>(), Some(&Shop(1)));
        assert!(forms.is_empty());
    }

    #[test]
    fn without_a_provider_server_settings_request_sends_nothing_and_is_not_unhandled() {
        let mut app = test_app();
        let player = spawn_session(&mut app, "p1", SessionState::Play);

        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::ServerSettingsRequestPacket(ServerSettingsRequestPacket {}.into()),
        });
        run_tick(&mut app);

        assert!(sent_settings(&app, player).is_empty());
        assert!(app.world().get::<PendingForms>(player).unwrap().is_empty());
        assert!(!app.world().get::<Session>(player).unwrap().unhandled_packets.contains_key("ServerSettingsRequestPacket"));
    }

    #[test]
    fn server_settings_are_only_handled_in_play_for_the_requesting_session() {
        #[derive(Component)]
        struct Label(&'static str);

        let mut app = test_app();
        let setup_player = spawn_session(&mut app, "setup", SessionState::Setup);
        let closed_player = spawn_session(&mut app, "closed", SessionState::Play);
        app.world_mut().get_mut::<Session>(closed_player).unwrap().close(None);
        let alice = spawn_session(&mut app, "alice", SessionState::Play);
        let bob = spawn_session(&mut app, "bob", SessionState::Play);
        app.world_mut().entity_mut(alice).insert(Label("Alice Settings"));
        app.world_mut().entity_mut(bob).insert(Label("Bob Settings"));

        app.add_observer(|mut ev: On<ServerSettingsRequested>, labels: Query<&Label>| {
            if let Ok(label) = labels.get(ev.entity) {
                ev.respond(SettingsContext(label.0), custom_form(label.0, true));
            }
        });

        for entity in [setup_player, closed_player, alice] {
            app.world_mut().write_message(RawPacketReceived {
                entity,
                packet: BedrockProtocol::ServerSettingsRequestPacket(ServerSettingsRequestPacket {}.into()),
            });
        }
        run_tick(&mut app);

        assert!(sent_settings(&app, setup_player).is_empty());
        assert!(sent_settings(&app, closed_player).is_empty());
        assert!(sent_settings(&app, bob).is_empty());

        let alice_sent = sent_settings(&app, alice);
        assert_eq!(alice_sent.len(), 1);
        let json: serde_json::Value = serde_json::from_str(&alice_sent[0].1).unwrap();
        assert_eq!(json["type"], "custom_form");
        assert_eq!(json["title"], "Alice Settings");
    }

    #[test]
    fn server_settings_round_trip_through_modal_form_response_and_preserve_normal_forms() {
        #[derive(Clone, Debug, PartialEq)]
        struct NormalMenu;

        #[derive(Resource, Default)]
        struct Seen(Vec<String>);

        let mut app = test_app();
        app.init_resource::<Seen>();
        app.add_observer(|mut ev: On<ServerSettingsRequested>| {
            ev.respond(SettingsContext("prefs"), custom_form("Prefs", false));
        });
        app.add_observer(|ev: On<FormSubmitted<SettingsContext>>, mut seen: ResMut<Seen>| {
            seen.0.push(format!("settings:{}={:?}", ev.context().0, ev.response().values()));
        });
        app.add_observer(|ev: On<FormClosed<SettingsContext>>, mut seen: ResMut<Seen>| {
            seen.0.push(format!("settings-closed:{}:{:?}", ev.context.0, ev.reason));
        });
        app.add_observer(|ev: On<FormSubmitted<NormalMenu>>, mut seen: ResMut<Seen>| {
            seen.0.push(format!("normal:{:?}", ev.response().button()));
        });

        let player = spawn_session(&mut app, "p1", SessionState::Play);

        app.world_mut().write_message(OpenFormRequest::typed(player, form(), NormalMenu));
        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::ServerSettingsRequestPacket(ServerSettingsRequestPacket {}.into()),
        });
        run_tick(&mut app);

        let first_id = sent_settings(&app, player)[0].0;

        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::ServerSettingsRequestPacket(ServerSettingsRequestPacket {}.into()),
        });
        run_tick(&mut app);

        let all_settings = sent_settings(&app, player);
        assert_eq!(all_settings.len(), 2);
        let second_id = all_settings[1].0;
        assert_ne!(first_id, second_id);
        assert_eq!(app.world().get::<PendingForms>(player).unwrap().len(), 2);

        let normal_id = app
            .world()
            .get::<Session>(player)
            .unwrap()
            .queued()
            .iter()
            .find_map(|packet| match packet {
                BedrockProtocol::ModalFormRequestPacket(packet) => Some(packet.form_id),
                _ => None,
            })
            .unwrap();

        for packet in [
            ModalFormResponsePacket {
                form_id: first_id,
                json_response: Some("[true]".into()),
                form_cancel_reason: None,
            },
            ModalFormResponsePacket {
                form_id: second_id,
                json_response: Some("[true]".into()),
                form_cancel_reason: None,
            },
            ModalFormResponsePacket {
                form_id: normal_id,
                json_response: Some("0".into()),
                form_cancel_reason: None,
            },
        ] {
            app.world_mut()
                .run_system_once(move |mut forms: Query<&mut PendingForms>, mut writer: MessageWriter<FormResponded>| {
                    let mut pending = forms.get_mut(player).unwrap();
                    decode::handle_modal_form_response(player, &packet, &mut pending, &mut writer);
                })
                .unwrap();
        }
        run_tick(&mut app);

        assert_eq!(app.world().resource::<Seen>().0, vec!["settings:prefs=Some([Bool(true)])".to_owned(), "normal:Some(0)".to_owned()]);
        assert!(app.world().get::<PendingForms>(player).unwrap().is_empty());

        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::ServerSettingsRequestPacket(ServerSettingsRequestPacket {}.into()),
        });
        run_tick(&mut app);
        let third_id = sent_settings(&app, player).last().unwrap().0;
        let closed_packet = ModalFormResponsePacket {
            form_id: third_id,
            json_response: None,
            form_cancel_reason: Some(ModalFormCancelReason::UserClosed),
        };
        app.world_mut()
            .run_system_once(move |mut forms: Query<&mut PendingForms>, mut writer: MessageWriter<FormResponded>| {
                let mut pending = forms.get_mut(player).unwrap();
                decode::handle_modal_form_response(player, &closed_packet, &mut pending, &mut writer);
            })
            .unwrap();
        run_tick(&mut app);

        assert_eq!(app.world().resource::<Seen>().0.last().unwrap(), "settings-closed:prefs:ByPlayer");
    }

    #[test]
    fn untyped_server_settings_observer_reports_through_form_responded_and_supports_override() {
        let mut app = test_app();
        app.add_observer(|mut ev: On<ServerSettingsRequested>| {
            assert!(!ev.is_answered());
            ev.respond_untyped(Shop(1), custom_form("First", true));
            assert!(ev.is_answered());
            ev.clear();
            assert!(!ev.is_answered());
            ev.respond_untyped(Shop(2), custom_form("Second", false));
        });

        let player = spawn_session(&mut app, "p1", SessionState::Play);
        app.world_mut().write_message(RawPacketReceived {
            entity: player,
            packet: BedrockProtocol::ServerSettingsRequestPacket(ServerSettingsRequestPacket {}.into()),
        });
        run_tick(&mut app);

        let sent = sent_settings(&app, player);
        assert_eq!(sent.len(), 1);
        let json: serde_json::Value = serde_json::from_str(&sent[0].1).unwrap();
        assert_eq!(json["title"], "Second");

        let response = ModalFormResponsePacket {
            form_id: sent[0].0,
            json_response: Some("[false]".into()),
            form_cancel_reason: None,
        };
        app.world_mut()
            .run_system_once(move |mut forms: Query<&mut PendingForms>, mut writer: MessageWriter<FormResponded>| {
                let mut pending = forms.get_mut(player).unwrap();
                decode::handle_modal_form_response(player, &response, &mut pending, &mut writer);
            })
            .unwrap();

        let messages = app.world().resource::<Messages<FormResponded>>();
        let responded: Vec<_> = messages.iter_current_update_messages().collect();
        assert_eq!(responded.len(), 1);
        assert_eq!(responded[0].context::<Shop>(), Some(&Shop(2)));
        assert_eq!(responded[0].response.values(), Some(vec![serde_json::json!(false)]));
    }

    #[test]
    fn server_settings_packets_encode_and_decode_on_the_wire() {
        use crate::protocol::codec::ProtoCodec;
        use std::io::Cursor;

        let mut req_bytes = Vec::new();
        ServerSettingsRequestPacket {}.serialize(&mut req_bytes).unwrap();
        assert!(req_bytes.is_empty());
        ServerSettingsRequestPacket::deserialize(&mut Cursor::new(&req_bytes)).unwrap();

        let response = ServerSettingsResponsePacket {
            form_id: 300,
            form_ui_json: r#"{"type":"custom_form","title":"S","content":[]}"#.into(),
        };
        let mut resp_bytes = Vec::new();
        response.serialize(&mut resp_bytes).unwrap();
        assert_eq!(&resp_bytes[..2], &[0xac, 0x02]);
        assert_eq!(resp_bytes[2] as usize, response.form_ui_json.len());
        assert_eq!(&resp_bytes[3..], response.form_ui_json.as_bytes());

        let decoded = ServerSettingsResponsePacket::deserialize(&mut Cursor::new(&resp_bytes)).unwrap();
        assert_eq!(decoded.form_id, 300);
        assert_eq!(decoded.form_ui_json, response.form_ui_json);
    }
}
