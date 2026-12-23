use crate::form::{FormCloseReason, FormResponded, FormResponse, PendingForms, ServerSettingsRequest};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::{BedrockProtocol, PacketReceived, ProtoVersionPackets};
use bedrock::protocol::v662::enums::ModalFormCancelReason;
use bedrock::protocol::v662::packets::ServerSettingsRequestPacket;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, Query, With};

pub fn form_response(json: Option<&str>, reason: Option<&ModalFormCancelReason>) -> FormResponse {
    match (json, reason) {
        (Some(json), _) if crate::json::valid(json, 64 * 1024) => FormResponse::Submitted(json.to_owned()),
        (Some(_), _) => FormResponse::Closed(FormCloseReason::ByPlayer),
        (None, Some(ModalFormCancelReason::UserBusy)) => FormResponse::Closed(FormCloseReason::Busy),
        (None, _) => FormResponse::Closed(FormCloseReason::ByPlayer),
    }
}

pub fn handle_modal_form_response(
    entity: Entity,
    packet: &<BedrockProtocol as ProtoVersionPackets>::ModalFormResponsePacket,
    forms: &mut PendingForms,
    form_writer: &mut MessageWriter<FormResponded>,
) {
    let Some((context, responder)) = forms.take_with(packet.form_id) else {
        return;
    };
    form_writer.write(FormResponded {
        entity,
        form_id: packet.form_id,
        response: form_response(packet.json_response.as_deref(), packet.form_cancel_reason.as_ref()),
        context,
        responder,
    });
}

pub fn decode_server_settings_requests(
    mut reader: MessageReader<PacketReceived<ServerSettingsRequestPacket>>,
    sessions: Query<&Session, With<PendingForms>>,
    mut requests: MessageWriter<ServerSettingsRequest>,
) {
    for ev in reader.read() {
        let Ok(session) = sessions.get(ev.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play || session.is_closed() {
            continue;
        }
        requests.write(ServerSettingsRequest { entity: ev.entity });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_answer_is_a_closed_form() {
        assert_eq!(form_response(Some("1"), None), FormResponse::Submitted("1".into()));
        assert_eq!(form_response(Some("{"), None), FormResponse::Closed(FormCloseReason::ByPlayer));
        assert_eq!(form_response(Some(&"[".repeat(65537)), None), FormResponse::Closed(FormCloseReason::ByPlayer));
        assert_eq!(form_response(None, Some(&ModalFormCancelReason::UserBusy)), FormResponse::Closed(FormCloseReason::Busy));
        assert_eq!(form_response(None, None), FormResponse::Closed(FormCloseReason::ByPlayer));
    }
}
