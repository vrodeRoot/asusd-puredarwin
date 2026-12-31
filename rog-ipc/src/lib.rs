//! Local IPC transport for asusd and asusctl.
//!
//! Replaces the D-Bus system bus with a Unix domain socket
//! (`/var/run/asusd.sock` by default) carrying newline-delimited JSON
//! request/response messages. The transport is platform neutral and works on
//! XNU/PureDarwin without any message broker.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_SOCKET_PATH: &str = "/var/run/asusd.sock";
pub const SOCKET_ENV: &str = "ASUSD_SOCKET";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Request sent from a client (asusctl) to the daemon (asusd).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

/// Response returned by the daemon for each [`Request`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub id: u64,
    pub ok: bool,
    #[serde(default)]
    pub result: Value,
    #[serde(default)]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(id: u64, result: Value) -> Self {
        Self { id, ok: true, result, error: None }
    }

    pub fn err(id: u64, error: impl Into<String>) -> Self {
        Self { id, ok: false, result: Value::Null, error: Some(error.into()) }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("daemon error: {0}")]
    Daemon(String),
    #[error("protocol error: {0}")]
    Protocol(String),
}

/// Resolve the socket path from `ASUSD_SOCKET`, falling back to the default.
pub fn socket_path() -> PathBuf {
    std::env::var_os(SOCKET_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOCKET_PATH))
}

/// Read one newline-delimited JSON message from a stream.
pub fn read_message<T: for<'de> Deserialize<'de>>(reader: &mut BufReader<&UnixStream>) -> Result<T, IpcError> {
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        return Err(IpcError::Protocol("connection closed".into()));
    }
    Ok(serde_json::from_str(line.trim_end())?)
}

/// Write one newline-delimited JSON message to a stream.
pub fn write_message<T: Serialize>(stream: &mut UnixStream, msg: &T) -> Result<(), IpcError> {
    let mut data = serde_json::to_vec(msg)?;
    data.push(b'\n');
    stream.write_all(&data)?;
    stream.flush()?;
    Ok(())
}

/// Blocking IPC client used by `asusctl`.
#[derive(Debug)]
pub struct Client {
    stream: UnixStream,
    next_id: u64,
}

impl Client {
    pub fn connect() -> Result<Self, IpcError> {
        Self::connect_path(&socket_path())
    }

    pub fn connect_path(path: &Path) -> Result<Self, IpcError> {
        let stream = UnixStream::connect(path)?;
        // Some ASUS WMI writes (for example dgpu_disable) can block in
        // firmware for more than 10 seconds before they return.
        stream.set_read_timeout(Some(Duration::from_secs(60)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(Self { stream, next_id: 1 })
    }

    /// Send a method call and wait for the reply.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, IpcError> {
        let id = self.next_id;
        self.next_id += 1;
        let req = Request { id, method: method.to_owned(), params };
        write_message(&mut self.stream, &req)?;

        let mut reader = BufReader::new(&self.stream);
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Err(IpcError::Protocol("connection closed by daemon".into()));
        }
        let resp: Response = serde_json::from_str(line.trim_end())?;
        if resp.id != id {
            return Err(IpcError::Protocol(format!(
                "response id {} does not match request id {id}",
                resp.id
            )));
        }
        if resp.ok {
            Ok(resp.result)
        } else {
            Err(IpcError::Daemon(resp.error.unwrap_or_else(|| "unknown error".into())))
        }
    }
}

/// Blocking single-threaded server helper.
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
}

impl Server {
    pub fn bind() -> Result<Self, IpcError> {
        Self::bind_path(&socket_path())
    }

    pub fn bind_path(path: &Path) -> Result<Self, IpcError> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        let listener = UnixListener::bind(path)?;
        // The daemon usually runs as root (or via launchd) while asusctl runs
        // as the logged-in user, so make the local control socket reachable.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(e) = std::fs::set_permissions(
                path,
                std::fs::Permissions::from_mode(0o666),
            ) {
                log::warn!("Could not set socket permissions: {e}");
            }
        }
        Ok(Self { listener, path: path.to_path_buf() })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Accept connections until `stop` becomes true, dispatching each request
    /// to `handler`. Used by daemons that integrate with launchd or signal
    /// handlers instead of running forever.
    pub fn run_until<F>(
        &self,
        stop: &std::sync::atomic::AtomicBool,
        handler: F,
    ) -> Result<(), IpcError>
    where
        F: Fn(&Request) -> Result<Value, String> + Send + Sync + 'static,
    {
        self.listener.set_nonblocking(true)?;
        let handler = std::sync::Arc::new(handler);
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let handler = handler.clone();
                    std::thread::spawn(move || {
                        let mut reader = match stream.try_clone() {
                            Ok(s) => BufReader::new(s),
                            Err(e) => {
                                log::warn!("IPC clone error: {e}");
                                return;
                            }
                        };
                        loop {
                            let mut line = String::new();
                            match reader.read_line(&mut line) {
                                Ok(0) | Err(_) => break,
                                Ok(_) => {}
                            }
                            let req: Request = match serde_json::from_str(line.trim_end()) {
                                Ok(r) => r,
                                Err(e) => {
                                    let resp = Response::err(0, format!("bad request: {e}"));
                                    let _ = write_message(&mut stream, &resp);
                                    continue;
                                }
                            };
                            let resp = match handler(&req) {
                                Ok(result) => Response::ok(req.id, result),
                                Err(e) => Response::err(req.id, e),
                            };
                            if let Err(e) = write_message(&mut stream, &resp) {
                                log::warn!("IPC write error: {e}");
                                break;
                            }
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    log::warn!("IPC accept error: {e}");
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        Ok(())
    }

    /// Accept connections forever, dispatching each request to `handler`.
    pub fn run<F>(&self, handler: F) -> Result<(), IpcError>
    where
        F: Fn(&Request) -> Result<Value, String> + Send + Sync + 'static,
    {
        let handler = std::sync::Arc::new(handler);
        for stream in self.listener.incoming() {
            let mut stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    log::warn!("IPC accept error: {e}");
                    continue;
                }
            };
            let handler = handler.clone();
            std::thread::spawn(move || {
                let mut reader = match stream.try_clone() {
                    Ok(s) => BufReader::new(s),
                    Err(e) => {
                        log::warn!("IPC clone error: {e}");
                        return;
                    }
                };
                loop {
                    let mut line = String::new();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let req: Request = match serde_json::from_str(line.trim_end()) {
                        Ok(r) => r,
                        Err(e) => {
                            let resp = Response::err(0, format!("bad request: {e}"));
                            let _ = write_message(&mut stream, &resp);
                            continue;
                        }
                    };
                    let resp = match handler(&req) {
                        Ok(result) => Response::ok(req.id, result),
                        Err(e) => Response::err(req.id, e),
                    };
                    if let Err(e) = write_message(&mut stream, &resp) {
                        log::warn!("IPC write error: {e}");
                        break;
                    }
                }
            });
        }
        Ok(())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn roundtrip_over_socket() {
        let path = std::env::temp_dir().join(format!("rog-ipc-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let server = Server::bind_path(&path).unwrap();
        let p = path.clone();
        std::thread::spawn(move || {
            let _ = server.run(move |req| Ok(json!({"echo": req.method})));
        });
        let mut c = Client::connect_path(&p).unwrap();
        let v = c.call("ping", json!({})).unwrap();
        assert_eq!(v, json!({"echo": "ping"}));
        let _ = std::fs::remove_file(&p);
    }
}
