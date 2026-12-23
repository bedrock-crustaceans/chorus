use super::{LoginProgress, Session};
use crate::login::auth::AuthKeys;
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
use std::time::{Duration, Instant};
use tracing::debug;

const KEY_WAIT_TIMEOUT: Duration = Duration::from_secs(15);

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
    AwaitKeys(PendingLogin),
    AwaitHandshake(Box<Login>),
    Done,
}

struct PendingLogin {
    request: Vec<u8>,
    deadline: Instant,
}

impl LoginState {
    fn name(&self) -> &'static str {
        match self {
            Self::AwaitSettings => "awaiting network settings request",
            Self::AwaitLogin => "awaiting login",
            Self::AwaitKeys(_) => "awaiting the auth keys",
            Self::AwaitHandshake(_) => "awaiting client handshake",
            Self::Done => "login finished",
        }
    }
}

#[derive(Debug)]
pub enum LoginFailure {
    InvalidName,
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
            Self::InvalidName => f.write_str("invalid player name"),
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

fn valid_name(name: &str, authenticated: bool) -> bool {
    let limit = if authenticated { 32 } else { 16 };
    !name.is_empty()
        && name.trim() == name
        && name.chars().nth(limit).is_none()
        && name.chars().any(char::is_alphanumeric)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || (authenticated && (c.is_alphanumeric() || matches!(c, ' ' | '#' | '-' | '.' | '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}'))))
}

impl Session {
    pub fn advance_login(&mut self, packet: BedrockProtocol, supported: &SupportedVersions, keys: &mut AuthKeys) -> Result<LoginProgress, LoginFailure> {
        match (replace(&mut self.login.state, LoginState::Done), packet) {
            (LoginState::Done, _) => Ok(LoginProgress::default()),
            (LoginState::AwaitSettings, BedrockProtocol::RequestNetworkSettingsPacket(request)) => self.accept_settings_request(request.client_network_version, supported),
            (LoginState::AwaitLogin, BedrockProtocol::LoginPacket(login)) => self.accept_login(login.client_network_version, &login.connection_request, keys),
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

    fn accept_login(&mut self, client_protocol: i32, connection_request: &[u8], keys: &mut AuthKeys) -> Result<LoginProgress, LoginFailure> {
        if client_protocol != self.version.reported() {
            return Err(LoginError::ProtocolMismatch {
                client: client_protocol,
                server: self.version.reported(),
            }
            .into());
        }
        let pending = PendingLogin {
            request: connection_request.to_vec(),
            deadline: Instant::now() + KEY_WAIT_TIMEOUT,
        };
        self.verify_login(pending, keys)
    }

    pub fn resume_login(&mut self, keys: &mut AuthKeys) -> Option<Result<LoginProgress, LoginFailure>> {
        match replace(&mut self.login.state, LoginState::Done) {
            LoginState::AwaitKeys(pending) if !keys.is_refreshing() || Instant::now() >= pending.deadline => Some(self.verify_login(pending, keys)),
            state => {
                self.login.state = state;
                None
            }
        }
    }

    fn verify_login(&mut self, pending: PendingLogin, keys: &mut AuthKeys) -> Result<LoginProgress, LoginFailure> {
        let options = self.login.config.options.clone();
        let options = match keys.oidc() {
            Some(oidc) => options.oidc(oidc),
            None => options,
        };
        let now = Instant::now();
        let login = match options.verify(&pending.request) {
            Err(error) if now < pending.deadline && keys.request_refresh(&error, now) => {
                self.login.state = LoginState::AwaitKeys(pending);
                return Ok(LoginProgress::default());
            }
            result => result?,
        };

        if !valid_name(&login.authentication.identity().display_name, login.authentication.is_authenticated()) {
            return Err(LoginFailure::InvalidName);
        }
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
        debug!("login rejected: {failure}");
        self.close(failure.disconnect_message());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_verified_identity() {
        for authenticated in [true, false] {
            for name in ["", " ", " Steve", "Alex ", "A\nB", "A\0B", "§aAlex", "A\u{202e}B", "@a"] {
                assert!(!super::valid_name(name, authenticated));
            }
            let limit = if authenticated { 32 } else { 16 };
            for len in [1, limit - 1, limit, limit + 1] {
                assert_eq!(super::valid_name(&"a".repeat(len), authenticated), len <= limit);
            }
        }
        for name in ["İpek Kaya", "東京#1234", "Jose\u{301}"] {
            assert!(super::valid_name(name, true));
            assert!(!super::valid_name(name, false));
        }
        assert!(super::valid_name("Player_42", false));
    }

    use crate::login::auth::tests::{enabled_keys, finish_refresh};
    use crate::login::login_config;
    use crate::protocol::ProtocolVersion;
    use crate::transport::SessionId;
    use bedrock::auth::{AuthData, AuthError, AuthPayload, AuthType, ConnectionRequest};
    use bedrock::protocol::v662::packets::RequestNetworkSettingsPacket;
    use bevy_ecs::entity::Entity;
    use chorus_core::config::{NetworkConfig, ServerConfig};

    fn session() -> Session {
        let (server, network) = (ServerConfig::default(), NetworkConfig::default());
        let id = SessionId::new("test", "1", false);
        Session::new(Entity::PLACEHOLDER, id.clone(), login_config(&server, &network, &id), &network.limits)
    }

    fn settings_request(client_network_version: i32) -> BedrockProtocol {
        BedrockProtocol::RequestNetworkSettingsPacket(RequestNetworkSettingsPacket { client_network_version }.into())
    }

    #[test]
    fn the_settings_request_sets_the_session_version() {
        let mut session = session();
        let progress = session
            .advance_login(settings_request(ProtocolVersion::CANONICAL.reported()), &SupportedVersions::default(), &mut AuthKeys::default())
            .unwrap();
        assert!(progress.settings_accepted);
        assert_eq!(session.version(), ProtocolVersion::CANONICAL);
    }

    #[test]
    fn a_version_outside_the_supported_ones_is_rejected_as_outdated() {
        let mut session = session();
        let older = ProtocolVersion::CANONICAL.reported() - 1;
        let failure = session.advance_login(settings_request(older), &SupportedVersions::default(), &mut AuthKeys::default()).err().unwrap();
        assert_eq!(failure.disconnect_message(), Some("disconnectionScreen.outdatedClient"));
    }

    const TOKEN_WITH_A_ROTATED_KEY: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InJvdGF0ZWQifQ.e30.AA";

    fn rotated_login() -> Vec<u8> {
        let auth = AuthData {
            auth_type: AuthType::Online,
            auth_payload: AuthPayload::Token(TOKEN_WITH_A_ROTATED_KEY.to_owned()),
        };
        ConnectionRequest { auth, client_data: String::new() }.to_bytes().unwrap()
    }

    fn accept(session: &mut Session, keys: &mut AuthKeys) -> Result<LoginProgress, LoginFailure> {
        session.accept_login(ProtocolVersion::CANONICAL.reported(), &rotated_login(), keys)
    }

    fn is_unknown_key(failure: LoginFailure) -> bool {
        matches!(failure, LoginFailure::Rejected(LoginError::Auth(AuthError::UnknownKeyId(kid))) if kid == "rotated")
    }

    #[test]
    fn a_login_before_the_first_keys_waits_for_them() {
        let (mut session, mut keys) = (session(), enabled_keys());
        assert!(accept(&mut session, &mut keys).unwrap().completed.is_none());
        assert!(session.resume_login(&mut keys).is_none());

        finish_refresh(&mut keys, Duration::MAX);
        let failure = session.resume_login(&mut keys).unwrap().err().unwrap();
        assert!(is_unknown_key(failure));
        assert!(session.resume_login(&mut keys).is_none());
    }

    #[test]
    fn a_login_signed_with_an_unknown_key_waits_for_a_refresh() {
        let (mut session, mut keys) = (session(), enabled_keys());
        finish_refresh(&mut keys, Duration::ZERO);
        assert!(!keys.is_refreshing());
        assert!(accept(&mut session, &mut keys).is_ok());
        assert!(keys.is_refreshing());
        assert!(session.resume_login(&mut keys).is_none());
    }

    #[test]
    fn a_login_stops_waiting_at_its_deadline() {
        let (mut session, mut keys) = (session(), enabled_keys());
        finish_refresh(&mut keys, Duration::ZERO);
        session.login.state = LoginState::AwaitKeys(PendingLogin {
            request: rotated_login(),
            deadline: Instant::now(),
        });
        assert!(keys.request_refresh(&AuthError::UnknownKeyId("rotated".to_owned()).into(), Instant::now()));
        assert!(is_unknown_key(session.resume_login(&mut keys).unwrap().err().unwrap()));
    }

    #[test]
    fn a_login_is_refused_at_once_when_keys_are_not_fetched() {
        assert!(accept(&mut session(), &mut AuthKeys::default()).is_err());
    }
}
