#!/bin/bash
# Build Mukhlay.app and wrap it in a drag-to-Applications DMG installer:
#   dist/Mukhlay-<version>-macos-<arch>.dmg
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This packaging script requires macOS." >&2
  exit 1
fi

# Fresh release build + signed .app bundle.
./installer/macos/package.sh

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)"
ARCH="$(uname -m)"
DMG="dist/Mukhlay-${VERSION}-macos-${ARCH}.dmg"

STAGE="$(mktemp -d)/Mukhlay"
mkdir -p "$STAGE"
cp -R dist/Mukhlay.app "$STAGE/"
cp installer/macos/INSTALL.txt "$STAGE/"
ln -s /Applications "$STAGE/Applications"

rm -f "$DMG"
hdiutil create -volname "Mukhlay" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$(dirname "$STAGE")"

if [[ -n "${MUKHLAY_SIGN_IDENTITY:-}" ]]; then
  codesign --force --sign "$MUKHLAY_SIGN_IDENTITY" "$DMG"
fi

echo "Built $DMG"
echo "Install: open the DMG and drag Mukhlay into Applications."
