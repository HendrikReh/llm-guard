//! Synthetic loopback only. Keep the received body intact for byte comparisons.
use std::{
    io::{BufRead, BufReader, Read},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

pub fn receive(listener: &TcpListener, expected_key: Option<&str>) -> (TcpStream, String) {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    let stream = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "no confirmed request arrived");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("loopback accept failed {e}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut size = None;
    let mut authenticated = false;
    for line in reader.by_ref().lines() {
        let line = line.unwrap();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                size = Some(value.trim().parse::<usize>().unwrap());
            }
            if name.eq_ignore_ascii_case("authorization") {
                assert!(!authenticated && expected_key.is_some());
                assert!(value.trim().strip_prefix("Bearer ") == expected_key);
                authenticated = true;
            }
        } else {
            assert_eq!(line, "POST /v1/chat/completions HTTP/1.1");
        }
    }
    assert_eq!(authenticated, expected_key.is_some());
    let mut body = vec![0; size.filter(|n| *n <= 65536).unwrap()];
    reader.read_exact(&mut body).unwrap();
    (stream, String::from_utf8(body).unwrap())
}
