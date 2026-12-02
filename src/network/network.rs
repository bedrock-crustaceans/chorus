use crate::chat::{BroadcastMessage, CancelChat, ChatEdit, ChatIds, ChatRequest, PlayerChatMessage, PlayerTextMessage, PlayerTranslatedMessage};
use crate::command::dispatch::{CancelCommand, CommandExecutedMessage, CommandIds, CommandPreprocessMessage, CommandRequest, CommandRequestedMessage};
use crate::item::ItemTakenMessage;
use crate::level::{BlockUpdatedMessage, LevelEventMessage, LevelSoundMessage};
use crate::network::bandwidth::BandwidthTracker;
use crate::network::handler::PacketHandlers;
use crate::network::handler::play::{PlayerConnectionMessage, PlayerInputMessage, QuitAnnounced};
use crate::network::handler::resource::ResourcePackResponseMessage;
use crate::network::session::state::SessionState;
use crate::network::session::{Batch, Session};
use crate::network::transport::{DisconnectSessionMessage, SendBatchMessage};
use crate::network::{NetworkPlugin, NetworkSet, NetworkState};
use crate::player::forms::FormResponseMessage;
use crate::server::ServerState;
use crate::server_auth::block::{BlockBreakMessage, BlockPlaceMessage};
use crate::server_auth::inventory::{InventoryChangedMessage, InventoryMessage};
use crate::{Tick, TickSet};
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

        Network::add_game(app);

        app.add_systems(PostUpdate, Network::flush.in_set(NetworkSet::Flush))
            .add_systems(Tick, Network::sample_bandwidth.in_set(TickSet::Last));
    }
}

impl Network {
    pub(crate) fn add_game(app: &mut App) {
        app.add_plugins((
            PacketHandlers,
            crate::world::WorldPlugin,
            crate::actor::ActorPlugin,
            crate::chat::ChatPlugin,
            crate::player::health::HealthPlugin,
            crate::player::fall::FallPlugin,
            crate::player::combat::CombatPlugin,
            crate::player::hunger::HungerPlugin,
            crate::player::food::FoodPlugin,
            crate::player::using::ItemUsePlugin,
            crate::player::potion::PotionPlugin,
            crate::player::effect::EffectPlugin,
            crate::player::wear::WearPlugin,
            crate::player::shield::ShieldPlugin,
            crate::player::smash::SmashPlugin,
        ))
        .add_plugins((crate::player::crossbow::CrossbowPlugin, crate::player::brush::BrushPlugin, crate::player::riptide::RiptidePlugin))
        .add_message::<PlayerInputMessage>()
        .add_message::<PlayerConnectionMessage>()
        .add_message::<ResourcePackResponseMessage>()
        .add_message::<BlockUpdatedMessage>()
        .add_message::<BlockBreakMessage>()
        .add_message::<BlockPlaceMessage>()
        .add_message::<ItemTakenMessage>()
        .add_message::<FormResponseMessage>()
        .add_message::<ResourcePackResponseMessage>()
        .init_resource::<ChatIds>()
        .add_message::<ChatRequest>()
        .add_message::<CancelChat>()
        .add_message::<ChatEdit>()
        .add_message::<PlayerChatMessage>()
        .init_resource::<CommandIds>()
        .add_message::<CommandPreprocessMessage>()
        .add_message::<CommandRequestedMessage>()
        .add_message::<CommandRequest>()
        .add_message::<CancelCommand>()
        .add_message::<CommandExecutedMessage>()
        .add_message::<BroadcastMessage>()
        .add_message::<PlayerTextMessage>()
        .add_message::<PlayerTranslatedMessage>()
        .add_message::<InventoryMessage>()
        .add_message::<InventoryChangedMessage>()
        .add_message::<crate::registry::command_registry::SoftEnumChangedMessage>()
        .add_message::<crate::player::PlayerTeleportMessage>()
        .add_message::<crate::player::PlayerImpulseMessage>()
        .add_message::<crate::player::spawn::SpawnPointChangedMessage>()
        .add_message::<crate::player::forms::OpenFormMessage>()
        .add_message::<crate::player::item_use::ItemUseMessage>()
        .add_message::<LevelEventMessage>()
        .add_message::<LevelSoundMessage>()
        .add_message::<crate::world::presentation::PlaySoundMessage>()
        .add_message::<crate::world::presentation::ParticleMessage>();
    }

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
