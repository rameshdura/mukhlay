use crate::audio;
use crate::config::{AppConfig, Shortcut, ThemeMode, TypingMode};
use crate::model_manager::{DownloadProgress, ModelStatus};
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
    RequestInputMonitoring,
    RequestAccessibility,
    RecheckPermissions,
}

pub struct UiState {
    pub config: AppConfig,
    pub phase: AppPhase,
    pub capture_target: CaptureTarget,
    pub listening_elapsed_secs: f32,
    pub mic_level: f32,
    pub last_transcript: String,
    pub status_message: String,
    pub download_progress: Option<DownloadProgress>,
    pub model_status: ModelStatus,
    pub input_devices: Vec<String>,
    pub license_text: Option<String>,
    pub show_license: bool,
    pub shaped_renderer: ShapedTextRenderer,
    pub preview_texture: Option<egui::TextureHandle>,
    pub preview_cache_key: (String, u32, bool),
}

impl UiState {
    pub fn new(
        config: AppConfig,
        phase: AppPhase,
        license_text: Option<String>,
        model_status: ModelStatus,
    ) -> Self {
        Self {
            config,
            phase,
            capture_target: CaptureTarget::None,
            listening_elapsed_secs: 0.0,
            mic_level: 0.0,
            last_transcript: String::new(),
            status_message: String::new(),
            download_progress: None,
            model_status,
            input_devices: audio::list_input_devices(),
            license_text,
            show_license: false,
            shaped_renderer: ShapedTextRenderer::new(),
            preview_texture: None,
            preview_cache_key: (String::new(), 0, true),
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

struct ThemePalette {
    is_dark: bool,
    bg: egui::Color32,
    card: egui::Color32,
    border: egui::Color32,
    widget_bg: egui::Color32,
    widget_hover: egui::Color32,
    text_primary: egui::Color32,
    text_muted: egui::Color32,
    accent: egui::Color32,
    accent_fg: egui::Color32,
}

impl ThemePalette {
    fn from_dark(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                bg: egui::Color32::from_rgb(17, 20, 27),
                card: egui::Color32::from_rgb(24, 29, 39),
                border: egui::Color32::from_rgb(45, 54, 72),
                widget_bg: egui::Color32::from_rgb(33, 40, 54),
                widget_hover: egui::Color32::from_rgb(44, 53, 70),
                text_primary: egui::Color32::from_rgb(241, 245, 249),
                text_muted: egui::Color32::from_rgb(148, 163, 184),
                accent: egui::Color32::from_rgb(16, 185, 129),
                accent_fg: egui::Color32::from_rgb(5, 46, 22),
            }
        } else {
            Self {
                is_dark: false,
                bg: egui::Color32::from_rgb(243, 246, 250),
                card: egui::Color32::from_rgb(255, 255, 255),
                border: egui::Color32::from_rgb(214, 222, 234),
                widget_bg: egui::Color32::from_rgb(233, 238, 246),
                widget_hover: egui::Color32::from_rgb(220, 228, 240),
                text_primary: egui::Color32::from_rgb(15, 23, 42),
                text_muted: egui::Color32::from_rgb(71, 85, 105),
                accent: egui::Color32::from_rgb(5, 150, 105),
                accent_fg: egui::Color32::WHITE,
            }
        }
    }
}

pub fn apply_minimal_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pref = match mode {
        ThemeMode::System => egui::ThemePreference::System,
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
    };
    ctx.set_theme(pref);
    let is_dark = ctx.theme() == egui::Theme::Dark;

    let p = ThemePalette::from_dark(is_dark);
    let mut visuals = if is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.window_fill = p.bg;
    visuals.panel_fill = p.bg;
    visuals.extreme_bg_color = p.card;
    visuals.faint_bg_color = p.widget_bg;
    visuals.override_text_color = Some(p.text_primary);
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.30);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = p.widget_bg;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = p.widget_hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.active.bg_fill = p.accent.gamma_multiply(0.22);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    ctx.set_style(style);
}

fn card_frame(p: &ThemePalette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
}

/// Button whose label never wraps onto a second line: the button grows
/// to fit its text instead of squeezing it when space is tight.
fn no_wrap_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text).wrap_mode(egui::TextWrapMode::Extend)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckState {
    Ok,
    Missing,
    Busy,
}

/// One row of the Setup checks card. Returns true if its action button
/// was clicked. `button` is (label, enabled).
fn check_row(
    ui: &mut egui::Ui,
    p: &ThemePalette,
    state: CheckState,
    label: &str,
    detail: &str,
    button: Option<(&str, bool)>,
) -> bool {
    let (icon, icon_color) = match state {
        CheckState::Ok => ("\u{2713}", egui::Color32::from_rgb(16, 185, 129)),
        CheckState::Missing => ("\u{2717}", egui::Color32::from_rgb(220, 38, 38)),
        CheckState::Busy => ("\u{2026}", egui::Color32::from_rgb(96, 165, 250)),
    };
    ui.label(egui::RichText::new(icon).strong().color(icon_color));
    ui.add(
        egui::Label::new(egui::RichText::new(label).color(p.text_primary))
            .wrap_mode(egui::TextWrapMode::Extend),
    );
    ui.label(egui::RichText::new(detail).size(12.5).color(p.text_muted));
    let clicked = match button {
        Some((text, enabled)) => ui
            .add_enabled(enabled, no_wrap_button(text))
            .clicked(),
        None => {
            ui.label("");
            false
        }
    };
    ui.end_row();
    clicked
}

fn status_pill_colors(phase: &AppPhase, is_dark: bool) -> (egui::Color32, egui::Color32, String) {
    match phase {
        AppPhase::ModelMissing => (
            if is_dark { egui::Color32::from_rgb(66, 44, 18) } else { egui::Color32::from_rgb(254, 243, 199) },
            if is_dark { egui::Color32::from_rgb(251, 191, 36) } else { egui::Color32::from_rgb(146, 64, 14) },
            "Model Missing".to_string(),
        ),
        AppPhase::DownloadingModel => (
            if is_dark { egui::Color32::from_rgb(23, 47, 79) } else { egui::Color32::from_rgb(219, 234, 254) },
            if is_dark { egui::Color32::from_rgb(96, 165, 250) } else { egui::Color32::from_rgb(30, 64, 175) },
            "Downloading...".to_string(),
        ),
        AppPhase::LoadingModel => (
            if is_dark { egui::Color32::from_rgb(23, 47, 79) } else { egui::Color32::from_rgb(219, 234, 254) },
            if is_dark { egui::Color32::from_rgb(96, 165, 250) } else { egui::Color32::from_rgb(30, 64, 175) },
            "Loading...".to_string(),
        ),
        AppPhase::Ready => (
            if is_dark { egui::Color32::from_rgb(16, 56, 44) } else { egui::Color32::from_rgb(209, 250, 229) },
            if is_dark { egui::Color32::from_rgb(52, 211, 153) } else { egui::Color32::from_rgb(6, 95, 70) },
            "Ready".to_string(),
        ),
        AppPhase::Listening => (
            if is_dark { egui::Color32::from_rgb(76, 24, 30) } else { egui::Color32::from_rgb(254, 226, 226) },
            if is_dark { egui::Color32::from_rgb(248, 113, 113) } else { egui::Color32::from_rgb(153, 27, 27) },
            "Listening".to_string(),
        ),
        AppPhase::Transcribing => (
            if is_dark { egui::Color32::from_rgb(53, 33, 79) } else { egui::Color32::from_rgb(243, 232, 255) },
            if is_dark { egui::Color32::from_rgb(192, 132, 252) } else { egui::Color32::from_rgb(107, 33, 168) },
            "Transcribing...".to_string(),
        ),
        AppPhase::Error(_) => (
            if is_dark { egui::Color32::from_rgb(76, 24, 30) } else { egui::Color32::from_rgb(254, 226, 226) },
            if is_dark { egui::Color32::from_rgb(248, 113, 113) } else { egui::Color32::from_rgb(153, 27, 27) },
            "Error".to_string(),
        ),
    }
}

pub fn render_main_ui(ctx: &egui::Context, state: &mut UiState) -> Vec<UiAction> {
    apply_minimal_theme(ctx, state.config.theme_mode);
    let p = ThemePalette::from_dark(ctx.style().visuals.dark_mode);

    let mut actions = Vec::new();
    let mut config_dirty = false;

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.bg)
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
                            .color(p.text_primary),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new("Nepali Voice Typing • IndicConformer v1.1.0")
                                .size(12.0)
                                .color(p.text_muted),
                        )
                        .wrap_mode(egui::TextWrapMode::Extend),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match state.phase {
                        AppPhase::Ready => {
                            let btn = no_wrap_button(
                                egui::RichText::new("Start Listening").strong().color(p.accent_fg),
                            )
                            .fill(p.accent)
                            .min_size(egui::vec2(136.0, 30.0));
                            if ui.add(btn).clicked() {
                                actions.push(UiAction::StartListening);
                            }
                        }
                        AppPhase::Listening => {
                            let btn = no_wrap_button(
                                egui::RichText::new("Stop & Transcribe").strong().color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(220, 38, 38))
                            .min_size(egui::vec2(150.0, 30.0));
                            if ui.add(btn).clicked() {
                                actions.push(UiAction::StopListening);
                            }
                        }
                        _ => {}
                    }

                    let (pill_bg, pill_fg, mut pill_text) = status_pill_colors(&state.phase, p.is_dark);
                    if state.phase == AppPhase::Listening {
                        let secs = state.listening_elapsed_secs as u64;
                        let max_secs = state.config.auto_stop_seconds;
                        pill_text = format!(
                            "Listening {:02}:{:02} / {:02}:{:02}",
                            secs / 60,
                            secs % 60,
                            max_secs / 60,
                            max_secs % 60
                        );
                    }

                    egui::Frame::new()
                        .fill(pill_bg)
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(pill_text).color(pill_fg).size(12.5).strong(),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            );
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
                // Setup checks: model download, macOS permissions, microphone.
                // Always visible so the state of every requirement is obvious.
                let perm = crate::permissions::status();
                let model_busy = matches!(
                    state.phase,
                    AppPhase::DownloadingModel | AppPhase::LoadingModel
                );
                let model_ok = state.model_status.ready && !model_busy;
                let mic_ok = !state.input_devices.is_empty();
                let all_ok = model_ok && perm.all_granted() && mic_ok;
                card_frame(&p).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new("Setup checks")
                                    .strong()
                                    .size(13.5)
                                    .color(p.text_primary),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                        let (summary, summary_color) = if all_ok {
                            ("All good", egui::Color32::from_rgb(16, 185, 129))
                        } else if model_busy {
                            ("Working\u{2026}", egui::Color32::from_rgb(96, 165, 250))
                        } else {
                            ("Needs attention", egui::Color32::from_rgb(220, 38, 38))
                        };
                        ui.label(
                            egui::RichText::new(summary).size(12.5).strong().color(summary_color),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(no_wrap_button("Recheck")).clicked() {
                                actions.push(UiAction::RecheckPermissions);
                            }
                        });
                    });
                    ui.add_space(4.0);

                    egui::Grid::new("setup_checks_grid")
                        .num_columns(4)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            // Speech model download / integrity
                            let (model_state, model_detail, model_btn) = match state.phase {
                                AppPhase::DownloadingModel => (
                                    CheckState::Busy,
                                    "Downloading\u{2026}".to_string(),
                                    Some(("Downloading", false)),
                                ),
                                AppPhase::LoadingModel => (
                                    CheckState::Busy,
                                    format!("{} \u{00b7} loading", state.model_status.detail()),
                                    None,
                                ),
                                _ if state.model_status.ready => (
                                    CheckState::Ok,
                                    state.model_status.detail(),
                                    Some((
                                        "Verify",
                                        !matches!(
                                            state.phase,
                                            AppPhase::Listening | AppPhase::Transcribing
                                        ),
                                    )),
                                ),
                                _ => (
                                    CheckState::Missing,
                                    state.model_status.detail(),
                                    Some(("Download Model", true)),
                                ),
                            };
                            if check_row(
                                ui,
                                &p,
                                model_state,
                                "Speech model",
                                &model_detail,
                                model_btn,
                            ) {
                                actions.push(UiAction::DownloadModel);
                            }

                            if cfg!(target_os = "macos") {
                                if check_row(
                                    ui,
                                    &p,
                                    if perm.input_monitoring {
                                        CheckState::Ok
                                    } else {
                                        CheckState::Missing
                                    },
                                    "Input Monitoring",
                                    if perm.input_monitoring {
                                        "Shortcut works in other apps"
                                    } else {
                                        "Needed for the global shortcut"
                                    },
                                    if perm.input_monitoring {
                                        None
                                    } else {
                                        Some(("Grant", true))
                                    },
                                ) {
                                    actions.push(UiAction::RequestInputMonitoring);
                                }

                                let typing_ok = perm.accessibility && perm.post_event;
                                if check_row(
                                    ui,
                                    &p,
                                    if typing_ok {
                                        CheckState::Ok
                                    } else {
                                        CheckState::Missing
                                    },
                                    "Accessibility",
                                    if typing_ok {
                                        "Can type into other apps"
                                    } else {
                                        "Needed to paste at the cursor"
                                    },
                                    if typing_ok { None } else { Some(("Grant", true)) },
                                ) {
                                    actions.push(UiAction::RequestAccessibility);
                                }
                            }

                            let mic_detail = if mic_ok {
                                format!("{} input device(s) found", state.input_devices.len())
                            } else {
                                "No input device found".to_string()
                            };
                            if check_row(
                                ui,
                                &p,
                                if mic_ok { CheckState::Ok } else { CheckState::Missing },
                                "Microphone",
                                &mic_detail,
                                Some(("Refresh", true)),
                            ) {
                                state.input_devices = audio::list_input_devices();
                            }
                        });

                    if cfg!(target_os = "macos") && !perm.input_monitoring {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "After granting Input Monitoring, quit Mukhlay fully (menu bar icon, not just closing this window) and relaunch it.",
                            )
                            .small()
                            .color(p.text_muted),
                        );
                    }
                });
                ui.add_space(10.0);

                // Shortcuts Card
                card_frame(&p).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(egui::RichText::new("Shortcuts").strong().size(13.5).color(p.text_primary));
                    ui.add_space(4.0);

                    egui::Grid::new("shortcuts_grid")
                        .num_columns(2)
                        .spacing([16.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Start Voice Typing").color(p.text_primary));
                            let start_label = if state.capture_target == CaptureTarget::Start {
                                "Press a key\u{2026}".to_string()
                            } else {
                                state.config.start_shortcut.display_name()
                            };
                            if ui
                                .add(
                                    no_wrap_button(egui::RichText::new(start_label).monospace().color(p.text_primary))
                                        .min_size(egui::vec2(160.0, 26.0)),
                                )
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

                            let stop_label_color = if state.config.toggle_mode {
                                p.text_muted
                            } else {
                                p.text_primary
                            };
                            ui.label(egui::RichText::new("Stop & Transcribe").color(stop_label_color));
                            ui.add_enabled_ui(!state.config.toggle_mode, |ui| {
                                let stop_label = if state.capture_target == CaptureTarget::Stop {
                                    "Press a key\u{2026}".to_string()
                                } else {
                                    state.config.stop_shortcut.display_name()
                                };
                                if ui
                                    .add(
                                        no_wrap_button(egui::RichText::new(stop_label).monospace().color(stop_label_color))
                                            .min_size(egui::vec2(160.0, 26.0)),
                                    )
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

                            ui.label(egui::RichText::new("Auto-Stop Timeout").color(p.text_primary));
                            ui.horizontal(|ui| {
                                if ui
                                    .add(egui::DragValue::new(&mut state.config.auto_stop_seconds).range(10..=120).suffix(" s"))
                                    .changed()
                                {
                                    config_dirty = true;
                                }
                                ui.label(egui::RichText::new("(max 120s / 2 min)").small().color(p.text_muted));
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
                card_frame(&p).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(egui::RichText::new("Audio & System").strong().size(13.5).color(p.text_primary));
                    ui.add_space(4.0);

                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Microphone").color(p.text_primary));
                        let selected_name = state
                            .config
                            .input_device_name
                            .clone()
                            .unwrap_or_else(|| "System Default".to_string());
                        egui::ComboBox::from_id_salt("mic_select")
                            .width((ui.available_width() - 190.0).clamp(180.0, 300.0))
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
                        if ui.add(no_wrap_button("Refresh")).clicked() {
                            state.input_devices = audio::list_input_devices();
                        }
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Typing Mode").color(p.text_primary));
                        let unicode_label = if cfg!(target_os = "macos") {
                            "Direct Unicode"
                        } else {
                            "SendInput Unicode"
                        };
                        let paste_label = if cfg!(target_os = "macos") {
                            "Clipboard Paste (recommended)"
                        } else {
                            "Clipboard Paste"
                        };
                        if ui
                            .radio_value(&mut state.config.typing_mode, TypingMode::ClipboardPaste, paste_label)
                            .changed()
                        {
                            config_dirty = true;
                        }
                        if ui
                            .radio_value(&mut state.config.typing_mode, TypingMode::SendInputUnicode, unicode_label)
                            .changed()
                        {
                            config_dirty = true;
                        }
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Theme").color(p.text_primary));
                        if ui
                            .radio_value(&mut state.config.theme_mode, ThemeMode::System, "System")
                            .changed()
                        {
                            config_dirty = true;
                        }
                        if ui
                            .radio_value(&mut state.config.theme_mode, ThemeMode::Dark, "Dark")
                            .changed()
                        {
                            config_dirty = true;
                        }
                        if ui
                            .radio_value(&mut state.config.theme_mode, ThemeMode::Light, "Light")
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

                    if cfg!(windows)
                        && ui
                            .checkbox(&mut state.config.launch_on_startup, "Start automatically with Windows (in system tray)")
                            .changed()
                    {
                        config_dirty = true;
                    }

                    if ui
                        .checkbox(&mut state.config.show_floating_pill, "Show floating voice waves pill below cursor")
                        .changed()
                    {
                        config_dirty = true;
                    }
                });

                ui.add_space(10.0);

                // Preview Card
                card_frame(&p).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Last Transcription").strong().size(13.5).color(p.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(no_wrap_button("Model / License").small()).clicked() {
                                state.show_license = !state.show_license;
                            }
                        });
                    });
                    ui.add_space(4.0);

                    if state.last_transcript.is_empty() {
                        ui.label(
                            egui::RichText::new("Press your Start shortcut, speak Nepali, then press Stop (or wait 2 min).")
                                .color(p.text_muted)
                                .size(13.0),
                        );
                    } else {
                        let ppp = ctx.pixels_per_point();
                        let avail_w_pt = ui.available_width().max(100.0);
                        let avail_w_px = (avail_w_pt * ppp).round() as u32;
                        let key = (state.last_transcript.clone(), avail_w_px, p.is_dark);
                        if state.preview_cache_key != key || state.preview_texture.is_none() {
                            let img = state.shaped_renderer.render_to_color_image(
                                &state.last_transcript,
                                avail_w_px as f32,
                                19.0 * ppp,
                                p.text_primary,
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
                        if let Some(lic) = &state.license_text {
                            egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                                ui.label(egui::RichText::new(lic).monospace().color(p.text_muted));
                            });
                        }
                    }
                });
            });

            // Footer
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let msg = if state.status_message.is_empty() {
                    if cfg!(target_os = "macos") {
                        "Closing this window keeps Mukhlay running in the menu bar."
                    } else {
                        "Closing this window keeps Mukhlay running in the system tray."
                    }
                } else {
                    &state.status_message
                };
                ui.add(
                    egui::Label::new(egui::RichText::new(msg).size(11.5).color(p.text_muted))
                        .wrap_mode(egui::TextWrapMode::Truncate),
                )
                .on_hover_text(msg);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(no_wrap_button("Quit").small()).clicked() {
                        actions.push(UiAction::QuitApp);
                    }
                    let hide_label = if cfg!(target_os = "macos") {
                        "Hide to Menu Bar"
                    } else {
                        "Hide to Tray"
                    };
                    if ui.add(no_wrap_button(hide_label).small()).clicked() {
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

pub fn render_floating_pill(ctx: &egui::Context, phase: &AppPhase, elapsed_secs: f32, mic_level: f32) {
    let time = ctx.input(|i| i.time) as f32;
    let is_transcribing = *phase == AppPhase::Transcribing;
    let speaking = mic_level > 0.08;

    let bg = egui::Color32::from_rgba_unmultiplied(15, 20, 29, 238);
    let border_color = if is_transcribing {
        egui::Color32::from_rgb(168, 85, 247)
    } else if speaking {
        egui::Color32::from_rgb(16, 185, 129)
    } else {
        egui::Color32::from_rgb(60, 72, 92)
    };

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            let painter = ui.painter();
            painter.rect(
                rect,
                egui::CornerRadius::ZERO,
                bg,
                egui::Stroke::new(1.5_f32, border_color),
                egui::StrokeKind::Inside,
            );

            // 7 animated vertical wave bars
            let bar_count = 7usize;
            let bar_w = 3.5f32;
            let gap = 3.5f32;
            let start_x = rect.left() + 14.0;
            let center_y = rect.center().y;
            let max_h = 18.0f32;

            for i in 0..bar_count {
                let phase_offset = i as f32 * 0.75;
                let wave = if is_transcribing {
                    0.35 + 0.45 * ((time * 6.0 + phase_offset).sin() * 0.5 + 0.5)
                } else {
                    let env = 1.0 - ((i as f32 - 3.0).abs() / 4.0) * 0.35;
                    let idle = 0.16 + 0.08 * ((time * 3.0 + phase_offset).sin() * 0.5 + 0.5);
                    let active = mic_level * env * (0.65 + 0.35 * ((time * 14.0 + phase_offset).sin() * 0.5 + 0.5));
                    (idle + active).clamp(0.15, 1.0)
                };

                let h = (wave * max_h).max(3.5);
                let x = start_x + i as f32 * (bar_w + gap);
                let bar_rect = egui::Rect::from_center_size(
                    egui::pos2(x + bar_w * 0.5, center_y),
                    egui::vec2(bar_w, h),
                );
                let bar_color = if is_transcribing {
                    egui::Color32::from_rgb(192, 132, 252)
                } else if speaking {
                    egui::Color32::from_rgb(52, 211, 153)
                } else {
                    egui::Color32::from_rgb(148, 163, 184)
                };
                painter.rect_filled(bar_rect, egui::CornerRadius::same(2), bar_color);
            }

            let label = if is_transcribing {
                "...".to_string()
            } else {
                let secs = elapsed_secs as u64;
                format!("{}:{:02}", secs / 60, secs % 60)
            };
            painter.text(
                egui::pos2(rect.right() - 12.0, center_y),
                egui::Align2::RIGHT_CENTER,
                label,
                egui::FontId::monospace(11.5),
                egui::Color32::from_rgb(226, 232, 240),
            );
        });
}
