use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

/// Where the control protocol of a window is served. The application runs on the window's thread, so the lines are
/// read on another one and answered between window events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// Standard input and output; stdout then carries nothing but answers.
    Stdio,
    /// A Unix socket at this path. Every connection is served at once (a script driving input and an agent
    /// reading the tree); the window answers their lines one after another.
    Socket(PathBuf),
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

#[cfg(unix)]
fn serve_socket(path: &std::path::Path, ask: Ask) -> io::Result<()> {
    use std::io::BufReader;
    use std::os::unix::net::UnixListener;

    if path.exists() {
        std::fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    let path = path.to_owned();
    std::thread::Builder::new()
        .name("zelazo-control".to_owned())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok((reader, writer)) = stream.and_then(|stream| Ok((BufReader::new(stream.try_clone()?), stream)))
                else {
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
            drop(std::fs::remove_file(&path));
        })?;
    Ok(())
}

#[cfg(not(unix))]
fn serve_socket(_path: &std::path::Path, _ask: Ask) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "a control socket needs Unix; use stdio here",
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;

    use super::*;

    #[test]
    fn a_second_connection_is_answered_while_the_first_stays_open() {
        let path = std::env::temp_dir().join(format!("zelazo-control-{}.sock", std::process::id()));
        let ask: Ask = Arc::new(|line| {
            let (sender, receiver) = mpsc::channel();
            sender.send(Some(format!("echo {line}"))).ok()?;
            Some(receiver)
        });
        serve(Control::Socket(path.clone()), ask).unwrap();
        let first = UnixStream::connect(&path).unwrap();
        let mut second = UnixStream::connect(&path).unwrap();
        second.write_all(b"ping\n").unwrap();
        let mut answer = String::new();
        BufReader::new(&second).read_line(&mut answer).unwrap();
        assert_eq!(answer, "echo ping\n");
        drop(first);
    }
}
