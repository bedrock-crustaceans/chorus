use bedrock::form::forms::Form;
use bevy_ecs::prelude::{Component, Entity};
use std::collections::HashMap;

type FormCallback = Box<dyn FnOnce() + Send + Sync>;

#[derive(Component, Default)]
pub struct PendingForms {
    next_id: u32,
    pending: HashMap<u32, (Form, FormCallback)>,
}

#[derive(bevy_ecs::message::Message, Clone, Debug)]
pub struct FormRequestMessage {
    pub entity: Entity,
    pub id: u32,
    pub json: String,
}

impl PendingForms {
    pub fn open<F>(&mut self, form: Form, on_response: F) -> Option<(u32, String)>
    where
        F: FnOnce() + Send + Sync + 'static,
    {
        let json = facet_json::to_string(&form).ok()?;

        let id = self.next_id;
        self.next_id += 1;

        self.pending.insert(id, (form, Box::new(on_response)));
        Some((id, json))
    }

    pub fn take(&mut self, id: u32) -> Option<(Form, FormCallback)> {
        self.pending.remove(&id)
    }
}
