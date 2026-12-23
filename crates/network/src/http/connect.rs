use super::poll::timeout;
use futures_lite::future::yield_now;
use socket2::{Domain, Socket, Type};
use std::io::{ErrorKind, Result};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tcp_stream::TcpStream;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

pub async fn connect(addresses: &[IpAddr], port: u16) -> Result<TcpStream> {
    let mut first_error = None;
    for address in addresses {
        match timeout(CONNECT_TIMEOUT, open(SocketAddr::new(*address, port))).await {
            Ok(stream) => return Ok(stream),
            Err(error) => first_error = first_error.or(Some(error)),
        }
    }
    Err(first_error.unwrap_or_else(|| ErrorKind::AddrNotAvailable.into()))
}

async fn open(address: SocketAddr) -> Result<TcpStream> {
    let socket = Socket::new(Domain::for_address(address), Type::STREAM, None)?;
    socket.set_nonblocking(true)?;
    let _ = socket.connect(&address.into());
    let mut stream = TcpStream::Plain(socket.into());
    while !stream.try_connect()? {
        yield_now().await;
    }
    Ok(stream)
}
