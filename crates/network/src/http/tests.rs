use super::exchange::MAX_BODY_SIZE;
use super::*;
use rcgen::{CertifiedKey, generate_simple_self_signed};
use rustls::pki_types::PrivateKeyDer;
use rustls::{ServerConfig, ServerConnection};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

struct Server {
    listener: TcpListener,
    tls: Arc<ServerConfig>,
    roots: RootCertStore,
    connection: Option<StreamOwned<ServerConnection, TcpStream>>,
    request: Vec<u8>,
    response: Vec<u8>,
    sent: bool,
}

impl Server {
    fn answering(response: impl Into<Vec<u8>>) -> Self {
        let CertifiedKey { cert, signing_key } = generate_simple_self_signed(["127.0.0.1".to_owned()]).unwrap();
        let key = PrivateKeyDer::try_from(signing_key.serialize_der()).unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(cert.der().clone()).unwrap();
        let tls = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert.der().clone()], key)
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        Self {
            listener,
            tls: Arc::new(tls),
            roots,
            connection: None,
            request: Vec::new(),
            response: response.into(),
            sent: false,
        }
    }

    fn url(&self) -> String {
        format!("https://{}/keys", self.listener.local_addr().unwrap())
    }

    fn update(&mut self) {
        if let Ok((stream, _)) = self.listener.accept() {
            stream.set_nonblocking(true).unwrap();
            self.connection = Some(StreamOwned::new(ServerConnection::new(self.tls.clone()).unwrap(), stream));
        }
        let Some(connection) = &mut self.connection else { return };
        let mut buffer = [0; 1024];
        if let Ok(length) = connection.read(&mut buffer) {
            self.request.extend_from_slice(&buffer[..length]);
        }
        if !self.sent && self.request.ends_with(b"\r\n\r\n") {
            self.sent = true;
            connection.conn.set_buffer_limit(None);
            connection.conn.writer().write_all(&self.response).unwrap();
            connection.conn.send_close_notify();
        }
        while connection.conn.wants_write() && connection.conn.write_tls(&mut connection.sock).is_ok() {}
    }

    fn serve(&mut self, client: &HttpsClient) -> Result<Vec<u8>, HttpError> {
        let url = self.url();
        let mut request = pin!(client.get(&url));
        loop {
            if let Poll::Ready(result) = request.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                return result;
            }
            self.update();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn fetch(&mut self) -> Result<Vec<u8>, HttpError> {
        let client = HttpsClient::with_roots(self.roots.clone());
        self.serve(&client)
    }
}

#[test]
fn a_body_with_a_length_is_read() {
    let mut server = Server::answering("HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello");
    assert_eq!(server.fetch().unwrap(), b"hello");
    assert!(server.request.starts_with(b"GET /keys HTTP/1.1\r\n"));
}

#[test]
fn a_chunked_body_is_read() {
    let mut server = Server::answering("HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n3\r\nhel\r\n2\r\nlo\r\n0\r\n\r\n");
    assert_eq!(server.fetch().unwrap(), b"hello");
}

#[test]
fn a_body_ended_by_the_close_is_read() {
    let mut server = Server::answering("HTTP/1.1 200 OK\r\n\r\nhello");
    assert_eq!(server.fetch().unwrap(), b"hello");
}

#[test]
fn a_body_shorter_than_its_length_is_an_error() {
    let mut server = Server::answering("HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\nhello");
    assert!(server.fetch().is_err());
}

#[test]
fn an_error_status_is_an_error() {
    let mut server = Server::answering("HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n");
    assert!(server.fetch().unwrap_err().to_string().contains("503"));
}

#[test]
fn an_oversized_body_is_refused() {
    let size = MAX_BODY_SIZE + 1;
    let mut response = format!("HTTP/1.1 200 OK\r\ncontent-length: {size}\r\n\r\n").into_bytes();
    response.resize(response.len() + size, b' ');
    assert!(Server::answering(response).fetch().unwrap_err().to_string().contains("too large"));
}

#[test]
fn an_untrusted_certificate_is_refused() {
    let mut server = Server::answering("HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello");
    assert!(server.serve(&HttpsClient::default()).is_err());
    assert!(server.request.is_empty());
}

#[test]
fn a_plain_http_url_is_refused() {
    let client = HttpsClient::default();
    let mut request = pin!(client.get("http://127.0.0.1/keys"));
    let result = request.as_mut().poll(&mut Context::from_waker(Waker::noop()));
    assert!(matches!(result, Poll::Ready(Err(_))));
}
