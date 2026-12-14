mod theme;
pub mod tray;
mod widgets;

use crate::config::{AppConfig, MediaFilters};
use crate::dlna::DlnaManager;
use crate::dlna::net::{LanInterface, list_lan_interfaces};
use crate::gui::theme::{Palette, apply_egui_visuals};
use crate::gui::tray::{TrayAction, TrayController};
use crate::gui::widgets::{
    AppTab, BadgeTone, dashed_rect, handle_borderless_resize, inset_panel, paint_dot_grid,
    primary_button, secondary_button, segmented_tabs, small_secondary_button, small_success_button,
    static_tag, status_badge, success_button, surface_card, toggle_switch, window_titlebar,
};
use crate::instance::SingleInstance;
use crate::library::ChildRef;
use crate::library::mime::{MediaKind, PICKER_MEDIA_EXTENSIONS};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Sense, Stroke, StrokeKind,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const SUPPORTED_FORMATS_SHORT: &str =
    "MP4, MKV, AVI, MOV, WebM, TS · MP3, FLAC, WAV, AAC · JPG, PNG · Subtitles: SRT, VTT, ASS";

enum PickerResult {
    Folders(Vec<PathBuf>),
    Files(Vec<PathBuf>),
}

#[derive(Clone)]
enum TreeChildView {
    Folder {
        id: String,
        title: String,
        item_count: usize,
    },
    File {
        filename: String,
        path: PathBuf,
        kind: MediaKind,
        size_bytes: u64,
        sub_names: Vec<String>,
    },
}

struct LibraryViewSnapshot {
    entry_node_ids: Vec<Option<String>>,
    expanded_children: HashMap<String, Vec<TreeChildView>>,
    single_file_info: HashMap<String, (MediaKind, u64, Vec<String>)>,
}

pub struct RustDlnaApp {
    config: AppConfig,
    config_path: PathBuf,
    dlna: Arc<DlnaManager>,
    single_instance: SingleInstance,
    tray: TrayController,
    hide_supported: bool,
    window_visible: bool,
    quitting: bool,
    active_tab: AppTab,
    palette: Palette,
    expanded_nodes: HashSet<String>,
    snapshot_rev: u64,
    cached_snapshot: Option<(u32, u64, Rc<LibraryViewSnapshot>)>,
    cached_log_rev: u64,
    cached_logs: Vec<String>,
    last_log_prune: Instant,
    port_input: String,
    port_edited: bool,
    interfaces: Vec<LanInterface>,
    settings_dirty: bool,
    copied_feedback: Option<(&'static str, Instant)>,
    picker_tx: mpsc::Sender<PickerResult>,
    picker_rx: mpsc::Receiver<PickerResult>,
}

impl RustDlnaApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut config: AppConfig,
        config_path: PathBuf,
        dlna: Arc<DlnaManager>,
        single_instance: SingleInstance,
    ) -> Self {
        let egui_ctx = cc.egui_ctx.clone();
        dlna.telemetry
            .set_repaint_callback(Arc::new(move || egui_ctx.request_repaint()));

        // Ensure all supported media types remain active since per-type toggles were removed.
        config.media_filters = MediaFilters::default();

        let palette = Palette::from_dark_mode(config.dark_mode);
        apply_egui_visuals(&cc.egui_ctx, &palette);
        cc.egui_ctx.set_zoom_factor(config.ui_scale);

        let tray = TrayController::init_with_telemetry(dlna.telemetry.clone());
        let hide_supported = supports_window_hide(cc);
        let port_input = config.http_port.to_string();
        let interfaces = list_lan_interfaces();

        dlna.trigger_rescan(&config);
        dlna.update_watcher(&config);
        if config.auto_start_server {
            dlna.start(&config);
        }

        let (picker_tx, picker_rx) = mpsc::channel();

        Self {
            config,
            config_path,
            dlna,
            single_instance,
            tray,
            hide_supported,
            window_visible: true,
            quitting: false,
            active_tab: AppTab::Library,
            palette,
            expanded_nodes: HashSet::new(),
            snapshot_rev: 0,
            cached_snapshot: None,
            cached_log_rev: u64::MAX,
            cached_logs: Vec::new(),
            last_log_prune: Instant::now(),
            port_input,
            port_edited: false,
            interfaces,
            settings_dirty: false,
            copied_feedback: None,
            picker_tx,
            picker_rx,
        }
    }

    fn is_copied(&mut self, key: &'static str, ctx: &egui::Context) -> bool {
        if let Some((active_key, at)) = self.copied_feedback {
            let elapsed = at.elapsed();
            if elapsed < Duration::from_millis(1600) {
                if active_key == key {
                    let remaining = Duration::from_millis(1600)
                        .saturating_sub(elapsed)
                        .saturating_add(Duration::from_millis(16));
                    ctx.request_repaint_after(remaining);
                    return true;
                }
                return false;
            }
            self.copied_feedback = None;
        }
        false
    }

    fn trigger_copy(&mut self, ctx: &egui::Context, key: &'static str, text: String) {
        ctx.copy_text(text);
        self.copied_feedback = Some((key, Instant::now()));
        ctx.request_repaint_after(Duration::from_millis(1616));
    }

    fn save_config(&self) {
        if let Err(err) = self.config.save(&self.config_path) {
            self.dlna.telemetry.set_error(Some(err));
        }
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut added = false;
        for path in paths {
            if self.config.add_shared_path(path) {
                added = true;
            }
        }
        if added {
            self.snapshot_rev = self.snapshot_rev.wrapping_add(1);
            self.save_config();
            self.dlna.trigger_rescan(&self.config);
            self.dlna.update_watcher(&self.config);
        }
    }

    fn outer_corner_radius(&self, ctx: &egui::Context) -> u8 {
        #[cfg(target_os = "linux")]
        {
            let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            if self.config.rounded_corners && !is_maximized {
                15
            } else {
                0
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = ctx;
            0
        }
    }

    fn handle_picker_and_tray(&mut self, ctx: &egui::Context) {
        if self.single_instance.take_show_requested() {
            if self.hide_supported {
                self.window_visible = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        while let Ok(res) = self.picker_rx.try_recv() {
            match res {
                PickerResult::Folders(paths) | PickerResult::Files(paths) => {
                    self.add_paths(paths);
                }
            }
        }

        while let Some(action) = self.tray.try_recv() {
            match action {
                TrayAction::ToggleWindow => {
                    if self.hide_supported {
                        self.window_visible = !self.window_visible;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(self.window_visible));
                        if self.window_visible {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        }
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                TrayAction::ToggleServer => {
                    if self.dlna.telemetry.running.load(Ordering::SeqCst) {
                        self.dlna.stop();
                    } else {
                        self.apply_port_input();
                        self.dlna.start(&self.config);
                    }
                }
                TrayAction::Rescan => {
                    self.dlna.trigger_rescan(&self.config);
                }
                TrayAction::Quit => {
                    self.quitting = true;
                    self.dlna.stop();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn apply_port_input(&mut self) {
        if self.port_edited {
            if let Ok(port) = self.port_input.trim().parse::<u16>()
                && port >= 1024
            {
                self.config.http_port = port;
                self.config.manual_port = true;
            } else {
                self.port_input = self.config.http_port.to_string();
            }
            self.port_edited = false;
        }
        self.save_config();
        self.settings_dirty = false;
    }

    fn spawn_folder_picker(&self, ctx: &egui::Context) {
        let tx = self.picker_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if let Some(folders) = rfd::FileDialog::new()
                .set_title("Select Media Folders to Share")
                .pick_folders()
            {
                let _ = tx.send(PickerResult::Folders(folders));
                ctx.request_repaint();
            }
        });
    }

    fn spawn_file_picker(&self, ctx: &egui::Context) {
        let tx = self.picker_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if let Some(files) = rfd::FileDialog::new()
                .set_title("Select Media Files to Share")
                .add_filter("Media Files", PICKER_MEDIA_EXTENSIONS)
                .pick_files()
            {
                let _ = tx.send(PickerResult::Files(files));
                ctx.request_repaint();
            }
        });
    }

    fn library_snapshot(&mut self) -> Rc<LibraryViewSnapshot> {
        let lib = self
            .dlna
            .library
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let update_id = lib.system_update_id;
        if let Some((cached_uid, cached_rev, ref snap)) = self.cached_snapshot
            && cached_uid == update_id
            && cached_rev == self.snapshot_rev
        {
            return Rc::clone(snap);
        }

        let entry_node_ids = lib.entry_node_ids.clone();
        let mut expanded_children = HashMap::new();
        let mut single_file_info = HashMap::new();

        for cid in &self.expanded_nodes {
            if let Some(container) = lib.containers.get(cid) {
                let mut children_vec = Vec::with_capacity(container.children.len());
                for child_ref in &container.children {
                    match child_ref {
                        ChildRef::Container(sub_id) => {
                            if let Some(sub) = lib.containers.get(sub_id) {
                                children_vec.push(TreeChildView::Folder {
                                    id: sub.id.clone(),
                                    title: sub.title.clone(),
                                    item_count: sub.children.len(),
                                });
                            }
                        }
                        ChildRef::Item(item_id) => {
                            if let Some(item) = lib.items.get(item_id) {
                                children_vec.push(TreeChildView::File {
                                    filename: item.filename.clone(),
                                    path: item.path.clone(),
                                    kind: item.info.kind,
                                    size_bytes: item.size_bytes,
                                    sub_names: item
                                        .subtitles
                                        .iter()
                                        .map(|s| s.filename.clone())
                                        .collect(),
                                });
                            }
                        }
                    }
                }
                expanded_children.insert(cid.clone(), children_vec);
            }
        }

        for id in entry_node_ids.iter().flatten() {
            if let Some(item) = lib.items.get(id) {
                single_file_info.insert(
                    id.clone(),
                    (
                        item.info.kind,
                        item.size_bytes,
                        item.subtitles.iter().map(|s| s.filename.clone()).collect(),
                    ),
                );
            }
        }

        let snap = Rc::new(LibraryViewSnapshot {
            entry_node_ids,
            expanded_children,
            single_file_info,
        });
        self.cached_snapshot = Some((update_id, self.snapshot_rev, Rc::clone(&snap)));
        snap
    }

    fn render_folder_children(
        ui: &mut egui::Ui,
        p: Palette,
        expanded_nodes: &mut HashSet<String>,
        snapshot_rev: &mut u64,
        snapshot: &LibraryViewSnapshot,
        container_id: &str,
        depth: usize,
    ) {
        let Some(children) = snapshot.expanded_children.get(container_id) else {
            return;
        };

        ui.indent(format!("tree_{container_id}_{depth}"), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if children.is_empty() {
                ui.label(
                    egui::RichText::new("No supported media files inside this folder.")
                        .color(p.text_muted)
                        .small(),
                );
                return;
            }

            for child in children {
                match child {
                    TreeChildView::Folder {
                        id,
                        title,
                        item_count,
                    } => {
                        let is_open = expanded_nodes.contains(id);
                        let arrow = if is_open { "v" } else { ">" };
                        let row_resp = egui::Frame::NONE
                            .fill(p.bg_surface)
                            .corner_radius(CornerRadius::same(4))
                            .stroke(Stroke::new(1.0, p.border_default))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                egui::Sides::new()
                                    .shrink_left()
                                    .truncate()
                                    .height(24.0)
                                    .show(
                                        ui,
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(arrow)
                                                    .monospace()
                                                    .color(p.accent_primary)
                                                    .strong(),
                                            );
                                            static_tag(ui, &p, "DIR");
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(title)
                                                        .color(p.text_primary)
                                                        .strong(),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(title);
                                        },
                                        |ui| {
                                            let count_txt = if *item_count == 1 {
                                                "1 entry".to_string()
                                            } else {
                                                format!("{item_count} entries")
                                            };
                                            static_tag(ui, &p, &count_txt);
                                        },
                                    );
                            })
                            .response
                            .interact(Sense::click());

                        if row_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if row_resp.clicked() {
                            if is_open {
                                expanded_nodes.remove(id);
                            } else {
                                expanded_nodes.insert(id.clone());
                            }
                            *snapshot_rev = snapshot_rev.wrapping_add(1);
                        }

                        if is_open {
                            Self::render_folder_children(
                                ui,
                                p,
                                expanded_nodes,
                                snapshot_rev,
                                snapshot,
                                id,
                                depth + 1,
                            );
                        }
                    }
                    TreeChildView::File {
                        filename,
                        path,
                        kind,
                        size_bytes,
                        sub_names,
                    } => {
                        let (kind_label, kind_tone) = match kind {
                            MediaKind::Video => ("VID", BadgeTone::Info),
                            MediaKind::Audio => ("AUD", BadgeTone::Success),
                            MediaKind::Image => ("IMG", BadgeTone::Neutral),
                        };

                        egui::Frame::NONE
                            .fill(p.bg_surface)
                            .corner_radius(CornerRadius::same(4))
                            .stroke(Stroke::new(1.0, p.border_default))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                egui::Sides::new()
                                    .shrink_left()
                                    .truncate()
                                    .height(24.0)
                                    .show(
                                        ui,
                                        |ui| {
                                            status_badge(ui, &p, kind_tone, kind_label, false);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(filename)
                                                        .color(p.text_secondary),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(path.display().to_string());
                                        },
                                        |ui| {
                                            static_tag(ui, &p, &format_bytes(*size_bytes));
                                            if !sub_names.is_empty() {
                                                let sub_badge = if sub_names.len() == 1 {
                                                    "+SUB".to_string()
                                                } else {
                                                    format!("+{} SUB", sub_names.len())
                                                };
                                                let sub_resp = ui
                                                    .scope(|ui| {
                                                        status_badge(
                                                            ui,
                                                            &p,
                                                            BadgeTone::Success,
                                                            &sub_badge,
                                                            false,
                                                        );
                                                    })
                                                    .response;
                                                sub_resp.on_hover_text(sub_names.join("\n"));
                                            }
                                        },
                                    );
                            });
                    }
                }
            }
        });
    }

    fn render_library_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        counts: &crate::state::LibraryCounts,
        active_streams_len: usize,
    ) {
        let p = self.palette;
        let snapshot = self.library_snapshot();

        // Shared Folders & Files Card
        surface_card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Shared Folders & Files")
                        .strong()
                        .size(15.0)
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, &p, "+ Add File").clicked() {
                        self.spawn_file_picker(ctx);
                    }
                    if primary_button(ui, &p, "+ Add Folder").clicked() {
                        self.spawn_folder_picker(ctx);
                    }
                });
            });

            ui.add_space(6.0);

            if self.config.shared_entries.is_empty() {
                let drop_h = (ui.available_height() - 62.0).max(170.0);
                let desired = egui::vec2(ui.available_width(), drop_h.min(240.0));
                let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
                let fill = if resp.hovered() {
                    p.accent_primary_glow
                } else {
                    p.bg_subtle
                };
                let stroke_color = if resp.hovered() {
                    p.accent_primary
                } else {
                    p.border_strong
                };
                ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
                dashed_rect(
                    ui.painter(),
                    rect.shrink(1.0),
                    Stroke::new(1.5, stroke_color),
                );

                let text_rect = rect.shrink2(egui::vec2(16.0, 20.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
                    ui.vertical_centered(|ui| {
                        let extra_top = ((text_rect.height() - 74.0) * 0.5).max(0.0);
                        ui.add_space(extra_top);
                        let primary_drop_msg = if self.hide_supported {
                            "Drop folders or media files here"
                        } else {
                            "Press Ctrl+V to paste paths or click to browse"
                        };
                        ui.label(
                            egui::RichText::new(primary_drop_msg)
                                .size(14.5)
                                .color(p.text_primary),
                        );
                        ui.label(
                            egui::RichText::new("or click here to browse for a folder")
                                .monospace()
                                .size(12.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(SUPPORTED_FORMATS_SHORT)
                                    .size(11.5)
                                    .color(p.text_muted),
                            )
                            .wrap(),
                        );
                    });
                });

                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.spawn_folder_picker(ctx);
                }
            } else {
                let list_h = (ui.available_height() - 122.0).max(140.0);
                egui::ScrollArea::vertical()
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        let mut remove_idx: Option<usize> = None;

                        for (idx, entry) in self.config.shared_entries.iter().enumerate() {
                            let path = entry.path();
                            let exists = path.exists();
                            let count = counts.entry_counts.get(idx).copied().unwrap_or(0);
                            let node_id =
                                snapshot.entry_node_ids.get(idx).and_then(|o| o.as_deref());
                            let is_folder = entry.is_folder();
                            let is_open = is_folder
                                && node_id.is_some_and(|id| self.expanded_nodes.contains(id));

                            let mut row_clicked = false;
                            egui::Frame::NONE
                                .fill(p.bg_subtle)
                                .corner_radius(CornerRadius::same(4))
                                .stroke(Stroke::new(
                                    1.0,
                                    if is_open {
                                        p.border_strong
                                    } else {
                                        p.border_default
                                    },
                                ))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    egui::Sides::new()
                                        .shrink_left()
                                        .truncate()
                                        .height(24.0)
                                        .show(
                                            ui,
                                            |ui| {
                                                let click_rect = ui.max_rect();
                                                if is_folder {
                                                    let arrow = if is_open { "v" } else { ">" };
                                                    ui.label(
                                                        egui::RichText::new(arrow)
                                                            .monospace()
                                                            .color(p.accent_primary)
                                                            .strong(),
                                                    );
                                                }

                                                let kind_tag =
                                                    if is_folder { "FOLDER" } else { "FILE" };
                                                static_tag(ui, &p, kind_tag);

                                                let name = path
                                                    .file_name()
                                                    .map(|n| n.to_string_lossy().into_owned())
                                                    .unwrap_or_else(|| path.display().to_string());

                                                let name_label = ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(name)
                                                            .color(p.text_primary)
                                                            .strong(),
                                                    )
                                                    .truncate(),
                                                );

                                                if is_folder {
                                                    let click_resp = ui
                                                        .interact(
                                                            click_rect,
                                                            ui.scope_id().with(("folder_row", idx)),
                                                            Sense::click(),
                                                        )
                                                        .on_hover_text(path.display().to_string());
                                                    if click_resp.hovered() {
                                                        ctx.set_cursor_icon(
                                                            egui::CursorIcon::PointingHand,
                                                        );
                                                    }
                                                    if click_resp.clicked() {
                                                        row_clicked = true;
                                                    }
                                                } else {
                                                    name_label
                                                        .on_hover_text(path.display().to_string());
                                                }
                                            },
                                            |ui| {
                                                if small_secondary_button(ui, &p, "Remove")
                                                    .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                                if exists {
                                                    if is_folder {
                                                        let item_label = if count == 1 {
                                                            "1 item".to_string()
                                                        } else {
                                                            format!("{count} items")
                                                        };
                                                        static_tag(ui, &p, &item_label);
                                                    } else if let Some(id) = node_id
                                                        && let Some((_, size_bytes, subs)) =
                                                            snapshot.single_file_info.get(id)
                                                    {
                                                        static_tag(
                                                            ui,
                                                            &p,
                                                            &format_bytes(*size_bytes),
                                                        );
                                                        if !subs.is_empty() {
                                                            let sub_lbl = if subs.len() == 1 {
                                                                "+SUB".to_string()
                                                            } else {
                                                                format!("+{} SUB", subs.len())
                                                            };
                                                            status_badge(
                                                                ui,
                                                                &p,
                                                                BadgeTone::Success,
                                                                &sub_lbl,
                                                                false,
                                                            );
                                                        }
                                                    }
                                                } else {
                                                    status_badge(
                                                        ui,
                                                        &p,
                                                        BadgeTone::Error,
                                                        "MISSING",
                                                        false,
                                                    );
                                                }
                                            },
                                        );
                                });

                            if row_clicked
                                && remove_idx != Some(idx)
                                && let Some(cid) = node_id
                            {
                                if is_open {
                                    self.expanded_nodes.remove(cid);
                                } else {
                                    self.expanded_nodes.insert(cid.to_string());
                                }
                                self.snapshot_rev = self.snapshot_rev.wrapping_add(1);
                            }

                            if is_open && let Some(cid) = node_id {
                                Self::render_folder_children(
                                    ui,
                                    p,
                                    &mut self.expanded_nodes,
                                    &mut self.snapshot_rev,
                                    &snapshot,
                                    cid,
                                    0,
                                );
                            }
                        }

                        if let Some(idx) = remove_idx {
                            self.config.shared_entries.remove(idx);
                            self.snapshot_rev = self.snapshot_rev.wrapping_add(1);
                            self.save_config();
                            self.dlna.trigger_rescan(&self.config);
                            self.dlna.update_watcher(&self.config);
                        }
                    });

                ui.add_space(6.0);

                // Compact dropzone footer showing supported formats (wrapped cleanly)
                let (drop_rect, _) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), Sense::hover());
                ui.painter()
                    .rect_filled(drop_rect, CornerRadius::same(4), p.bg_subtle);
                dashed_rect(
                    ui.painter(),
                    drop_rect.shrink(1.0),
                    Stroke::new(1.0, p.border_strong),
                );
                let inner_drop = drop_rect.shrink2(egui::vec2(12.0, 7.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner_drop), |ui| {
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            egui::RichText::new("Drop folders or media files anywhere to add")
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(SUPPORTED_FORMATS_SHORT)
                                    .size(11.0)
                                    .color(p.text_muted),
                            )
                            .wrap(),
                        );
                    });
                });
            }
        });

        // Library Summary Strip
        ui.horizontal_wrapped(|ui| {
            static_tag(ui, &p, &format!("Videos: {}", counts.videos));
            static_tag(ui, &p, &format!("Audio: {}", counts.audio));
            static_tag(ui, &p, &format!("Images: {}", counts.images));
            static_tag(ui, &p, &format!("Subtitles: {}", counts.subtitles));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tone = if active_streams_len > 0 {
                    BadgeTone::Success
                } else {
                    BadgeTone::Neutral
                };
                status_badge(
                    ui,
                    &p,
                    tone,
                    &format!("Streams: {active_streams_len}"),
                    active_streams_len > 0,
                );
            });
        });
    }

    fn render_settings_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        is_running: bool,
        bound_port: u16,
        active_ips: &[std::net::Ipv4Addr],
    ) {
        let p = self.palette;

        surface_card(ui, &p, |ui| {
            ui.label(
                egui::RichText::new("Server Configuration")
                    .strong()
                    .size(15.0)
                    .color(p.text_primary),
            );
            ui.add_space(4.0);

            egui::Grid::new("server_settings_grid")
                .num_columns(2)
                .spacing([14.0, 10.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Server Address").color(p.text_secondary));
                    let url_copied = self.is_copied("server_url", ctx);
                    ui.horizontal(|ui| {
                        if is_running && let Some(ip) = active_ips.first() {
                            let base_url = format!("http://{ip}:{bound_port}");
                            let device_url = format!("{base_url}/device.xml");
                            static_tag(ui, &p, &base_url);
                            let clicked = if url_copied {
                                small_success_button(ui, &p, "Copied!").clicked()
                            } else {
                                small_secondary_button(ui, &p, "Copy URL").clicked()
                            };
                            if clicked {
                                self.trigger_copy(ctx, "server_url", device_url);
                            }
                        } else {
                            static_tag(ui, &p, "Not running");
                        }
                    });
                    ui.end_row();

                    ui.label(egui::RichText::new("Server Name").color(p.text_secondary));
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.config.server_name)
                                .desired_width(260.0),
                        )
                        .changed()
                    {
                        self.settings_dirty = true;
                        self.save_config();
                    }
                    ui.end_row();

                    ui.label(egui::RichText::new("HTTP Port").color(p.text_secondary));
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.port_input)
                                    .desired_width(90.0),
                            )
                            .changed()
                        {
                            self.port_edited = true;
                            self.settings_dirty = true;
                        }
                        if self.config.manual_port || self.port_edited {
                            if small_secondary_button(ui, &p, "Auto").clicked() {
                                self.config.http_port = 8200;
                                self.config.manual_port = false;
                                self.port_input = "8200".to_string();
                                self.port_edited = false;
                                self.settings_dirty = true;
                                self.save_config();
                            }
                        } else if is_running
                            && bound_port != 0
                            && bound_port != self.config.http_port
                        {
                            static_tag(ui, &p, &format!("Using {bound_port}"));
                        } else {
                            ui.label(
                                egui::RichText::new("Auto if in use")
                                    .color(p.text_muted)
                                    .small(),
                            );
                        }
                    });
                    ui.end_row();

                    ui.label(egui::RichText::new("Network Interface").color(p.text_secondary));
                    let current_label = self
                        .config
                        .bind_interface
                        .clone()
                        .unwrap_or_else(|| "Auto (LAN)".to_string());
                    egui::ComboBox::from_id_salt("iface_combo")
                        .width(260.0)
                        .selected_text(current_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut self.config.bind_interface,
                                    None,
                                    "Auto (LAN)",
                                )
                                .changed()
                            {
                                self.settings_dirty = true;
                                self.save_config();
                            }
                            for iface in &self.interfaces {
                                let label = format!("{} ({})", iface.name, iface.ip);
                                if ui
                                    .selectable_value(
                                        &mut self.config.bind_interface,
                                        Some(iface.name.clone()),
                                        label,
                                    )
                                    .changed()
                                {
                                    self.settings_dirty = true;
                                    self.save_config();
                                }
                            }
                        });
                    ui.end_row();
                });

            if self.settings_dirty {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, &p, "Apply & Restart Server").clicked() {
                        self.apply_port_input();
                        self.dlna.start(&self.config);
                    }
                    ui.label(
                        egui::RichText::new("Restart server to apply updated settings")
                            .color(p.accent_primary)
                            .small(),
                    );
                });
            }
        });

        surface_card(ui, &p, |ui| {
            ui.label(
                egui::RichText::new("Behavior")
                    .strong()
                    .size(15.0)
                    .color(p.text_primary),
            );
            ui.add_space(4.0);

            if toggle_switch(
                ui,
                &p,
                &mut self.config.auto_start_server,
                true,
                "Auto-start server on launch",
            )
            .changed()
            {
                self.save_config();
            }

            ui.add_space(4.0);

            if toggle_switch(
                ui,
                &p,
                &mut self.config.prevent_sleep,
                true,
                "Prevent sleep while server is running",
            )
            .changed()
            {
                self.save_config();
                self.dlna.update_prevent_sleep(self.config.prevent_sleep);
            }

            ui.add_space(4.0);

            let can_minimize_to_tray = self.hide_supported && self.tray.is_available();
            let tray_resp = toggle_switch(
                ui,
                &p,
                &mut self.config.minimize_to_tray,
                can_minimize_to_tray,
                "Minimize to tray on close",
            );
            if tray_resp.changed() {
                self.save_config();
            }
            if !self.hide_supported {
                ui.label(
                    egui::RichText::new(
                        "Unavailable on Wayland (closing the window exits the app).",
                    )
                    .color(p.text_muted)
                    .small(),
                );
            } else if !self.tray.is_available() {
                ui.label(
                    egui::RichText::new("No system tray service detected in this session.")
                        .color(p.text_muted)
                        .small(),
                );
            }

            #[cfg(target_os = "linux")]
            {
                ui.add_space(4.0);
                if toggle_switch(
                    ui,
                    &p,
                    &mut self.config.rounded_corners,
                    true,
                    "Rounded window corners",
                )
                .changed()
                {
                    self.save_config();
                }
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("UI Scale").color(p.text_secondary));
                ui.add_space(8.0);

                let mut new_scale = None;
                if small_secondary_button(ui, &p, "-").clicked() {
                    new_scale = Some((self.config.ui_scale - 0.05).clamp(0.75, 1.75));
                }

                let pct_label = format!("{:.0}%", self.config.ui_scale * 100.0);
                egui::ComboBox::from_id_salt("ui_scale_combo")
                    .width(96.0)
                    .selected_text(pct_label)
                    .show_ui(ui, |ui| {
                        for preset in [0.80_f32, 0.90, 1.00, 1.10, 1.25, 1.50] {
                            let label = if (preset - 1.0).abs() < 0.01 {
                                "100% (Default)".to_string()
                            } else {
                                format!("{:.0}%", preset * 100.0)
                            };
                            let selected = (self.config.ui_scale - preset).abs() < 0.01;
                            if ui.selectable_label(selected, label).clicked() {
                                new_scale = Some(preset);
                            }
                        }
                    });

                if small_secondary_button(ui, &p, "+").clicked() {
                    new_scale = Some((self.config.ui_scale + 0.05).clamp(0.75, 1.75));
                }

                if (self.config.ui_scale - 1.0).abs() >= 0.01
                    && small_secondary_button(ui, &p, "Reset").clicked()
                {
                    new_scale = Some(1.0);
                }

                if let Some(scale) = new_scale {
                    let rounded = (scale * 100.0).round() / 100.0;
                    self.config.ui_scale = rounded.clamp(0.75, 1.75);
                    ctx.set_zoom_factor(self.config.ui_scale);
                    self.save_config();
                }
            });
        });
    }

    fn render_activity_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        active_streams: &[crate::state::ActiveStream],
    ) {
        let p = self.palette;

        let current_rev = self.dlna.telemetry.log_revision();
        if current_rev != self.cached_log_rev
            || self.last_log_prune.elapsed() >= Duration::from_secs(5)
        {
            let (rev, lines) = self.dlna.telemetry.recent_log_lines();
            self.cached_log_rev = rev;
            self.cached_logs = lines;
            self.last_log_prune = Instant::now();
        }
        if !self.cached_logs.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(5));
        }

        surface_card(ui, &p, |ui| {
            egui::Sides::new().height(24.0).show(
                ui,
                |ui| {
                    ui.label(
                        egui::RichText::new("Active Streams")
                            .strong()
                            .size(15.0)
                            .color(p.text_primary),
                    );
                },
                |ui| {
                    let tone = if active_streams.is_empty() {
                        BadgeTone::Neutral
                    } else {
                        BadgeTone::Success
                    };
                    status_badge(
                        ui,
                        &p,
                        tone,
                        &format!("{} active", active_streams.len()),
                        !active_streams.is_empty(),
                    );
                },
            );
            ui.add_space(4.0);

            if active_streams.is_empty() {
                ui.label(
                    egui::RichText::new("No devices are currently streaming.").color(p.text_muted),
                );
            } else {
                for s in active_streams {
                    egui::Sides::new()
                        .shrink_left()
                        .truncate()
                        .height(24.0)
                        .show(
                            ui,
                            |ui| {
                                status_badge(ui, &p, BadgeTone::Success, "STREAMING", true);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&s.title)
                                            .color(p.text_primary)
                                            .strong(),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&s.title);
                            },
                            |ui| {
                                static_tag(ui, &p, &s.client_ip);
                            },
                        );
                }
            }
        });

        surface_card(ui, &p, |ui| {
            let mut clear_clicked = false;
            egui::Sides::new().height(24.0).show(
                ui,
                |ui| {
                    ui.label(
                        egui::RichText::new("Activity Log")
                            .strong()
                            .size(15.0)
                            .color(p.text_primary),
                    );
                },
                |ui| {
                    if !self.cached_logs.is_empty()
                        && small_secondary_button(ui, &p, "Clear").clicked()
                    {
                        clear_clicked = true;
                    }
                },
            );
            if clear_clicked {
                self.dlna.telemetry.clear_logs();
                self.cached_logs.clear();
                self.cached_log_rev = self.dlna.telemetry.log_revision();
                self.last_log_prune = Instant::now();
            }
            ui.add_space(4.0);

            let log_h = (ui.available_height() - 34.0).max(160.0);
            inset_panel(ui, &p, |ui| {
                let inner_w = ui.available_width();
                ui.set_max_width(inner_w);
                egui::ScrollArea::vertical()
                    .max_height(log_h)
                    .max_width(inner_w)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        if self.cached_logs.is_empty() {
                            ui.label(
                                egui::RichText::new("No activity logged yet.")
                                    .monospace()
                                    .color(p.text_muted),
                            );
                        } else {
                            for line in &self.cached_logs {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(line)
                                            .monospace()
                                            .size(12.0)
                                            .color(p.text_secondary),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                    });
            });
        });
    }

    fn render_about_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let version = env!("CARGO_PKG_VERSION");
        let github_url = "https://github.com/omwardhanM/RustDLNA";

        let cfg_copied = self.is_copied("config_path", ctx);
        let uuid_copied = self.is_copied("server_uuid", ctx);
        let gh_copied = self.is_copied("github_url", ctx);
        let mut copy_cfg_clicked = false;
        let mut copy_uuid_clicked = false;

        surface_card(ui, &p, |ui| {
            let body_font = egui::TextStyle::Body.resolve(ui.style());
            let mut col0_w = ui
                .painter()
                .layout_no_wrap(
                    "RustDLNA".to_string(),
                    FontId::proportional(16.0),
                    p.text_primary,
                )
                .size()
                .x
                + 6.0;
            for lbl in ["Platform", "Config File", "Server UUID", "Developer"] {
                col0_w = col0_w.max(
                    ui.painter()
                        .layout_no_wrap(lbl.to_string(), body_font.clone(), p.text_muted)
                        .size()
                        .x,
                );
            }

            let col_gap = 22.0;
            ui.horizontal(|ui| {
                let gap = (col_gap - ui.spacing().item_spacing.x).max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(col0_w, 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(
                            egui::RichText::new("RustDLNA")
                                .strong()
                                .size(16.0)
                                .color(p.text_primary),
                        );
                    },
                );
                ui.add_space(gap);
                static_tag(ui, &p, &format!("v{version}"));
                static_tag(ui, &p, "MIT License");
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Lightweight DLNA/UPnP Digital Media Server for local networks.",
                )
                .color(p.text_secondary),
            );
            ui.add_space(8.0);

            egui::Grid::new("about_details_grid")
                .num_columns(2)
                .min_col_width(col0_w)
                .spacing([col_gap, 8.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Platform").color(p.text_muted));
                    ui.label(
                        egui::RichText::new(format!(
                            "{} ({})",
                            std::env::consts::OS,
                            std::env::consts::ARCH
                        ))
                        .monospace()
                        .size(12.5)
                        .color(p.text_primary),
                    );
                    ui.end_row();

                    ui.label(egui::RichText::new("Config File").color(p.text_muted));
                    let cfg_str = self.config_path.display().to_string();
                    egui::Sides::new()
                        .shrink_left()
                        .truncate()
                        .height(24.0)
                        .show(
                            ui,
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&cfg_str)
                                            .monospace()
                                            .size(12.0)
                                            .color(p.text_secondary),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&cfg_str);
                            },
                            |ui| {
                                copy_cfg_clicked = if cfg_copied {
                                    small_success_button(ui, &p, "Copied!").clicked()
                                } else {
                                    small_secondary_button(ui, &p, "Copy").clicked()
                                };
                            },
                        );
                    ui.end_row();

                    ui.label(egui::RichText::new("Server UUID").color(p.text_muted));
                    let uuid_str = self.config.server_uuid.clone();
                    egui::Sides::new()
                        .shrink_left()
                        .truncate()
                        .height(24.0)
                        .show(
                            ui,
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&uuid_str)
                                            .monospace()
                                            .size(12.0)
                                            .color(p.text_secondary),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&uuid_str);
                            },
                            |ui| {
                                copy_uuid_clicked = if uuid_copied {
                                    small_success_button(ui, &p, "Copied!").clicked()
                                } else {
                                    small_secondary_button(ui, &p, "Copy").clicked()
                                };
                            },
                        );
                    ui.end_row();

                    ui.label(egui::RichText::new("Developer").color(p.text_muted));
                    ui.label(
                        egui::RichText::new("Omwardhan Mishra")
                            .size(13.0)
                            .color(p.text_primary),
                    );
                    ui.end_row();
                });

            ui.add_space(8.0);
            let feedback_url = "https://github.com/omwardhanM/RustDLNA/issues/new";
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, &p, "Open GitHub")
                    .on_hover_text(github_url)
                    .clicked()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(github_url));
                }
                let gh_btn = if gh_copied {
                    success_button(ui, &p, "Copied!").clicked()
                } else {
                    secondary_button(ui, &p, "Copy GitHub URL").clicked()
                };
                if gh_btn {
                    self.trigger_copy(ctx, "github_url", github_url.to_string());
                }
                if secondary_button(ui, &p, "Submit Feedback")
                    .on_hover_text(feedback_url)
                    .clicked()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(feedback_url));
                }
            });
        });

        if copy_cfg_clicked {
            let cfg_str = self.config_path.display().to_string();
            self.trigger_copy(ctx, "config_path", cfg_str);
        }
        if copy_uuid_clicked {
            let uuid_str = self.config.server_uuid.clone();
            self.trigger_copy(ctx, "server_uuid", uuid_str);
        }

        surface_card(ui, &p, |ui| {
            ui.label(
                egui::RichText::new("Tips")
                    .strong()
                    .size(15.0)
                    .color(p.text_primary),
            );
            ui.add_space(4.0);
            for line in [
                "Open VLC -> Local Network -> UPnP, or browse directly on your TV.",
                "Place rustdlna.json next to the binary for portable settings.",
            ] {
                ui.label(
                    egui::RichText::new(format!("• {line}"))
                        .color(p.text_secondary)
                        .small(),
                );
            }
        });
    }
}

impl eframe::App for RustDlnaApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_picker_and_tray(ctx);

        let is_running = self.dlna.telemetry.running.load(Ordering::SeqCst);
        let bound_port = *self
            .dlna
            .telemetry
            .bound_port
            .read()
            .unwrap_or_else(|p| p.into_inner());
        // Minimize to tray on close only when supported by display backend (X11/Win/macOS; Wayland cannot hide/unhide)
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.hide_supported
            && self.config.minimize_to_tray
            && self.tray.is_available()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.window_visible = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        if self.active_tab != AppTab::Activity
            && self.last_log_prune.elapsed() >= Duration::from_secs(30)
        {
            self.dlna.telemetry.prune_expired();
            self.last_log_prune = Instant::now();
        }

        self.tray.sync_status(
            is_running,
            bound_port,
            self.window_visible,
            self.hide_supported,
        );
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        #[cfg(target_os = "linux")]
        if self.config.rounded_corners {
            return [0.0, 0.0, 0.0, 0.0];
        }
        self.palette.bg_app.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = self.palette;
        let outer_radius = self.outer_corner_radius(&ctx);

        handle_borderless_resize(&ctx);
        window_titlebar(ui, &p, outer_radius);

        // Handle drag & drop of files or folders onto the window
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|path| !path.as_os_str().is_empty())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_paths(dropped);
        }

        // Handle Ctrl+V paste of file paths / file:// URIs when no text input is focused
        if !ctx.egui_wants_keyboard_input() {
            let pasted_paths: Vec<PathBuf> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|ev| match ev {
                        egui::Event::Paste(text) => Some(parse_pasted_paths(text)),
                        _ => None,
                    })
                    .flatten()
                    .collect()
            });
            if !pasted_paths.is_empty() {
                self.add_paths(pasted_paths);
            }
        }

        let is_running = self.dlna.telemetry.running.load(Ordering::SeqCst);
        let is_scanning = self.dlna.telemetry.scanning.load(Ordering::SeqCst);
        let bound_port = *self
            .dlna
            .telemetry
            .bound_port
            .read()
            .unwrap_or_else(|p| p.into_inner());
        let active_ips = self
            .dlna
            .telemetry
            .active_ips
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let counts = self
            .dlna
            .telemetry
            .counts
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let last_error = self
            .dlna
            .telemetry
            .last_error
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let active_streams = self.dlna.telemetry.active_streams_snapshot();

        let panel_frame = egui::Frame::NONE
            .fill(p.bg_app)
            .corner_radius(CornerRadius {
                nw: 0,
                ne: 0,
                sw: outer_radius,
                se: outer_radius,
            })
            .inner_margin(Margin::same(16));

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                paint_dot_grid(ui.painter(), ui.max_rect(), &p);
                ui.spacing_mut().item_spacing.y = 10.0;

                // 1. Persistent Server Status & Action Bar
                surface_card(ui, &p, |ui| {
                    egui::Sides::new().height(30.0).show(
                        ui,
                        |ui| {
                            ui.label(
                                egui::RichText::new("Media Server")
                                    .size(17.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.add_space(6.0);

                            if is_running {
                                status_badge(ui, &p, BadgeTone::Success, "RUNNING", true);
                            } else {
                                status_badge(ui, &p, BadgeTone::Neutral, "STOPPED", true);
                            }

                            if is_scanning {
                                ui.spinner();
                            }
                        },
                        |ui| {
                            let start_stop_clicked = if is_running {
                                secondary_button(ui, &p, "Stop").clicked()
                            } else {
                                primary_button(ui, &p, "Start").clicked()
                            };
                            if start_stop_clicked {
                                if is_running {
                                    self.dlna.stop();
                                } else {
                                    self.apply_port_input();
                                    self.dlna.start(&self.config);
                                }
                            }

                            if secondary_button(ui, &p, "Refresh").clicked() {
                                self.dlna.trigger_rescan(&self.config);
                            }

                            let theme_label = if self.config.dark_mode {
                                "Light"
                            } else {
                                "Dark"
                            };
                            if secondary_button(ui, &p, theme_label).clicked() {
                                self.config.dark_mode = !self.config.dark_mode;
                                self.palette = Palette::from_dark_mode(self.config.dark_mode);
                                apply_egui_visuals(&ctx, &self.palette);
                                self.save_config();
                            }
                        },
                    );
                });

                // 2. Error Banner (if any)
                if let Some(err) = last_error {
                    egui::Frame::NONE
                        .fill(p.accent_error_glow)
                        .corner_radius(CornerRadius::same(6))
                        .stroke(Stroke::new(1.0, p.accent_error))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(err).color(p.accent_error));
                        });
                }

                // 3. Segmented Navigation Tabs
                let prev_tab = self.active_tab;
                segmented_tabs(ui, &p, &mut self.active_tab, active_streams.len());
                if prev_tab != self.active_tab && self.active_tab == AppTab::Settings {
                    self.interfaces = list_lan_interfaces();
                }

                // 4. Active Tab Content
                egui::ScrollArea::vertical()
                    .id_salt(("tab_scroll", self.active_tab as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        match self.active_tab {
                            AppTab::Library => {
                                self.render_library_tab(ui, &ctx, &counts, active_streams.len());
                            }
                            AppTab::Settings => {
                                self.render_settings_tab(
                                    ui,
                                    &ctx,
                                    is_running,
                                    bound_port,
                                    &active_ips,
                                );
                            }
                            AppTab::Activity => {
                                self.render_activity_tab(ui, &ctx, &active_streams);
                            }
                            AppTab::About => self.render_about_tab(ui, &ctx),
                        }
                    });
            });

        // Subtle outer border around frameless window
        let win_rect = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            ui.scope_id().with("window_frame_border"),
        ))
        .rect_stroke(
            win_rect,
            CornerRadius::same(outer_radius),
            Stroke::new(1.0, p.border_strong),
            StrokeKind::Inside,
        );

        // Drag-and-drop highlight overlay
        if !ctx.input(|i| i.raw.hovered_files.is_empty()) {
            let overlay_id = ui.scope_id().with("drop_overlay");
            let painter =
                ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, overlay_id));
            let scrim = if p.dark_mode {
                Color32::from_rgba_unmultiplied(10, 12, 16, 215)
            } else {
                Color32::from_rgba_unmultiplied(247, 245, 242, 225)
            };
            painter.rect_filled(win_rect, CornerRadius::same(outer_radius), scrim);
            let inner_rect = win_rect.shrink(20.0);
            painter.rect(
                inner_rect,
                CornerRadius::same(8),
                p.accent_primary_glow,
                Stroke::NONE,
                StrokeKind::Inside,
            );
            dashed_rect(&painter, inner_rect, Stroke::new(2.0, p.accent_primary));
            painter.text(
                egui::pos2(win_rect.center().x, win_rect.center().y - 10.0),
                Align2::CENTER_CENTER,
                "Drop folders or media files to share",
                FontId::proportional(19.0),
                p.text_primary,
            );
            painter.text(
                egui::pos2(win_rect.center().x, win_rect.center().y + 16.0),
                Align2::CENTER_CENTER,
                SUPPORTED_FORMATS_SHORT,
                FontId::proportional(12.0),
                p.text_muted,
            );
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.dlna.stop();
        self.tray.shutdown();
        self.single_instance.shutdown();
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn parse_pasted_paths(raw: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "copy" || trimmed == "cut" {
            continue;
        }

        let candidate = if let Some(rest) = trimmed.strip_prefix("file://") {
            let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
            let decoded = percent_encoding::percent_decode_str(path_part)
                .decode_utf8_lossy()
                .into_owned();
            #[cfg(windows)]
            let decoded = strip_windows_file_uri_slash(&decoded);
            PathBuf::from(decoded)
        } else {
            let unquoted = trimmed
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .or_else(|| {
                    trimmed
                        .strip_prefix('\'')
                        .and_then(|s| s.strip_suffix('\''))
                })
                .unwrap_or(trimmed);
            PathBuf::from(unquoted)
        };

        if candidate.exists() && seen.insert(candidate.clone()) {
            out.push(candidate);
        }
    }

    out
}

#[cfg(any(windows, test))]
fn strip_windows_file_uri_slash(path: &str) -> &str {
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        &path[1..]
    } else {
        path
    }
}

fn supports_window_hide(cc: &eframe::CreationContext<'_>) -> bool {
    #[cfg(target_os = "linux")]
    {
        use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
        !matches!(
            cc.display_handle().map(|h| h.as_raw()),
            Ok(RawDisplayHandle::Wayland(_))
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cc;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_pasted_paths, strip_windows_file_uri_slash};
    use std::fs;

    #[test]
    fn parses_pasted_file_uris_and_plain_paths() {
        let base = std::env::temp_dir().join(format!("rustdlna_paste_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let spaced = base.join("Movies and Shows");
        fs::create_dir_all(&spaced).unwrap();
        let file = spaced.join("Demo.mp4");
        fs::write(&file, b"demo").unwrap();

        let dir_uri = format!("file://{}", spaced.to_string_lossy().replace(' ', "%20"));
        let raw = format!(
            "copy\n{dir_uri}\r\n\"{}\"\n/definitely/nonexistent/path/video.mkv\n",
            file.display()
        );
        let parsed = parse_pasted_paths(&raw);
        assert_eq!(parsed, vec![spaced, file]);

        assert_eq!(
            strip_windows_file_uri_slash("/C:/Users/om/Videos"),
            "C:/Users/om/Videos"
        );
        assert_eq!(
            strip_windows_file_uri_slash("/home/om/Videos"),
            "/home/om/Videos"
        );

        let _ = fs::remove_dir_all(&base);
    }
}
