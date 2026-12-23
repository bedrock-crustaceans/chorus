pub mod auth;

use crate::session::LoginConfig;
use crate::transport::SessionId;
use bedrock::network::compression::Compression;
use bedrock::network::login::{LoginOptions, NetworkSettings};
use chorus_core::config::NetworkCompression;
use chorus_core::config::{NetworkConfig, ServerConfig};

pub fn login_config(server: &ServerConfig, network: &NetworkConfig, id: &SessionId) -> LoginConfig {
    LoginConfig {
        options: LoginOptions::default().require_authentication(server.authentication),
        settings: NetworkSettings::new(match network.compression {
            NetworkCompression::Zlib => Compression::Zlib {
                threshold: network.zlib.threshold,
                compression_level: network.zlib.level,
            },
            NetworkCompression::Snappy => Compression::Snappy { threshold: network.snappy.threshold },
            NetworkCompression::None => Compression::None,
        }),
        encryption: id.supports_encryption(),
    }
}
