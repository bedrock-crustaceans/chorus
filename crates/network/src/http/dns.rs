use futures_lite::future::yield_now;
use sansio_dns::hickory_proto::rr::Name;
use sansio_dns::{Config, IpLookup, IpStrategy, Progress, QueryId, Resolver, Transport};
use std::collections::HashMap;
use std::io::{Error, ErrorKind, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_DATAGRAM_SIZE: usize = 4096;

type Sockets = HashMap<QueryId, (SocketAddr, UdpSocket)>;

pub async fn resolve(mut config: Config, host: &str) -> Result<Vec<IpAddr>> {
    config.timeout = ANSWER_TIMEOUT;
    config.ip_strategy = IpStrategy::Ipv4First;
    let mut name = Name::from_ascii(host).map_err(Error::other)?;
    name.set_fqdn(true);

    let mut resolver = Resolver::new(config);
    let mut lookup = IpLookup::start(&mut resolver, name, Instant::now()).map_err(Error::other)?;
    let mut sockets = Sockets::new();
    loop {
        send_queries(&mut resolver, &mut sockets);
        receive_answers(&mut resolver, &sockets);
        resolver.handle_timeout(Instant::now());
        while let Some(event) = resolver.poll_event() {
            lookup = match lookup.handle_event(&mut resolver, &event, Instant::now()) {
                Progress::Waiting(lookup) => lookup,
                Progress::Done(Ok(addresses)) if addresses.is_empty() => return Err(Error::new(ErrorKind::NotFound, format!("{host} has no address"))),
                Progress::Done(result) => return result.map_err(|error| Error::other(format!("could not resolve {host}: {error}"))),
            };
        }
        yield_now().await;
    }
}

fn send_queries(resolver: &mut Resolver, sockets: &mut Sockets) {
    while let Some(transmit) = resolver.poll_transmit() {
        match transmit.transport {
            Transport::Udp(query) => {
                let sent = open(transmit.destination).and_then(|socket| {
                    socket.send(&transmit.payload)?;
                    Ok(socket)
                });
                match sent {
                    Ok(socket) => {
                        sockets.insert(query, (transmit.destination, socket));
                    }
                    Err(error) => resolver.handle_udp_error(query, transmit.destination, error.kind(), Instant::now()),
                }
            }
            Transport::TcpConnect(connection) => resolver.handle_stream_error(connection, ErrorKind::Unsupported, Instant::now()),
            Transport::TcpWrite(_) | Transport::TcpClose(_) => {}
        }
    }
}

fn receive_answers(resolver: &mut Resolver, sockets: &Sockets) {
    let mut buffer = [0; MAX_DATAGRAM_SIZE];
    for (query, (server, socket)) in sockets {
        loop {
            match socket.recv(&mut buffer) {
                Ok(length) => resolver.handle_datagram(*query, *server, &buffer[..length], Instant::now()),
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => {
                    resolver.handle_udp_error(*query, *server, error.kind(), Instant::now());
                    break;
                }
            }
        }
    }
}

fn open(server: SocketAddr) -> Result<UdpSocket> {
    let local: IpAddr = if server.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
    let socket = UdpSocket::bind((local, 0))?;
    socket.set_nonblocking(true)?;
    socket.connect(server)?;
    Ok(socket)
}

#[cfg(windows)]
pub fn system_config() -> Result<Config> {
    use ipconfig::OperStatus;

    const DNS_PORT: u16 = 53;

    let mut adapters = ipconfig::get_adapters().map_err(Error::other)?;
    adapters.retain(|adapter| adapter.oper_status() == OperStatus::IfOperStatusUp);
    adapters.sort_by_key(|adapter| (adapter.gateways().is_empty(), adapter.ipv4_metric()));
    let mut servers = Vec::new();
    for server in adapters.iter().flat_map(|adapter| adapter.dns_servers()) {
        if !is_scoped(server) && !servers.contains(server) {
            servers.push(*server);
        }
    }
    let mut servers = servers.into_iter().map(|address| SocketAddr::new(address, DNS_PORT));
    let first = servers.next().ok_or_else(|| Error::new(ErrorKind::NotFound, "no DNS server is configured"))?;
    Ok(Config::new(first, servers))
}

#[cfg(windows)]
fn is_scoped(address: &IpAddr) -> bool {
    matches!(address, IpAddr::V6(address) if address.segments()[0] & 0xff80 == 0xfe80)
}

#[cfg(unix)]
pub fn system_config() -> Result<Config> {
    Ok(Config::from_resolv_conf(&std::fs::read("/etc/resolv.conf")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sansio_dns::hickory_proto::op::{Message, ResponseCode};
    use sansio_dns::hickory_proto::rr::rdata::{A, AAAA};
    use sansio_dns::hickory_proto::rr::{RData, Record, RecordType};
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    fn server() -> (UdpSocket, SocketAddr) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let address = socket.local_addr().unwrap();
        (socket, address)
    }

    fn resolve_with(config: Config, server: &UdpSocket, code: ResponseCode) -> Result<Vec<IpAddr>> {
        let mut lookup = pin!(resolve(config, "auth.test"));
        loop {
            if let Poll::Ready(result) = lookup.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                return result;
            }
            let mut buffer = [0; MAX_DATAGRAM_SIZE];
            while let Ok((length, client)) = server.recv_from(&mut buffer) {
                server.send_to(&answer(&buffer[..length], code), client).unwrap();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn answer(query: &[u8], code: ResponseCode) -> Vec<u8> {
        let query = Message::from_vec(query).unwrap();
        let question = query.queries[0].clone();
        let mut response = Message::response(query.metadata.id, query.metadata.op_code);
        response.metadata.recursion_available = true;
        response.metadata.response_code = code;
        if code == ResponseCode::NoError {
            let data = match question.query_type() {
                RecordType::A => RData::A(A::new(10, 0, 0, 1)),
                _ => RData::AAAA(AAAA(Ipv6Addr::LOCALHOST)),
            };
            response.add_answer(Record::from_rdata(question.name().clone(), 60, data));
        }
        response.add_query(question);
        response.to_vec().unwrap()
    }

    #[test]
    fn a_silent_server_is_skipped_and_ipv4_comes_first() {
        let (_silent, silent_address) = server();
        let (answering, address) = server();
        let addresses = resolve_with(Config::new(silent_address, [address]), &answering, ResponseCode::NoError).unwrap();
        assert_eq!(addresses, [IpAddr::from([10, 0, 0, 1]), Ipv6Addr::LOCALHOST.into()]);
    }

    #[test]
    fn an_unknown_host_is_an_error() {
        let (answering, address) = server();
        let result = resolve_with(Config::new(address, []), &answering, ResponseCode::NXDomain);
        assert_eq!(result.unwrap_err().kind(), ErrorKind::NotFound);
    }
}
