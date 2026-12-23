use super::*;

const HANDSHAKE: &[u8] = b"\xfe\xfd\x09\x01\x02\x03\x04";
const STAT: &[u8] = b"\xfe\xfd\0\x01\x02\x03\x04";

fn response(full: bool) -> Vec<u8> {
    let server = ServerConfig {
        name: "§aTest\0".into(),
        ..ServerConfig::default()
    };
    stats(full, &server, &NetworkConfig::default(), "map", ["§bAlex\0", "Steve"].into_iter())
}

#[test]
fn stat_layouts() {
    assert_eq!(response(false), b"Test\0SMP\0map\0\x32\0\x32\x30\0\xbc\x4a0.0.0.0\0");
    let expected = format!(
        "hostname\0Test\0gametype\0SMP\0game_id\0MINECRAFTPE\0version\0{}\0plugins\0Chorus {}\0map\0map\0numplayers\0",
        BedrockProtocol::GAME_VERSION,
        env!("CARGO_PKG_VERSION")
    );
    let mut full = b"splitnum\0\x80\0".to_vec();
    full.extend(expected.as_bytes());
    full.extend(b"2\0maxplayers\0\x32\x30\0whitelist\0off\0hostip\0\x30.0.0.0\0hostport\0\x31\x39\x31\x33\x32\0\0\x01player_\0\0Alex\0Steve\0\0");
    assert_eq!(response(true), full);
    let bounded = stats(true, &ServerConfig::default(), &NetworkConfig::default(), "map", std::iter::repeat_n("Steve", 1000));
    assert!(bounded.len() + 5 <= MAX_REPLY);
    assert!(bounded.ends_with(b"Steve\0\0"));
}

#[test]
fn challenges_require_the_same_endpoint_and_expire() {
    let now = Instant::now();
    let mut keys = Challenges::new(now);
    let addr = SocketAddr::from(([127, 0, 0, 1], 1234));
    let token = Challenges::token(&keys.current, addr);
    let request = [STAT, &token.to_be_bytes()].concat();
    assert!(keys.reply(addr, &[STAT, &(token ^ 1).to_be_bytes()].concat(), response).is_none());
    for other in [SocketAddr::from(([127, 0, 0, 2], 1234)), SocketAddr::from(([127, 0, 0, 1], 1235))] {
        assert!(keys.reply(other, &request, response).is_none());
    }
    keys.rotate(now + ROTATION);
    assert!(keys.reply(addr, &request, response).is_some());
    keys.rotate(now + ROTATION * 2);
    assert!(keys.reply(addr, &request, response).is_none());
}

#[test]
fn malformed_packets_are_ignored() {
    let keys = Challenges::new(Instant::now());
    let addr = SocketAddr::from(([127, 0, 0, 1], 1234));
    let token = Challenges::token(&keys.current, addr).to_be_bytes();
    let request = [STAT, &token, &[0; 5]].concat();
    for len in 0..=request.len() {
        if !matches!(len, 11 | 15) {
            assert!(keys.reply(addr, &request[..len], response).is_none());
        }
    }
    for packet in [b"\0\xfd\x09abcd".as_slice(), b"\xfe\xfd\x08abcd", &[HANDSHAKE, &[0]].concat()] {
        assert!(keys.reply(addr, packet, response).is_none());
    }
    for padding in [[0; 4], [0xff, 0xff, 0xff, 1]] {
        assert_eq!(keys.reply(addr, &[STAT, &token, &padding].concat(), response), Some([&STAT[2..], &response(true)].concat()));
    }
}

#[test]
fn loopback_handshake_and_stats() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.set_nonblocking(true).unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    client.connect(socket.local_addr().unwrap()).unwrap();
    client.set_read_timeout(Some(Duration::from_millis(10))).unwrap();
    let mut listener = Listener {
        socket,
        challenges: Challenges::new(Instant::now()),
    };
    let mut exchange = |packet: &[u8]| {
        client.send(packet).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut buf = [0; MAX_REPLY];
        loop {
            listener.receive(response);
            match client.recv(&mut buf) {
                Ok(len) => break buf[..len].to_vec(),
                Err(err) if matches!(err.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) && Instant::now() < deadline => continue,
                Err(err) => panic!("query {packet:?} failed: {err}"),
            }
        }
    };
    let reply = exchange(HANDSHAKE);
    assert_eq!(&reply[..5], &HANDSHAKE[2..]);
    assert_eq!(reply.last(), Some(&0));
    let token: i32 = std::str::from_utf8(&reply[5..reply.len() - 1]).unwrap().parse().unwrap();
    let mut request = [STAT, &token.to_be_bytes()].concat();
    for full in [false, true] {
        assert_eq!(exchange(&request), [&STAT[2..], &response(full)].concat());
        request.extend([0; 4]);
    }
}
