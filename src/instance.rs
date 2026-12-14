use crate::state::Telemetry;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Cross-platform single-instance guard that forwards launch-again signals to the active window.
pub struct SingleInstance {
    state: Arc<InstanceState>,
}

struct InstanceState {
    show_requested: AtomicBool,
    shutting_down: AtomicBool,
    path: Option<PathBuf>,
}

impl SingleInstance {
    /// Acquires the single-instance lock for the current user session.
    /// Returns `None` if an existing instance is already active and was signaled to show its window.
    pub fn acquire(telemetry: Arc<Telemetry>) -> Option<Self> {
        Self::acquire_at(default_instance_path(), telemetry)
    }

    fn acquire_at(path: PathBuf, telemetry: Arc<Telemetry>) -> Option<Self> {
        #[cfg(unix)]
        {
            acquire_unix(path, telemetry)
        }
        #[cfg(windows)]
        {
            acquire_windows(path, telemetry)
        }
    }

    /// Consumes a pending "show window" request triggered by a secondary launch attempt.
    pub fn take_show_requested(&self) -> bool {
        self.state.show_requested.swap(false, Ordering::SeqCst)
    }

    /// Removes the instance endpoint immediately on exit so rapid relaunches start cleanly.
    pub fn shutdown(&self) {
        self.state.shutting_down.store(true, Ordering::SeqCst);
        if let Some(ref path) = self.state.path {
            let _ = fs::remove_file(path);
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn default_instance_path() -> PathBuf {
    #[cfg(unix)]
    {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("io.github.omwardhanm.rustdlna.instance.sock")
    }
    #[cfg(windows)]
    {
        std::env::temp_dir().join("io.github.omwardhanm.rustdlna.instance.port")
    }
}

fn disabled_instance() -> SingleInstance {
    SingleInstance {
        state: Arc::new(InstanceState {
            show_requested: AtomicBool::new(false),
            shutting_down: AtomicBool::new(false),
            path: None,
        }),
    }
}

fn handle_client_stream(mut stream: impl Read, state: &InstanceState, telemetry: &Telemetry) {
    if state.shutting_down.load(Ordering::SeqCst) {
        return;
    }
    let mut buf = [0_u8; 16];
    let n = stream.read(&mut buf).unwrap_or(0);
    if n == 0 || buf[..n].windows(4).any(|w| w == b"SHOW") {
        state.show_requested.store(true, Ordering::SeqCst);
        telemetry.request_repaint();
    }
}

#[cfg(unix)]
fn acquire_unix(path: PathBuf, telemetry: Arc<Telemetry>) -> Option<SingleInstance> {
    use std::io::ErrorKind;
    use std::os::unix::net::{UnixListener, UnixStream};

    match UnixStream::connect(&path) {
        Ok(mut stream) => {
            let _ = stream.write_all(b"SHOW\n");
            let _ = stream.flush();
            return None;
        }
        Err(err)
            if matches!(
                err.kind(),
                ErrorKind::ConnectionRefused | ErrorKind::NotFound
            ) =>
        {
            remove_if_exists(&path);
        }
        Err(_) => return Some(disabled_instance()),
    }

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(err) if err.kind() == ErrorKind::AddrInUse => {
            if let Ok(mut stream) = UnixStream::connect(&path) {
                let _ = stream.write_all(b"SHOW\n");
                let _ = stream.flush();
                return None;
            }
            return Some(disabled_instance());
        }
        Err(_) => return Some(disabled_instance()),
    };

    let state = Arc::new(InstanceState {
        show_requested: AtomicBool::new(false),
        shutting_down: AtomicBool::new(false),
        path: Some(path),
    });
    let thread_state = state.clone();

    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            if thread_state.shutting_down.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(stream) = incoming {
                handle_client_stream(stream, &thread_state, &telemetry);
            }
        }
    });

    Some(SingleInstance { state })
}

#[cfg(windows)]
fn acquire_windows(path: PathBuf, telemetry: Arc<Telemetry>) -> Option<SingleInstance> {
    use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
    use std::time::Duration;

    if let Ok(raw) = fs::read_to_string(&path)
        && let Ok(port) = raw.trim().parse::<u16>()
        && let Ok(mut stream) = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            Duration::from_millis(250),
        )
    {
        let _ = stream.write_all(b"SHOW\n");
        let _ = stream.flush();
        return None;
    }

    let Ok(listener) = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))) else {
        return Some(disabled_instance());
    };
    let Ok(addr) = listener.local_addr() else {
        return Some(disabled_instance());
    };

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let port_text = addr.port().to_string();
    let tmp_path = path.with_extension("port.tmp");
    if fs::write(&tmp_path, &port_text).is_ok() {
        if fs::rename(&tmp_path, &path).is_err() {
            let _ = fs::write(&path, &port_text);
            let _ = fs::remove_file(&tmp_path);
        }
    } else {
        let _ = fs::write(&path, &port_text);
    }

    let state = Arc::new(InstanceState {
        show_requested: AtomicBool::new(false),
        shutting_down: AtomicBool::new(false),
        path: Some(path),
    });
    let thread_state = state.clone();

    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            if thread_state.shutting_down.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(stream) = incoming {
                handle_client_stream(stream, &thread_state, &telemetry);
            }
        }
    });

    Some(SingleInstance { state })
}

#[cfg(unix)]
fn remove_if_exists(path: &std::path::Path) {
    if path.exists() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::SingleInstance;
    use crate::state::Telemetry;
    use std::fs;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::{Duration, Instant};

    #[test]
    fn single_instance_signals_existing_and_releases_on_drop() {
        let dir =
            std::env::temp_dir().join(format!("rustdlna_instance_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let endpoint = dir.join("instance.endpoint");

        let woken = Arc::new(AtomicBool::new(false));
        let woken_cb = woken.clone();
        let telemetry = Telemetry::new();
        telemetry.set_repaint_callback(Arc::new(move || {
            woken_cb.store(true, Ordering::SeqCst);
        }));

        let primary = SingleInstance::acquire_at(endpoint.clone(), telemetry.clone())
            .expect("first instance should acquire lock");
        assert!(!primary.take_show_requested());

        // Second acquire should signal the primary and return None
        assert!(SingleInstance::acquire_at(endpoint.clone(), telemetry.clone()).is_none());

        let deadline = Instant::now() + Duration::from_secs(2);
        while !primary.take_show_requested() {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for SHOW signal"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(woken.load(Ordering::SeqCst));

        drop(primary);

        // After primary drops, a new instance can acquire the lock again
        let next = SingleInstance::acquire_at(endpoint, telemetry)
            .expect("lock should be available after drop");
        drop(next);

        let _ = fs::remove_dir_all(&dir);
    }
}
