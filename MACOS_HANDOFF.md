# Mukhlay on macOS

Status: **working end to end** on Apple Silicon (verified 2026-12-27):
global shortcut, floating waveform pill, transcription, and paste at the
active cursor in other apps.

## How it works

- `src/hotkeys.rs` — CoreGraphics `CGEventTap` global shortcuts (default
  F9/F10; on a MacBook use Fn+F9 / Fn+F10 unless F-keys are set as standard
  function keys). The tap re-enables itself if macOS disables it.
- `src/permissions.rs` — checks/requests Input Monitoring, Accessibility,
  and post-event access; the Setup checks card in the UI shows the state of
  each grant plus the speech-model download and microphone.
- `src/typer.rs` — text insertion. Clipboard Paste (pasteboard swap +
  synthetic Cmd+V, previous clipboard restored) is the macOS default;
  Direct Unicode CGEvents are the fallback.
- `src/model_manager.rs` — downloads `model.int8.onnx`, `tokens.txt`, and
  `LICENSE.txt` to
  `~/Library/Application Support/Mukhlay/models/indicconformer-ne-1.1.0/`,
  with size/integrity validation before a file is accepted.
- `src/audio.rs`, `src/stt.rs`, `src/text_render.rs`, `src/ui.rs` —
  cross-platform (cpal/CoreAudio, ort ONNX, cosmic-text Devanagari shaping,
  eframe/egui UI). The waveform pill never takes keyboard focus, so the
  cursor stays in the app being dictated into.

## Packaging

```sh
./installer/macos/package.sh        # dist/Mukhlay.app
bash installer/macos/make-dmg.sh    # dist/Mukhlay-<version>-macos-arm64.dmg
```

The DMG contains the app, an Applications shortcut, and `INSTALL.txt`
(Gatekeeper first-launch steps + permission setup for recipients).

Signing: ad-hoc by default, which makes macOS treat every rebuild as a new
app — Input Monitoring / Accessibility grants must be re-added after each
rebuild. Set `MUKHLAY_SIGN_IDENTITY` to a stable Apple Development identity
to keep grants. The DMG is not notarized; public distribution needs
Developer ID signing + notarization.

## Remaining work

1. `src/startup.rs` — launch-at-login on macOS (LaunchAgent plist) is still
   a stub; the checkbox is hidden on macOS.
2. `src/caret.rs` — pill anchoring at the text caret via Accessibility;
   currently falls back to a fixed/mouse-based position.
3. Universal (arm64 + x86_64) build and notarization for public release.
