pub mod decode;

use bedrock::form::forms::Form;
use bevy_app::{App, Plugin};
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Component, Entity};
use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

pub type FormContext = Arc<dyn Any + Send + Sync>;

#[derive(Component, Default)]
pub struct PendingForms {
    next_id: u32,
    pending: HashMap<u32, FormContext>,
}

impl PendingForms {
    pub fn open(&mut self, form: &Form, context: FormContext) -> Option<(u32, String)> {
        let json = facet_json::to_string(form).ok()?;
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.pending.insert(id, context);
        Some((id, json))
    }

    pub fn take(&mut self, id: u32) -> Option<FormContext> {
        self.pending.remove(&id)
    }

    pub fn is_waiting_for<C: Any>(&self) -> bool {
        self.pending.values().any(|context| context.is::<C>())
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[derive(Message)]
pub struct OpenFormMessage {
    pub entity: Entity,
    pub form: Form,
    pub context: FormContext,
}

impl OpenFormMessage {
    pub fn new(entity: Entity, form: Form, context: impl Any + Send + Sync) -> Self {
        Self {
            entity,
            form,
            context: Arc::new(context),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormClosed {
    ByPlayer,
    Busy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormResponse {
    Submitted(String),
    Closed(FormClosed),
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
pub struct FormResponseMessage {
    pub entity: Entity,
    pub form_id: u32,
    pub response: FormResponse,
    pub context: FormContext,
}

impl FormResponseMessage {
    pub fn context<C: Any>(&self) -> Option<&C> {
        self.context.downcast_ref()
    }
}

pub struct FormPlugin;

impl Plugin for FormPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<crate::player::Player, PendingForms>();
        app.add_message::<OpenFormMessage>().add_message::<FormResponseMessage>();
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
    fn responses_decode_buttons_toggles_and_custom_values() {
        assert_eq!(FormResponse::Submitted("2\n".into()).button(), Some(2));
        assert_eq!(FormResponse::Submitted("true".into()).accepted(), Some(true));
        assert_eq!(
            FormResponse::Submitted(r#"["name",4,false]"#.into()).values(),
            Some(vec![serde_json::json!("name"), serde_json::json!(4), serde_json::json!(false)])
        );
        assert_eq!(FormResponse::Closed(FormClosed::ByPlayer).button(), None);
        assert_eq!(FormResponse::Submitted("null".into()).button(), None);
    }
}
