//! Where a control connection is served and reached: a Unix socket at a path, or a TCP port on the loopback
//! interface. TCP is what every system has: Windows has no Unix sockets in Rust's standard library, nor in Python's.

use std::{
    ffi::OsStr,
    fmt,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
};

/// A control endpoint as `--control` and `ZELAZO_CONTROL` name it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    /// A Unix socket at this path (Linux, macOS).
    Unix(PathBuf),
    /// A TCP port of this machine, `127.0.0.1:7878`; port 0 takes a free one, which `Listener::endpoint` tells.
    Tcp(SocketAddr),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EndpointError {
    /// Anyone who reaches the port drives the application and has it write files (`screenshot` to a path).
    #[error("the control protocol listens only on this machine (127.0.0.1 or [::1]), not on {0}")]
    NotLoopback(SocketAddr),
    #[error("the control endpoint is empty")]
    Empty,
}

impl Endpoint {
    /// A TCP address (`127.0.0.1:7878`, `[::1]:7878`, `localhost:7878`, or `tcp:7878` for the IPv4 loopback) or else
    /// a path of a Unix socket.
    pub fn parse(value: &OsStr) -> Result<Self, EndpointError> {
        if value.is_empty() {
            return Err(EndpointError::Empty);
        }
        let Some(text) = value.to_str() else {
            return Ok(Self::Unix(PathBuf::from(value)));
        };
        // `localhost` would make a client try `::1` first, and on Windows a refused connection there takes two
        // seconds of retries before IPv4 is tried; the loopback address is what every client reaches at once.
        let port = text
            .strip_prefix("tcp:")
            .or_else(|| text.strip_prefix("localhost:"))
            .and_then(|port| port.parse::<u16>().ok());
        let tcp = port
            .map(|port| SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
            .or_else(|| text.parse::<SocketAddr>().ok());
        match tcp {
            Some(address) if address.ip().is_loopback() => Ok(Self::Tcp(address)),
            Some(address) => Err(EndpointError::NotLoopback(address)),
            None => Ok(Self::Unix(PathBuf::from(value))),
        }
    }

    /// Connects to the endpoint, as a controller does.
    pub fn connect(&self) -> io::Result<Stream> {
        match self {
            Self::Tcp(address) => {
                let stream = TcpStream::connect(address)?;
                stream.set_nodelay(true)?;
                Ok(Stream::Tcp(stream))
            }
            #[cfg(unix)]
            Self::Unix(path) => Ok(Stream::Unix(std::os::unix::net::UnixStream::connect(path)?)),
            #[cfg(not(unix))]
            Self::Unix(path) => Err(no_unix_sockets(path)),
        }
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unix(path) => write!(f, "{}", path.display()),
            Self::Tcp(address) => write!(f, "{address}"),
        }
    }
}

#[cfg(not(unix))]
fn no_unix_sockets(path: &std::path::Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "{} would be a Unix socket, which this system does not have; give a port of this machine instead, such \
             as 127.0.0.1:7878",
            path.display()
        ),
    )
}

/// A listening endpoint. A Unix socket's file is removed when it is dropped.
pub struct Listener {
    inner: ListenerInner,
}

enum ListenerInner {
    Tcp(TcpListener),
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixListener, PathBuf),
}

impl Listener {
    /// Listens at the endpoint. A Unix socket file left by a crashed run is replaced.
    pub fn bind(endpoint: &Endpoint) -> io::Result<Self> {
        let inner = match endpoint {
            Endpoint::Tcp(address) => ListenerInner::Tcp(TcpListener::bind(address)?),
            #[cfg(unix)]
            Endpoint::Unix(path) => {
                if path.exists() {
                    std::fs::remove_file(path)?;
                }
                ListenerInner::Unix(std::os::unix::net::UnixListener::bind(path)?, path.clone())
            }
            #[cfg(not(unix))]
            Endpoint::Unix(path) => return Err(no_unix_sockets(path)),
        };
        Ok(Self { inner })
    }

    /// Where controllers reach it, with the port a request for port 0 was given.
    pub fn endpoint(&self) -> io::Result<Endpoint> {
        match &self.inner {
            ListenerInner::Tcp(listener) => Ok(Endpoint::Tcp(listener.local_addr()?)),
            #[cfg(unix)]
            ListenerInner::Unix(_, path) => Ok(Endpoint::Unix(path.clone())),
        }
    }

    /// Where a port asked as 0 ended up, told on stderr as `control: 127.0.0.1:50123` for whoever started the
    /// process; nothing for any other endpoint.
    #[expect(clippy::print_stderr, reason = "the line a launching script reads to learn the port")]
    pub fn announce_chosen_port(&self, asked: &Endpoint) -> io::Result<()> {
        if matches!(asked, Endpoint::Tcp(address) if address.port() == 0) {
            eprintln!("control: {}", self.endpoint()?);
        }
        Ok(())
    }

    /// The next connection.
    pub fn accept(&self) -> io::Result<Stream> {
        match &self.inner {
            ListenerInner::Tcp(listener) => {
                let (stream, _) = listener.accept()?;
                // One short line asked, one answered: without this Nagle's algorithm holds the answer until the
                // client's delayed acknowledgement, up to 200 ms on Windows.
                stream.set_nodelay(true)?;
                Ok(Stream::Tcp(stream))
            }
            #[cfg(unix)]
            ListenerInner::Unix(listener, _) => Ok(Stream::Unix(listener.accept()?.0)),
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let ListenerInner::Unix(_, path) = &self.inner {
            drop(std::fs::remove_file(path));
        }
    }
}

/// One control connection, either kind.
#[derive(Debug)]
pub enum Stream {
    Tcp(TcpStream),
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
}

impl Stream {
    /// How long a read waits for the other end before it fails; `None` waits for ever.
    pub fn set_read_timeout(&self, timeout: Option<std::time::Duration>) -> io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.set_read_timeout(timeout),
            #[cfg(unix)]
            Self::Unix(stream) => stream.set_read_timeout(timeout),
        }
    }

    /// A second handle on the same connection, so one thread can read lines while answers are written.
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(match self {
            Self::Tcp(stream) => Self::Tcp(stream.try_clone()?),
            #[cfg(unix)]
            Self::Unix(stream) => Self::Unix(stream.try_clone()?),
        })
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.read(buf),
            #[cfg(unix)]
            Self::Unix(stream) => stream.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.write(buf),
            #[cfg(unix)]
            Self::Unix(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.flush(),
            #[cfg(unix)]
            Self::Unix(stream) => stream.flush(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(value: &str) -> Result<Endpoint, EndpointError> {
        Endpoint::parse(OsStr::new(value))
    }

    #[test]
    fn loopback_addresses_are_tcp_and_anything_else_a_socket_path() {
        let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, 7878));
        assert_eq!(parsed("127.0.0.1:7878"), Ok(Endpoint::Tcp(v4)));
        assert_eq!(parsed("tcp:7878"), Ok(Endpoint::Tcp(v4)));
        assert_eq!(
            parsed("localhost:7878"),
            Ok(Endpoint::Tcp(v4)),
            "IPv4, never a slow try of ::1 first"
        );
        assert_eq!(parsed("[::1]:0"), Ok(Endpoint::Tcp("[::1]:0".parse().unwrap())));
        assert_eq!(parsed("/tmp/app.sock"), Ok(Endpoint::Unix("/tmp/app.sock".into())));
        assert_eq!(
            parsed(r"C:\Users\me\app.sock"),
            Ok(Endpoint::Unix(r"C:\Users\me\app.sock".into()))
        );
        assert_eq!(parsed("app.sock"), Ok(Endpoint::Unix("app.sock".into())));
        assert_eq!(parsed(""), Err(EndpointError::Empty));
    }

    #[test]
    fn an_address_other_machines_reach_is_refused() {
        for open in ["0.0.0.0:7878", "192.168.1.5:7878", "[::]:7878"] {
            assert!(matches!(parsed(open), Err(EndpointError::NotLoopback(_))), "{open}");
        }
    }

    #[test]
    fn a_tcp_listener_on_port_zero_tells_its_port_and_carries_lines_both_ways() {
        let listener = Listener::bind(&parsed("127.0.0.1:0").unwrap()).unwrap();
        let endpoint = listener.endpoint().unwrap();
        assert!(matches!(endpoint, Endpoint::Tcp(address) if address.port() != 0));
        let mut client = endpoint.connect().unwrap();
        let mut served = listener.accept().unwrap();
        client.write_all(b"ping\n").unwrap();
        let mut line = [0; 5];
        served.read_exact(&mut line).unwrap();
        assert_eq!(&line, b"ping\n");
        served.try_clone().unwrap().write_all(b"pong\n").unwrap();
        client.read_exact(&mut line).unwrap();
        assert_eq!(&line, b"pong\n");
    }

    #[cfg(not(unix))]
    #[test]
    fn a_socket_path_without_unix_sockets_says_to_use_a_port() {
        let Err(error) = Listener::bind(&Endpoint::Unix("app.sock".into())) else {
            panic!("no Unix sockets here");
        };
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        assert!(error.to_string().contains("127.0.0.1:7878"), "{error}");
    }
}
