use crate::handler::{handle_request, DaemonState};
use crate::playback::{commit_if_engine_replaced, EngineEpoch};
use opensynapse_core::codec::{decode_frame, encode_frame};
use opensynapse_core::constants::IPC_MAX_MESSAGE_BYTES;
use opensynapse_core::error::ErrorCode;
use opensynapse_core::ipc::{
    parse_request, request_error_message, EventMethod, EventMsg, EventTag, Method, ResTag,
    ResponseMsg, WireError,
};
use opensynapse_core::lighting::LightingClient;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::broadcast;

const SOCKET_DIR_MODE: u32 = 0o700;
const READ_CHUNK: usize = 4096;
/// The file beside the socket that carries the single-instance lock.
const LOCK_FILE_NAME: &str = "daemon.lock";
const LOCK_FILE_MODE: u32 = 0o600;
const FLOCK_OK: i32 = 0;

/// Where the single-instance lock file sits: beside the socket, in the same
/// runtime directory.
pub fn lock_path(socket: &Path) -> PathBuf {
    socket.with_file_name(LOCK_FILE_NAME)
}

/// An exclusive lock on the daemon's lock file, held for the life of the
/// process. The lock belongs to the open file, so dropping this releases it,
/// and so does the process exiting for any reason.
///
/// Two daemons starting in the same moment used to both find the socket dead,
/// both unlink it and both bind one of their own, which left the user with
/// two daemons and two tray icons. The lock is taken before the socket is
/// touched at all, so only one of them ever reaches that code.
#[derive(Debug)]
pub struct InstanceLock {
    file: fs::File,
}

impl InstanceLock {
    /// Takes the lock, or reports `AddrInUse` when another daemon holds it.
    pub fn take(path: &Path) -> io::Result<Self> {
        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .mode(LOCK_FILE_MODE)
            .open(path)?;
        // SAFETY: the descriptor comes from the file opened just above and
        // stays open for as long as this struct lives.
        let taken = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if taken == FLOCK_OK {
            return Ok(Self { file });
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            return Err(io::Error::new(
                ErrorKind::AddrInUse,
                ErrorCode::AlreadyRunning.wire_name(),
            ));
        }
        Err(err)
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is still open until this struct is gone.
        let _ = unsafe { libc::flock(self.file.as_raw_fd(), libc::LOCK_UN) };
    }
}

/// Takes the single-instance lock, then binds the socket. The caller must
/// keep the lock for as long as the daemon runs.
pub fn bind_exclusive(socket: &Path) -> io::Result<(UnixListener, InstanceLock)> {
    if let Some(parent) = socket.parent() {
        fs::create_dir_all(parent)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(SOCKET_DIR_MODE))?;
    }
    let lock = InstanceLock::take(&lock_path(socket))?;
    // The lock makes this the only daemon of this version here. One from an
    // older version took no lock, so a live socket still has to be found.
    if socket.exists() {
        match std::os::unix::net::UnixStream::connect(socket) {
            Ok(_) => {
                return Err(io::Error::new(
                    ErrorKind::AddrInUse,
                    ErrorCode::AlreadyRunning.wire_name(),
                ));
            }
            Err(err) if err.kind() == ErrorKind::PermissionDenied => return Err(err),
            Err(_) => {
                fs::remove_file(socket)?;
            }
        }
    }
    Ok((UnixListener::bind(socket)?, lock))
}

pub fn listen_error_code(err: &io::Error) -> ErrorCode {
    if err.kind() == ErrorKind::AddrInUse {
        ErrorCode::AlreadyRunning
    } else {
        ErrorCode::Io
    }
}

pub fn emit_event(tx: &broadcast::Sender<EventMsg>, method: EventMethod, params: Value) {
    let _ = tx.send(EventMsg {
        r#type: EventTag,
        method,
        params,
    });
}

pub async fn accept_loop<L: LightingClient + Send + 'static>(
    listener: UnixListener,
    state: Arc<Mutex<DaemonState<L>>>,
    events: broadcast::Sender<EventMsg>,
    quit: Arc<AtomicBool>,
    clients: Arc<AtomicUsize>,
    epoch: Arc<EngineEpoch>,
) {
    loop {
        if quit.load(Ordering::SeqCst) {
            break;
        }
        match listener.accept().await {
            Ok((stream, _)) => {
                clients.fetch_add(1, Ordering::SeqCst);
                let state = Arc::clone(&state);
                let events = events.clone();
                let quit = Arc::clone(&quit);
                let clients = Arc::clone(&clients);
                let epoch = Arc::clone(&epoch);
                tokio::spawn(async move {
                    let _guard = ClientGuard(clients);
                    handle_client(stream, state, events, quit, epoch).await;
                });
            }
            Err(_) => {
                if quit.load(Ordering::SeqCst) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
    }
}

struct ClientGuard(Arc<AtomicUsize>);

impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn handle_client<L: LightingClient + Send>(
    stream: UnixStream,
    state: Arc<Mutex<DaemonState<L>>>,
    events: broadcast::Sender<EventMsg>,
    quit: Arc<AtomicBool>,
    epoch: Arc<EngineEpoch>,
) {
    let (mut reader, mut writer) = stream.into_split();
    let mut events_rx = events.subscribe();
    let mut buf = Vec::new();
    loop {
        if quit.load(Ordering::SeqCst) {
            break;
        }
        tokio::select! {
            frame = read_frame(&mut reader, &mut buf) => {
                match frame {
                    Ok(payload) => {
                        let method = request_method(&payload);
                        let out = {
                            let mut st = state.lock().expect("daemon state");
                            let out = dispatch_json(&mut *st, &payload);
                            commit_if_engine_replaced(response_ok(&out), method, &epoch);
                            out
                        };
                        if write_bytes(&mut writer, &out).await.is_err() {
                            break;
                        }
                        after_request(method, &out, &state, &events, &quit);
                    }
                    Err(_) => break,
                }
            }
            event = events_rx.recv() => {
                match event {
                    Ok(msg) => {
                        if write_json(&mut writer, &msg).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

fn request_method(bytes: &[u8]) -> Option<Method> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    parse_request(&value).ok().map(|req| req.method)
}

fn response_ok(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .and_then(|value| value.get("ok").and_then(Value::as_bool))
        .unwrap_or(false)
}

fn after_request<L: LightingClient>(
    method: Option<Method>,
    response: &[u8],
    state: &Mutex<DaemonState<L>>,
    events: &broadcast::Sender<EventMsg>,
    quit: &Arc<AtomicBool>,
) {
    let Ok(value) = serde_json::from_slice::<Value>(response) else {
        return;
    };
    let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false);
    match method {
        Some(Method::QuitDaemon) => {
            emit_event(events, EventMethod::DaemonStopping, json!({}));
            quit.store(true, Ordering::SeqCst);
        }
        Some(Method::ApplyProfile) if ok => {
            if let Some(id) = value.pointer("/result/id").and_then(Value::as_str) {
                emit_event(events, EventMethod::ProfileApplied, json!({ "id": id }));
            }
        }
        Some(Method::SubmitRecord) if ok => {
            if let Some(result) = value.get("result") {
                emit_event(events, EventMethod::Recorded, result.clone());
                if let Ok(st) = state.lock() {
                    if let Some(id) = st.active_id.as_deref() {
                        emit_event(events, EventMethod::ProfileApplied, json!({ "id": id }));
                    }
                }
            }
        }
        Some(Method::StopRecord)
            if ok
                && value
                    .pointer("/result/cancelled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false) =>
        {
            emit_event(
                events,
                EventMethod::RecordCancelled,
                json!({ "reason": "user" }),
            );
        }
        Some(
            Method::SetBinding | Method::ClearBinding | Method::SetLighting | Method::SetStickMode,
        ) if ok => {
            if let Some(id) = value.pointer("/result/id").and_then(Value::as_str) {
                emit_event(events, EventMethod::ProfileApplied, json!({ "id": id }));
            }
        }
        // Reverting changes the bindings of the profile it names, and it can
        // put a shipped name back, so it is both kinds of change at once.
        Some(Method::RevertProfile) if ok => {
            if let Some(id) = value.pointer("/result/id").and_then(Value::as_str) {
                emit_event(events, EventMethod::ProfileApplied, json!({ "id": id }));
            }
            emit_event(events, EventMethod::ProfilesChanged, json!({}));
        }
        // Creating activates the new profile. Deleting falls back to another
        // one, which the result names as the active id, not as `id`.
        Some(Method::CreateProfile | Method::DeleteProfile) if ok => {
            let pointer = match method {
                Some(Method::DeleteProfile) => "/result/active_id",
                _ => "/result/id",
            };
            if let Some(id) = value.pointer(pointer).and_then(Value::as_str) {
                emit_event(events, EventMethod::ProfileApplied, json!({ "id": id }));
            }
            emit_event(events, EventMethod::ProfilesChanged, json!({}));
        }
        // A rename leaves every binding and the active profile alone. Only
        // the lists of names have to be read again.
        Some(Method::RenameProfile) if ok => {
            emit_event(events, EventMethod::ProfilesChanged, json!({}));
        }
        _ => {}
    }
}

async fn read_frame(reader: &mut OwnedReadHalf, buf: &mut Vec<u8>) -> Result<Vec<u8>, ErrorCode> {
    loop {
        if buf.len() >= 4 {
            let len = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
            if len == 0 || len > IPC_MAX_MESSAGE_BYTES {
                return Err(ErrorCode::InvalidProfile);
            }
            if buf.len() >= 4 + len as usize {
                let (payload, consumed) = decode_frame(buf)?;
                buf.drain(..consumed);
                return Ok(payload);
            }
        }
        let mut chunk = [0u8; READ_CHUNK];
        let n = reader.read(&mut chunk).await.map_err(|_| ErrorCode::Io)?;
        if n == 0 {
            return Err(ErrorCode::Io);
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

async fn write_bytes(writer: &mut OwnedWriteHalf, payload: &[u8]) -> Result<(), ErrorCode> {
    let frame = encode_frame(payload)?;
    writer.write_all(&frame).await.map_err(|_| ErrorCode::Io)
}

async fn write_json<T: serde::Serialize>(
    writer: &mut OwnedWriteHalf,
    value: &T,
) -> Result<(), ErrorCode> {
    let payload = serde_json::to_vec(value).map_err(|_| ErrorCode::InvalidProfile)?;
    write_bytes(writer, &payload).await
}

pub fn dispatch_json<L: LightingClient>(state: &mut DaemonState<L>, bytes: &[u8]) -> Vec<u8> {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let value: Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(_) => return encode_error(generated_id(), ErrorCode::InvalidProfile),
    };
    match parse_request(&value) {
        Ok(req) => {
            let result = handle_request(state, req.method, req.params, now_ms);
            encode_response(req.id, result, Some(req.method))
        }
        Err(err) => {
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(generated_id);
            encode_wire_error(id, err)
        }
    }
}

fn generated_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn encode_error(id: String, code: ErrorCode) -> Vec<u8> {
    encode_response(id, Err(code), None)
}

fn encode_wire_error(id: String, error: WireError) -> Vec<u8> {
    let msg = ResponseMsg {
        r#type: ResTag,
        id,
        ok: false,
        result: None,
        error: Some(error),
    };
    serde_json::to_vec(&msg).expect("ResponseMsg is serializable")
}

fn encode_response(
    id: String,
    result: Result<Value, ErrorCode>,
    method: Option<Method>,
) -> Vec<u8> {
    let msg = match result {
        Ok(value) => ResponseMsg {
            r#type: ResTag,
            id,
            ok: true,
            result: Some(value),
            error: None,
        },
        Err(code) => ResponseMsg {
            r#type: ResTag,
            id,
            ok: false,
            result: None,
            error: Some(WireError {
                code,
                message: request_error_message(code, method).to_string(),
            }),
        },
    };
    serde_json::to_vec(&msg).expect("ResponseMsg is serializable")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handler::DaemonState;
    use opensynapse_core::lighting::RecordingLighting;
    use opensynapse_core::paths::Paths;
    use opensynapse_core::record::Recorder;
    use opensynapse_core::remap::RemapEngine;
    use opensynapse_core::types::DeviceModel;
    use serde_json::Value;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn state() -> DaemonState<RecordingLighting> {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("opensynapse-s-{n}"));
        let paths = Paths::from_dirs(root.join("c"), root.join("r"), root.join("s"));
        DaemonState {
            paths,
            engine: RemapEngine::new(DeviceModel::V2),
            recorder: Recorder::default(),
            lighting: RecordingLighting {
                available: true,
                last: None,
            },
            active_id: None,
            device_present: true,
            model: Some(DeviceModel::V2),
            openrazer_available: true,
            evdev_ok: true,
            uinput_ok: true,
            grab_conflict: None,
            stick_rotation_deg: 0,
        }
    }

    #[test]
    fn dispatch_json_get_status_ok() {
        let mut st = state();
        let bytes = br#"{"type":"req","id":"u1","method":"GetStatus","params":{}}"#;
        let out = dispatch_json(&mut st, bytes);
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["type"], "res");
        assert_eq!(v["id"], "u1");
        assert_eq!(v["ok"], true);
        assert_eq!(v["result"]["device"]["pid"], "022b");
    }

    #[test]
    fn dispatch_json_unknown_method_is_not_found() {
        let mut st = state();
        let bytes = br#"{"type":"req","id":"u2","method":"Explode","params":{}}"#;
        let out = dispatch_json(&mut st, bytes);
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["error"]["code"], "not_found");
        assert_eq!(v["error"]["message"], "Unknown method");
    }

    #[test]
    fn dispatch_json_submit_record_without_session_is_not_recording() {
        let mut st = state();
        let bytes = br#"{"type":"req","id":"u3","method":"SubmitRecord","params":{"key":"a","modifiers":[]}}"#;
        let out = dispatch_json(&mut st, bytes);
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["error"]["code"], "not_found");
        assert_eq!(v["error"]["message"], "Not recording.");
    }

    #[tokio::test]
    async fn stale_socket_is_unlinked_then_bound() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("opensynapse-sock-{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("daemon.sock");
        let stale = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        drop(stale);
        assert!(socket.exists());
        let held = bind_exclusive(&socket).expect("dead leftover socket must be replaced");
        drop(held);
        let _ = std::fs::remove_file(&socket);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The bug behind issue #4: both daemons saw a dead socket, both unlinked
    /// it, and both bound one. The lock has to stop the second one before it
    /// can touch the socket at all.
    #[tokio::test]
    async fn the_lock_stops_a_second_daemon_with_a_dead_socket_in_place() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("opensynapse-lock-{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("daemon.sock");

        let stale = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        drop(stale);
        let first = bind_exclusive(&socket).expect("the first daemon wins");
        let err = bind_exclusive(&socket).expect_err("the second must be turned away");
        assert_eq!(listen_error_code(&err), ErrorCode::AlreadyRunning);

        // The lock goes with the daemon that held it, so the next start works.
        drop(first);
        let after = bind_exclusive(&socket).expect("the lock is free again");
        drop(after);
        let _ = std::fs::remove_file(&socket);
        let _ = std::fs::remove_file(lock_path(&socket));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lock_file_sits_beside_the_socket() {
        let socket = std::path::Path::new("/run/user/1000/opensynapse/daemon.sock");
        assert_eq!(
            lock_path(socket),
            std::path::Path::new("/run/user/1000/opensynapse/daemon.lock")
        );
    }

    #[tokio::test]
    async fn live_socket_stays_already_running() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("opensynapse-live-{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("daemon.sock");
        let live = bind_exclusive(&socket).unwrap();
        let err = bind_exclusive(&socket).expect_err("live listener must win");
        let _ = std::fs::remove_file(lock_path(&socket));
        assert_eq!(err.kind(), ErrorKind::AddrInUse);
        assert_eq!(listen_error_code(&err), ErrorCode::AlreadyRunning);
        assert_ne!(listen_error_code(&err), ErrorCode::GrabConflict);
        assert_ne!(listen_error_code(&err), ErrorCode::NotFound);
        drop(live);
        let _ = std::fs::remove_file(&socket);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_daemon_is_already_running_not_grab_or_missing() {
        let err = std::io::Error::new(ErrorKind::AddrInUse, "already_running");
        assert_eq!(listen_error_code(&err), ErrorCode::AlreadyRunning);
        assert_ne!(listen_error_code(&err), ErrorCode::GrabConflict);
        assert_ne!(listen_error_code(&err), ErrorCode::NotFound);
        assert_ne!(listen_error_code(&err), ErrorCode::Permission);
    }
}
