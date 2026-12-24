use std::io::{self, BufRead, BufReader, Write};

use zelazo_app::App;

use crate::{
    endpoint::{Endpoint, Listener},
    mcp::McpServer,
    server::Server,
};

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

/// Listens at `endpoint` and serves one connection at a time (the application is single threaded, so two controllers
/// at once would only interleave). `connections` limits how many are served; `None` serves forever. A port asked as 0
/// is told on stderr (`control: 127.0.0.1:50123`), so whoever started the process can connect.
#[expect(
    clippy::print_stderr,
    reason = "a server without a window has no other place to tell of it"
)]
pub fn serve_socket<A: App>(server: &mut Server<A>, endpoint: &Endpoint, connections: Option<usize>) -> io::Result<()> {
    let listener = Listener::bind(endpoint)?;
    listener.announce_chosen_port(endpoint)?;
    let mut served = 0;
    loop {
        if connections.is_some_and(|limit| served >= limit) {
            return Ok(());
        }
        let stream = listener.accept()?;
        // A client that went away or sent no text ends its own connection only.
        let ended = stream
            .try_clone()
            .and_then(|reader| serve_lines(server, BufReader::new(reader), stream));
        if let Err(error) = ended {
            eprintln!("control: a connection ended: {error}");
        }
        served += 1;
    }
}
