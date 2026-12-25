//! The server behind a Unix socket and a loopback port.

use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use zelazo_protocol::{Endpoint, serve_socket};

use crate::common::server;

#[cfg(unix)]
fn socket_path() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("zelazo-{}-{nanos}.sock", std::process::id()))
}

/// Serves one connection at `endpoint` on a thread, asks two requests over it and returns what the application saved.
fn talk_over(endpoint: &Endpoint) -> u32 {
    let served = endpoint.clone();
    let handle = std::thread::spawn(move || {
        let mut s = server();
        serve_socket(&mut s, &served, Some(1)).expect("served");
        s.harness().app().saved
    });
    let stream = (0..200)
        .find_map(|_| {
            endpoint.connect().ok().or_else(|| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            })
        })
        .expect("the endpoint appears");
    let mut reader = BufReader::new(stream.try_clone().expect("clone"));
    let mut writer = stream;
    let mut ask = |request: Value| {
        writeln!(writer, "{request}").expect("write");
        let mut line = String::new();
        reader.read_line(&mut line).expect("read");
        serde_json::from_str::<Value>(&line).expect("JSON")
    };
    assert_eq!(
        ask(json!({"jsonrpc": "2.0", "id": 1, "method": "hello"})).pointer("/result/protocol_format"),
        Some(&json!(1))
    );
    assert_eq!(
        ask(
            json!({"jsonrpc": "2.0", "id": 2, "method": "input", "params": {"action": "click", "target": {"key": "save"}}})
        )
        .pointer("/result/messages"),
        Some(&json!(["Save"]))
    );
    drop(writer);
    drop(reader);
    handle.join().expect("server thread")
}

#[cfg(unix)]
#[test]
fn a_controller_can_talk_to_the_server_over_a_unix_socket() {
    let path = socket_path();
    assert_eq!(talk_over(&Endpoint::Unix(path.clone())), 1);
    assert!(!path.exists(), "the socket file is removed when serving ends");
}

#[test]
fn a_controller_can_talk_to_the_server_over_a_loopback_port() {
    // A free port, given back before the server takes it: the test runs where port 0 could not be told to the client.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|probe| probe.local_addr())
        .expect("a free port")
        .port();
    let endpoint = Endpoint::parse(format!("127.0.0.1:{port}").as_ref()).expect("a loopback address");
    assert_eq!(talk_over(&endpoint), 1);
}

#[cfg(unix)]
#[test]
fn a_connection_that_sends_no_text_ends_alone() {
    let endpoint = Endpoint::Unix(socket_path());
    let served = endpoint.clone();
    let handle = std::thread::spawn(move || serve_socket(&mut server(), &served, Some(2)));
    let connect = || {
        (0..200)
            .find_map(|_| {
                endpoint.connect().ok().or_else(|| {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    None
                })
            })
            .expect("the endpoint answers")
    };
    let mut broken = connect();
    broken.write_all(b"\xff\xfe\n").expect("write");
    drop(broken);
    let mut writer = connect();
    let mut reader = BufReader::new(writer.try_clone().expect("clone"));
    writeln!(writer, r#"{{"jsonrpc":"2.0","id":1,"method":"hello"}}"#).expect("write");
    let mut line = String::new();
    reader.read_line(&mut line).expect("read");
    assert!(line.contains("protocol_format"), "{line}");
    drop((reader, writer));
    handle.join().expect("the server").expect("served");
}
