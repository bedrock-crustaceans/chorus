mod connect;
mod dns;
mod exchange;
mod poll;

use self::connect::connect;
use self::exchange::exchange;
use self::poll::timeout;
use bedrock::auth::{AsyncHttpClient, HttpError};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;
use ureq_proto::client::Call;
use ureq_proto::http::{Request, Uri};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct HttpsClient {
    tls: Arc<ClientConfig>,
}

impl Default for HttpsClient {
    fn default() -> Self {
        Self::with_roots(webpki_roots::TLS_SERVER_ROOTS.iter().cloned().collect())
    }
}

impl HttpsClient {
    pub fn with_roots(roots: RootCertStore) -> Self {
        let tls = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("the crypto provider supports the default TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        Self { tls: Arc::new(tls) }
    }

    async fn fetch(&self, url: &str) -> Result<Vec<u8>, HttpError> {
        let uri: Uri = url.parse()?;
        if uri.scheme_str() != Some("https") {
            return Err(format!("{url} is not an https url").into());
        }
        let host = uri.host().ok_or_else(|| format!("{url} has no host"))?.trim_matches(['[', ']']).to_owned();
        let port = uri.port_u16().unwrap_or(443);
        let request = Request::get(uri).header("accept", "application/json").header("connection", "close").body(())?;
        let session = ClientConnection::new(self.tls.clone(), ServerName::try_from(host.clone())?)?;

        let addresses = match host.parse::<IpAddr>() {
            Ok(address) => vec![address],
            Err(_) => dns::resolve(dns::system_config()?, &host).await?,
        };
        let mut stream = StreamOwned::new(session, connect(&addresses, port).await?);
        exchange(&mut stream, Call::new(request)?.proceed()).await
    }
}

impl AsyncHttpClient for HttpsClient {
    async fn get(&self, url: &str) -> Result<Vec<u8>, HttpError> {
        timeout(REQUEST_TIMEOUT, self.fetch(url)).await
    }
}

#[cfg(test)]
mod tests;
