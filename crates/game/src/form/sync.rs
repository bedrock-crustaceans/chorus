use crate::form::{OpenFormRequest, PendingForms, ServerSettingsResponse};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::{ModalFormRequestPacket, ServerSettingsResponsePacket};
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

pub fn send_server_settings(mut reader: MessageReader<ServerSettingsResponse>, mut players: Query<(&mut PendingForms, &mut Session)>) {
    for message in reader.read() {
        let Ok((mut forms, mut session)) = players.get_mut(message.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        let Some((form_id, form_ui_json)) = forms.open_server_settings_with(&message.form, message.context.clone(), message.responder) else {
            continue;
        };
        session.send(BedrockProtocol::ServerSettingsResponsePacket(ServerSettingsResponsePacket { form_id, form_ui_json }.into()));
    }
}
