# macOS Porting Guide for Mukhlay

This project is already structured so that `cargo check` and `cargo build` compile on macOS out of the box (Windows-only crates are gated under `[target.'cfg(windows)'.dependencies]` in `Cargo.toml`, and OS-specific modules have `#[cfg(not(windows))]` stubs).

## Already Cross-Platform (No Changes Needed)
- `src/audio.rs` — `cpal` (CoreAudio on macOS) + `rubato` 16 kHz mono resampling + live RMS level
- `src/stt.rs` — `ort` ONNX Runtime + NeMo 80-bin log-mel fbank + CTC greedy decoder
- `src/model_manager.rs` — Downloads `model.int8.onnx`, `tokens.txt`, `LICENSE.txt` to `~/Library/Application Support/Mukhlay/models/indicconformer-ne-1.1.0/`
- `src/text_render.rs` — `cosmic-text` (`rustybuzz`) Devanagari shaping with embedded `assets/fonts/Mukta-Regular.ttf`
- `src/ui.rs` — `eframe`/`egui` Settings UI (System/Dark/Light theme) + floating voice-activity waves bar
- `src/main.rs` — Tray icon (`tray-icon`), worker threads, 120s auto-stop timer

## 4 Modules to Implement for `#[cfg(target_os = "macos")]`

1. **`src/hotkeys.rs`**
   - Implement `HotkeyManager` using CoreGraphics `CGEventTap` (`core-graphics` crate) on a dedicated `CFRunLoop` thread.
   - Note: `src/config.rs` currently uses Windows Virtual-Key (`vk`) defaults (`0x78` = F9, `0x79` = F10) and `vk_name()`. Update `config.rs` with `#[cfg(target_os = "macos")]` keycode defaults (`CGKeyCode`: F9 = `101`, F10 = `109`) and `vk_name()` mappings for macOS `CGKeyCode` values (and display `Cmd` instead of `Win` for the Super/Command modifier).
   - Requires **Accessibility** (or **Input Monitoring**) permission in *System Settings → Privacy & Security*.

2. **`src/typer.rs`**
   - Implement `type_text_impl` using `CGEvent::new_keyboard_event` + `CGEventKeyboardSetUnicodeString` + `CGEventPost(CGEventTapLocation::HID)` for Unicode Devanagari injection, and `Cmd+V` (`kCGEventFlagMaskCommand` + keycode `9`) for `ClipboardPaste` fallback.

3. **`src/startup.rs`**
   - Implement `set_launch_on_startup(enabled)` by writing/removing `~/Library/LaunchAgents/com.yohostudio.mukhlay.plist` pointing to `std::env::current_exe()` with `"--minimized"`.

4. **`src/caret.rs`**
   - Implement `get_pill_anchor_physical` using macOS Accessibility (`AXUIElementCopyAttributeValue` for `kAXSelectedTextRangeAttribute` / `kAXBoundsForRangeParameterizedAttribute`), falling back to `CGEvent` mouse location.

## macOS App Bundle & Permissions
- Convert `assets/icon.png` into `AppIcon.icns` (`iconutil -c icns`).
- Package as `Mukhlay.app` with `Info.plist` including:
  - `NSMicrophoneUsageDescription` (required for microphone access on macOS)
  - `LSUIElement` (optional `true` if you want menu-bar-only utility behavior without a Dock icon)
- Package as `Mukhlay-Setup-0.1.0.dmg` using `hdiutil` or `cargo-bundle`.
