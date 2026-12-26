use crate::protocol::BedrockProtocol;
use crate::protocol::version::{self, CANONICAL_PALETTE_VERSION, DecodedBatch, ProtocolVersion, VersionAdapter};
use crate::session::limits::{Expiry, OutgoingBudget, PacketBudget, PacketTypeBudget, Violation, budget_for, expiry};
use crate::session::state::{SessionState, SessionStateChanged};
use crate::transport::SessionId;
use bedrock::auth::Login;
use bedrock::network::compression::Compression;
use bedrock::network::encryption::Encryption;
use bedrock::network::error::{CompressionError, NetworkCodecError};
use bedrock::protocol::v662::enums::PlayStatus;
use bedrock::protocol::v662::packets::PlayStatusPacket;
use bedrock::protocol::v712::packets::DisconnectMessage;
use bedrock::protocol::v712::packets::DisconnectPacket;
use bedrock::protocol::v2259::enums::ConnectionFailReason;
use bevy_ecs::prelude::{Component, Entity, MessageWriter};
use chorus_core::config::{LimitAction, NetworkLimitsConfig};
use std::collections::HashMap;
use std::mem::take;
use std::time::Duration;
use std::time::Instant;
use tracing::{debug, error, warn};

mod input;
pub mod limits;
pub mod load;
pub mod login;
pub mod state;
#[cfg(test)]
mod tests;

pub use load::NetworkLoad;
use login::LoginFlow;
pub use login::{LoginConfig, LoginFailure};

#[derive(Default)]
pub struct LoginProgress {
    pub settings_accepted: bool,
    pub completed: Option<Box<Login>>,
}

pub struct Batch {
    pub data: Vec<u8>,
    pub immediate: bool,
}

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionLatency {
    pub round_trip: Option<Duration>,
}

#[derive(Component)]
pub struct Session {
    entity: Entity,
    pub id: SessionId,
    network_load: NetworkLoad,

    closed: bool,
    overflowed: bool,
    setup_responded: bool,
    state: SessionState,
    login: LoginFlow,
    version: ProtocolVersion,
    adapter: Option<Box<dyn VersionAdapter>>,

    compression: Option<Compression>,
    encryption: Option<Encryption>,

    out_q: Vec<BedrockProtocol>,
    pending_wire: Vec<Batch>,

    pub unhandled_packets: HashMap<&'static str, usize>,

    limits: NetworkLimitsConfig,
    budget: PacketBudget,
    type_budget: PacketTypeBudget,
    outgoing: OutgoingBudget,
    state_since: Instant,
    last_packet: Instant,
}

impl Session {
    pub fn new(entity: Entity, id: SessionId, login: LoginConfig, limits: &NetworkLimitsConfig) -> Self {
        let now = Instant::now();
        Self {
            entity,
            id,
            network_load: NetworkLoad::default(),

            closed: false,
            overflowed: false,
            setup_responded: false,
            state: SessionState::Negotiating,
            login: LoginFlow::new(login),
            version: ProtocolVersion::CANONICAL,
            adapter: None,

            compression: None,
            encryption: None,

            out_q: vec![],
            pending_wire: vec![],

            unhandled_packets: HashMap::new(),

            limits: limits.clone(),
            budget: PacketBudget::new(&budget_for(limits, &SessionState::Negotiating), now),
            type_budget: PacketTypeBudget::default(),
            outgoing: OutgoingBudget::default(),
            state_since: now,
            last_packet: now,
        }
    }

    pub fn charge(&mut self, packets: usize, bytes: usize, now: Instant) -> bool {
        if packets > 0 {
            self.last_packet = now;
        }
        self.budget.charge(packets.max(1), bytes, now)
    }

    pub fn expired(&self, now: Instant) -> Option<Expiry> {
        expiry(
            &self.state,
            now.saturating_duration_since(self.state_since),
            now.saturating_duration_since(self.last_packet),
            self.limits.login_timeout.get(),
            self.limits.idle_timeout.get(),
        )
    }

    pub fn receive(&mut self, stream: Vec<u8>, max_batch_size: usize, now: Instant) -> Vec<BedrockProtocol> {
        if self.closed {
            return Vec::new();
        }
        match self.accept(stream, max_batch_size, now) {
            Ok(packets) => packets,
            Err(violation) => {
                warn!(transport = self.id.transport, key = %self.id.key, "closing session, {violation}");
                self.close(Some(violation.reason()));
                Vec::new()
            }
        }
    }

    fn accept(&mut self, stream: Vec<u8>, max_batch_size: usize, now: Instant) -> Result<Vec<BedrockProtocol>, Violation> {
        // batches sent without compression never reach the limit in the decompressor
        if stream.len() > max_batch_size {
            return Err(Violation::OversizedBatch);
        }
        if !self.budget.charge(0, stream.len(), now) {
            return Err(Violation::Budget);
        }
        let DecodedBatch { mut packets, undecodable } = match self.try_decode(stream, max_batch_size) {
            Ok(packets) => packets,
            Err(NetworkCodecError::CompressionError(CompressionError::DecompressedSizeExceeded(_)) | NetworkCodecError::PacketCountExceeded(_)) => {
                return Err(Violation::OversizedBatch);
            }
            Err(err) => {
                debug!("error decoding packets, dropping batch {:?}", err);
                DecodedBatch::default()
            }
        };
        for (id, err) in &undecodable {
            debug!(transport = self.id.transport, key = %self.id.key, id, "undecodable packet skipped: {err:?}");
        }
        if !self.charge(packets.len() + undecodable.len(), 0, now) {
            return Err(Violation::Budget);
        }
        let mut violation = None;
        packets.retain(|packet| {
            let packet = packet.as_ref();
            let name = packet.meta().name;
            match self.type_budget.charge(packet.id(), name, &self.limits, now) {
                None => return true,
                Some(LimitAction::Ignore) => debug!(transport = self.id.transport, key = %self.id.key, "ignoring {name}, it is over its limit"),
                Some(LimitAction::Kick) => violation = violation.or(Some(Violation::PacketRate(name))),
            }
            false
        });
        if let Some(violation) = violation {
            return Err(violation);
        }
        packets.retain_mut(input::retain_valid);
        Ok(packets)
    }

    pub fn decode(&mut self, stream: Vec<u8>, max_batch_size: usize) -> Vec<BedrockProtocol> {
        let decoded = self.try_decode(stream, max_batch_size).unwrap_or_else(|err| {
            error!("error decoding packets, dropping batch {:?}", err);
            DecodedBatch::default()
        });
        for (id, err) in &decoded.undecodable {
            error!(id, "undecodable packet skipped: {err:?}");
        }
        decoded.packets
    }

    fn try_decode(&mut self, stream: Vec<u8>, max_batch_size: usize) -> Result<DecodedBatch, NetworkCodecError> {
        version::decode(stream, &mut self.adapter, self.compression.as_ref(), self.encryption.as_mut(), max_batch_size)
    }

    pub fn send_immediate(&mut self, packet: BedrockProtocol) {
        self.flush_queue();
        self.encode_now(vec![packet], true);
    }

    pub fn send(&mut self, packet: BedrockProtocol) {
        self.out_q.push(packet);
    }

    fn flush_queue(&mut self) {
        let out = take(&mut self.out_q);
        if !out.is_empty() {
            self.encode_now(out, false);
        }
    }

    fn encode_now(&mut self, packets: Vec<BedrockProtocol>, immediate: bool) {
        match version::encode(&packets, &mut self.adapter, self.compression.as_ref(), self.encryption.as_mut()) {
            Ok(data) => {
                let within_budget = self.outgoing.add(data.len(), self.limits.max_outgoing_queue);
                self.pending_wire.push(Batch { data, immediate });
                if !within_budget && !self.overflowed {
                    self.overflow();
                }
            }
            Err(err) => error!("error encoding packets, dropping batch {:?}", err),
        }
    }

    pub fn queued(&self) -> &[BedrockProtocol] {
        &self.out_q
    }

    pub fn has_queued(&self) -> bool {
        !self.out_q.is_empty()
    }

    fn overflow(&mut self) {
        warn!(transport = self.id.transport, key = %self.id.key, limit = self.limits.max_outgoing_queue, "closing session, its outgoing queue exceeded the limit");
        self.overflowed = true;
        self.pending_wire.clear();
        self.out_q.clear();
        self.outgoing.clear();
        self.close(Some("disconnect.timeout"));
    }

    /// Drains everything encoded this tick for `Network::flush`
    /// to hand to the transport, in the order it was produced.
    pub fn take_outgoing(&mut self) -> Vec<Batch> {
        self.flush_queue();
        self.outgoing.clear();
        take(&mut self.pending_wire)
    }

    pub fn version(&self) -> ProtocolVersion {
        self.version
    }

    pub fn set_version_adapter(&mut self, adapter: Option<Box<dyn VersionAdapter>>) {
        self.adapter = adapter;
    }

    pub fn palette_version(&self) -> u32 {
        CANONICAL_PALETTE_VERSION
    }

    pub fn network_load(&self) -> NetworkLoad {
        self.network_load
    }

    pub fn set_network_load(&mut self, load: NetworkLoad) {
        self.network_load = load;
    }

    pub fn set_compression(&mut self, compression: Option<Compression>) {
        debug!("Setting compression to {:?}", compression);
        self.compression = compression;
    }

    pub fn set_encryption(&mut self, encryption: Option<Encryption>) {
        if !self.id.supports_encryption() {
            return;
        }

        debug!("Setting encryption");
        self.encryption = encryption;
    }

    /// States only advance: a closed session keeps its state, and no session returns to an earlier one.
    pub fn set_state(&mut self, state: SessionState, writer: &mut MessageWriter<SessionStateChanged>) {
        if self.closed || state <= self.state {
            return;
        }

        writer.write(SessionStateChanged {
            entity: self.entity,
            from: self.state.clone(),
            to: state.clone(),
        });

        self.state = state;
        let now = Instant::now();
        self.state_since = now;
        self.budget = PacketBudget::new(&budget_for(&self.limits, &self.state), now);

        debug!("set session state to {:?}", self.state);
    }

    pub fn get_state(&self) -> SessionState {
        self.state.clone()
    }

    pub fn close(&mut self, reason: Option<&str>) {
        if self.is_closed() {
            return;
        }

        if let Some(reason) = reason {
            self.send_immediate(BedrockProtocol::DisconnectPacket(
                DisconnectPacket {
                    reason: ConnectionFailReason::Disconnected,
                    message: Some(DisconnectMessage {
                        kick_message: reason.to_string(),
                        filtered_message: reason.to_string(),
                    }),
                }
                .into(),
            ));
        }

        self.closed = true;
    }

    pub fn take_first_setup_response(&mut self) -> bool {
        !std::mem::replace(&mut self.setup_responded, true)
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn is_logged_in(&self) -> bool {
        !self.closed && self.state != SessionState::Negotiating
    }

    pub fn is_playing(&self) -> bool {
        !self.closed && self.state == SessionState::Play
    }

    pub fn on_login_success(&mut self) {
        self.send_play_status(PlayStatus::LoginSuccess, false);
    }

    pub fn send_play_status(&mut self, status: PlayStatus, immediate: bool) {
        debug!("Sending play status: {:?}", status);

        let packet = BedrockProtocol::PlayStatusPacket(PlayStatusPacket { status }.into());
        if immediate {
            self.send_immediate(packet);
        } else {
            self.send(packet);
        }
    }
}
