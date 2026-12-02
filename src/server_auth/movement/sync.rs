use super::message::{ClientReportMessage, ClientResyncMessage};
use super::{AuthoritativeMovement, MovementSimulatorResource};
use crate::movement::{ReportedState, compare};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::*;
use tracing::debug;

pub fn record_client_reports(mut reader: MessageReader<ClientReportMessage>, mut movements: Query<&mut AuthoritativeMovement>) {
    for message in reader.read() {
        if let Ok(mut movement) = movements.get_mut(message.entity) {
            movement.client_report = Some(message.report);
        }
    }
}

pub fn detect_resyncs(simulator: Res<MovementSimulatorResource>, mut movements: Query<(Entity, &mut AuthoritativeMovement)>, mut writer: MessageWriter<ClientResyncMessage>) {
    for (entity, mut movement) in &mut movements {
        let Some(reported) = movement.client_report.take() else {
            continue;
        };
        let expected = ReportedState {
            attributes: simulator.reported_attributes(&movement.state),
            flying: movement.state.flying,
            status: movement.state.status(),
            bounds: reported.bounds,
        };
        let discrepancy = compare(&reported, &expected);
        if discrepancy.any() {
            debug!("client movement report differs: {discrepancy:?}");
            writer.write(ClientResyncMessage { entity, discrepancy });
        }
    }
}
