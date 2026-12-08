use super::{LoginProgress, Session};
use crate::protocol::BedrockProtocol;
use crate::protocol::SupportedVersions;
use bedrock::auth::Login;
use bedrock::network::compression::Compression;
use bedrock::network::error::LoginError;
use bedrock::network::login::{LoginOptions, NetworkSettings, begin_encryption};
use bedrock::protocol::v662::enums::PacketCompressionAlgorithm;
use bedrock::protocol::v662::enums::PlayStatus;
use bedrock::protocol::v662::packets::ServerToClientHandshakePacket;
use bedrock::protocol::v2259::packets::{NetworkSettingsPacket, SctpRecoveryProfile};
use std::fmt::{Display, Formatter};
use std::mem::replace;
use tracing::warn;

pub struct LoginConfig {
    pub options: LoginOptions,
    pub settings: NetworkSettings,
    pub encryption: bool,
}

pub struct LoginFlow {
    config: LoginConfig,
    state: LoginState,
}

impl LoginFlow {
    pub fn new(config: LoginConfig) -> Self {
        Self {
            config,
            state: LoginState::AwaitSettings,
        }
    }

    pub fn is_done(&self) -> bool {
        matches!(self.state, LoginState::Done)
    }
}

enum LoginState {
    AwaitSettings,
    AwaitLogin,
    AwaitHandshake(Box<Login>),
    Done,
}

impl LoginState {
    fn name(&self) -> &'static str {
        match self {
            Self::AwaitSettings => "awaiting network settings request",
            Self::AwaitLogin => "awaiting login",
            Self::AwaitHandshake(_) => "awaiting client handshake",
            Self::Done => "login finished",
        }
    }
}

#[derive(Debug)]
pub enum LoginFailure {
    Rejected(LoginError),
    UnexpectedPacket { state: &'static str },
}

impl From<LoginError> for LoginFailure {
    fn from(error: LoginError) -> Self {
        Self::Rejected(error)
    }
}

impl Display for LoginFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(error) => error.fmt(f),
            Self::UnexpectedPacket { state } => write!(f, "unexpected packet while {state}"),
        }
    }
}

impl LoginFailure {
    pub fn disconnect_message(&self) -> Option<&'static str> {
        match self {
            Self::Rejected(LoginError::ProtocolMismatch { client, server }) if client < server => Some("disconnectionScreen.outdatedClient"),
            Self::Rejected(LoginError::ProtocolMismatch { .. }) => Some("disconnectionScreen.outdatedServer"),
            Self::Rejected(LoginError::Auth(_) | LoginError::NotAuthenticated) => Some("disconnectionScreen.notAuthenticated"),
            _ => Some("disconnectionScreen.noReason"),
        }
    }
}

impl Session {
    pub fn advance_login(&mut self, packet: BedrockProtocol, supported: &SupportedVersions) -> Result<LoginProgress, LoginFailure> {
        match (replace(&mut self.login.state, LoginState::Done), packet) {
            (LoginState::Done, _) => Ok(LoginProgress::default()),
            (LoginState::AwaitSettings, BedrockProtocol::RequestNetworkSettingsPacket(request)) => self.accept_settings_request(request.client_network_version, supported),
            (LoginState::AwaitLogin, BedrockProtocol::LoginPacket(login)) => self.accept_login(login.client_network_version, &login.connection_request),
            (LoginState::AwaitHandshake(login), BedrockProtocol::ClientToServerHandshakePacket(_)) => Ok(self.finish_login(login)),
            (state, _) => {
                let failure = LoginFailure::UnexpectedPacket { state: state.name() };
                self.login.state = state;
                Err(failure)
            }
        }
    }

    fn accept_settings_request(&mut self, client_protocol: i32, supported: &SupportedVersions) -> Result<LoginProgress, LoginFailure> {
        self.version = match supported.check(client_protocol) {
            Ok(version) => version,
            Err(error) => {
                let status = match error {
                    LoginError::ProtocolMismatch { client, server } if client < server => PlayStatus::LoginFailedClientOld,
                    _ => PlayStatus::LoginFailedServerOld,
                };
                self.send_play_status(status, true);
                return Err(error.into());
            }
        };

        let settings = self.login.config.settings.clone();
        let algorithm = match settings.compression {
            Compression::Zlib { .. } => PacketCompressionAlgorithm::ZLib,
            Compression::Snappy { .. } => PacketCompressionAlgorithm::Snappy,
            Compression::None => PacketCompressionAlgorithm::None,
        };
        self.send_immediate(BedrockProtocol::NetworkSettingsPacket(
            NetworkSettingsPacket {
                compression_threshold: settings.threshold(),
                compression_algorithm: algorithm,
                client_throttle_enabled: false,
                client_throttle_threshold: 0,
                client_throttle_scalar: 0.0,
                sctp_recovery_profile: SctpRecoveryProfile::Default,
            }
            .into(),
        ));
        self.set_compression(Some(settings.compression));

        self.login.state = LoginState::AwaitLogin;
        Ok(LoginProgress {
            settings_accepted: true,
            completed: None,
        })
    }

    fn accept_login(&mut self, client_protocol: i32, connection_request: &[u8]) -> Result<LoginProgress, LoginFailure> {
        if client_protocol != self.version.reported() {
            return Err(LoginError::ProtocolMismatch {
                client: client_protocol,
                server: self.version.reported(),
            }
            .into());
        }
        let login = self.login.config.options.verify(connection_request)?;

        if !self.login.config.encryption {
            return Ok(self.finish_login(Box::new(login)));
        }

        let (token, encryption) = begin_encryption(&login)?;
        self.send_immediate(BedrockProtocol::ServerToClientHandshakePacket(ServerToClientHandshakePacket { handshake_web_token: token }.into()));
        self.set_encryption(Some(encryption));
        self.login.state = LoginState::AwaitHandshake(Box::new(login));
        Ok(LoginProgress::default())
    }

    fn finish_login(&mut self, login: Box<Login>) -> LoginProgress {
        self.send_play_status(PlayStatus::LoginSuccess, true);
        LoginProgress {
            settings_accepted: false,
            completed: Some(login),
        }
    }

    pub fn fail_login(&mut self, failure: LoginFailure) {
        warn!("login rejected: {failure}");
        self.close(failure.disconnect_message());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login::login_config;
    use crate::protocol::ProtocolVersion;
    use crate::transport::SessionId;
    use bedrock::protocol::v662::packets::RequestNetworkSettingsPacket;
    use bevy_ecs::entity::Entity;
    use chorus_core::config::{NetworkConfig, ServerConfig};

    fn session() -> Session {
        let (server, network) = (ServerConfig::default(), NetworkConfig::default());
        let id = SessionId::new("test", "1", false);
        Session::new(Entity::PLACEHOLDER, id.clone(), login_config(&server, &network, None, &id), &network.limits)
    }

    fn settings_request(client_network_version: i32) -> BedrockProtocol {
        BedrockProtocol::RequestNetworkSettingsPacket(RequestNetworkSettingsPacket { client_network_version }.into())
    }

    #[test]
    fn the_settings_request_sets_the_session_version() {
        let mut session = session();
        let progress = session.advance_login(settings_request(ProtocolVersion::CANONICAL.reported()), &SupportedVersions::default()).unwrap();
        assert!(progress.settings_accepted);
        assert_eq!(session.version(), ProtocolVersion::CANONICAL);
    }

    #[test]
    fn a_version_outside_the_supported_ones_is_rejected_as_outdated() {
        let mut session = session();
        let older = ProtocolVersion::CANONICAL.reported() - 1;
        let failure = session.advance_login(settings_request(older), &SupportedVersions::default()).err().unwrap();
        assert_eq!(failure.disconnect_message(), Some("disconnectionScreen.outdatedClient"));
    }
}
