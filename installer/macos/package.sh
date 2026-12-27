#!/bin/bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This packaging script requires macOS." >&2
  exit 1
fi

cargo build --release

APP="dist/Mukhlay.app"
CONTENTS="$APP/Contents"
rm -rf "$APP"
mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Resources"
cp target/release/mukhlay "$CONTENTS/MacOS/mukhlay"
cp installer/macos/Info.plist "$CONTENTS/Info.plist"

if [[ -f assets/icon.png ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET="$(mktemp -d)/AppIcon.iconset"
  mkdir -p "$ICONSET"
  for size in 16 32 128 256 512; do
    sips -s format png -z "$size" "$size" assets/icon.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -s format png -z "$double" "$double" assets/icon.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$CONTENTS/Resources/AppIcon.icns"
  /usr/libexec/PlistBuddy -c 'Add :CFBundleIconFile string AppIcon' "$CONTENTS/Info.plist"
fi

# Ad-hoc signing makes macOS treat every rebuild as a new app, so Input
# Monitoring / Accessibility grants silently stop applying. Set
# MUKHLAY_SIGN_IDENTITY to a stable Apple Development identity to keep them.
SIGN_IDENTITY="${MUKHLAY_SIGN_IDENTITY:--}"
codesign --force --deep --sign "$SIGN_IDENTITY" "$APP"
if [[ "$SIGN_IDENTITY" == "-" ]]; then
  echo 'Warning: ad-hoc signed. After each rebuild, remove and re-add Mukhlay'
  echo 'in Privacy and Security, Input Monitoring and Accessibility.'
fi
echo "Built $APP"
echo "Run it with: open '$APP'"
