use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const PORTABLE_CONFIG_FILE: &str = "rustdlna.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SharedEntry {
    Folder { path: PathBuf },
    File { path: PathBuf },
}

impl SharedEntry {
    pub fn path(&self) -> &Path {
        match self {
            SharedEntry::Folder { path } | SharedEntry::File { path } => path.as_path(),
        }
    }

    pub fn is_folder(&self) -> bool {
        matches!(self, SharedEntry::Folder { .. })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaFilters {
    pub video: bool,
    pub audio: bool,
    pub images: bool,
    pub subtitles: bool,
}

impl Default for MediaFilters {
    fn default() -> Self {
        Self {
            video: true,
            audio: true,
            images: true,
            subtitles: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub server_name: String,
    pub server_uuid: String,
    pub http_port: u16,
    pub manual_port: bool,
    pub bind_interface: Option<String>,
    pub shared_entries: Vec<SharedEntry>,
    pub media_filters: MediaFilters,
    pub minimize_to_tray: bool,
    pub auto_start_server: bool,
    pub prevent_sleep: bool,
    pub dark_mode: bool,
    pub rounded_corners: bool,
    pub ui_scale: f32,
}

impl Default for AppConfig {
    fn default() -> Self {
        let host = hostname_or_default();
        Self {
            server_name: format!("RustDLNA ({host})"),
            server_uuid: Uuid::new_v4().to_string(),
            http_port: 8200,
            manual_port: false,
            bind_interface: None,
            shared_entries: Vec::new(),
            media_filters: MediaFilters::default(),
            minimize_to_tray: false,
            auto_start_server: true,
            prevent_sleep: false,
            dark_mode: false,
            rounded_corners: true,
            ui_scale: 1.0,
        }
    }
}

impl AppConfig {
    /// Resolves config path: uses `rustdlna.json` beside the executable, `.AppImage`,
    /// or macOS `.app` bundle if it exists (portable mode), otherwise falls back to the OS user config directory.
    pub fn resolve_config_path() -> PathBuf {
        let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
        let exe = std::env::current_exe().ok();
        Self::resolve_config_path_from(appimage.as_deref(), exe.as_deref())
    }

    fn resolve_config_path_from(appimage_path: Option<&Path>, exe_path: Option<&Path>) -> PathBuf {
        let bundle_parent = exe_path.and_then(macos_bundle_parent_dir);
        for candidate in [
            appimage_path.and_then(Path::parent),
            exe_path.and_then(Path::parent),
            bundle_parent,
        ]
        .into_iter()
        .flatten()
        {
            let portable_path = candidate.join(PORTABLE_CONFIG_FILE);
            if portable_path.exists() {
                return portable_path;
            }
        }

        if let Some(proj_dirs) = directories::ProjectDirs::from("io", "rustdlna", "RustDLNA") {
            return proj_dirs.config_dir().join(PORTABLE_CONFIG_FILE);
        }

        PathBuf::from(PORTABLE_CONFIG_FILE)
    }

    pub fn load_or_default() -> (Self, PathBuf) {
        let path = Self::resolve_config_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(cfg) = Self::from_json_str(&raw)
        {
            return (cfg, path);
        }

        let cfg = Self::default();
        (cfg, path)
    }

    fn from_json_str(raw: &str) -> Result<Self, serde_json::Error> {
        let mut cfg = serde_json::from_str::<AppConfig>(raw)?;
        let has_manual_port = serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.get("manual_port").cloned())
            .is_some();

        if Uuid::parse_str(&cfg.server_uuid).is_err() {
            cfg.server_uuid = Uuid::new_v4().to_string();
        }
        if cfg.server_name.trim().is_empty() {
            cfg.server_name = format!("RustDLNA ({})", hostname_or_default());
        }
        if cfg.http_port == 0 {
            cfg.http_port = 8200;
            cfg.manual_port = false;
        } else if !has_manual_port && cfg.http_port != 8200 {
            cfg.manual_port = true;
        }
        if !cfg.ui_scale.is_finite() {
            cfg.ui_scale = 1.0;
        } else {
            cfg.ui_scale = cfg.ui_scale.clamp(0.75, 1.75);
        }
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create config dir {}: {e}", parent.display()))?;
        }

        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("failed to serialize config: {e}"))?;
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, json)
            .map_err(|e| format!("failed to write temp config {}: {e}", tmp_path.display()))?;
        if let Err(e) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("failed to save config {}: {e}", path.display()));
        }
        Ok(())
    }

    pub fn add_shared_path(&mut self, path: PathBuf) -> bool {
        let normalized = canonicalize_clean(path);
        let entry = if normalized.is_dir() {
            SharedEntry::Folder { path: normalized }
        } else if normalized.is_file() {
            SharedEntry::File { path: normalized }
        } else {
            return false;
        };

        if self
            .shared_entries
            .iter()
            .any(|existing| existing.path() == entry.path())
        {
            return false;
        }

        self.shared_entries.push(entry);
        true
    }
}

fn canonicalize_clean(path: PathBuf) -> PathBuf {
    let resolved = fs::canonicalize(&path).unwrap_or(path);
    #[cfg(windows)]
    {
        strip_windows_verbatim_prefix(resolved)
    }
    #[cfg(not(windows))]
    {
        resolved
    }
}

#[cfg(any(windows, test))]
fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(local) = raw.strip_prefix(r"\\?\") {
        return PathBuf::from(local);
    }
    path
}

fn hostname_or_default() -> String {
    if let Ok(name) = std::env::var("HOSTNAME")
        && !name.trim().is_empty()
    {
        return name.trim().to_string();
    }
    if let Ok(name) = std::env::var("COMPUTERNAME")
        && !name.trim().is_empty()
    {
        return name.trim().to_string();
    }
    if let Ok(raw) = fs::read_to_string("/etc/hostname") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "Desktop".to_string()
}

fn macos_bundle_parent_dir(exe_path: &Path) -> Option<&Path> {
    let macos_dir = exe_path.parent()?;
    if macos_dir.file_name() != Some(std::ffi::OsStr::new("MacOS")) {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name() != Some(std::ffi::OsStr::new("Contents")) {
        return None;
    }
    let bundle_dir = contents_dir.parent()?;
    let is_app = bundle_dir
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
    is_app.then(|| bundle_dir.parent()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_config_json() {
        let mut cfg = AppConfig::default();
        cfg.shared_entries.push(SharedEntry::Folder {
            path: PathBuf::from("/tmp/videos"),
        });
        cfg.shared_entries.push(SharedEntry::File {
            path: PathBuf::from("/tmp/movie.mkv"),
        });

        let raw = serde_json::to_string_pretty(&cfg).expect("serialize");
        let parsed: AppConfig = serde_json::from_str(&raw).expect("deserialize");

        assert_eq!(parsed.server_uuid, cfg.server_uuid);
        assert_eq!(parsed.shared_entries, cfg.shared_entries);
        assert_eq!(parsed.http_port, 8200);
        assert!(!parsed.manual_port);
        assert!(!parsed.dark_mode);
        assert!(parsed.rounded_corners);
        assert!(!parsed.prevent_sleep);
        assert!((parsed.ui_scale - 1.0).abs() < f32::EPSILON);

        // Missing `dark_mode` / `ui_scale` / `prevent_sleep` / `manual_port` in older config files fall back to defaults
        let legacy: AppConfig =
            AppConfig::from_json_str(r#"{"server_name":"Old","http_port":8200}"#).expect("legacy");
        assert!(!legacy.dark_mode);
        assert!(legacy.rounded_corners);
        assert!(!legacy.manual_port);
        assert!(!legacy.prevent_sleep);
        assert!((legacy.ui_scale - 1.0).abs() < f32::EPSILON);

        // Older config with a custom non-default port treats it as manually configured
        let legacy_custom =
            AppConfig::from_json_str(r#"{"server_name":"Old","http_port":9000}"#).expect("custom");
        assert_eq!(legacy_custom.http_port, 9000);
        assert!(legacy_custom.manual_port);

        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\C:\Media\Movies")),
            PathBuf::from(r"C:\Media\Movies")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\UNC\nas\share")),
            PathBuf::from(r"\\nas\share")
        );

        let appimage_dir =
            std::env::temp_dir().join(format!("rustdlna_appimage_{}", std::process::id()));
        let _ = fs::remove_dir_all(&appimage_dir);
        fs::create_dir_all(&appimage_dir).unwrap();
        let portable_cfg = appimage_dir.join(PORTABLE_CONFIG_FILE);
        fs::write(&portable_cfg, "{}").unwrap();
        let fake_appimage = appimage_dir.join("RustDLNA_v2_Linux_x86_64.AppImage");
        let fake_mount_exe = Path::new("/tmp/.mount_RustDLNA/usr/bin/rustdlna");
        assert_eq!(
            AppConfig::resolve_config_path_from(Some(&fake_appimage), Some(fake_mount_exe)),
            portable_cfg
        );
        let _ = fs::remove_dir_all(&appimage_dir);

        let mac_usb_dir =
            std::env::temp_dir().join(format!("rustdlna_macos_{}", std::process::id()));
        let _ = fs::remove_dir_all(&mac_usb_dir);
        let fake_mac_exe = mac_usb_dir.join("RustDLNA.app/Contents/MacOS/rustdlna");
        fs::create_dir_all(fake_mac_exe.parent().unwrap()).unwrap();
        let mac_portable_cfg = mac_usb_dir.join(PORTABLE_CONFIG_FILE);
        fs::write(&mac_portable_cfg, "{}").unwrap();
        assert_eq!(
            AppConfig::resolve_config_path_from(None, Some(&fake_mac_exe)),
            mac_portable_cfg
        );
        let _ = fs::remove_dir_all(&mac_usb_dir);
    }
}
