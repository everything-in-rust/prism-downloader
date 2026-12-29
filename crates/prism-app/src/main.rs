#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod config;
mod manager;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use config::AppConfig;
use eframe::egui::{self, Color32, ColorImage, Pos2, RichText, Rounding, Stroke, TextureHandle, Vec2};
use manager::{DownloadEntry, DownloadManager, DownloadStatus, NewDownloadRequest};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon as TrayIconImage, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const LOGO_BYTES: &[u8] = include_bytes!("../assets/prism.png");
const SINGLE_INSTANCE_ADDR: &str = "127.0.0.1:41921";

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetupStep {
    Preferences,
    Browser,
}

struct TrayHandle {
    _tray: TrayIcon,
    open_id: MenuId,
    toggle_id: MenuId,
    quit_id: MenuId,
    tray_rx: Receiver<TrayIconEvent>,
    menu_rx: Receiver<MenuEvent>,
}

struct PrismApp {
    _runtime: tokio::runtime::Runtime,
    manager: DownloadManager,
    bridge_online: Arc<AtomicBool>,
    extension_seen: Arc<AtomicBool>,
    show_requested: Arc<AtomicBool>,
    native_hwnd: Arc<AtomicIsize>,
    config: AppConfig,
    draft_dir: String,
    url_input: String,
    ext_feedback: Option<String>,
    view: ViewMode,
    setup_step: SetupStep,
    tab: FilterTab,
    logo_tex: Option<TextureHandle>,
    tray: Option<TrayHandle>,
    quitting: bool,
    close_confirm: bool,
}

impl PrismApp {
    fn new(cc: &eframe::CreationContext<'_>, instance_listener: Option<TcpListener>) -> Self {
        apply_prism_theme(&cc.egui_ctx);

        let native_hwnd = Arc::new(AtomicIsize::new(extract_native_hwnd(cc)));
        let logo_tex = load_logo_texture(&cc.egui_ctx);
        let tray = create_system_tray(cc.egui_ctx.clone(), native_hwnd.clone());

        let show_requested = Arc::new(AtomicBool::new(false));
        if let Some(listener) = instance_listener {
            let flag = show_requested.clone();
            let hwnd = native_hwnd.clone();
            let wake_ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut s = stream;
                    let mut buf = [0u8; 16];
                    let _ = s.read(&mut buf);
                    flag.store(true, Ordering::Relaxed);
                    restore_native_window(&hwnd, &wake_ctx);
                }
            });
        }

        let config = AppConfig::load();
        // STRICT setup gate: users cannot enter the main app until both setup & browser extension are done.
        let (initial_view, initial_step) = if config.setup_complete && config.extension_connected {
            (ViewMode::Autopilot, SetupStep::Preferences)
        } else if config.setup_complete {
            (ViewMode::Setup, SetupStep::Browser)
        } else {
            (ViewMode::Setup, SetupStep::Preferences)
        };
        let draft_dir = config.download_dir.to_string_lossy().to_string();

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to start tokio runtime");
        let handle = runtime.handle().clone();

        let manager = DownloadManager::new(handle.clone(), config.clone());
        let bridge_online = Arc::new(AtomicBool::new(false));
        let extension_seen = Arc::new(AtomicBool::new(config.extension_connected));
        bridge::spawn_bridge(
            manager.clone(),
            &handle,
            bridge_online.clone(),
            extension_seen.clone(),
            show_requested.clone(),
            native_hwnd.clone(),
            cc.egui_ctx.clone(),
        );

        Self {
            _runtime: runtime,
            manager,
            bridge_online,
            extension_seen,
            show_requested,
            native_hwnd,
            config,
            draft_dir,
            url_input: String::new(),
            ext_feedback: None,
            view: initial_view,
            setup_step: initial_step,
            tab: FilterTab::All,
            logo_tex,
            tray,
            quitting: false,
            close_confirm: false,
        }
    }

    fn handle_tray_and_close(&mut self, ctx: &egui::Context) {
        if self.show_requested.swap(false, Ordering::Relaxed) {
            restore_native_window(&self.native_hwnd, ctx);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            if self.manager.has_active() {
                // Never let the window close button silently stop an active download.
                // Confirm with the user and default to keeping Prism running in the background.
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.close_confirm = true;
                ctx.request_repaint();
            } else if self.config.minimize_to_tray && self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                hide_native_window(&self.native_hwnd, ctx);
            }
        }

        let Some(tray) = &self.tray else {
            return;
        };

        let mut should_restore = false;
        let mut clicked_toggle = false;
        let mut clicked_quit = false;

        while let Ok(event) = tray.tray_rx.try_recv() {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            ) {
                should_restore = true;
            }
        }

        while let Ok(event) = tray.menu_rx.try_recv() {
            if event.id == tray.open_id {
                should_restore = true;
            } else if event.id == tray.toggle_id {
                clicked_toggle = true;
            } else if event.id == tray.quit_id {
                clicked_quit = true;
            }
        }

        if should_restore {
            restore_native_window(&self.native_hwnd, ctx);
        }
        if clicked_toggle {
            self.toggle_autopilot();
        }
        if clicked_quit {
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            std::process::exit(0);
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
        self.config.extension_connected = true;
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
            referrer: None,
            cookies: None,
            http_method: None,
            body: None,
            content_type: None,
            connections: Some(self.config.connections),
            auto_extract: Some(self.config.auto_extract_zip),
        });
        self.url_input.clear();
    }
}

impl eframe::App for PrismApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_tray_and_close(ctx);

        let refresh_ms = if self.manager.has_active() { 160 } else { 300 };
        ctx.request_repaint_after(Duration::from_millis(refresh_ms));

        let online = self.bridge_online.load(Ordering::Relaxed);

        if self.view == ViewMode::Setup {
            self.render_setup(ctx, online);
            self.render_close_confirm(ctx);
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
                    render_logo(ui, self.logo_tex.as_ref(), 22.0);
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

        // Clean, non-scary in-app confirmation popup before installing any optional helper (e.g. yt-dlp / aria2c)
        if let Some(prompt) = self.manager.pending_helper_prompt() {
            egui::Window::new(format!("Install {} helper?", prompt.tool))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    egui::Frame::none()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, ACCENT))
                        .rounding(Rounding::same(12.0))
                        .inner_margin(egui::Margin::same(22.0)),
                )
                .show(ctx, |ui| {
                    ui.set_max_width(390.0);
                    ui.label(
                        RichText::new(prompt.reason)
                            .size(13.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "It installs silently in the background with no terminal window, and your download starts automatically right after.",
                        )
                        .size(12.0)
                        .color(TEXT_MUTED),
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        let cancel_btn = egui::Button::new(
                            RichText::new("Cancel").size(13.0).color(TEXT_SECONDARY),
                        )
                        .fill(BG_CONTROL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(Rounding::same(7.0))
                        .min_size(Vec2::new(88.0, 34.0));
                        if ui.add(cancel_btn).clicked() {
                            self.manager.cancel_helper_install(prompt.download_id);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let ok_btn = egui::Button::new(
                                RichText::new("Yes, install & download")
                                    .size(13.0)
                                    .strong()
                                    .color(ACCENT_INK),
                            )
                            .fill(ACCENT)
                            .rounding(Rounding::same(7.0))
                            .min_size(Vec2::new(188.0, 34.0));
                            if ui.add(ok_btn).clicked() {
                                self.manager.confirm_helper_install(prompt.download_id);
                            }
                        });
                    });
                });
        }

        self.render_close_confirm(ctx);
    }
}

impl PrismApp {
    fn render_close_confirm(&mut self, ctx: &egui::Context) {
        if !self.close_confirm {
            return;
        }
        let active = self.manager.active_count();
        let has_tray = self.tray.is_some();
        // 0 = Cancel, 1 = Keep running in background, 2 = Quit and stop downloads
        let mut choice: Option<u8> = None;

        egui::Window::new(if active > 0 {
            "Downloads still running"
        } else {
            "Close Prism?"
        })
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(
            egui::Frame::none()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, ACCENT))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(22.0)),
        )
        .show(ctx, |ui| {
            ui.set_max_width(430.0);
            if active > 0 {
                ui.label(
                    RichText::new(format!(
                        "{active} download{} still running.",
                        if active == 1 { "" } else { "s" }
                    ))
                    .size(14.0)
                    .strong()
                    .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Closing now would stop it. Keep Prism running in the background and your download will finish automatically.",
                    )
                    .size(12.5)
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(if has_tray {
                        "Prism will stay in the system tray. Click the tray icon to reopen it."
                    } else {
                        "Prism will minimize to the taskbar and keep downloading."
                    })
                    .size(11.5)
                    .color(TEXT_MUTED),
                );
            } else {
                ui.label(
                    RichText::new("All downloads have finished.")
                        .size(13.0)
                        .color(TEXT_SECONDARY),
                );
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let cancel_btn = egui::Button::new(
                    RichText::new("Cancel").size(13.0).color(TEXT_SECONDARY),
                )
                .fill(BG_CONTROL)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .rounding(Rounding::same(7.0))
                .min_size(Vec2::new(78.0, 34.0));
                if ui.add(cancel_btn).clicked() {
                    choice = Some(0);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let keep_btn = egui::Button::new(
                        RichText::new(if active > 0 {
                            "Keep downloading"
                        } else {
                            "Keep running in tray"
                        })
                        .size(13.0)
                        .strong()
                        .color(ACCENT_INK),
                    )
                    .fill(ACCENT)
                    .rounding(Rounding::same(7.0))
                    .min_size(Vec2::new(172.0, 34.0));
                    if ui.add(keep_btn).clicked() {
                        choice = Some(1);
                    }

                    ui.add_space(4.0);
                    let quit_btn = egui::Button::new(
                        RichText::new(if active > 0 {
                            "Quit & stop"
                        } else {
                            "Close Prism"
                        })
                        .size(13.0)
                        .color(if active > 0 { STATUS_ERR } else { TEXT_SECONDARY }),
                    )
                    .fill(BG_CONTROL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .rounding(Rounding::same(7.0))
                    .min_size(Vec2::new(112.0, 34.0));
                    if ui.add(quit_btn).clicked() {
                        choice = Some(2);
                    }
                });
            });
        });

        match choice {
            Some(0) => {
                self.close_confirm = false;
                ctx.request_repaint();
            }
            Some(1) => {
                self.close_confirm = false;
                if self.tray.is_some() {
                    hide_native_window(&self.native_hwnd, ctx);
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                ctx.request_repaint();
            }
            Some(2) => {
                self.close_confirm = false;
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
    }

    fn render_setup(&mut self, ctx: &egui::Context, online: bool) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_APP))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            let top_pad = ((ui.available_height() - 520.0) * 0.35).max(18.0);
                            ui.add_space(top_pad);

                            egui::Frame::none()
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .rounding(Rounding::same(12.0))
                                .inner_margin(egui::Margin::same(26.0))
                                .show(ui, |ui| {
                                    ui.set_max_width(480.0);
                                    ui.set_min_width(420.0);

                                    match self.setup_step {
                                        SetupStep::Preferences => {
                                            self.render_setup_preferences(ui, online)
                                        }
                                        SetupStep::Browser => self.render_setup_browser(ui, online),
                                    }
                                });

                            ui.add_space(20.0);
                        });
                    });
            });
    }

    fn render_setup_preferences(&mut self, ui: &mut egui::Ui, online: bool) {
        ui.horizontal(|ui| {
            render_logo(ui, self.logo_tex.as_ref(), 28.0);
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

        ui.add_space(18.0);
        self.render_config_fields(ui);
        ui.add_space(14.0);

        let bridge_note = if online {
            "Ready to link with your browser."
        } else {
            "Port 41920 is busy; close any other Prism instance to link your browser."
        };
        ui.label(
            RichText::new(bridge_note)
                .size(12.0)
                .color(if online { TEXT_MUTED } else { STATUS_ERR }),
        );

        ui.add_space(18.0);
        let cta = egui::Button::new(
            RichText::new("Next: Connect browser")
                .size(14.0)
                .strong()
                .color(ACCENT_INK),
        )
        .fill(ACCENT)
        .rounding(Rounding::same(8.0))
        .min_size(Vec2::new(ui.available_width(), 38.0));

        if ui.add(cta).clicked() {
            // Save user preferences, but keep `setup_complete = false` until the browser extension connects!
            self.config.autopilot_enabled = true;
            self.persist_config();
            self.ext_feedback = None;
            self.setup_step = SetupStep::Browser;
        }
    }

    fn render_setup_browser(&mut self, ui: &mut egui::Ui, online: bool) {
        ui.horizontal(|ui| {
            render_logo(ui, self.logo_tex.as_ref(), 28.0);
            ui.add_space(8.0);
            ui.label(
                RichText::new("Connect your browser")
                    .size(22.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "This takes 30 seconds and only needs to be done once. It lets Prism automatically speed up downloads from Chrome, Edge, or Brave.",
            )
            .size(13.0)
            .color(TEXT_SECONDARY),
        );

        ui.add_space(16.0);

        // Step 1
        ui.label(
            RichText::new("1. Open the extension folder")
                .size(13.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Click the button below. We'll open the folder and copy its location for you.")
                .size(12.5)
                .color(TEXT_SECONDARY),
        );
        ui.add_space(6.0);
        let folder_btn = egui::Button::new(
            RichText::new("Open extension folder & copy path")
                .size(13.0)
                .strong()
                .color(ACCENT_INK),
        )
        .fill(ACCENT)
        .rounding(Rounding::same(7.0))
        .min_size(Vec2::new(ui.available_width(), 34.0));

        if ui.add(folder_btn).clicked() {
            if let Some(ext_dir) = config::find_extension_dir() {
                ui.ctx().copy_text(ext_dir.to_string_lossy().to_string());
                self.manager.open_folder(&ext_dir);
                self.ext_feedback = Some("Folder opened and path copied!".to_string());
            } else {
                self.ext_feedback = Some(
                    "Couldn't find the extension/ folder next to Prism. Make sure you extracted the full zip.".to_string(),
                );
            }
        }
        if let Some(msg) = &self.ext_feedback {
            ui.add_space(4.0);
            ui.label(RichText::new(msg).size(12.0).color(STATUS_OK));
        }

        ui.add_space(12.0);

        // Step 2
        ui.label(
            RichText::new("2. Open your browser's Extensions page")
                .size(13.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Copy one of these, paste it into a new browser tab, and press Enter:")
                .size(12.5)
                .color(TEXT_SECONDARY),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Copy chrome://extensions").clicked() {
                ui.ctx().copy_text("chrome://extensions".to_string());
                self.ext_feedback = Some("Copied chrome://extensions — paste it in Chrome or Brave.".to_string());
            }
            if ui.button("Copy edge://extensions").clicked() {
                ui.ctx().copy_text("edge://extensions".to_string());
                self.ext_feedback = Some("Copied edge://extensions — paste it in Microsoft Edge.".to_string());
            }
        });

        ui.add_space(12.0);

        // Step 3
        ui.label(
            RichText::new("3. Turn on \"Developer mode\"")
                .size(13.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Look in the top-right corner of the Extensions page and flip the Developer mode switch ON.")
                .size(12.5)
                .color(TEXT_SECONDARY),
        );

        ui.add_space(12.0);

        // Step 4
        ui.label(
            RichText::new("4. Click \"Load unpacked\"")
                .size(13.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Click the \"Load unpacked\" button (top-left), pick the extension folder we opened in Step 1 (or press Ctrl+V / Cmd+V), and click Select Folder.")
                .size(12.5)
                .color(TEXT_SECONDARY),
        );

        let ext_connected = self.extension_seen.load(Ordering::Relaxed);

        ui.add_space(14.0);
        // Live verification indicator for strict browser extension setup
        let (status_color, status_msg) = if !online {
            (
                STATUS_ERR,
                "Port 41920 is busy. Close any other Prism window to connect your browser.",
            )
        } else if ext_connected {
            (
                STATUS_OK,
                "Browser extension connected! Click Finish & open Prism to start.",
            )
        } else {
            (
                STATUS_WARN,
                "Waiting for browser extension... Load the folder in Steps 1–4 and Prism will detect it automatically.",
            )
        };
        egui::Frame::none()
            .fill(BG_CONTROL)
            .stroke(Stroke::new(1.0_f32, status_color))
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::symmetric(12.0, 9.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 4.0, status_color);
                    ui.label(RichText::new(status_msg).size(12.0).color(TEXT_PRIMARY));
                });
            });

        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("Back").size(13.0).color(TEXT_SECONDARY))
                        .fill(BG_CONTROL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(Rounding::same(7.0))
                        .min_size(Vec2::new(84.0, 36.0)),
                )
                .clicked()
            {
                self.setup_step = SetupStep::Preferences;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn_label = if ext_connected {
                    "Finish & open Prism"
                } else {
                    "Connect extension to continue"
                };
                let done_btn = egui::Button::new(
                    RichText::new(btn_label)
                        .size(13.5)
                        .strong()
                        .color(if ext_connected { ACCENT_INK } else { TEXT_MUTED }),
                )
                .fill(if ext_connected { ACCENT } else { BG_CONTROL })
                .rounding(Rounding::same(7.0))
                .min_size(Vec2::new(208.0, 36.0));

                if ui.add_enabled(ext_connected, done_btn).clicked() {
                    self.complete_setup();
                }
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
            RichText::new("Start Prism automatically when you sign in").color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.checkbox(
            &mut self.config.minimize_to_tray,
            RichText::new("Keep running in system tray when no downloads are active")
                .color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.checkbox(
            &mut self.config.desktop_shortcut,
            RichText::new("Create a Desktop shortcut").color(TEXT_PRIMARY),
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
                "Browsers require a quick manual Load unpacked step for free extensions. Click below to open the folder and copy its path.",
            )
            .size(12.5)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Open extension folder & copy path").clicked() {
                if let Some(ext_dir) = config::find_extension_dir() {
                    ui.ctx().copy_text(ext_dir.to_string_lossy().to_string());
                    self.manager.open_folder(&ext_dir);
                    self.ext_feedback = Some(
                        "Copied path. Open chrome://extensions (or edge://extensions), enable Developer mode, and click Load unpacked.".to_string(),
                    );
                } else {
                    self.ext_feedback = Some(
                        "Couldn't find the bundled extension/ folder next to Prism.".to_string(),
                    );
                }
            }
        });
        if let Some(msg) = &self.ext_feedback {
            ui.add_space(4.0);
            ui.label(RichText::new(msg).size(12.0).color(ACCENT));
        }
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

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(12.0);
        ui.label(
            RichText::new("Media converters & stream engines")
                .size(13.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        let tools = prism_core::available_tools();
        ui.label(
            RichText::new(format!(
                "Direct/HLS/.7z/ZIP/Images (built-in) · ffmpeg: {} · yt-dlp: {} · aria2c: {}",
                if tools.ffmpeg { "cached" } else { "auto-downloads on use" },
                if tools.ytdlp { "cached" } else { "auto-downloads on use" },
                if tools.aria2c { "cached" } else { "auto-downloads on use" },
            ))
            .size(12.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "No manual installs needed. Prism handles .zip/.7z/.tar.*/.gz/.zst/.xz/.bz2, .m3u8 streams, and image conversions natively, and auto-fetches ffmpeg/yt-dlp/aria2c the first time you need them.",
            )
            .size(11.5)
            .color(TEXT_MUTED),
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
            ui.add_space(8.0);
            if ui.button("Run setup wizard").clicked() {
                self.setup_step = SetupStep::Preferences;
                self.view = ViewMode::Setup;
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
                    .hint_text("Paste any URL (direct file, .mp4, .mp3, .html, stream, or magnet: link)"),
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
                    DownloadStatus::Queued
                        | DownloadStatus::Downloading
                        | DownloadStatus::Extracting
                        | DownloadStatus::Converting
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
                    DownloadStatus::Queued
                        | DownloadStatus::Downloading
                        | DownloadStatus::Extracting
                        | DownloadStatus::Converting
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
        DownloadStatus::Converting => ("Converting", STATUS_EXTRACT),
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
                DownloadStatus::Queued
                    | DownloadStatus::Downloading
                    | DownloadStatus::Extracting
                    | DownloadStatus::Converting
            ) {
                // Detailed Windows-style active download card: description, hero progress bar, ETA, and live chunk map
                ui.label(
                    RichText::new(format!("From: {}", truncate_middle(&item.url, 72)))
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
                ui.label(
                    RichText::new(format!("Saving to: {}", item.output_path.display()))
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
                ui.add_space(6.0);

                let pct_text = match item.total_bytes {
                    Some(t) if t > 0 => format!("{}%", (fraction * 100.0).round() as u32),
                    _ => "Working...".to_string(),
                };
                let bar = egui::ProgressBar::new(fraction)
                    .desired_height(16.0)
                    .text(RichText::new(pct_text).size(11.5).strong().color(ACCENT_INK))
                    .fill(if matches!(
                        item.status,
                        DownloadStatus::Extracting | DownloadStatus::Converting
                    ) {
                        STATUS_EXTRACT
                    } else {
                        ACCENT
                    })
                    .animate(false);
                ui.add(bar);

                if item.segments.is_empty()
                    && item.status == DownloadStatus::Downloading
                    && prism_core::is_hls_manifest(&item.url)
                {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "HLS: downloading fragments with up to {} parallel connections...",
                            manager.config().connections
                        ))
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                    );
                } else if item.segments.is_empty()
                    && item.status == DownloadStatus::Downloading
                    && prism_core::is_streaming_source(&item.url)
                {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "yt-dlp is fetching video + audio with up to {} parallel connections...",
                            manager.config().connections
                        ))
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                    );
                }

                // Live per-chunk visualization (every active/completed stream + stolen chunks)
                if !item.segments.is_empty() {
                    ui.add_space(8.0);
                    let stream_count = item.segments.len();
                    let has_video_audio_lanes = item
                        .segments
                        .iter()
                        .any(|s| s.label.as_deref().unwrap_or("").starts_with("video"))
                        && item
                            .segments
                            .iter()
                            .any(|s| s.label.as_deref().unwrap_or("").starts_with("audio"));
                    let stream_heading = if stream_count > 1 && has_video_audio_lanes {
                        format!("{stream_count} streams (video + audio) downloading")
                    } else if stream_count > 1 {
                        format!(
                            "{stream_count} parallel streams downloading{}",
                            if item.stolen_segments > 0 {
                                format!(", {} dynamically stolen", item.stolen_segments)
                            } else {
                                String::new()
                            }
                        )
                    } else if item.http_method.eq_ignore_ascii_case("POST") {
                        "1 stream (form download - server generates the file on the fly)".to_string()
                    } else if prism_core::is_streaming_source(&item.url) {
                        "1 stream (single combined video+audio format)".to_string()
                    } else {
                        "1 stream (this server doesn't support parallel byte-range requests)".to_string()
                    };
                    ui.label(
                        RichText::new(stream_heading)
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);

                    // Draw a sleek unified chunk map strip across the full width (like IDM / Windows
                    // disk bar). Only when the total size is known - otherwise offsets are meaningless.
                    if let Some(total_file_bytes) = item.total_bytes.filter(|t| *t > 0) {
                        let map_width = ui.available_width().max(120.0);
                        let (map_rect, _) =
                            ui.allocate_exact_size(Vec2::new(map_width, 14.0), egui::Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(map_rect, Rounding::same(4.0), BG_CONTROL);
                        let total_file_bytes = total_file_bytes as f32;
                        for seg in &item.segments {
                            let x0 = map_rect.left()
                                + (seg.start as f32 / total_file_bytes) * map_rect.width();
                            let x1 = map_rect.left()
                                + ((seg.start + seg.downloaded) as f32 / total_file_bytes)
                                    * map_rect.width();
                            if x1 > x0 {
                                let fill_rect = egui::Rect::from_min_max(
                                    Pos2::new(x0, map_rect.top()),
                                    Pos2::new(x1.min(map_rect.right()), map_rect.bottom()),
                                );
                                let color = if seg.stolen { STATUS_EXTRACT } else { ACCENT };
                                painter.rect_filled(fill_rect, Rounding::same(2.0), color);
                            }
                            // Hairline divider at chunk boundary
                            if x0 > map_rect.left() {
                                painter.line_segment(
                                    [
                                        Pos2::new(x0, map_rect.top()),
                                        Pos2::new(x0, map_rect.bottom()),
                                    ],
                                    Stroke::new(1.0_f32, BG_APP),
                                );
                            }
                        }
                    }

                    // Individual compact chunk bars in a 2-column grid
                    ui.add_space(6.0);
                    let col_w = ((ui.available_width() - 12.0) / 2.0).max(120.0);
                    egui::Grid::new(format!("chunks_grid_{}", item.id))
                        .num_columns(2)
                        .spacing(Vec2::new(12.0, 4.0))
                        .show(ui, |ui| {
                            for (i, seg) in item.segments.iter().enumerate() {
                                let seg_frac = if seg.total > 0 {
                                    (seg.downloaded as f32 / seg.total as f32).clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                let base_tag = seg
                                    .label
                                    .clone()
                                    .unwrap_or_else(|| format!("#{}", seg.id + 1));
                                let tag = if seg.stolen {
                                    format!("{base_tag}*")
                                } else {
                                    base_tag
                                };
                                ui.horizontal(|ui| {
                                    ui.set_min_width(col_w);
                                    ui.label(
                                        RichText::new(tag)
                                            .size(11.0)
                                            .color(if seg.stolen { STATUS_EXTRACT } else { TEXT_SECONDARY }),
                                    );
                                    let seg_complete = seg.total > 0 && seg.downloaded >= seg.total;
                                    let seg_bar = egui::ProgressBar::new(seg_frac)
                                        .desired_width((col_w - 140.0).max(50.0))
                                        .desired_height(9.0)
                                        .fill(if seg.stolen {
                                            STATUS_EXTRACT
                                        } else if seg_complete {
                                            STATUS_OK
                                        } else {
                                            ACCENT
                                        })
                                        .animate(false);
                                    ui.add(seg_bar);
                                    let seg_text = if seg.total > 0 {
                                        format!("{}%", (seg_frac * 100.0).round() as u32)
                                    } else {
                                        format_bytes(seg.downloaded)
                                    };
                                    ui.label(
                                        RichText::new(seg_text)
                                            .size(10.5)
                                            .color(TEXT_MUTED),
                                    );
                                });
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                }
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
                let eta_label = match (item.status, item.eta_seconds) {
                    (DownloadStatus::Downloading, Some(secs)) if secs > 0 => {
                        format!(" · ETA {}", format_eta(secs))
                    }
                    _ => String::new(),
                };
                let steal_label = if item.stolen_segments > 0 {
                    format!(" (+{} stolen)", item.stolen_segments)
                } else {
                    String::new()
                };

                let stream_word = if item.used_segments == 1 { "stream" } else { "streams" };
                ui.label(
                    RichText::new(format!(
                        "{} of {}{}{} · {} {}{}",
                        format_bytes(item.downloaded_bytes),
                        total_label,
                        speed_label,
                        eta_label,
                        item.used_segments,
                        stream_word,
                        steal_label,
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
                        if prism_core::is_supported_archive(&item.output_path)
                            && row_action_button(ui, "Extract", ACCENT)
                        {
                            manager.extract_now(item.id);
                        }
                        let targets = prism_core::suggested_targets_for(&item.output_path);
                        ui.menu_button(RichText::new("Convert").size(12.0).color(ACCENT), |ui| {
                            for target in targets {
                                if ui.button(format!("To .{target}")).clicked() {
                                    manager.convert_now(item.id, (*target).to_string());
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
            });

            if let Some(note) = &item.note {
                ui.add_space(4.0);
                ui.label(RichText::new(note).size(12.0).color(STATUS_OK));
            }
            if let Some(err) = &item.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(12.0).color(STATUS_ERR));
            }
        });
}

fn truncate_middle(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        return s.to_string();
    }
    let head = max_len / 2 - 2;
    let tail = max_len - head - 3;
    let start: String = s.chars().take(head).collect();
    let end: String = s.chars().rev().take(tail).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{start}...{end}")
}

fn format_eta(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
    } else if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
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

fn render_logo(ui: &mut egui::Ui, tex: Option<&TextureHandle>, size: f32) {
    if let Some(t) = tex {
        ui.add(
            egui::Image::new(t)
                .fit_to_exact_size(Vec2::splat(size))
                .rounding(Rounding::same(5.0)),
        );
    }
}

fn load_logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let img = image::load_from_memory(LOGO_BYTES).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("prism_logo", color_image, egui::TextureOptions::LINEAR))
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(LOGO_BYTES).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn extract_native_hwnd(cc: &eframe::CreationContext<'_>) -> isize {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = cc.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                return win32.hwnd.get();
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = cc;
    }
    0
}

pub fn restore_native_window(hwnd: &Arc<AtomicIsize>, ctx: &egui::Context) {
    #[cfg(windows)]
    {
        let raw = hwnd.load(Ordering::Relaxed);
        if raw != 0 {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
            };
            unsafe {
                let h = raw as windows_sys::Win32::Foundation::HWND;
                ShowWindow(h, SW_SHOW);
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

fn hide_native_window(hwnd: &Arc<AtomicIsize>, ctx: &egui::Context) {
    #[cfg(windows)]
    {
        let raw = hwnd.load(Ordering::Relaxed);
        if raw != 0 {
            use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
            unsafe {
                let h = raw as windows_sys::Win32::Foundation::HWND;
                ShowWindow(h, SW_HIDE);
            }
            return;
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
}

fn create_system_tray(ctx: egui::Context, native_hwnd: Arc<AtomicIsize>) -> Option<TrayHandle> {
    let img = image::load_from_memory(LOGO_BYTES)
        .ok()?
        .resize_exact(32, 32, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let (w, h) = img.dimensions();
    let icon = TrayIconImage::from_rgba(img.into_raw(), w, h).ok()?;

    let menu = Menu::new();
    let open_item = MenuItem::new("Open Prism Downloader", true, None);
    let toggle_item = MenuItem::new("Toggle Autopilot", true, None);
    let quit_item = MenuItem::new("Quit Prism", true, None);

    let open_id = open_item.id().clone();
    let toggle_id = toggle_item.id().clone();
    let quit_id = quit_item.id().clone();

    let _ = menu.append(&open_item);
    let _ = menu.append(&toggle_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);

    let (tray_tx, tray_rx) = mpsc::channel();
    let wake_tray = ctx.clone();
    let tray_hwnd = native_hwnd.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let should_open = matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
        );
        let _ = tray_tx.send(event);
        if should_open {
            restore_native_window(&tray_hwnd, &wake_tray);
        } else {
            wake_tray.request_repaint();
        }
    }));

    let (menu_tx, menu_rx) = mpsc::channel();
    let open_id_handler = open_id.clone();
    let quit_id_handler = quit_id.clone();
    let menu_hwnd = native_hwnd;
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let is_open = event.id == open_id_handler;
        let is_quit = event.id == quit_id_handler;
        let _ = menu_tx.send(event);
        if is_open {
            restore_native_window(&menu_hwnd, &ctx);
        } else if is_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            std::process::exit(0);
        } else {
            ctx.request_repaint();
        }
    }));

    let tray = TrayIconBuilder::new()
        .with_tooltip("Prism Downloader — Autopilot")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .build()
        .ok()?;

    Some(TrayHandle {
        _tray: tray,
        open_id,
        toggle_id,
        quit_id,
        tray_rx,
        menu_rx,
    })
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

    // Cross-OS single-instance guard: if Prism is already running, ask it to show its window and exit.
    let instance_listener = match TcpListener::bind(SINGLE_INSTANCE_ADDR) {
        Ok(listener) => Some(listener),
        Err(_) => {
            if let Ok(mut stream) = TcpStream::connect(SINGLE_INSTANCE_ADDR) {
                let _ = stream.write_all(b"SHOW\n");
                return Ok(());
            }
            None
        }
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Prism Downloader")
        .with_inner_size([880.0, 580.0])
        .with_min_inner_size([620.0, 420.0]);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Prism Downloader",
        options,
        Box::new(move |cc| Ok(Box::new(PrismApp::new(cc, instance_listener)))),
    )
}
