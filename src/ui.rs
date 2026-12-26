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
    HideToTray,
    QuitApp,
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

pub fn apply_minimal_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    let bg = egui::Color32::from_rgb(17, 20, 27);
    let panel = egui::Color32::from_rgb(24, 29, 39);
    let widget_bg = egui::Color32::from_rgb(33, 40, 54);
    let widget_hover = egui::Color32::from_rgb(44, 53, 70);
    let border = egui::Color32::from_rgb(45, 54, 72);
    let accent = egui::Color32::from_rgb(16, 185, 129);

    visuals.window_fill = bg;
    visuals.panel_fill = bg;
    visuals.extreme_bg_color = panel;
    visuals.faint_bg_color = panel;
    visuals.selection.bg_fill = accent.gamma_multiply(0.35);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);

    visuals.widgets.noninteractive.bg_fill = panel;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = widget_bg;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = widget_hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, accent);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.active.bg_fill = accent.gamma_multiply(0.25);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, accent);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    ctx.set_style(style);
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(24, 29, 39))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(42, 50, 66)))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
}

pub fn render_main_ui(ctx: &egui::Context, state: &mut UiState) -> Vec<UiAction> {
    let mut actions = Vec::new();
    let mut config_dirty = false;

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(egui::Color32::from_rgb(17, 20, 27))
                .inner_margin(egui::Margin::same(16)),
        )
        .show(ctx, |ui| {
            // Header + Status Pill
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Mukhlay")
                            .size(20.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    );
                    ui.label(
                        egui::RichText::new("Nepali Voice Typing • IndicConformer v1.1.0")
                            .size(12.0)
                            .color(egui::Color32::from_rgb(148, 163, 184)),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match state.phase {
                        AppPhase::Ready => {
                            let btn = egui::Button::new(
                                egui::RichText::new("Start Listening").strong().color(egui::Color32::BLACK),
                            )
                            .fill(egui::Color32::from_rgb(16, 185, 129));
                            if ui.add(btn).clicked() {
                                actions.push(UiAction::StartListening);
                            }
                        }
                        AppPhase::Listening => {
                            let btn = egui::Button::new(
                                egui::RichText::new("Stop & Transcribe").strong().color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(220, 60, 60));
                            if ui.add(btn).clicked() {
                                actions.push(UiAction::StopListening);
                            }
                        }
                        _ => {}
                    }

                    let (pill_bg, pill_fg, pill_text) = match &state.phase {
                        AppPhase::ModelMissing => (
                            egui::Color32::from_rgb(66, 44, 18),
                            egui::Color32::from_rgb(251, 191, 36),
                            "Model Missing".to_string(),
                        ),
                        AppPhase::DownloadingModel => (
                            egui::Color32::from_rgb(23, 47, 79),
                            egui::Color32::from_rgb(96, 165, 250),
                            "Downloading...".to_string(),
                        ),
                        AppPhase::LoadingModel => (
                            egui::Color32::from_rgb(23, 47, 79),
                            egui::Color32::from_rgb(96, 165, 250),
                            "Loading...".to_string(),
                        ),
                        AppPhase::Ready => (
                            egui::Color32::from_rgb(16, 56, 44),
                            egui::Color32::from_rgb(52, 211, 153),
                            "Ready".to_string(),
                        ),
                        AppPhase::Listening => {
                            let secs = state.listening_elapsed_secs as u64;
                            let max_secs = state.config.auto_stop_seconds;
                            (
                                egui::Color32::from_rgb(76, 24, 30),
                                egui::Color32::from_rgb(248, 113, 113),
                                format!(
                                    "Listening {:02}:{:02} / {:02}:{:02}",
                                    secs / 60,
                                    secs % 60,
                                    max_secs / 60,
                                    max_secs % 60
                                ),
                            )
                        }
                        AppPhase::Transcribing => (
                            egui::Color32::from_rgb(53, 33, 79),
                            egui::Color32::from_rgb(192, 132, 252),
                            "Transcribing...".to_string(),
                        ),
                        AppPhase::Error(_) => (
                            egui::Color32::from_rgb(76, 24, 30),
                            egui::Color32::from_rgb(248, 113, 113),
                            "Error".to_string(),
                        ),
                    };

                    egui::Frame::new()
                        .fill(pill_bg)
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(pill_text).color(pill_fg).size(12.5).strong());
                        });
                });
            });

            if let Some(prog) = &state.download_progress {
                ui.add_space(6.0);
                let frac = prog
                    .total_bytes
                    .filter(|&t| t > 0)
                    .map(|t| prog.downloaded_bytes as f32 / t as f32)
                    .unwrap_or(0.0);
                let mb_done = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                let text = if let Some(total) = prog.total_bytes {
                    format!(
                        "{} ({:.1} / {:.1} MB)",
                        prog.file_name,
                        mb_done,
                        total as f64 / (1024.0 * 1024.0)
                    )
                } else {
                    format!("{} ({:.1} MB)", prog.file_name, mb_done)
                };
                ui.add(egui::ProgressBar::new(frac).text(text));
            }

            ui.add_space(10.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                // Shortcuts Card
                card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(egui::RichText::new("Shortcuts").strong().size(13.5));
                    ui.add_space(4.0);

                    egui::Grid::new("shortcuts_grid")
                        .num_columns(2)
                        .spacing([16.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Start Voice Typing");
                            let start_label = if state.capture_target == CaptureTarget::Start {
                                "Press any key or combo...".to_string()
                            } else {
                                state.config.start_shortcut.display_name()
                            };
                            if ui
                                .add(egui::Button::new(egui::RichText::new(start_label).monospace()).min_size(egui::vec2(160.0, 26.0)))
                                .clicked()
                            {
                                if state.capture_target == CaptureTarget::Start {
                                    state.capture_target = CaptureTarget::None;
                                    actions.push(UiAction::CancelCapture);
                                } else {
                                    state.capture_target = CaptureTarget::Start;
                                    actions.push(UiAction::BeginCapture(CaptureTarget::Start));
                                }
                            }
                            ui.end_row();

                            ui.add_enabled(!state.config.toggle_mode, egui::Label::new("Stop & Transcribe"));
                            ui.add_enabled_ui(!state.config.toggle_mode, |ui| {
                                let stop_label = if state.capture_target == CaptureTarget::Stop {
                                    "Press any key or combo...".to_string()
                                } else {
                                    state.config.stop_shortcut.display_name()
                                };
                                if ui
                                    .add(egui::Button::new(egui::RichText::new(stop_label).monospace()).min_size(egui::vec2(160.0, 26.0)))
                                    .clicked()
                                {
                                    if state.capture_target == CaptureTarget::Stop {
                                        state.capture_target = CaptureTarget::None;
                                        actions.push(UiAction::CancelCapture);
                                    } else {
                                        state.capture_target = CaptureTarget::Stop;
                                        actions.push(UiAction::BeginCapture(CaptureTarget::Stop));
                                    }
                                }
                            });
                            ui.end_row();

                            ui.label("Auto-Stop Timeout");
                            ui.horizontal(|ui| {
                                if ui
                                    .add(egui::DragValue::new(&mut state.config.auto_stop_seconds).range(10..=120).suffix(" s"))
                                    .changed()
                                {
                                    config_dirty = true;
                                }
                                ui.label(egui::RichText::new("(max 120s / 2 min)").small().color(egui::Color32::from_rgb(148, 163, 184)));
                            });
                            ui.end_row();
                        });

                    ui.add_space(4.0);
                    if ui
                        .checkbox(&mut state.config.toggle_mode, "Toggle mode (same shortcut starts & stops)")
                        .changed()
                    {
                        config_dirty = true;
                    }
                    if ui
                        .checkbox(&mut state.config.suppress_hotkey, "Suppress shortcut keystroke from active window")
                        .changed()
                    {
                        config_dirty = true;
                    }
                });

                ui.add_space(10.0);

                // Audio, Typing & Startup Card
                card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(egui::RichText::new("Audio & System").strong().size(13.5));
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.label("Microphone");
                        let selected_name = state
                            .config
                            .input_device_name
                            .clone()
                            .unwrap_or_else(|| "System Default".to_string());
                        egui::ComboBox::from_id_salt("mic_select")
                            .width(280.0)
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
                                        .selectable_value(&mut state.config.input_device_name, Some(dev.clone()), dev)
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
                        ui.label("Typing Mode");
                        if ui
                            .radio_value(&mut state.config.typing_mode, TypingMode::SendInputUnicode, "SendInput Unicode")
                            .changed()
                        {
                            config_dirty = true;
                        }
                        if ui
                            .radio_value(&mut state.config.typing_mode, TypingMode::ClipboardPaste, "Clipboard Paste")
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

                    if ui
                        .checkbox(&mut state.config.launch_on_startup, "Start automatically with Windows (in system tray)")
                        .changed()
                    {
                        config_dirty = true;
                    }
                });

                ui.add_space(10.0);

                // Preview Card
                card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Last Transcription").strong().size(13.5));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Model / License").clicked() {
                                state.show_license = !state.show_license;
                            }
                            if matches!(state.phase, AppPhase::ModelMissing | AppPhase::Error(_))
                                && ui.small_button("Download Model").clicked()
                            {
                                actions.push(UiAction::DownloadModel);
                            }
                        });
                    });
                    ui.add_space(4.0);

                    if state.last_transcript.is_empty() {
                        ui.label(
                            egui::RichText::new("Press your Start shortcut, speak Nepali, then press Stop (or wait 2 min).")
                                .color(egui::Color32::from_rgb(148, 163, 184))
                                .size(13.0),
                        );
                    } else {
                        let ppp = ctx.pixels_per_point();
                        let avail_w_pt = ui.available_width().max(100.0);
                        let avail_w_px = (avail_w_pt * ppp).round() as u32;
                        let key = (state.last_transcript.clone(), avail_w_px);
                        if state.preview_cache_key != key || state.preview_texture.is_none() {
                            let text_color = egui::Color32::from_rgb(241, 245, 249);
                            let img = state.shaped_renderer.render_to_color_image(
                                &state.last_transcript,
                                avail_w_px as f32,
                                19.0 * ppp,
                                text_color,
                            );
                            let tex = ctx.load_texture("transcript_preview", img, egui::TextureOptions::LINEAR);
                            state.preview_texture = Some(tex);
                            state.preview_cache_key = key;
                        }
                        if let Some(tex) = &state.preview_texture {
                            let size_pt = egui::vec2(tex.size()[0] as f32 / ppp, tex.size()[1] as f32 / ppp);
                            ui.add(egui::Image::from_texture((tex.id(), size_pt)));
                        }
                    }

                    if state.show_license {
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Verify / Re-download Model").clicked() {
                                actions.push(UiAction::DownloadModel);
                            }
                        });
                        if let Some(lic) = &state.license_text {
                            egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                                ui.monospace(lic);
                            });
                        }
                    }
                });
            });

            // Footer
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let msg = if state.status_message.is_empty() {
                    "Closing this window keeps Mukhlay running in the system tray."
                } else {
                    &state.status_message
                };
                ui.label(
                    egui::RichText::new(msg)
                        .size(11.5)
                        .color(egui::Color32::from_rgb(148, 163, 184)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Quit").clicked() {
                        actions.push(UiAction::QuitApp);
                    }
                    if ui.small_button("Hide to Tray").clicked() {
                        actions.push(UiAction::HideToTray);
                    }
                });
            });
        });

    if config_dirty {
        actions.push(UiAction::SaveConfig(state.config.clone()));
    }

    actions
}
