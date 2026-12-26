#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod hotkeys;
mod model_manager;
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
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use stt::IndicConformerStt;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use ui::{AppPhase, CaptureTarget, UiAction, UiState};

enum WorkerEvent {
    DownloadProgress(DownloadProgress),
    ModelReady(Result<IndicConformerStt, String>),
    Transcribed(Result<String, String>),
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
    tray_show_id: tray_icon::menu::MenuId,
    tray_toggle_id: tray_icon::menu::MenuId,
    tray_quit_id: tray_icon::menu::MenuId,
}

impl MukhlayApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_devanagari_font(&cc.egui_ctx);
        let config = AppConfig::load();
        let model_paths = ModelPaths::resolve().expect("Failed to resolve model directory");
        let license_text = fs::read_to_string(&model_paths.license_txt).ok();

        let (hotkey_tx, hotkey_rx) = mpsc::channel();
        let hotkey_mgr = HotkeyManager::start(
            HotkeyConfig {
                start: config.start_shortcut.clone(),
                stop: config.stop_shortcut.clone(),
                toggle_mode: config.toggle_mode,
                suppress: config.suppress_hotkey,
            },
            hotkey_tx,
        );

        let (worker_tx, worker_rx) = mpsc::channel();

        let initial_phase = if model_paths.is_ready() {
            AppPhase::LoadingModel
        } else {
            AppPhase::ModelMissing
        };

        let mut state = UiState::new(config, initial_phase.clone(), license_text);

        if initial_phase == AppPhase::LoadingModel {
            spawn_load_model(model_paths.clone(), worker_tx.clone(), cc.egui_ctx.clone());
        } else {
            state.status_message = "Click 'Download / Verify Model' to fetch IndicConformer Nepali Large v1.1.0 (126 MB).".into();
        }

        // Setup system tray
        let menu = Menu::new();
        let show_item = MenuItem::new("Open Mukhlay Settings", true, None);
        let toggle_item = MenuItem::new("Start / Stop Listening", true, None);
        let quit_item = MenuItem::new("Exit", true, None);
        let tray_show_id = show_item.id().clone();
        let tray_toggle_id = toggle_item.id().clone();
        let tray_quit_id = quit_item.id().clone();
        let _ = menu.append(&show_item);
        let _ = menu.append(&toggle_item);
        let _ = menu.append(&quit_item);

        let tray = create_tray_icon(menu);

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
            tray_show_id,
            tray_toggle_id,
            tray_quit_id,
        }
    }

    fn start_listening(&mut self) {
        if self.state.phase != AppPhase::Ready {
            return;
        }
        match AudioRecorder::start(self.state.config.input_device_name.as_deref()) {
            Ok(rec) => {
                self.recorder = Some(rec);
                self.state.listening_elapsed_secs = 0.0;
                self.state.phase = AppPhase::Listening;
                self.state.status_message = "Recording audio... Press Stop shortcut or wait 2 minutes.".into();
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
                let mut model = stt_arc.lock().map_err(|_| anyhow::anyhow!("Model lock poisoned"))?;
                model.transcribe(&samples)
            })();
            let _ = tx.send(WorkerEvent::Transcribed(res.map_err(|e| e.to_string())));
            ctx_clone.request_repaint();
        });
    }

    fn trigger_download(&mut self, ctx: &egui::Context) {
        if matches!(self.state.phase, AppPhase::DownloadingModel | AppPhase::LoadingModel) {
            return;
        }
        self.state.phase = AppPhase::DownloadingModel;
        self.state.status_message = "Downloading model from dl.yohostudios.com...".into();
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
        if let Err(e) = cfg.save() {
            self.state.status_message = format!("Failed to save config: {e}");
        }
        self.state.config = cfg;
    }
}

impl eframe::App for MukhlayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Minimize to tray instead of quitting when window close button is clicked?
        // Keep standard close or allow tray restore; we handle tray events below.
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.tray_show_id {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            } else if ev.id == self.tray_toggle_id {
                match self.state.phase {
                    AppPhase::Ready => self.start_listening(),
                    AppPhase::Listening => self.stop_and_transcribe(ctx),
                    _ => {}
                }
            } else if ev.id == self.tray_quit_id {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // Poll hotkey events
        while let Ok(ev) = self.hotkey_rx.try_recv() {
            match ev {
                HotkeyEvent::StartPressed => match self.state.phase {
                    AppPhase::Ready => self.start_listening(),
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

        // Poll background worker events
        while let Ok(ev) = self.worker_rx.try_recv() {
            match ev {
                WorkerEvent::DownloadProgress(prog) => {
                    self.state.download_progress = Some(prog);
                }
                WorkerEvent::ModelReady(res) => {
                    self.state.download_progress = None;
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
                WorkerEvent::Transcribed(res) => {
                    self.state.phase = AppPhase::Ready;
                    match res {
                        Ok(text) => {
                            self.state.last_transcript = text.clone();
                            if text.is_empty() {
                                self.state.status_message = "No speech detected.".into();
                            } else if let Err(e) = typer::type_text(
                                &text,
                                self.state.config.typing_mode,
                                self.state.config.append_space,
                            ) {
                                self.state.status_message = format!("Typing failed: {e}");
                            } else {
                                self.state.status_message = "Typed into active window.".into();
                            }
                        }
                        Err(err) => {
                            self.state.status_message = format!("Transcription error: {err}");
                        }
                    }
                }
            }
        }

        // Check 2-minute (auto_stop_seconds) auto-stop timer while listening
        if self.state.phase == AppPhase::Listening {
            if let Some(rec) = &self.recorder {
                let elapsed = rec.elapsed_secs();
                self.state.listening_elapsed_secs = elapsed;
                if elapsed >= self.state.config.auto_stop_seconds as f32 {
                    self.stop_and_transcribe(ctx);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            ctx.request_repaint_after(Duration::from_millis(150));
        }

        let actions = ui::render_main_ui(ctx, &mut self.state);
        for action in actions {
            match action {
                UiAction::StartListening => self.start_listening(),
                UiAction::StopListening => self.stop_and_transcribe(ctx),
                UiAction::BeginCapture(target) => {
                    if target != CaptureTarget::None {
                        self.hotkey_mgr.set_capturing(true);
                    }
                }
                UiAction::CancelCapture => self.hotkey_mgr.set_capturing(false),
                UiAction::SaveConfig(cfg) => self.save_config(cfg),
                UiAction::DownloadModel => self.trigger_download(ctx),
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

fn create_tray_icon(menu: Menu) -> Option<TrayIcon> {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * size + x) * 4) as usize;
            if dist <= 14.0 {
                rgba[idx] = 35;
                rgba[idx + 1] = 155;
                rgba[idx + 2] = 140;
                rgba[idx + 3] = 255;
            }
        }
    }
    let icon = Icon::from_rgba(rgba, size, size).ok()?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Mukhlay — Nepali Voice Typing")
        .with_icon(icon)
        .build()
        .ok()
}

fn main() -> eframe::Result<()> {
    env_logger::init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 520.0])
            .with_min_inner_size([480.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Mukhlay — Nepali Voice Typing",
        options,
        Box::new(|cc| Ok(Box::new(MukhlayApp::new(cc)))),
    )
}
