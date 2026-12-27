#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod caret;
mod config;
mod hotkeys;
mod model_manager;
mod permissions;
mod startup;
mod stt;
mod text_render;
mod typer;
mod ui;

use anyhow::Result;
use audio::AudioRecorder;
use config::AppConfig;
use eframe::egui;
use hotkeys::{HotkeyConfig, HotkeyEvent, HotkeyManager};
use model_manager::{DownloadProgress, ModelPaths};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use stt::IndicConformerStt;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use ui::{AppPhase, CaptureTarget, UiAction, UiState};

const ICON_PNG_BYTES: &[u8] = include_bytes!("../assets/icon.png");

enum WorkerEvent {
    DownloadProgress(DownloadProgress),
    ModelReady(Result<IndicConformerStt, String>),
    Transcribed(Result<String, String>),
    Typed(Result<(), String>),
    TrayToggleListening,
}

struct MukhlayApp {
    state: UiState,
    hotkey_mgr: HotkeyManager,
    hotkey_rx: Receiver<HotkeyEvent>,
    worker_tx: Sender<WorkerEvent>,
    worker_rx: Receiver<WorkerEvent>,
    stt: Option<Arc<Mutex<IndicConformerStt>>>,
    recorder: Option<AudioRecorder>,
    model_paths: ModelPaths,
    _tray: Option<TrayIcon>,
    should_quit: Arc<AtomicBool>,
    pill_pos_pt: Option<egui::Pos2>,
}

impl MukhlayApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_devanagari_font(&cc.egui_ctx);
        let config = AppConfig::load();
        ui::apply_minimal_theme(&cc.egui_ctx, config.theme_mode);
        if let Err(e) = startup::set_launch_on_startup(config.launch_on_startup) {
            log::warn!("Failed to sync startup registry entry: {e}");
        }

        let model_paths = ModelPaths::resolve().expect("Failed to resolve model directory");
        let license_text = fs::read_to_string(&model_paths.license_txt).ok();

        let (hotkey_tx, hotkey_rx) = mpsc::channel();
        let wake_ctx = cc.egui_ctx.clone();
        let hotkey_mgr = HotkeyManager::start(
            HotkeyConfig {
                start: config.start_shortcut.clone(),
                stop: config.stop_shortcut.clone(),
                toggle_mode: config.toggle_mode,
                suppress: config.suppress_hotkey,
            },
            hotkey_tx,
            Arc::new(move || wake_ctx.request_repaint()),
        );

        let (worker_tx, worker_rx) = mpsc::channel();

        let initial_phase = if model_paths.is_ready() {
            AppPhase::LoadingModel
        } else {
            AppPhase::ModelMissing
        };

        let mut state = UiState::new(
            config,
            initial_phase.clone(),
            license_text,
            model_paths.status(),
        );

        let perm = permissions::status();
        if !perm.all_granted() {
            state.status_message = format!(
                "macOS permission missing: {}. Grant it above, then quit fully and relaunch.",
                perm.missing_summary()
            );
        }

        if initial_phase == AppPhase::LoadingModel {
            spawn_load_model(model_paths.clone(), worker_tx.clone(), cc.egui_ctx.clone());
        } else {
            state.status_message =
                "Speech model not downloaded yet - use Download Model in Setup checks (126 MB)."
                    .into();
        }

        let menu = Menu::new();
        let show_item = MenuItem::new("Open Mukhlay Settings", true, None);
        let toggle_item = MenuItem::new("Start / Stop Listening", true, None);
        let quit_item = MenuItem::new("Exit Mukhlay", true, None);
        let tray_show_id = show_item.id().clone();
        let tray_toggle_id = toggle_item.id().clone();
        let tray_quit_id = quit_item.id().clone();
        let _ = menu.append(&show_item);
        let _ = menu.append(&toggle_item);
        let _ = menu.append(&quit_item);

        let tray = create_tray_icon(menu);
        let should_quit = Arc::new(AtomicBool::new(false));

        // Dedicated tray menu listener so Exit & Open work instantly even when window is hidden.
        {
            let ctx_menu = cc.egui_ctx.clone();
            let quit_flag = should_quit.clone();
            let worker_tx_menu = worker_tx.clone();
            thread::spawn(move || {
                while let Ok(ev) = MenuEvent::receiver().recv() {
                    if ev.id == tray_show_id {
                        ctx_menu.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx_menu.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx_menu.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx_menu.request_repaint();
                    } else if ev.id == tray_toggle_id {
                        let _ = worker_tx_menu.send(WorkerEvent::TrayToggleListening);
                        ctx_menu.request_repaint();
                    } else if ev.id == tray_quit_id {
                        quit_flag.store(true, Ordering::SeqCst);
                        ctx_menu.send_viewport_cmd(egui::ViewportCommand::Close);
                        ctx_menu.request_repaint();
                        thread::sleep(Duration::from_millis(150));
                        std::process::exit(0);
                    }
                }
            });
        }

        // Dedicated tray icon click listener.
        {
            let ctx_tray = cc.egui_ctx.clone();
            thread::spawn(move || {
                while let Ok(ev) = TrayIconEvent::receiver().recv() {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        ctx_tray.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx_tray.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx_tray.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx_tray.request_repaint();
                    }
                }
            });
        }

        Self {
            state,
            hotkey_mgr,
            hotkey_rx,
            worker_tx,
            worker_rx,
            stt: None,
            recorder: None,
            model_paths,
            _tray: tray,
            should_quit,
            pill_pos_pt: None,
        }
    }

    fn show_window(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_to_tray(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn start_listening(&mut self, ctx: &egui::Context) {
        if self.state.phase != AppPhase::Ready {
            return;
        }
        match AudioRecorder::start(self.state.config.input_device_name.as_deref()) {
            Ok(rec) => {
                self.recorder = Some(rec);
                self.state.listening_elapsed_secs = 0.0;
                self.state.mic_level = 0.0;
                let ppp = ctx.pixels_per_point().max(1.0);
                let (px_x, px_y) = caret::get_pill_anchor_physical((136.0 * ppp) as i32, (34.0 * ppp) as i32);
                self.pill_pos_pt = Some(egui::pos2(px_x as f32 / ppp, px_y as f32 / ppp));
                self.state.phase = AppPhase::Listening;
                self.state.status_message =
                    "Recording audio... Press Stop shortcut or wait 2 minutes.".into();
                if let Some(tray) = &self._tray {
                    let _ = tray.set_tooltip(Some("Mukhlay — Listening..."));
                }
            }
            Err(err) => {
                self.state.status_message = format!("Microphone error: {err}");
            }
        }
    }

    fn stop_and_transcribe(&mut self, ctx: &egui::Context) {
        let Some(rec) = self.recorder.take() else {
            return;
        };
        self.state.phase = AppPhase::Transcribing;
        self.state.status_message = "Running IndicConformer STT...".into();
        if let Some(tray) = &self._tray {
            let _ = tray.set_tooltip(Some("Mukhlay — Transcribing..."));
        }

        let stt_arc = match &self.stt {
            Some(s) => s.clone(),
            None => {
                self.state.phase = AppPhase::Error("STT model not loaded".into());
                return;
            }
        };

        let samples_res = rec.stop();
        let tx = self.worker_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let res = (|| -> Result<String> {
                let samples = samples_res?;
                let mut model = stt_arc
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Model lock poisoned"))?;
                model.transcribe(&samples)
            })();
            let _ = tx.send(WorkerEvent::Transcribed(res.map_err(|e| e.to_string())));
            ctx_clone.request_repaint();
        });
    }

    fn trigger_download(&mut self, ctx: &egui::Context) {
        if matches!(
            self.state.phase,
            AppPhase::DownloadingModel
                | AppPhase::LoadingModel
                | AppPhase::Listening
                | AppPhase::Transcribing
        ) {
            return;
        }
        self.state.phase = AppPhase::DownloadingModel;
        self.state.status_message = if self.state.model_status.ready {
            "Verifying model files...".into()
        } else {
            "Downloading model from dl.yohostudios.com...".into()
        };
        let paths = self.model_paths.clone();
        let tx = self.worker_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let dl_res = paths.ensure_downloaded(|prog| {
                let _ = tx.send(WorkerEvent::DownloadProgress(prog));
                ctx_clone.request_repaint();
            });
            match dl_res {
                Ok(()) => {
                    let loaded = IndicConformerStt::load(&paths.model_onnx, &paths.tokens_txt)
                        .map_err(|e| e.to_string());
                    let _ = tx.send(WorkerEvent::ModelReady(loaded));
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::ModelReady(Err(e.to_string())));
                }
            }
            ctx_clone.request_repaint();
        });
    }

    fn save_config(&mut self, cfg: AppConfig) {
        self.hotkey_mgr.update_config(HotkeyConfig {
            start: cfg.start_shortcut.clone(),
            stop: cfg.stop_shortcut.clone(),
            toggle_mode: cfg.toggle_mode,
            suppress: cfg.suppress_hotkey,
        });
        if cfg.launch_on_startup != self.state.config.launch_on_startup {
            if let Err(e) = startup::set_launch_on_startup(cfg.launch_on_startup) {
                self.state.status_message = format!("Failed to update startup setting: {e}");
            }
        }
        if let Err(e) = cfg.save() {
            self.state.status_message = format!("Failed to save config: {e}");
        }
        self.state.config = cfg;
    }
}

impl eframe::App for MukhlayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Intercept window close button (X) to keep running in the system tray.
        if ctx.input(|i| i.viewport().close_requested()) && !self.should_quit.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }

        // Poll hotkey events.
        while let Ok(ev) = self.hotkey_rx.try_recv() {
            match ev {
                HotkeyEvent::StartPressed => match self.state.phase {
                    AppPhase::Ready => self.start_listening(ctx),
                    AppPhase::Listening if self.state.config.toggle_mode => {
                        self.stop_and_transcribe(ctx);
                    }
                    _ => {}
                },
                HotkeyEvent::StopPressed => {
                    if self.state.phase == AppPhase::Listening {
                        self.stop_and_transcribe(ctx);
                    }
                }
                HotkeyEvent::Captured(sc) => {
                    if let Some(updated_cfg) = self.state.apply_captured_shortcut(sc) {
                        self.save_config(updated_cfg);
                    }
                }
            }
        }

        // Poll background worker events.
        while let Ok(ev) = self.worker_rx.try_recv() {
            match ev {
                WorkerEvent::DownloadProgress(prog) => {
                    self.state.download_progress = Some(prog);
                }
                WorkerEvent::ModelReady(res) => {
                    self.state.download_progress = None;
                    self.state.model_status = self.model_paths.status();
                    match res {
                        Ok(model) => {
                            self.stt = Some(Arc::new(Mutex::new(model)));
                            self.state.license_text =
                                fs::read_to_string(&self.model_paths.license_txt).ok();
                            self.state.phase = AppPhase::Ready;
                            self.state.status_message = "Model loaded and ready.".into();
                        }
                        Err(err) => {
                            self.state.phase = AppPhase::Error(err.clone());
                            self.state.status_message = err;
                        }
                    }
                }
                WorkerEvent::Typed(res) => match res {
                    Ok(()) => {
                        self.state.status_message =
                            "Inserted at cursor in active window.".into();
                    }
                    Err(e) => {
                        self.state.status_message = format!("Typing failed: {e}");
                    }
                },
                WorkerEvent::TrayToggleListening => match self.state.phase {
                    AppPhase::Ready => self.start_listening(ctx),
                    AppPhase::Listening => self.stop_and_transcribe(ctx),
                    _ => {}
                },
                WorkerEvent::Transcribed(res) => {
                    self.state.phase = AppPhase::Ready;
                    self.state.mic_level = 0.0;
                    self.pill_pos_pt = None;
                    if let Some(tray) = &self._tray {
                        let _ = tray.set_tooltip(Some("Mukhlay — Nepali Voice Typing"));
                    }
                    match res {
                        Ok(text) => {
                            self.state.last_transcript = text.clone();
                            if text.trim().is_empty() {
                                self.state.status_message = "No speech detected.".into();
                            } else {
                                // Insert on a worker thread after a short
                                // delay: the floating pill must close and
                                // keyboard focus must be back in the user's
                                // app (at their cursor) before Cmd+V lands,
                                // otherwise the text goes to Mukhlay itself.
                                self.state.status_message =
                                    "Inserting text at cursor...".into();
                                let mode = self.state.config.typing_mode;
                                let append_space = self.state.config.append_space;
                                let tx = self.worker_tx.clone();
                                let ctx_clone = ctx.clone();
                                thread::spawn(move || {
                                    thread::sleep(Duration::from_millis(220));
                                    let res = typer::type_text(&text, mode, append_space)
                                        .map_err(|e| e.to_string());
                                    let _ = tx.send(WorkerEvent::Typed(res));
                                    ctx_clone.request_repaint();
                                });
                            }
                        }
                        Err(err) => {
                            self.state.status_message = format!("Transcription error: {err}");
                        }
                    }
                }
            }
        }

        // Check 2-minute (auto_stop_seconds) auto-stop timer while listening.
        if self.state.phase == AppPhase::Listening {
            if let Some(rec) = &self.recorder {
                let elapsed = rec.elapsed_secs();
                self.state.listening_elapsed_secs = elapsed;
                self.state.mic_level = rec.current_level();
                if elapsed >= self.state.config.auto_stop_seconds as f32 {
                    self.stop_and_transcribe(ctx);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.state.phase == AppPhase::Transcribing {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        if self.state.config.show_floating_pill
            && matches!(self.state.phase, AppPhase::Listening | AppPhase::Transcribing)
        {
            let pos = self.pill_pos_pt.unwrap_or(egui::pos2(200.0, 200.0));
            let phase = self.state.phase.clone();
            let elapsed = self.state.listening_elapsed_secs;
            let mic_level = self.state.mic_level;
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("mukhlay_floating_pill"),
                egui::ViewportBuilder::default()
                    .with_decorations(false)
                    .with_transparent(false)
                    .with_always_on_top()
                    // Never take keyboard focus: the user's cursor must stay
                    // in the app they are dictating into, or the transcribed
                    // text would be typed into Mukhlay instead.
                    .with_active(false)
                    .with_mouse_passthrough(true)
                    .with_taskbar(false)
                    .with_resizable(false)
                    .with_inner_size([136.0, 34.0])
                    .with_position(pos),
                move |pill_ctx, _| {
                    ui::render_floating_pill(pill_ctx, &phase, elapsed, mic_level);
                },
            );
        }

        let actions = ui::render_main_ui(ctx, &mut self.state);
        for action in actions {
            match action {
                UiAction::StartListening => self.start_listening(ctx),
                UiAction::StopListening => self.stop_and_transcribe(ctx),
                UiAction::BeginCapture(target) => {
                    if target != CaptureTarget::None {
                        self.hotkey_mgr.set_capturing(true);
                    }
                }
                UiAction::CancelCapture => self.hotkey_mgr.set_capturing(false),
                UiAction::SaveConfig(cfg) => self.save_config(cfg),
                UiAction::DownloadModel => self.trigger_download(ctx),
                UiAction::HideToTray => self.hide_to_tray(ctx),
                UiAction::RequestInputMonitoring => {
                    let perm = permissions::request_input_monitoring();
                    self.state.status_message = if perm.input_monitoring {
                        "Input Monitoring granted. Quit Mukhlay fully and relaunch it.".into()
                    } else {
                        "Enable Mukhlay under Input Monitoring, then quit fully and relaunch."
                            .into()
                    };
                }
                UiAction::RequestAccessibility => {
                    let perm = permissions::request_accessibility();
                    self.hotkey_mgr.ensure_running();
                    self.state.status_message =
                        if perm.accessibility && perm.post_event {
                            "Accessibility granted. Shortcut listener restarted.".into()
                        } else {
                            "Enable Mukhlay under Accessibility in System Settings."
                                .into()
                        };
                }
                UiAction::RecheckPermissions => {
                    // Recheck everything in Setup checks: model files,
                    // permissions, and microphone devices.
                    self.state.model_status = self.model_paths.status();
                    self.state.input_devices = audio::list_input_devices();
                    if self.state.model_status.ready
                        && matches!(
                            self.state.phase,
                            AppPhase::ModelMissing | AppPhase::Error(_)
                        )
                    {
                        self.state.phase = AppPhase::LoadingModel;
                        spawn_load_model(
                            self.model_paths.clone(),
                            self.worker_tx.clone(),
                            ctx.clone(),
                        );
                    }
                    let perm = permissions::status();
                    if perm.all_granted() {
                        self.hotkey_mgr.ensure_running();
                        self.state.status_message =
                            "Setup rechecked. Shortcut listener restarted.".into();
                    } else {
                        self.state.status_message = format!(
                            "Still missing: {}. Input Monitoring needs a full quit and relaunch.",
                            perm.missing_summary()
                        );
                    }
                }
                UiAction::QuitApp => {
                    self.should_quit.store(true, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    thread::spawn(|| {
                        thread::sleep(Duration::from_millis(150));
                        std::process::exit(0);
                    });
                }
            }
        }
    }
}

fn configure_devanagari_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "mukta".to_owned(),
        Arc::new(egui::FontData::from_static(text_render::MUKTA_BYTES)),
    );
    fonts
        .families
        .entry(egui::FontFamily::Name("mukta".into()))
        .or_default()
        .push("mukta".to_owned());
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("mukta".to_owned());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push("mukta".to_owned());
    ctx.set_fonts(fonts);
}

fn spawn_load_model(paths: ModelPaths, tx: Sender<WorkerEvent>, ctx: egui::Context) {
    thread::spawn(move || {
        let res = IndicConformerStt::load(&paths.model_onnx, &paths.tokens_txt)
            .map_err(|e| e.to_string());
        let _ = tx.send(WorkerEvent::ModelReady(res));
        ctx.request_repaint();
    });
}

fn load_app_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(ICON_PNG_BYTES).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

fn create_tray_icon(menu: Menu) -> Option<TrayIcon> {
    let (rgba, w, h) = load_app_icon_rgba()?;
    let icon = Icon::from_rgba(rgba, w, h).ok()?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Mukhlay — Nepali Voice Typing")
        .with_icon(icon)
        .build()
        .ok()
}

fn main() -> eframe::Result<()> {
    env_logger::init();
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([560.0, 560.0])
        .with_min_inner_size([500.0, 480.0])
        .with_visible(!start_minimized);

    if let Some((rgba, w, h)) = load_app_icon_rgba() {
        viewport = viewport.with_icon(Arc::new(egui::IconData {
            rgba,
            width: w,
            height: h,
        }));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Mukhlay — Nepali Voice Typing",
        options,
        Box::new(|cc| Ok(Box::new(MukhlayApp::new(cc)))),
    )
}
