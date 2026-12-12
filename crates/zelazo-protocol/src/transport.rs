use std::io::{self, BufRead, Write};

use zelazo_app::App;

use crate::mcp::McpServer;
use crate::server::Server;

/// Newline delimited JSON: one request per line in, one response per line out, until the reader ends.
pub fn serve_lines<A: App>(server: &mut Server<A>, reader: impl BufRead, writer: impl Write) -> io::Result<()> {
    pump_lines(reader, writer, |line| server.handle_line(line))
}

/// The same framing for the Model Context Protocol, which also uses one JSON message per line on stdio.
pub fn serve_mcp<A: App>(server: &mut McpServer<A>, reader: impl BufRead, writer: impl Write) -> io::Result<()> {
    pump_lines(reader, writer, |line| server.handle_line(line))
}

fn pump_lines(
    reader: impl BufRead,
    mut writer: impl Write,
    mut handle: impl FnMut(&str) -> Option<String>,
) -> io::Result<()> {
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = handle(&line) {
            writeln!(writer, "{answer}")?;
            writer.flush()?;
        }
    }
    Ok(())
}

#[cfg(unix)]
pub use unix::serve_unix;

#[cfg(unix)]
mod unix {
    use std::io::{self, BufReader};
    use std::os::unix::net::UnixListener;
    use std::path::Path;

    use zelazo_app::App;

    use super::serve_lines;
    use crate::server::Server;

    /// Listens on a Unix socket and serves one connection at a time (the application is single threaded, so two
    /// controllers at once would only interleave). `connections` limits how many are served; `None` serves forever.
    /// A stale socket file from a crashed run is replaced; the file is removed when serving ends.
    pub fn serve_unix<A: App>(server: &mut Server<A>, path: &Path, connections: Option<usize>) -> io::Result<()> {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        let listener = UnixListener::bind(path)?;
        let result = accept_loop(server, &listener, connections);
        let _ = std::fs::remove_file(path);
        result
    }

    fn accept_loop<A: App>(
        server: &mut Server<A>,
        listener: &UnixListener,
        connections: Option<usize>,
    ) -> io::Result<()> {
        for (served, stream) in listener.incoming().enumerate() {
            let stream = stream?;
            serve_lines(server, BufReader::new(stream.try_clone()?), stream)?;
            if connections.is_some_and(|limit| served + 1 >= limit) {
                break;
            }
        }
        Ok(())
    }
}
