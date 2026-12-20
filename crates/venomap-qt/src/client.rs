//! The window's connection to the daemon: a thread of its own that sends
//! requests and hands every response and event to the window.

use crate::state::{Message, View};
use crate::theme;
use serde_json::Value;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::mpsc;
use tokio::time::sleep;
use venomap_core::binpath::resolve_bin_from_env;
use venomap_core::codec::{decode_frame, encode_frame};
use venomap_core::constants::IPC_MAX_MESSAGE_BYTES;
use venomap_core::error::ErrorCode;
use venomap_core::ipc::{EventMethod, EventMsg, Method, ReqTag, RequestMsg, ResponseMsg};
use venomap_core::paths::Paths;

pub const DAEMON_BIN: &str = "venomap-daemon";
pub const PKEXEC_BIN: &str = "pkexec";
pub const FIX_PERMISSIONS_HELPER: &str = "/usr/libexec/venomap-fix-permissions";
pub const CONNECT_RETRY: Duration = Duration::from_millis(100);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const READ_CHUNK: usize = 4096;

#[derive(Debug, Clone)]
pub struct Outgoing {
    pub method: Method,
    pub params: Value,
    /// What the window showed when it asked. The answer comes back with it.
    pub view: View,
}

/// Something that passes a message on to the window.
pub type Deliver = Arc<dyn Fn(Message) + Send + Sync>;

/// Starts the connection on its own thread and returns the way to send it
/// requests. It starts the daemon if none is running, and reconnects if the
/// daemon goes away.
pub fn start(deliver: Deliver) -> mpsc::UnboundedSender<Outgoing> {
    let (tx, rx) = mpsc::unbounded_channel();
    std::thread::Builder::new()
        .name(String::from("daemon-client"))
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a tokio runtime for the daemon connection");
            runtime.block_on(run_client(rx, deliver));
        })
        .expect("a thread for the daemon connection");
    tx
}

async fn run_client(mut rx: mpsc::UnboundedReceiver<Outgoing>, output: Deliver) {
    let socket = Paths::from_env().socket;
    loop {
        match connect_with_retry(&socket, &output).await {
            Some(stream) => {
                output(Message::DaemonConnected);
                if pump_connection(stream, &mut rx, &output).await {
                    break;
                }
            }
            None => {
                std::future::pending::<()>().await;
            }
        }
    }
}

async fn connect_with_retry(socket: &Path, output: &Deliver) -> Option<UnixStream> {
    if let Ok(stream) = UnixStream::connect(socket).await {
        return Some(stream);
    }
    if let Err(message) = spawn_daemon() {
        output(Message::DaemonFailed(message));
        return None;
    }
    output(Message::DaemonStarting);
    let started = Instant::now();
    loop {
        if let Ok(stream) = UnixStream::connect(socket).await {
            return Some(stream);
        }
        if started.elapsed() >= CONNECT_TIMEOUT {
            output(Message::DaemonFailed(connect_timeout_message(socket)));
            return None;
        }
        sleep(CONNECT_RETRY).await;
    }
}

fn spawn_daemon() -> Result<(), String> {
    let bin = daemon_bin();
    std::process::Command::new(&bin)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| spawn_failure_message(&bin, &err))
}

pub fn daemon_bin() -> PathBuf {
    resolve_bin_from_env(DAEMON_BIN)
}

pub fn spawn_failure_message(bin: &Path, err: &std::io::Error) -> String {
    let reason = match err.kind() {
        ErrorKind::NotFound => format!("Couldn’t find the tray program ({}).", bin.display()),
        ErrorKind::PermissionDenied => {
            format!("No permission to start the tray ({}).", bin.display())
        }
        _ => format!("Couldn’t start the tray ({}): {err}.", bin.display()),
    };
    theme::could_not_start_message(&reason)
}

pub fn connect_timeout_message(socket: &Path) -> String {
    theme::could_not_start_message(&format!(
        "Couldn’t connect to the tray ({}).",
        socket.display()
    ))
}

async fn pump_connection(
    stream: UnixStream,
    rx: &mut mpsc::UnboundedReceiver<Outgoing>,
    output: &Deliver,
) -> bool {
    let (mut reader, mut writer) = stream.into_split();
    let mut buf = Vec::new();
    let mut next_id: u64 = 1;
    let mut pending: HashMap<String, (Method, View)> = HashMap::new();
    loop {
        tokio::select! {
            outgoing = rx.recv() => {
                match outgoing {
                    Some(req) => {
                        let id = format!("u{next_id}");
                        next_id += 1;
                        pending.insert(id.clone(), (req.method, req.view));
                        let msg = RequestMsg {
                            r#type: ReqTag,
                            id,
                            method: req.method,
                            params: req.params,
                        };
                        if write_json(&mut writer, &msg).await.is_err() {
                            return false;
                        }
                    }
                    None => return true,
                }
            }
            frame = read_json(&mut reader, &mut buf) => {
                match frame {
                    Ok(value) => {
                        if dispatch_incoming(value, &mut pending, output).await {
                            return true;
                        }
                    }
                    Err(_) => return false,
                }
            }
        }
    }
}

async fn dispatch_incoming(
    value: Value,
    pending: &mut HashMap<String, (Method, View)>,
    output: &Deliver,
) -> bool {
    if let Ok(res) = serde_json::from_value::<ResponseMsg>(value.clone()) {
        let (method, view) = pending.remove(&res.id).unzip();
        output(Message::IpcResponse {
            method,
            view,
            ok: res.ok,
            result: res.result,
            error: res.error,
        });
        return false;
    }
    if let Ok(event) = serde_json::from_value::<EventMsg>(value) {
        if event.method == EventMethod::DaemonStopping {
            output(Message::DaemonStopping);
            return true;
        }
        output(Message::IpcEvent {
            method: event.method,
            params: event.params,
        });
    }
    false
}

async fn write_json<T: serde::Serialize>(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    value: &T,
) -> Result<(), ErrorCode> {
    let payload = serde_json::to_vec(value).map_err(|_| ErrorCode::InvalidProfile)?;
    let frame = encode_frame(&payload)?;
    writer.write_all(&frame).await.map_err(|_| ErrorCode::Io)
}

async fn read_json(
    reader: &mut tokio::net::unix::OwnedReadHalf,
    buf: &mut Vec<u8>,
) -> Result<Value, ErrorCode> {
    loop {
        if let Some(value) = try_decode(buf)? {
            return Ok(value);
        }
        let mut chunk = [0u8; READ_CHUNK];
        let n = reader.read(&mut chunk).await.map_err(|_| ErrorCode::Io)?;
        if n == 0 {
            return Err(ErrorCode::Io);
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn try_decode(buf: &mut Vec<u8>) -> Result<Option<Value>, ErrorCode> {
    if buf.len() < 4 {
        return Ok(None);
    }
    let len = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    if len == 0 || len > IPC_MAX_MESSAGE_BYTES {
        return Err(ErrorCode::InvalidProfile);
    }
    if buf.len() < 4 + len as usize {
        return Ok(None);
    }
    let (payload, consumed) = decode_frame(buf)?;
    buf.drain(..consumed);
    serde_json::from_slice(&payload)
        .map(Some)
        .map_err(|_| ErrorCode::InvalidProfile)
}

#[cfg(test)]
mod tests {
    use super::{connect_timeout_message, spawn_failure_message, try_decode};
    use std::io::ErrorKind;
    use std::path::Path;
    use venomap_core::constants::IPC_MAX_MESSAGE_BYTES;
    use venomap_core::error::ErrorCode;

    #[test]
    fn try_decode_rejects_oversize_length_before_buffering() {
        let mut buf = (IPC_MAX_MESSAGE_BYTES + 1).to_le_bytes().to_vec();
        assert_eq!(try_decode(&mut buf).unwrap_err(), ErrorCode::InvalidProfile);
    }

    #[test]
    fn try_decode_rejects_zero_length_before_buffering() {
        let mut buf = 0u32.to_le_bytes().to_vec();
        assert_eq!(try_decode(&mut buf).unwrap_err(), ErrorCode::InvalidProfile);
    }

    #[test]
    fn spawn_not_found_names_the_bin() {
        let err = std::io::Error::new(ErrorKind::NotFound, "not found");
        let message = spawn_failure_message(Path::new("/repo/target/debug/venomap-daemon"), &err);
        assert!(message.starts_with("Venomap couldn’t start."));
        assert!(message.contains("/repo/target/debug/venomap-daemon"));
        assert!(message.contains("Couldn’t find the tray program"));
    }

    #[test]
    fn connect_timeout_names_the_socket() {
        let message = connect_timeout_message(Path::new("/run/user/1000/venomap/daemon.sock"));
        assert!(message.starts_with("Venomap couldn’t start."));
        assert!(message.contains("/run/user/1000/venomap/daemon.sock"));
        assert!(!message.contains("Try opening it again"));
    }
}

/// Asks for the system password and repairs device permissions. Blocks
/// until the password dialog is answered, so it runs on its own thread.
pub fn run_fix_permissions() -> FixPermissionsOutcome {
    match std::process::Command::new(PKEXEC_BIN)
        .arg(FIX_PERMISSIONS_HELPER)
        .status()
    {
        Ok(status) if status.success() => FixPermissionsOutcome::Success,
        Ok(_) => FixPermissionsOutcome::Cancelled,
        Err(_) => FixPermissionsOutcome::Failed,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixPermissionsOutcome {
    Success,
    Cancelled,
    Failed,
}
