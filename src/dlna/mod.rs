pub mod didl;
pub mod net;
pub mod soap;
pub mod ssdp;
pub mod xml;

use crate::config::{AppConfig, MediaFilters, SharedEntry};
use crate::dlna::net::select_interfaces;
use crate::dlna::ssdp::{SsdpConfig, run_ssdp};
use crate::http::{HttpAppState, build_router};
use crate::library::MediaLibrary;
use crate::library::scanner::scan_library;
use crate::state::Telemetry;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

struct RunningServer {
    shutdown_tx: watch::Sender<bool>,
    http_task: JoinHandle<()>,
    ssdp_task: JoinHandle<()>,
}

pub struct DlnaManager {
    runtime: Arc<Runtime>,
    pub library: Arc<RwLock<MediaLibrary>>,
    pub telemetry: Arc<Telemetry>,
    server: Mutex<Option<RunningServer>>,
    watcher: Mutex<Option<RecommendedWatcher>>,
    wake_lock: Mutex<Option<keepawake::KeepAwake>>,
    scan_tx: mpsc::UnboundedSender<(Vec<SharedEntry>, MediaFilters)>,
}

impl DlnaManager {
    pub fn new(runtime: Arc<Runtime>, telemetry: Arc<Telemetry>) -> Arc<Self> {
        let library = Arc::new(RwLock::new(MediaLibrary::default()));
        let (scan_tx, mut scan_rx) = mpsc::unbounded_channel::<(Vec<SharedEntry>, MediaFilters)>();

        let lib_for_scan = library.clone();
        let tel_for_scan = telemetry.clone();
        runtime.spawn(async move {
            while let Some((mut entries, mut filters)) = scan_rx.recv().await {
                // Coalesce bursty rescan requests (e.g. filesystem watcher events)
                tokio::time::sleep(Duration::from_millis(120)).await;
                while let Ok((newer_entries, newer_filters)) = scan_rx.try_recv() {
                    entries = newer_entries;
                    filters = newer_filters;
                }

                tel_for_scan.scanning.store(true, Ordering::SeqCst);
                tel_for_scan.request_repaint();

                let prev_id = lib_for_scan.read().map(|l| l.system_update_id).unwrap_or(1);

                let scanned =
                    tokio::task::spawn_blocking(move || scan_library(&entries, &filters, prev_id))
                        .await;

                if let Ok(new_lib) = scanned {
                    let counts = new_lib.counts.clone();
                    if let Ok(mut lib_guard) = lib_for_scan.write() {
                        *lib_guard = new_lib;
                    }
                    if let Ok(mut cnt_guard) = tel_for_scan.counts.write() {
                        *cnt_guard = counts.clone();
                    }
                    tel_for_scan.log(format!(
                        "Indexed {} videos, {} audio, {} images ({} subtitles)",
                        counts.videos, counts.audio, counts.images, counts.subtitles
                    ));
                }

                tel_for_scan.scanning.store(false, Ordering::SeqCst);
                tel_for_scan.request_repaint();
            }
        });

        Arc::new(Self {
            runtime,
            library,
            telemetry,
            server: Mutex::new(None),
            watcher: Mutex::new(None),
            wake_lock: Mutex::new(None),
            scan_tx,
        })
    }

    pub fn trigger_rescan(&self, config: &AppConfig) {
        let _ = self
            .scan_tx
            .send((config.shared_entries.clone(), config.media_filters.clone()));
    }

    pub fn update_watcher(self: &Arc<Self>, config: &AppConfig) {
        let entries = config.shared_entries.clone();
        let filters = config.media_filters.clone();
        let scan_tx = self.scan_tx.clone();

        let watcher_res = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res
                && matches!(
                    ev.kind,
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                )
            {
                let _ = scan_tx.send((entries.clone(), filters.clone()));
            }
        });

        let mut guard = self
            .watcher
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = None;

        if let Ok(mut watcher) = watcher_res {
            for entry in &config.shared_entries {
                match entry {
                    SharedEntry::Folder { path } if path.is_dir() => {
                        let _ = watcher.watch(path, RecursiveMode::Recursive);
                    }
                    SharedEntry::File { path } if path.exists() => {
                        if let Some(parent) = path.parent() {
                            let _ = watcher.watch(parent, RecursiveMode::NonRecursive);
                        }
                    }
                    _ => {}
                }
            }
            *guard = Some(watcher);
        }
    }

    pub fn start(&self, config: &AppConfig) {
        self.stop();
        self.telemetry.set_error(None);

        let interfaces = select_interfaces(config.bind_interface.as_deref());
        let ips: Vec<Ipv4Addr> = interfaces.iter().map(|i| i.ip).collect();
        let desired_port = config.http_port;

        let bind_result = self.runtime.block_on(bind_http_listener_at(
            Ipv4Addr::UNSPECIFIED,
            desired_port,
            config.manual_port,
        ));

        let (listener, bound_port) = match bind_result {
            Ok(bound) => bound,
            Err(err_msg) => {
                self.telemetry.set_error(Some(err_msg));
                return;
            }
        };

        if bound_port != desired_port {
            self.telemetry.log(format!(
                "Port {desired_port} is in use; switched to port {bound_port}."
            ));
        }

        if let Ok(mut port_guard) = self.telemetry.bound_port.write() {
            *port_guard = bound_port;
        }
        if let Ok(mut ip_guard) = self.telemetry.active_ips.write() {
            *ip_guard = ips;
        }

        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let http_state = Arc::new(HttpAppState {
            server_name: config.server_name.clone(),
            server_uuid: config.server_uuid.clone(),
            port: bound_port,
            interfaces: interfaces.clone(),
            library: self.library.clone(),
            telemetry: self.telemetry.clone(),
        });

        let router = build_router(http_state);
        let mut http_shutdown = shutdown_rx.clone();
        let tel_http = self.telemetry.clone();

        let http_task = self.runtime.spawn(async move {
            let svc = router.into_make_service_with_connect_info::<SocketAddr>();
            let server = axum::serve(listener, svc).with_graceful_shutdown(async move {
                let _ = http_shutdown.wait_for(|v| *v).await;
            });
            if let Err(err) = server.await {
                tel_http.set_error(Some(format!("HTTP server stopped unexpectedly: {err}")));
            }
        });

        let ssdp_cfg = SsdpConfig {
            server_uuid: config.server_uuid.clone(),
            http_port: bound_port,
            interfaces,
        };
        let tel_ssdp = self.telemetry.clone();
        let ssdp_task = self.runtime.spawn(async move {
            run_ssdp(ssdp_cfg, tel_ssdp, shutdown_rx).await;
        });

        self.telemetry.running.store(true, Ordering::SeqCst);
        self.telemetry.log(format!(
            "DLNA Server \"{}\" started on port {bound_port}",
            config.server_name
        ));
        self.telemetry.request_repaint();

        if let Ok(mut guard) = self.server.lock() {
            *guard = Some(RunningServer {
                shutdown_tx,
                http_task,
                ssdp_task,
            });
        }

        self.sync_wake_lock(config.prevent_sleep);
    }

    pub fn update_prevent_sleep(&self, prevent_sleep: bool) {
        self.sync_wake_lock(prevent_sleep);
    }

    fn sync_wake_lock(&self, prevent_sleep: bool) {
        let should_hold = prevent_sleep && self.telemetry.running.load(Ordering::SeqCst);
        let Ok(mut guard) = self.wake_lock.lock() else {
            return;
        };

        if should_hold {
            if guard.is_none() {
                match keepawake::Builder::default()
                    .idle(true)
                    .display(false)
                    .app_name("RustDLNA")
                    .reason("Streaming media over DLNA")
                    .create()
                {
                    Ok(lock) => {
                        *guard = Some(lock);
                        self.telemetry
                            .log("Sleep prevention enabled while server is running.");
                    }
                    Err(err) => {
                        self.telemetry
                            .log(format!("Could not acquire sleep lock: {err}"));
                    }
                }
            }
        } else if guard.take().is_some() {
            self.telemetry.log("Sleep prevention released.");
        }
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.wake_lock.lock() {
            let _ = guard.take();
        }
        let taken = self.server.lock().ok().and_then(|mut g| g.take());
        if let Some(running) = taken {
            let _ = running.shutdown_tx.send(true);
            self.runtime.block_on(async {
                let _ = tokio::time::timeout(Duration::from_secs(2), async {
                    let _ = running.ssdp_task.await;
                    let _ = running.http_task.await;
                })
                .await;
            });
            self.telemetry.running.store(false, Ordering::SeqCst);
            if let Ok(mut port_guard) = self.telemetry.bound_port.write() {
                *port_guard = 0;
            }
            self.telemetry.log("DLNA Server stopped.");
            self.telemetry.request_repaint();
        }
    }
}

impl Drop for DlnaManager {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.wake_lock.lock() {
            let _ = guard.take();
        }
        if let Ok(mut guard) = self.server.lock()
            && let Some(running) = guard.take()
        {
            let _ = running.shutdown_tx.send(true);
        }
        if let Ok(mut watcher) = self.watcher.lock() {
            let _ = watcher.take();
        }
    }
}

async fn bind_http_listener_at(
    ip: Ipv4Addr,
    desired_port: u16,
    manual_port: bool,
) -> Result<(TcpListener, u16), String> {
    if manual_port {
        return match TcpListener::bind(SocketAddr::from((ip, desired_port))).await {
            Ok(listener) => {
                let bound_port = listener
                    .local_addr()
                    .map(|a| a.port())
                    .unwrap_or(desired_port);
                Ok((listener, bound_port))
            }
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                Err(format!("Port {desired_port} is in use."))
            }
            Err(err) => Err(format!("Could not bind HTTP port {desired_port}: {err}")),
        };
    }

    let max_port = desired_port.saturating_add(100);
    for port in desired_port..=max_port {
        match TcpListener::bind(SocketAddr::from((ip, port))).await {
            Ok(listener) => {
                let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
                return Ok((listener, bound_port));
            }
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => continue,
            Err(err) => return Err(format!("Could not bind HTTP port {port}: {err}")),
        }
    }

    Err(format!("Ports {desired_port}-{max_port} are in use."))
}

#[cfg(test)]
mod tests {
    use super::bind_http_listener_at;
    use std::net::{Ipv4Addr, SocketAddr};
    use tokio::net::TcpListener;

    #[test]
    fn port_fallback_and_manual_port_conflict() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async {
            let occupied = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
                .await
                .unwrap();
            let base_port = occupied.local_addr().unwrap().port();

            // Manual port must not fall back and should report port in use
            let manual_err = bind_http_listener_at(Ipv4Addr::LOCALHOST, base_port, true)
                .await
                .unwrap_err();
            assert_eq!(manual_err, format!("Port {base_port} is in use."));

            // Auto port switches to next available port when desired port is busy
            let (_listener, fallback_port) =
                bind_http_listener_at(Ipv4Addr::LOCALHOST, base_port, false)
                    .await
                    .unwrap();
            assert!(fallback_port > base_port);
        });
    }
}
