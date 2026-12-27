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

## macOS Development Setup

Install the current stable Rust toolchain (including `cargo`) and Xcode Command Line Tools:

```sh
xcode-select --install
```

Build and launch the development binary:

```sh
cargo build
cargo run
```

Create a local `Mukhlay.app` bundle for Apple Silicon or Intel (based on the current Mac):

```sh
./installer/macos/package.sh
open dist/Mukhlay.app
```

Build the drag-to-Applications DMG installer (`dist/Mukhlay-<version>-macos-<arch>.dmg`):

```sh
bash installer/macos/make-dmg.sh
```

macOS will request microphone access when recording starts. Global shortcuts support single keys and modifier combinations such as `Cmd+Shift+Space`. The app's Setup checks card verifies the speech model download, Input Monitoring (global shortcut), Accessibility (paste at the active cursor), and microphone devices, with Grant/Download/Recheck actions. Text is inserted at the cursor via clipboard paste (recommended) or direct Unicode events. Rebuilds are ad-hoc signed by default, which resets macOS permission grants; set `MUKHLAY_SIGN_IDENTITY` to an Apple Development identity when packaging to keep grants across rebuilds.

## Platform Roadmap
- **Windows**: Supported (`Mukhlay-Setup-0.1.0.exe` in Releases).
- **macOS**: Working end to end (global shortcut, waveform pill, paste at cursor); locally packageable with `installer/macos/package.sh`.
