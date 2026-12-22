use std::{
    io::{self, BufRead, BufReader, Write},
    sync::{Arc, mpsc},
};

use zelazo_protocol::{Endpoint, Listener};

/// Where the control protocol of a window is served. The application runs on the window's thread, so the lines are
/// read on another one and answered between window events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// Standard input and output; stdout then carries nothing but answers.
    Stdio,
    /// A Unix socket or a loopback TCP port. Every connection is served at once (a script driving input and an agent
    /// reading the tree); the window answers their lines one after another.
    Socket(Endpoint),
}

/// Sends one request line to the window thread and returns its answer; `None` once the window is gone.
pub(crate) type Ask = Arc<dyn Fn(String) -> Option<mpsc::Receiver<Option<String>>> + Send + Sync>;

fn pump(reader: impl BufRead, mut writer: impl Write, ask: &Ask) -> io::Result<bool> {
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Some(Ok(answer)) = ask(line).map(|receiver| receiver.recv()) else {
            return Ok(false);
        };
        if let Some(answer) = answer {
            writeln!(writer, "{answer}")?;
            writer.flush()?;
        }
    }
    Ok(true)
}

/// Starts the thread that serves the control channel. It ends with the window or with the channel; a socket that
/// cannot be opened is reported here, before the window appears.
pub(crate) fn serve(control: Control, ask: Ask) -> io::Result<()> {
    match control {
        Control::Stdio => {
            std::thread::Builder::new()
                .name("zelazo-control".to_owned())
                .spawn(move || {
                    // An error here means the controller closed its end, which is how a session ends.
                    drop(pump(io::stdin().lock(), io::stdout().lock(), &ask));
                })?;
            Ok(())
        }
        Control::Socket(path) => serve_socket(&path, ask),
    }
}

/// A port asked as 0 is told on stderr (`control: 127.0.0.1:50123`), so whoever started the window can connect.
fn serve_socket(endpoint: &Endpoint, ask: Ask) -> io::Result<()> {
    let listener = Listener::bind(endpoint)?;
    listener.announce_chosen_port(endpoint)?;
    std::thread::Builder::new()
        .name("zelazo-control".to_owned())
        .spawn(move || {
            loop {
                let Ok(accepted) = listener.accept() else {
                    continue;
                };
                let Ok((reader, writer)) = accepted.try_clone().map(|reader| (BufReader::new(reader), accepted)) else {
                    continue;
                };
                let ask = Arc::clone(&ask);
                let spawned = std::thread::Builder::new()
                    .name("zelazo-control".to_owned())
                    // A broken connection ends that connection only.
                    .spawn(move || drop(pump(reader, writer, &ask)));
                if spawned.is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_second_connection_is_answered_while_the_first_stays_open(endpoint: &Endpoint) -> std::io::Result<()> {
        let ask: Ask = Arc::new(|line| {
            let (sender, receiver) = mpsc::channel();
            sender.send(Some(format!("echo {line}"))).ok()?;
            Some(receiver)
        });
        serve(Control::Socket(endpoint.clone()), ask)?;
        let first = endpoint.connect().unwrap();
        let mut second = endpoint.connect().unwrap();
        second.write_all(b"ping\n").unwrap();
        let mut answer = String::new();
        BufReader::new(&mut second).read_line(&mut answer).unwrap();
        assert_eq!(answer, "echo ping\n");
        drop(first);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_second_unix_connection_is_answered_while_the_first_stays_open() {
        let path = std::env::temp_dir().join(format!("zelazo-control-{}.sock", std::process::id()));
        a_second_connection_is_answered_while_the_first_stays_open(&Endpoint::Unix(path)).unwrap();
    }

    #[test]
    fn a_second_tcp_connection_is_answered_while_the_first_stays_open() {
        // Another process can take the port between probing it and serving on it: try a fresh one.
        const TRIES: usize = 5;
        for attempt in 1..=TRIES {
            let port = std::net::TcpListener::bind("127.0.0.1:0")
                .and_then(|probe| probe.local_addr())
                .unwrap()
                .port();
            let endpoint = Endpoint::Tcp(([127, 0, 0, 1], port).into());
            match a_second_connection_is_answered_while_the_first_stays_open(&endpoint) {
                Err(error) if error.kind() == std::io::ErrorKind::AddrInUse && attempt < TRIES => {}
                result => return result.unwrap(),
            }
        }
    }
}
