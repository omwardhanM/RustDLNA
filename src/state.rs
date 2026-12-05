use std::collections::{HashMap, VecDeque};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_ENTRIES: usize = 250;

#[derive(Debug, Clone)]
pub struct ActiveStream {
    pub client_ip: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct LibraryCounts {
    pub videos: usize,
    pub audio: usize,
    pub images: usize,
    pub subtitles: usize,
    pub entry_counts: Vec<usize>,
}

pub type RepaintCallback = Arc<dyn Fn() + Send + Sync>;

pub struct Telemetry {
    pub running: AtomicBool,
    pub scanning: AtomicBool,
    pub bound_port: RwLock<u16>,
    pub active_ips: RwLock<Vec<Ipv4Addr>>,
    pub last_error: RwLock<Option<String>>,
    pub counts: RwLock<LibraryCounts>,
    next_stream_id: AtomicU64,
    active_streams: RwLock<HashMap<u64, ActiveStream>>,
    logs: Mutex<VecDeque<LogEntry>>,
    repaint: Mutex<Option<RepaintCallback>>,
}

impl Telemetry {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            running: AtomicBool::new(false),
            scanning: AtomicBool::new(false),
            bound_port: RwLock::new(0),
            active_ips: RwLock::new(Vec::new()),
            last_error: RwLock::new(None),
            counts: RwLock::new(LibraryCounts::default()),
            next_stream_id: AtomicU64::new(1),
            active_streams: RwLock::new(HashMap::new()),
            logs: Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)),
            repaint: Mutex::new(None),
        })
    }

    pub fn set_repaint_callback(&self, cb: RepaintCallback) {
        if let Ok(mut guard) = self.repaint.lock() {
            *guard = Some(cb);
        }
    }

    pub fn request_repaint(&self) {
        if let Ok(guard) = self.repaint.lock()
            && let Some(cb) = guard.as_ref()
        {
            cb();
        }
    }

    pub fn log(&self, message: impl Into<String>) {
        let msg = message.into();
        let entry = LogEntry {
            timestamp: format_hms_utc(),
            message: msg,
        };
        if let Ok(mut logs) = self.logs.lock() {
            if logs.len() >= MAX_LOG_ENTRIES {
                logs.pop_front();
            }
            logs.push_back(entry);
        }
        self.request_repaint();
    }

    pub fn recent_logs(&self) -> Vec<LogEntry> {
        self.logs
            .lock()
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn begin_stream(&self, client_ip: String, title: String) -> u64 {
        let id = self.next_stream_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut map) = self.active_streams.write() {
            map.insert(id, ActiveStream { client_ip, title });
        }
        self.request_repaint();
        id
    }

    pub fn end_stream(&self, id: u64) {
        if let Ok(mut map) = self.active_streams.write() {
            map.remove(&id);
        }
        self.request_repaint();
    }

    pub fn active_streams_snapshot(&self) -> Vec<ActiveStream> {
        self.active_streams
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn set_error(&self, err: Option<String>) {
        if let Some(ref e) = err {
            self.log(format!("ERROR: {e}"));
        }
        if let Ok(mut guard) = self.last_error.write() {
            *guard = err;
        }
        self.request_repaint();
    }
}

fn format_hms_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let tod = secs % 86_400;
    let h = tod / 3600;
    let m = (tod % 3600) / 60;
    let s = tod % 60;
    format!("{h:02}:{m:02}:{s:02}")
}
