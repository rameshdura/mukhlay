use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Represents a global keyboard shortcut: either a single key or a modifier+key combo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows Virtual-Key code (e.g. 0x78 for F9, 0x20 for Space).
    pub vk: u32,
}

impl Shortcut {
    pub fn single(vk: u32) -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            vk,
        }
    }

    pub fn combo(ctrl: bool, alt: bool, shift: bool, win: bool, vk: u32) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            win,
            vk,
        }
    }

    pub fn display_name(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl && !is_ctrl_vk(self.vk) {
            parts.push("Ctrl".to_string());
        }
        if self.alt && !is_alt_vk(self.vk) {
            parts.push("Alt".to_string());
        }
        if self.shift && !is_shift_vk(self.vk) {
            parts.push("Shift".to_string());
        }
        if self.win && !is_win_vk(self.vk) {
            parts.push(
                if cfg!(target_os = "macos") {
                    "Cmd"
                } else {
                    "Win"
                }
                .to_string(),
            );
        }
        parts.push(vk_name(self.vk));
        parts.join("+")
    }
}

pub fn is_ctrl_vk(vk: u32) -> bool {
    matches!(vk, 0x11 | 0xA2 | 0xA3) // VK_CONTROL, VK_LCONTROL, VK_RCONTROL
}

pub fn is_alt_vk(vk: u32) -> bool {
    matches!(vk, 0x12 | 0xA4 | 0xA5) // VK_MENU, VK_LMENU, VK_RMENU
}

pub fn is_shift_vk(vk: u32) -> bool {
    matches!(vk, 0x10 | 0xA0 | 0xA1) // VK_SHIFT, VK_LSHIFT, VK_RSHIFT
}

pub fn is_win_vk(vk: u32) -> bool {
    if cfg!(target_os = "macos") {
        matches!(vk, 0x36 | 0x37) // Right/Left Command
    } else {
        matches!(vk, 0x5B | 0x5C) // VK_LWIN, VK_RWIN
    }
}

pub fn is_modifier_vk(vk: u32) -> bool {
    is_ctrl_vk(vk) || is_alt_vk(vk) || is_shift_vk(vk) || is_win_vk(vk)
}

pub fn vk_name(vk: u32) -> String {
    if cfg!(target_os = "macos") {
        return match vk {
            0x00 => "A".into(),
            0x01 => "S".into(),
            0x02 => "D".into(),
            0x03 => "F".into(),
            0x04 => "H".into(),
            0x05 => "G".into(),
            0x06 => "Z".into(),
            0x07 => "X".into(),
            0x08 => "C".into(),
            0x09 => "V".into(),
            0x0B => "B".into(),
            0x0C => "Q".into(),
            0x0D => "W".into(),
            0x0E => "E".into(),
            0x0F => "R".into(),
            0x10 => "Y".into(),
            0x11 => "T".into(),
            0x12 => "1".into(),
            0x13 => "2".into(),
            0x14 => "3".into(),
            0x15 => "4".into(),
            0x16 => "6".into(),
            0x17 => "5".into(),
            0x18 => "=".into(),
            0x19 => "9".into(),
            0x1A => "7".into(),
            0x1B => "-".into(),
            0x1C => "8".into(),
            0x1D => "0".into(),
            0x1E => "]".into(),
            0x1F => "O".into(),
            0x20 => "U".into(),
            0x21 => "[".into(),
            0x22 => "I".into(),
            0x23 => "P".into(),
            0x24 => "Enter".into(),
            0x25 => "L".into(),
            0x26 => "J".into(),
            0x27 => "'".into(),
            0x28 => "K".into(),
            0x29 => ";".into(),
            0x2A => "\\".into(),
            0x2B => ",".into(),
            0x2C => "/".into(),
            0x2D => "N".into(),
            0x2E => "M".into(),
            0x2F => ".".into(),
            0x30 => "Tab".into(),
            0x31 => "Space".into(),
            0x32 => "`".into(),
            0x33 => "Backspace".into(),
            0x35 => "Esc".into(),
            0x36 => "RightCmd".into(),
            0x37 => "Cmd".into(),
            0x38 => "Shift".into(),
            0x39 => "CapsLock".into(),
            0x3A => "Option".into(),
            0x3B => "Ctrl".into(),
            0x3C => "RightShift".into(),
            0x3D => "RightOption".into(),
            0x3E => "RightCtrl".into(),
            0x60 => "F5".into(),
            0x61 => "F6".into(),
            0x62 => "F7".into(),
            0x63 => "F3".into(),
            0x64 => "F8".into(),
            0x65 => "F9".into(),
            0x67 => "F11".into(),
            0x69 => "F13".into(),
            0x6A => "F16".into(),
            0x6B => "F14".into(),
            0x6D => "F10".into(),
            0x6F => "F12".into(),
            0x71 => "F15".into(),
            0x72 => "Help".into(),
            0x73 => "Home".into(),
            0x74 => "PageUp".into(),
            0x75 => "ForwardDelete".into(),
            0x76 => "F4".into(),
            0x77 => "End".into(),
            0x78 => "F2".into(),
            0x79 => "PageDown".into(),
            0x7A => "F1".into(),
            0x7B => "Left".into(),
            0x7C => "Right".into(),
            0x7D => "Down".into(),
            0x7E => "Up".into(),
            _ => format!("Key({})", vk),
        };
    }
    match vk {
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x13 => "Pause".into(),
        0x14 => "CapsLock".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2C => "PrintScreen".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x30..=0x39 => format!("{}", (vk as u8) as char),
        0x41..=0x5A => format!("{}", (vk as u8) as char),
        0x5B => "LeftWin".into(),
        0x5C => "RightWin".into(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x90 => "NumLock".into(),
        0x91 => "ScrollLock".into(),
        0xA0 => "LeftShift".into(),
        0xA1 => "RightShift".into(),
        0xA2 => "LeftCtrl".into(),
        0xA3 => "RightCtrl".into(),
        0xA4 => "LeftAlt".into(),
        0xA5 => "RightAlt".into(),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("VK(0x{:02X})", vk),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypingMode {
    SendInputUnicode,
    ClipboardPaste,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Shortcut to start voice typing (single key or combo). Default: F9.
    pub start_shortcut: Shortcut,
    /// Shortcut to stop voice typing (single key or combo). Default: F10.
    pub stop_shortcut: Shortcut,
    /// If true, pressing start_shortcut while listening also stops & transcribes.
    pub toggle_mode: bool,
    /// Whether to swallow the shortcut keystroke so it isn't passed to the active app.
    pub suppress_hotkey: bool,
    /// Auto-stop listening timeout in seconds (default: 120 = 2 minutes).
    pub auto_stop_seconds: u64,
    /// Preferred audio input device name (None = system default).
    pub input_device_name: Option<String>,
    /// How transcribed Devanagari text is typed into the focused window.
    pub typing_mode: TypingMode,
    /// Append a trailing space after each typed utterance.
    pub append_space: bool,
    /// Launch automatically on Windows startup (default: true).
    #[serde(default = "default_true")]
    pub launch_on_startup: bool,
    /// UI theme preference (System, Dark, Light).
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// Show floating animated waves pill near cursor while listening/transcribing.
    #[serde(default = "default_true")]
    pub show_floating_pill: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            start_shortcut: Shortcut::single(if cfg!(target_os = "macos") { 101 } else { 0x78 }), // F9
            stop_shortcut: Shortcut::single(if cfg!(target_os = "macos") { 109 } else { 0x79 }), // F10
            toggle_mode: false,
            suppress_hotkey: true,
            auto_stop_seconds: 120,
            input_device_name: None,
            // macOS: keycode-0 Unicode CGEvents can be silently dropped by
            // the receiving app, so pasteboard + Cmd+V is the reliable
            // default there. Windows SendInput Unicode works fine.
            typing_mode: if cfg!(target_os = "macos") {
                TypingMode::ClipboardPaste
            } else {
                TypingMode::SendInputUnicode
            },
            append_space: true,
            launch_on_startup: true,
            theme_mode: ThemeMode::System,
            show_floating_pill: true,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("com", "yohostudio", "Mukhlay")
            .context("Failed to resolve application config directory")?;
        Ok(dirs.config_dir().join("config.json"))
    }

    pub fn load() -> Self {
        match Self::config_path() {
            Ok(path) if path.exists() => match fs::read_to_string(&path) {
                Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
                Err(_) => Self::default(),
            },
            _ => Self::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }
}
