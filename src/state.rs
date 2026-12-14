use std::collections::{HashMap, VecDeque};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_LOG_ENTRIES: usize = 100;
const LOG_TTL: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone)]
pub struct ActiveStream {
    pub client_ip: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub formatted: String,
    created_at: Instant,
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
    log_rev: AtomicU64,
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
            log_rev: AtomicU64::new(0),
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
        let now = Instant::now();
        self.log_at(message, now);
        self.request_repaint();
    }

    fn log_at(&self, message: impl Into<String>, now: Instant) {
        let timestamp = format_hms_utc();
        let msg = message.into();
        let entry = LogEntry {
            formatted: format!("[{timestamp}] {msg}"),
            created_at: now,
        };
        if let Ok(mut logs) = self.logs.lock() {
            prune_expired_locked(&mut logs, now);
            while logs.len() >= MAX_LOG_ENTRIES {
                logs.pop_front();
            }
            logs.push_back(entry);
            self.log_rev.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub fn log_revision(&self) -> u64 {
        self.log_rev.load(Ordering::SeqCst)
    }

    pub fn prune_expired(&self) -> bool {
        self.prune_expired_at(Instant::now())
    }

    fn prune_expired_at(&self, now: Instant) -> bool {
        if let Ok(mut logs) = self.logs.lock()
            && prune_expired_locked(&mut logs, now)
        {
            self.log_rev.fetch_add(1, Ordering::SeqCst);
            return true;
        }
        false
    }

    pub fn clear_logs(&self) {
        if let Ok(mut logs) = self.logs.lock()
            && !logs.is_empty()
        {
            logs.clear();
            self.log_rev.fetch_add(1, Ordering::SeqCst);
        }
        self.request_repaint();
    }

    pub fn recent_log_lines(&self) -> (u64, Vec<String>) {
        let now = Instant::now();
        let Ok(mut logs) = self.logs.lock() else {
            return (self.log_rev.load(Ordering::SeqCst), Vec::new());
        };
        if prune_expired_locked(&mut logs, now) {
            self.log_rev.fetch_add(1, Ordering::SeqCst);
        }
        let rev = self.log_rev.load(Ordering::SeqCst);
        let lines = logs.iter().map(|e| e.formatted.clone()).collect();
        (rev, lines)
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

fn prune_expired_locked(logs: &mut VecDeque<LogEntry>, now: Instant) -> bool {
    let mut removed = false;
    while let Some(front) = logs.front() {
        if now.saturating_duration_since(front.created_at) >= LOG_TTL {
            logs.pop_front();
            removed = true;
        } else {
            break;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::{LOG_TTL, MAX_LOG_ENTRIES, Telemetry};
    use std::time::{Duration, Instant};

    #[test]
    fn activity_logs_cap_and_auto_expire() {
        let tel = Telemetry::new();
        let start = Instant::now();

        for i in 0..(MAX_LOG_ENTRIES + 25) {
            tel.log_at(format!("event {i}"), start);
        }
        let (rev1, lines) = tel.recent_log_lines();
        assert_eq!(lines.len(), MAX_LOG_ENTRIES);
        assert!(lines.first().unwrap().contains("event 25"));

        // Add one newer event after TTL passes; old entries should be auto-cleared
        let after_ttl = start + LOG_TTL + Duration::from_secs(1);
        assert!(tel.prune_expired_at(after_ttl));
        let (rev2, lines_after) = tel.recent_log_lines();
        assert!(rev2 > rev1);
        assert!(lines_after.is_empty());

        tel.log("fresh event");
        assert_eq!(tel.recent_log_lines().1.len(), 1);
        tel.clear_logs();
        assert!(tel.recent_log_lines().1.is_empty());
    }
}
