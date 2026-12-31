use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use pizza_delivery_core::{Request, Response};
use thiserror::Error;

use crate::config::Config;

const START_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(25);

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("daemon unreachable at {0}")]
    Unreachable(String),
    #[error("protocol error: {0}")]
    Protocol(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Start {
    IfNeeded,
    Never,
}

fn connect(config: &Config) -> std::io::Result<UnixStream> {
    UnixStream::connect(&config.socket_path)
}

fn spawn_daemon() -> std::io::Result<()> {
    Command::new(std::env::current_exe()?)
        .arg("daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(|_| ())
}

fn stream(config: &Config, start: Start) -> Result<UnixStream, ClientError> {
    let unreachable = || ClientError::Unreachable(config.socket_path.display().to_string());
    if let Ok(s) = connect(config) {
        return Ok(s);
    }
    if start == Start::Never {
        return Err(unreachable());
    }
    spawn_daemon().map_err(|_| unreachable())?;
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(s) = connect(config) {
            return Ok(s);
        }
        std::thread::sleep(POLL);
    }
    Err(unreachable())
}

pub fn send(config: &Config, request: &Request, start: Start) -> Result<Response, ClientError> {
    exchange(stream(config, start)?, request)
}

pub fn send_to_running(
    config: &Config,
    request: &Request,
    timeout: Duration,
) -> Result<Response, ClientError> {
    use std::io::ErrorKind;

    let socket = connect(config).map_err(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => {
            ClientError::Unreachable(config.socket_path.display().to_string())
        }
        _ => ClientError::Protocol(error.to_string()),
    })?;
    socket
        .set_read_timeout(Some(timeout))
        .and_then(|()| socket.set_write_timeout(Some(timeout)))
        .map_err(|e| ClientError::Protocol(e.to_string()))?;
    exchange(socket, request)
}

fn exchange(mut s: UnixStream, request: &Request) -> Result<Response, ClientError> {
    let protocol = |e: &dyn std::fmt::Display| ClientError::Protocol(e.to_string());
    let body = serde_json::to_string(request).map_err(|e| protocol(&e))?;
    writeln!(s, "{body}").map_err(|e| protocol(&e))?;
    let mut line = String::new();
    BufReader::new(&s)
        .read_line(&mut line)
        .map_err(|e| protocol(&e))?;
    serde_json::from_str(&line).map_err(|e| protocol(&e))
}
