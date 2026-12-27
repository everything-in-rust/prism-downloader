mod bridge;
mod config;
mod manager;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use config::AppConfig;
use eframe::egui::{self, Color32, Pos2, RichText, Rounding, Sense, Stroke, Vec2};
use manager::{DownloadEntry, DownloadManager, DownloadStatus, NewDownloadRequest};

// Restrained precision dark palette (Operate mode)
const BG_APP: Color32 = Color32::from_rgb(11, 15, 23);
const BG_SURFACE: Color32 = Color32::from_rgb(17, 23, 35);
const BG_CONTROL: Color32 = Color32::from_rgb(24, 32, 48);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(33, 44, 64);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 238, 247);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
const TEXT_MUTED: Color32 = Color32::from_rgb(130, 148, 174);
const ACCENT: Color32 = Color32::from_rgb(34, 211, 238);
const ACCENT_INK: Color32 = Color32::from_rgb(6, 36, 48);
const STATUS_OK: Color32 = Color32::from_rgb(52, 211, 153);
const STATUS_WARN: Color32 = Color32::from_rgb(251, 191, 36);
const STATUS_ERR: Color32 = Color32::from_rgb(248, 113, 113);
const STATUS_EXTRACT: Color32 = Color32::from_rgb(167, 139, 250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilterTab {
    All,
    Active,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Setup,
    Autopilot,
    Settings,
}

struct PrismApp {
    _runtime: tokio::runtime::Runtime,
    manager: DownloadManager,
    bridge_online: Arc<AtomicBool>,
    config: AppConfig,
    draft_dir: String,
    url_input: String,
    view: ViewMode,
    tab: FilterTab,
}

impl PrismApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_prism_theme(&cc.egui_ctx);

        let config = AppConfig::load();
        let initial_view = if config.setup_complete {
            ViewMode::Autopilot
        } else {
            ViewMode::Setup
        };
        let draft_dir = config.download_dir.to_string_lossy().to_string();

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to start tokio runtime");
        let handle = runtime.handle().clone();

        let manager = DownloadManager::new(handle.clone(), config.clone());
        let bridge_online = Arc::new(AtomicBool::new(false));
        bridge::spawn_bridge(manager.clone(), &handle, bridge_online.clone());

        Self {
            _runtime: runtime,
            manager,
            bridge_online,
            config,
            draft_dir,
            url_input: String::new(),
            view: initial_view,
            tab: FilterTab::All,
        }
    }

    fn persist_config(&mut self) {
        let dir = PathBuf::from(self.draft_dir.trim());
        if !dir.as_os_str().is_empty() {
            self.config.download_dir = dir;
        }
        self.manager.update_config(self.config.clone());
    }

    fn complete_setup(&mut self) {
        self.config.setup_complete = true;
        self.config.autopilot_enabled = true;
        self.persist_config();
        self.view = ViewMode::Autopilot;
    }

    fn toggle_autopilot(&mut self) {
        self.config.autopilot_enabled = !self.config.autopilot_enabled;
        self.manager.update_config(self.config.clone());
    }

    fn submit_url(&mut self) {
        let url = self.url_input.trim().to_string();
        if url.is_empty() {
            return;
        }
        self.manager.enqueue(NewDownloadRequest {
            url,
            filename: None,
            connections: Some(self.config.connections),
            auto_extract: Some(self.config.auto_extract_zip),
        });
        self.url_input.clear();
    }
}

impl eframe::App for PrismApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let refresh_ms = if self.manager.has_active() { 160 } else { 700 };
        ctx.request_repaint_after(Duration::from_millis(refresh_ms));

        let online = self.bridge_online.load(Ordering::Relaxed);

        if self.view == ViewMode::Setup {
            self.render_setup(ctx, online);
            return;
        }

        // Top navigation bar
        egui::TopBottomPanel::top("prism_topbar")
            .exact_height(52.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_SURFACE)
                    .inner_margin(egui::Margin::symmetric(20.0, 0.0))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    draw_prism_mark(ui, 16.0);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Prism Downloader")
                            .size(15.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let settings_label = if self.view == ViewMode::Settings {
                            "Done"
                        } else {
                            "Settings"
                        };
                        let settings_btn = egui::Button::new(
                            RichText::new(settings_label).size(12.5).color(TEXT_PRIMARY),
                        )
                        .fill(if self.view == ViewMode::Settings {
                            BG_CONTROL
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(68.0, 28.0));

                        if ui.add(settings_btn).clicked() {
                            if self.view == ViewMode::Settings {
                                self.persist_config();
                                self.view = ViewMode::Autopilot;
                            } else {
                                self.draft_dir =
                                    self.config.download_dir.to_string_lossy().to_string();
                                self.view = ViewMode::Settings;
                            }
                        }

                        ui.add_space(10.0);

                        let (auto_text, auto_dot) = if self.config.autopilot_enabled {
                            ("Autopilot on", STATUS_OK)
                        } else {
                            ("Autopilot paused", STATUS_WARN)
                        };
                        let pill = egui::Button::new(
                            RichText::new(auto_text).size(12.5).color(TEXT_PRIMARY),
                        )
                        .fill(BG_CONTROL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(Rounding::same(999.0))
                        .min_size(Vec2::new(124.0, 28.0));

                        let pill_resp = ui.add(pill);
                        // Small status indicator dot inside left side of pill
                        let dot_pos = Pos2::new(pill_resp.rect.left() + 12.0, pill_resp.rect.center().y);
                        ui.painter().circle_filled(dot_pos, 3.5, auto_dot);
                        if pill_resp.clicked() {
                            self.toggle_autopilot();
                        }

                        ui.add_space(10.0);
                        let bridge_label = if online {
                            "Browser linked"
                        } else {
                            "Bridge unavailable"
                        };
                        let bridge_color = if online { TEXT_SECONDARY } else { STATUS_ERR };
                        ui.label(RichText::new(bridge_label).size(12.0).color(bridge_color));
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_APP)
                    .inner_margin(egui::Margin::symmetric(20.0, 18.0)),
            )
            .show(ctx, |ui| match self.view {
                ViewMode::Settings => self.render_settings(ui, online),
                _ => self.render_autopilot(ui),
            });
    }
}

impl PrismApp {
    fn render_setup(&mut self, ctx: &egui::Context, online: bool) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_APP))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let top_pad = ((ui.available_height() - 420.0) * 0.42).max(28.0);
                    ui.add_space(top_pad);

                    egui::Frame::none()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(Rounding::same(12.0))
                        .inner_margin(egui::Margin::same(28.0))
                        .show(ui, |ui| {
                            ui.set_max_width(440.0);
                            ui.set_min_width(400.0);

                            ui.horizontal(|ui| {
                                draw_prism_mark(ui, 20.0);
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Set up Prism once")
                                        .size(22.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                            });

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(
                                    "Choose your defaults below. After this, Prism catches browser downloads and extracts ZIP files automatically.",
                                )
                                .size(13.0)
                                .color(TEXT_SECONDARY),
                            );

                            ui.add_space(20.0);
                            self.render_config_fields(ui);
                            ui.add_space(16.0);

                            let bridge_note = if online {
                                "Local browser bridge is active on 127.0.0.1:41920."
                            } else {
                                "Port 41920 is busy; close any other Prism instance to link your browser."
                            };
                            ui.label(
                                RichText::new(bridge_note)
                                    .size(12.0)
                                    .color(if online { TEXT_MUTED } else { STATUS_ERR }),
                            );

                            ui.add_space(20.0);
                            let cta = egui::Button::new(
                                RichText::new("Turn on Autopilot")
                                    .size(14.0)
                                    .strong()
                                    .color(ACCENT_INK),
                            )
                            .fill(ACCENT)
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(ui.available_width(), 38.0));

                            if ui.add(cta).clicked() {
                                self.complete_setup();
                            }
                        });
                });
            });
    }

    fn render_config_fields(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Download folder")
                .size(12.5)
                .color(TEXT_SECONDARY),
        );
        ui.add_space(4.0);
        ui.add_sized(
            Vec2::new(ui.available_width(), 32.0),
            egui::TextEdit::singleline(&mut self.draft_dir)
                .hint_text("C:\\Users\\You\\Downloads"),
        );

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Parallel connections")
                    .size(12.5)
                    .color(TEXT_SECONDARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::ComboBox::from_id_salt("setup_conn_select")
                    .selected_text(format!("{} streams", self.config.connections))
                    .width(104.0)
                    .show_ui(ui, |ui| {
                        for c in [4, 8, 12, 16] {
                            ui.selectable_value(
                                &mut self.config.connections,
                                c,
                                format!("{c} streams"),
                            );
                        }
                    });
            });
        });

        ui.add_space(12.0);
        ui.checkbox(
            &mut self.config.auto_extract_zip,
            RichText::new("Extract ZIP archives automatically").color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.checkbox(
            &mut self.config.auto_start_on_login,
            RichText::new("Start Prism silently when Windows opens").color(TEXT_PRIMARY),
        );
    }

    fn render_settings(&mut self, ui: &mut egui::Ui, online: bool) {
        ui.set_max_width(520.0);
        ui.label(
            RichText::new("Autopilot settings")
                .size(20.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Changes apply immediately to new browser and manual downloads.")
                .size(13.0)
                .color(TEXT_SECONDARY),
        );

        ui.add_space(20.0);
        self.render_config_fields(ui);

        ui.add_space(20.0);
        ui.separator();
        ui.add_space(14.0);
        ui.label(
            RichText::new("Browser extension")
                .size(13.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Load the extension/ folder once in chrome://extensions (Developer mode -> Load unpacked). It stays synced with your autopilot settings automatically.",
            )
            .size(12.5)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(if online {
                format!("Bridge listening on http://{}", bridge::BRIDGE_ADDR)
            } else {
                format!("Bridge failed to bind {}", bridge::BRIDGE_ADDR)
            })
            .size(12.0)
            .color(if online { STATUS_OK } else { STATUS_ERR }),
        );

        ui.add_space(22.0);
        ui.horizontal(|ui| {
            let save_btn = egui::Button::new(
                RichText::new("Save settings")
                    .size(13.0)
                    .strong()
                    .color(ACCENT_INK),
            )
            .fill(ACCENT)
            .rounding(Rounding::same(7.0))
            .min_size(Vec2::new(124.0, 34.0));

            if ui.add(save_btn).clicked() {
                self.persist_config();
                self.view = ViewMode::Autopilot;
            }

            ui.add_space(8.0);
            if ui.button("Open config folder").clicked() {
                self.manager.open_folder(&AppConfig::config_path());
            }
        });
    }

    fn render_autopilot(&mut self, ui: &mut egui::Ui) {
        // Minimal URL quick-add row
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 122.0).max(220.0);
            let input_resp = ui.add_sized(
                Vec2::new(input_w, 36.0),
                egui::TextEdit::singleline(&mut self.url_input)
                    .margin(egui::Margin::symmetric(12.0, 8.0))
                    .hint_text("Paste a download URL and press Enter"),
            );
            let enter_pressed =
                input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            ui.add_space(8.0);
            let btn = egui::Button::new(
                RichText::new("Download")
                    .size(13.0)
                    .strong()
                    .color(ACCENT_INK),
            )
            .fill(ACCENT)
            .rounding(Rounding::same(7.0))
            .min_size(Vec2::new(112.0, 36.0));

            if ui.add(btn).clicked() || enter_pressed {
                self.submit_url();
            }
        });

        ui.add_space(16.0);

        // Filter bar with subtle underline divider
        let entries = self.manager.snapshot();
        let active_count = entries
            .iter()
            .filter(|e| {
                matches!(
                    e.status,
                    DownloadStatus::Queued | DownloadStatus::Downloading | DownloadStatus::Extracting
                )
            })
            .count();
        let done_count = entries
            .iter()
            .filter(|e| e.status == DownloadStatus::Completed)
            .count();
        let fail_count = entries
            .iter()
            .filter(|e| e.status == DownloadStatus::Failed)
            .count();

        ui.horizontal(|ui| {
            tab_button(ui, &mut self.tab, FilterTab::All, &format!("All ({})", entries.len()));
            tab_button(ui, &mut self.tab, FilterTab::Active, &format!("Active ({active_count})"));
            tab_button(ui, &mut self.tab, FilterTab::Completed, &format!("Completed ({done_count})"));
            tab_button(ui, &mut self.tab, FilterTab::Failed, &format!("Failed ({fail_count})"));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if done_count > 0
                    && ui
                        .add(
                            egui::Button::new(
                                RichText::new("Clear completed")
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            )
                            .fill(Color32::TRANSPARENT)
                            .frame(false),
                        )
                        .clicked()
                {
                    self.manager.clear_completed();
                }
            });
        });

        let sep_rect = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [Pos2::new(sep_rect.left(), sep_rect.top() + 2.0), Pos2::new(sep_rect.right(), sep_rect.top() + 2.0)],
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );
        ui.add_space(6.0);

        let filtered: Vec<DownloadEntry> = entries
            .into_iter()
            .filter(|e| match self.tab {
                FilterTab::All => true,
                FilterTab::Active => matches!(
                    e.status,
                    DownloadStatus::Queued | DownloadStatus::Downloading | DownloadStatus::Extracting
                ),
                FilterTab::Completed => e.status == DownloadStatus::Completed,
                FilterTab::Failed => e.status == DownloadStatus::Failed,
            })
            .collect();

        if filtered.is_empty() {
            ui.add_space(64.0);
            ui.vertical_centered(|ui| {
                let (title, hint) = if self.tab == FilterTab::All && self.config.autopilot_enabled {
                    (
                        "Autopilot is standing by",
                        "Start any download in your browser to hand it off here, or paste a link above.",
                    )
                } else if self.tab == FilterTab::All {
                    (
                        "Autopilot is paused",
                        "Toggle Autopilot on in the top bar to catch browser downloads again.",
                    )
                } else {
                    ("Nothing in this view", "Switch tabs to see your other downloads.")
                };

                ui.label(RichText::new(title).size(16.0).strong().color(TEXT_PRIMARY));
                ui.add_space(6.0);
                ui.label(RichText::new(hint).size(13.0).color(TEXT_SECONDARY));
                if self.tab == FilterTab::All {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!(
                            "Saving to {} · {} streams{}",
                            self.config.download_dir.display(),
                            self.config.connections,
                            if self.config.auto_extract_zip {
                                " · Auto-extract ZIP"
                            } else {
                                ""
                            }
                        ))
                        .size(12.0)
                        .color(TEXT_MUTED),
                    );
                }
            });
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, item) in filtered.iter().enumerate() {
                render_download_row(ui, &self.manager, item);
                if idx + 1 < filtered.len() {
                    let r = ui.available_rect_before_wrap();
                    ui.painter().line_segment(
                        [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
                        Stroke::new(1.0_f32, BORDER_SUBTLE),
                    );
                }
            }
        });
    }
}

fn tab_button(ui: &mut egui::Ui, current: &mut FilterTab, value: FilterTab, label: &str) {
    let selected = *current == value;
    let text_color = if selected { TEXT_PRIMARY } else { TEXT_SECONDARY };
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(12.5).color(text_color))
            .fill(Color32::TRANSPARENT)
            .frame(false),
    );
    if selected {
        ui.painter().line_segment(
            [
                Pos2::new(resp.rect.left(), resp.rect.bottom() + 4.0),
                Pos2::new(resp.rect.right(), resp.rect.bottom() + 4.0),
            ],
            Stroke::new(2.0_f32, ACCENT),
        );
    }
    if resp.clicked() {
        *current = value;
    }
    ui.add_space(12.0);
}

fn render_download_row(ui: &mut egui::Ui, manager: &DownloadManager, item: &DownloadEntry) {
    let fraction = match (item.status, item.total_bytes) {
        (DownloadStatus::Completed, _) => 1.0,
        (_, Some(total)) if total > 0 => (item.downloaded_bytes as f32 / total as f32).clamp(0.0, 1.0),
        _ => 0.0,
    };

    let (status_text, status_color) = match item.status {
        DownloadStatus::Queued => ("Queued", TEXT_SECONDARY),
        DownloadStatus::Downloading => ("Downloading", ACCENT),
        DownloadStatus::Extracting => ("Extracting", STATUS_EXTRACT),
        DownloadStatus::Completed => ("Completed", STATUS_OK),
        DownloadStatus::Failed => ("Failed", STATUS_ERR),
    };

    egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(2.0, 12.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&item.filename)
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(status_text).size(12.0).color(status_color));
                });
            });

            ui.add_space(6.0);
            if matches!(
                item.status,
                DownloadStatus::Queued | DownloadStatus::Downloading | DownloadStatus::Extracting
            ) {
                let bar = egui::ProgressBar::new(fraction)
                    .desired_height(6.0)
                    .fill(if item.status == DownloadStatus::Extracting {
                        STATUS_EXTRACT
                    } else {
                        ACCENT
                    })
                    .animate(true);
                ui.add(bar);
                ui.add_space(6.0);
            }

            ui.horizontal(|ui| {
                let total_label = item
                    .total_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| "Unknown size".to_string());
                let speed_label = if item.status == DownloadStatus::Downloading && item.speed_bps > 0.0 {
                    format!(" · {}/s", format_bytes(item.speed_bps as u64))
                } else {
                    String::new()
                };

                ui.label(
                    RichText::new(format!(
                        "{} of {}{} · {} streams",
                        format_bytes(item.downloaded_bytes),
                        total_label,
                        speed_label,
                        item.used_segments
                    ))
                    .size(12.0)
                    .color(TEXT_MUTED),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if row_action_button(ui, "Remove", TEXT_MUTED) {
                        manager.remove(item.id);
                    }
                    if item.status == DownloadStatus::Failed
                        && row_action_button(ui, "Retry", ACCENT)
                    {
                        manager.retry(item.id);
                    }
                    if item.status == DownloadStatus::Completed {
                        if row_action_button(ui, "Open folder", TEXT_SECONDARY) {
                            manager.open_folder(&item.output_path);
                        }
                        let is_zip = item
                            .output_path
                            .extension()
                            .and_then(|s| s.to_str())
                            .map(|s| s.eq_ignore_ascii_case("zip"))
                            .unwrap_or(false);
                        if is_zip && row_action_button(ui, "Extract ZIP", ACCENT) {
                            manager.extract_now(item.id);
                        }
                    }
                });
            });

            if let Some(err) = &item.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(12.0).color(STATUS_ERR));
            }
        });
}

fn row_action_button(ui: &mut egui::Ui, label: &str, color: Color32) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(color))
            .fill(Color32::TRANSPARENT)
            .frame(false),
    );
    ui.add_space(10.0);
    resp.clicked()
}

fn draw_prism_mark(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let top = Pos2::new(rect.center().x, rect.top() + 1.0);
    let left = Pos2::new(rect.left() + 1.0, rect.bottom() - 1.0);
    let right = Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0);
    let mid_bottom = Pos2::new(rect.center().x, rect.bottom() - 1.0);
    let painter = ui.painter();
    painter.add(egui::Shape::convex_polygon(
        vec![top, right, left],
        Color32::TRANSPARENT,
        Stroke::new(1.6_f32, ACCENT),
    ));
    painter.line_segment([top, mid_bottom], Stroke::new(1.2_f32, Color32::from_rgb(125, 211, 252)));
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn apply_prism_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_SURFACE;
    visuals.panel_fill = BG_APP;
    visuals.extreme_bg_color = BG_CONTROL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = BG_CONTROL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.rounding = Rounding::same(7.0);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(33, 44, 64);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.rounding = Rounding::same(7.0);
    visuals.widgets.active.bg_fill = Color32::from_rgb(39, 53, 76);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_INK);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    ctx.set_style(style);
}

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Prism Downloader")
            .with_inner_size([880.0, 580.0])
            .with_min_inner_size([620.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Prism Downloader",
        options,
        Box::new(|cc| Ok(Box::new(PrismApp::new(cc)))),
    )
}
