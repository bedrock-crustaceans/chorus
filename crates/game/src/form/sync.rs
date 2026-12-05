use crate::form::{OpenFormRequest, PendingForms};
use crate::network::session::Session;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::ModalFormRequestPacket;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Query;

pub fn send_form_requests(mut reader: MessageReader<OpenFormRequest>, mut players: Query<(&mut PendingForms, &mut Session)>) {
    for message in reader.read() {
        let Ok((mut forms, mut session)) = players.get_mut(message.entity) else {
            continue;
        };
        let Some((form_id, form_ui_json)) = forms.open_with(&message.form, message.context.clone(), message.responder) else {
            continue;
        };
        session.send(BedrockProtocol::ModalFormRequestPacket(ModalFormRequestPacket { form_id, form_ui_json }.into()));
    }
}
