pub mod decode;
pub mod sync;

pub use bedrock::form::elements::button::{Button, ButtonImage};
pub use bedrock::form::elements::{Element, dropdown::Dropdown, input::Input, label::Label, slider::Slider, step_slider::StepSlider, toggle::Toggle};
pub use bedrock::form::forms::{Form, custom::CustomForm, modal::ModalForm, simple::SimpleForm};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::prelude::{Commands, Component, Entity, EntityCommands, EntityEvent, EntityWorldMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

pub type FormContext = Arc<dyn Any + Send + Sync>;

pub type FormResponder = fn(&mut Commands, Entity, &FormResponse, &FormContext);

#[derive(Component, Default)]
pub struct PendingForms {
    next_id: u32,
    pending: HashMap<u32, (FormContext, Option<FormResponder>)>,
}

impl PendingForms {
    pub fn open(&mut self, form: &Form, context: FormContext) -> Option<(u32, String)> {
        self.open_with(form, context, None)
    }

    pub fn open_with(&mut self, form: &Form, context: FormContext, responder: Option<FormResponder>) -> Option<(u32, String)> {
        let json = bedrock::form::facet::to_string(form).ok()?;
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.pending.insert(id, (context, responder));
        Some((id, json))
    }

    pub fn take(&mut self, id: u32) -> Option<FormContext> {
        self.take_with(id).map(|(context, _)| context)
    }

    pub fn take_with(&mut self, id: u32) -> Option<(FormContext, Option<FormResponder>)> {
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
        app.add_message::<OpenFormRequest>()
            .add_message::<FormResponded>()
            .add_systems(crate::schedule::Players, trigger_form_events.in_set(crate::schedule::PlayerStage::Request))
            .add_systems(crate::schedule::Finish, sync::send_form_requests.in_set(crate::schedule::FinishStage::Send));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedrock::form::forms::simple::SimpleForm;

    #[derive(Debug, PartialEq)]
    struct Shop(u32);

    fn form() -> Form {
        Form::Simple(SimpleForm {
            title: "Shop".to_owned(),
            body: String::new(),
            buttons: Vec::new(),
        })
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
        use bevy_ecs::prelude::{On, Resource, World};
        use bevy_ecs::system::RunSystemOnce;

        #[derive(Clone, Debug, PartialEq)]
        enum Menu {
            Main,
        }
        #[derive(Resource, Default)]
        struct Seen(Vec<String>);

        let mut world = World::new();
        world.init_resource::<Seen>();
        world.init_resource::<bevy_ecs::message::Messages<FormResponded>>();
        world.add_observer(|ev: On<FormSubmitted<Menu>>, mut seen: bevy_ecs::prelude::ResMut<Seen>| seen.0.push(format!("{:?} {:?}", ev.context(), ev.response().button())));
        world.add_observer(|ev: On<FormClosed<Menu>>, mut seen: bevy_ecs::prelude::ResMut<Seen>| seen.0.push(format!("closed {:?}", ev.reason)));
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
}
