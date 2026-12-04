use crate::network::bandwidth::BandwidthTracker;
use crate::network::handler::play::QuitAnnounced;
use crate::network::session::state::SessionState;
use crate::network::session::{Batch, Session};
use crate::network::transport::{DisconnectSessionMessage, SendBatchMessage};
use crate::network::{NetworkPlugin, NetworkState, NetworkSystems};
use crate::schedule::{Finish, FinishStage};
use crate::server::ServerState;
use bevy_app::{App, Plugin, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_tasks::ComputeTaskPool;
use std::collections::HashMap;

pub struct Network;

impl Plugin for Network {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<NetworkPlugin>() {
            app.add_plugins(NetworkPlugin);
        }

        app.add_systems(PostUpdate, Network::flush.in_set(NetworkSystems::Flush))
            .add_systems(Finish, Network::sample_bandwidth.in_set(FinishStage::End));
    }
}

impl Network {
    fn sample_bandwidth(mut tracker: ResMut<BandwidthTracker>, state: Res<ServerState>) {
        tracker.sample(state.tick());
    }

    /// Pushes everything the handlers queued this tick out, and reaps closed sessions.
    pub fn flush(
        mut sends: MessageWriter<SendBatchMessage>,
        mut disconnects: MessageWriter<DisconnectSessionMessage>,
        mut state: ResMut<NetworkState>,
        bandwidth: Res<BandwidthTracker>,
        mut query: Query<(Entity, &mut Session)>,
        announced: Query<(), With<QuitAnnounced>>,
        mut commands: Commands,
    ) {
        let mut sessions: Vec<(Entity, Mut<Session>)> = query.iter_mut().collect();

        let mut busy: Vec<usize> = Vec::new();
        for (index, (_, session)) in sessions.iter().enumerate() {
            if session.has_queued() {
                busy.push(index);
            }
        }
        let mut encoded: HashMap<usize, Vec<Batch>> = HashMap::new();
        if !busy.is_empty() {
            let mut selected: Vec<(usize, &mut Mut<Session>)> = Vec::new();
            for (index, (_, session)) in sessions.iter_mut().enumerate() {
                if busy.binary_search(&index).is_ok() {
                    selected.push((index, session));
                }
            }
            let results = ComputeTaskPool::get().scope(|scope| {
                for (index, session) in selected {
                    scope.spawn(async move { (index, session.take_outgoing()) });
                }
            });
            encoded.extend(results);
        }

        for (index, (entity, mut session)) in sessions.into_iter().enumerate() {
            let batches = match encoded.remove(&index) {
                Some(batches) => batches,
                None => session.take_outgoing(),
            };
            for batch in batches {
                bandwidth.counters().add_sent(batch.data.len() as u64);
                sends.write(SendBatchMessage { id: session.id.clone(), batch });
            }

            let announced = session.get_state() != SessionState::Play || announced.contains(entity);
            if session.is_closed() && announced {
                disconnects.write(DisconnectSessionMessage { id: session.id.clone() });
                state.forget(&session.id);
                commands.entity(entity).despawn();
            }
        }
    }
}
