use crate::form::{FormCloseReason, FormResponded, FormResponse, PendingForms};
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use bedrock::protocol::v662::enums::ModalFormCancelReason;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::Entity;

pub fn form_response(json: Option<&str>, reason: Option<&ModalFormCancelReason>) -> FormResponse {
    match (json, reason) {
        (Some(json), _) => FormResponse::Submitted(json.to_owned()),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_answer_is_a_closed_form() {
        assert_eq!(form_response(Some("1"), None), FormResponse::Submitted("1".into()));
        assert_eq!(form_response(None, Some(&ModalFormCancelReason::UserBusy)), FormResponse::Closed(FormCloseReason::Busy));
        assert_eq!(form_response(None, None), FormResponse::Closed(FormCloseReason::ByPlayer));
    }
}
