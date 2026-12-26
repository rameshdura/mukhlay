use crate::audio;
use crate::config::{AppConfig, Shortcut, TypingMode};
use crate::model_manager::DownloadProgress;
use crate::text_render::ShapedTextRenderer;
use eframe::egui;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureTarget {
    None,
    Start,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppPhase {
    ModelMissing,
    DownloadingModel,
    LoadingModel,
    Ready,
    Listening,
    Transcribing,
    Error(String),
}

pub enum UiAction {
    StartListening,
    StopListening,
    BeginCapture(CaptureTarget),
    CancelCapture,
    SaveConfig(AppConfig),
    DownloadModel,
}

pub struct UiState {
    pub config: AppConfig,
    pub phase: AppPhase,
    pub capture_target: CaptureTarget,
    pub listening_elapsed_secs: f32,
    pub last_transcript: String,
    pub status_message: String,
    pub download_progress: Option<DownloadProgress>,
    pub input_devices: Vec<String>,
    pub license_text: Option<String>,
    pub show_license: bool,
    pub shaped_renderer: ShapedTextRenderer,
    pub preview_texture: Option<egui::TextureHandle>,
    pub preview_cache_key: (String, u32),
}

impl UiState {
    pub fn new(config: AppConfig, phase: AppPhase, license_text: Option<String>) -> Self {
        Self {
            config,
            phase,
            capture_target: CaptureTarget::None,
            listening_elapsed_secs: 0.0,
            last_transcript: String::new(),
            status_message: String::new(),
            download_progress: None,
            input_devices: audio::list_input_devices(),
            license_text,
            show_license: false,
            shaped_renderer: ShapedTextRenderer::new(),
            preview_texture: None,
            preview_cache_key: (String::new(), 0),
        }
    }

    pub fn apply_captured_shortcut(&mut self, sc: Shortcut) -> Option<AppConfig> {
        match self.capture_target {
            CaptureTarget::Start => {
                self.config.start_shortcut = sc;
                self.capture_target = CaptureTarget::None;
                Some(self.config.clone())
            }
            CaptureTarget::Stop => {
                self.config.stop_shortcut = sc;
                self.capture_target = CaptureTarget::None;
                Some(self.config.clone())
            }
            CaptureTarget::None => None,
        }
    }
}

pub fn render_main_ui(ctx: &egui::Context, state: &mut UiState) -> Vec<UiAction> {
    let mut actions = Vec::new();
    let mut config_dirty = false;

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.heading("Mukhlay — Nepali Voice Typing");
        ui.label("Offline post-speech STT powered by YohoStudio IndicConformer Large v1.1.0");
        ui.separator();

        // Status banner
        ui.horizontal(|ui| {
            let (badge_color, label) = match &state.phase {
                AppPhase::ModelMissing => (egui::Color32::from_rgb(200, 130, 40), "Model Not Downloaded".to_string()),
                AppPhase::DownloadingModel => (egui::Color32::from_rgb(60, 140, 220), "Downloading Model...".to_string()),
                AppPhase::LoadingModel => (egui::Color32::from_rgb(60, 140, 220), "Loading Model...".to_string()),
                AppPhase::Ready => (egui::Color32::from_rgb(40, 170, 90), "Ready".to_string()),
                AppPhase::Listening => {
                    let secs = state.listening_elapsed_secs as u64;
                    let max_secs = state.config.auto_stop_seconds;
                    (
                        egui::Color32::from_rgb(220, 60, 60),
                        format!(
                            "Listening... {:02}:{:02} / {:02}:{:02}",
                            secs / 60,
                            secs % 60,
                            max_secs / 60,
                            max_secs % 60
                        ),
                    )
                }
                AppPhase::Transcribing => (egui::Color32::from_rgb(170, 100, 220), "Transcribing...".to_string()),
                AppPhase::Error(err) => (egui::Color32::from_rgb(220, 60, 60), format!("Error: {err}")),
            };
            ui.colored_label(badge_color, egui::RichText::new(label).strong().size(15.0));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match state.phase {
                    AppPhase::Ready => {
                        if ui.button("Start Listening").clicked() {
                            actions.push(UiAction::StartListening);
                        }
                    }
                    AppPhase::Listening => {
                        if ui.button("Stop & Transcribe").clicked() {
                            actions.push(UiAction::StopListening);
                        }
                    }
                    _ => {}
                }
            });
        });

        if let Some(prog) = &state.download_progress {
            let frac = prog
                .total_bytes
                .filter(|&t| t > 0)
                .map(|t| prog.downloaded_bytes as f32 / t as f32)
                .unwrap_or(0.0);
            let mb_done = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
            let text = if let Some(total) = prog.total_bytes {
                format!("{} ({:.1} / {:.1} MB)", prog.file_name, mb_done, total as f64 / (1024.0 * 1024.0))
            } else {
                format!("{} ({:.1} MB)", prog.file_name, mb_done)
            };
            ui.add(egui::ProgressBar::new(frac).text(text));
        }

        if !state.status_message.is_empty() {
            ui.small(&state.status_message);
        }

        ui.add_space(8.0);
        egui::CollapsingHeader::new("Shortcuts (Single Key or Combo)")
            .default_open(true)
            .show(ui, |ui| {
                // Start shortcut
                ui.horizontal(|ui| {
                    ui.label("Start Voice Typing:");
                    let btn_label = if state.capture_target == CaptureTarget::Start {
                        "Press any key or combo...".to_string()
                    } else {
                        state.config.start_shortcut.display_name()
                    };
                    if ui.button(btn_label).clicked() {
                        if state.capture_target == CaptureTarget::Start {
                            state.capture_target = CaptureTarget::None;
                            actions.push(UiAction::CancelCapture);
                        } else {
                            state.capture_target = CaptureTarget::Start;
                            actions.push(UiAction::BeginCapture(CaptureTarget::Start));
                        }
                    }
                });

                // Stop shortcut
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!state.config.toggle_mode, |ui| {
                        ui.label("Stop & Transcribe:");
                        let btn_label = if state.capture_target == CaptureTarget::Stop {
                            "Press any key or combo...".to_string()
                        } else {
                            state.config.stop_shortcut.display_name()
                        };
                        if ui.button(btn_label).clicked() {
                            if state.capture_target == CaptureTarget::Stop {
                                state.capture_target = CaptureTarget::None;
                                actions.push(UiAction::CancelCapture);
                            } else {
                                state.capture_target = CaptureTarget::Stop;
                                actions.push(UiAction::BeginCapture(CaptureTarget::Stop));
                            }
                        }
                    });
                });

                if ui
                    .checkbox(
                        &mut state.config.toggle_mode,
                        "Toggle mode (use Start shortcut to also stop & transcribe)",
                    )
                    .changed()
                {
                    config_dirty = true;
                }

                if ui
                    .checkbox(
                        &mut state.config.suppress_hotkey,
                        "Suppress shortcut keystroke from active application",
                    )
                    .changed()
                {
                    config_dirty = true;
                }

                ui.horizontal(|ui| {
                    ui.label("Auto-stop timeout (seconds):");
                    if ui
                        .add(egui::DragValue::new(&mut state.config.auto_stop_seconds).range(10..=120))
                        .changed()
                    {
                        config_dirty = true;
                    }
                    ui.small("(Max / default: 120s = 2 minutes)");
                });
            });

        ui.add_space(6.0);
        egui::CollapsingHeader::new("Audio & Typing")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Microphone:");
                    let selected_name = state
                        .config
                        .input_device_name
                        .clone()
                        .unwrap_or_else(|| "System Default".to_string());
                    egui::ComboBox::from_id_salt("mic_select")
                        .selected_text(selected_name)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(&mut state.config.input_device_name, None, "System Default")
                                .changed()
                            {
                                config_dirty = true;
                            }
                            for dev in &state.input_devices {
                                if ui
                                    .selectable_value(
                                        &mut state.config.input_device_name,
                                        Some(dev.clone()),
                                        dev,
                                    )
                                    .changed()
                                {
                                    config_dirty = true;
                                }
                            }
                        });
                    if ui.button("Refresh").clicked() {
                        state.input_devices = audio::list_input_devices();
                    }
                });

                ui.horizontal(|ui| {
                    ui.label("Typing Mode:");
                    if ui
                        .radio_value(
                            &mut state.config.typing_mode,
                            TypingMode::SendInputUnicode,
                            "SendInput Unicode (Recommended)",
                        )
                        .changed()
                    {
                        config_dirty = true;
                    }
                    if ui
                        .radio_value(
                            &mut state.config.typing_mode,
                            TypingMode::ClipboardPaste,
                            "Clipboard Paste (Ctrl+V)",
                        )
                        .changed()
                    {
                        config_dirty = true;
                    }
                });

                if ui
                    .checkbox(&mut state.config.append_space, "Append trailing space after typing")
                    .changed()
                {
                    config_dirty = true;
                }
            });

        ui.add_space(6.0);
        egui::CollapsingHeader::new("Model (YohoStudio Nepali IndicConformer Large v1.1.0)")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Download / Verify Model").clicked() {
                        actions.push(UiAction::DownloadModel);
                    }
                    if state.license_text.is_some() && ui.button("View License").clicked() {
                        state.show_license = !state.show_license;
                    }
                });
                if state.show_license {
                    if let Some(lic) = &state.license_text {
                        egui::ScrollArea::vertical()
                            .max_height(120.0)
                            .show(ui, |ui| {
                                ui.monospace(lic);
                            });
                    }
                }
            });

        ui.add_space(8.0);
        ui.separator();
        ui.label("Last Transcription:");
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(48.0);
            if state.last_transcript.is_empty() {
                ui.weak("No transcription yet. Press your Start shortcut, speak Nepali, then press Stop (or wait 2 min).");
            } else {
                let ppp = ctx.pixels_per_point();
                let avail_w_pt = ui.available_width().max(100.0);
                let avail_w_px = (avail_w_pt * ppp).round() as u32;
                let key = (state.last_transcript.clone(), avail_w_px);
                if state.preview_cache_key != key || state.preview_texture.is_none() {
                    let text_color = ui.visuals().text_color();
                    let img = state.shaped_renderer.render_to_color_image(
                        &state.last_transcript,
                        avail_w_px as f32,
                        18.0 * ppp,
                        text_color,
                    );
                    let tex = ctx.load_texture(
                        "transcript_preview",
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    state.preview_texture = Some(tex);
                    state.preview_cache_key = key;
                }
                if let Some(tex) = &state.preview_texture {
                    let size_pt = egui::vec2(tex.size()[0] as f32 / ppp, tex.size()[1] as f32 / ppp);
                    ui.add(egui::Image::from_texture((tex.id(), size_pt)));
                }
            }
        });
    });

    if config_dirty {
        actions.push(UiAction::SaveConfig(state.config.clone()));
    }

    actions
}
