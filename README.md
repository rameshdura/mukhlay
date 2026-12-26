# Mukhlay

Offline Nepali voice typing desktop application written in Rust, powered by the **YohoStudio Nepali IndicConformer Large v1.1.0** (`indicconformer_stt_ne_hybrid_ctc_rnnt_large` INT8) ONNX model.

## Features
- **Custom Global Shortcuts**: Bind any single key (e.g. `F9`, `F10`, `Pause`, `RightAlt`) or modifier combination (e.g. `Ctrl+Shift+Space`) for **Start** and **Stop** (or enable **Toggle Mode**).
- **Post-Speech Processing with 2-Minute Auto-Stop**: Records 16 kHz mono audio while listening and automatically stops and transcribes at 120 seconds if the stop shortcut isn't pressed.
- **Offline Nepali STT**: Downloads `model.int8.onnx`, `tokens.txt`, and `LICENSE.txt` from `dl.yohostudios.com` into `%LOCALAPPDATA%\Mukhlay\models\indicconformer-ne-1.1.0\` on first use.
- **Devanagari Text Injection**: Types directly into the active window via Win32 `SendInput` (`KEYEVENTF_UNICODE`) with an optional `Clipboard Paste (Ctrl+V)` fallback.
- **Bundled Mukta Font & OpenType Shaping**: Embeds `Mukta-Regular.ttf` and uses `cosmic-text` (`rustybuzz`) so Devanagari `ि` (ikar) and conjuncts render accurately in the preview.

## Building from Source (Windows)
```powershell
cargo build --release
```
To build the Windows installer (`dist/Mukhlay-Setup-0.1.0.exe`) with Inno Setup 6:
```powershell
iscc installer/windows/mukhlay.iss
```

## Platform Roadmap
- **Windows**: Supported (`Mukhlay-Setup-0.1.0.exe` in Releases).
- **macOS**: Planned (core audio, STT, config, UI, and text rendering modules are cross-platform; global hotkeys and text injection will be added for macOS).
