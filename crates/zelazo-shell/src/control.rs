use std::{
    io::{self, BufRead, BufReader, Write},
    sync::{Arc, mpsc},
    time::Duration,
};

use zelazo_app::{RunningWork, WorkMonitor};
use zelazo_protocol::{Endpoint, Listener, RpcError, WINDOW_BUSY, answer_requests, failure, parse_line};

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

/// One update or view that runs longer than this has most likely stopped for good: whoever asks is told so instead of
/// waiting with it.
const BUSY: Duration = Duration::from_secs(10);
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// The answer of the window, or that it cannot answer; `None` once it is gone.
fn wait_for(
    answer: &mpsc::Receiver<Option<String>>,
    line: &str,
    monitor: &WorkMonitor,
    patience: Duration,
) -> Option<Option<String>> {
    loop {
        match answer.recv_timeout(LOOK_AGAIN.min(patience)) {
            Ok(answer) => return Some(answer),
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(running) = monitor.running().filter(|running| running.lasts() >= patience) {
            return Some(busy(line, &running));
        }
    }
}

fn busy(line: &str, running: &RunningWork) -> Option<String> {
    let ms = u64::try_from(running.lasts().as_millis()).unwrap_or(u64::MAX);
    let message = format!(
        "the window stands still: {} has not come back for {:.0} s; the request waits in line until it does",
        running.work,
        running.lasts().as_secs_f64()
    );
    let error = RpcError::new(WINDOW_BUSY, message)
        .with_data(serde_json::json!({"kind": "window_busy", "work": running.work.to_string(), "ms": ms}));
    let request = parse_line(line).ok()?;
    answer_requests(&request, |request| request.get("id").map(|id| failure(id, &error)))
        .map(|answer| answer.to_string())
}

fn pump(reader: impl BufRead, mut writer: impl Write, ask: &Ask, monitor: &WorkMonitor) -> io::Result<bool> {
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Some(answer) = ask(line.clone()).and_then(|answer| wait_for(&answer, &line, monitor, BUSY)) else {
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
pub(crate) fn serve(control: Control, ask: Ask, monitor: WorkMonitor) -> io::Result<()> {
    match control {
        Control::Stdio => {
            std::thread::Builder::new()
                .name("zelazo-control".to_owned())
                .spawn(move || {
                    // An error here means the controller closed its end, which is how a session ends.
                    drop(pump(io::stdin().lock(), io::stdout().lock(), &ask, &monitor));
                })?;
            Ok(())
        }
        Control::Socket(path) => serve_socket(&path, ask, monitor),
    }
}

/// A port asked as 0 is told on stderr (`control: 127.0.0.1:50123`), so whoever started the window can connect.
fn serve_socket(endpoint: &Endpoint, ask: Ask, monitor: WorkMonitor) -> io::Result<()> {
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
                let monitor = monitor.clone();
                let spawned = std::thread::Builder::new()
                    .name("zelazo-control".to_owned())
                    // A broken connection ends that connection only.
                    .spawn(move || drop(pump(reader, writer, &ask, &monitor)));
                if spawned.is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use zelazo_app::Work;

    use super::*;

    #[test]
    fn a_request_is_refused_while_the_application_does_not_come_back_and_answered_otherwise() {
        const SHORT: Duration = Duration::from_millis(20);
        let monitor = WorkMonitor::default();
        let (window, receiver) = mpsc::channel();
        let running = monitor.begin(Work::View);
        let line = r#"{"jsonrpc":"2.0","id":7,"method":"tree"}"#;
        let refused = wait_for(&receiver, line, &monitor, SHORT).flatten().expect("an answer");
        let refused: serde_json::Value = serde_json::from_str(&refused).expect("JSON");
        assert_eq!(
            (&refused["id"], &refused["error"]["code"]),
            (&7.into(), &WINDOW_BUSY.into())
        );
        assert_eq!(refused["error"]["data"]["work"], "`view`");
        drop(running);
        let answering = std::thread::spawn(move || {
            std::thread::sleep(SHORT * 4);
            window.send(Some("late".to_owned())).expect("somebody waits");
        });
        assert_eq!(
            wait_for(&receiver, line, &monitor, SHORT),
            Some(Some("late".to_owned()))
        );
        answering.join().expect("no panic");
        assert_eq!(wait_for(&receiver, line, &monitor, SHORT), None, "the window is gone");
    }

    fn a_second_connection_is_answered_while_the_first_stays_open(endpoint: &Endpoint) -> std::io::Result<()> {
        let ask: Ask = Arc::new(|line| {
            let (sender, receiver) = mpsc::channel();
            sender.send(Some(format!("echo {line}"))).ok()?;
            Some(receiver)
        });
        serve(Control::Socket(endpoint.clone()), ask, WorkMonitor::default())?;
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
