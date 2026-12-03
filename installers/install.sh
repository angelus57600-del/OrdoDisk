#!/usr/bin/env bash
set -euo pipefail

echo "============================================"
echo "  Installation de OrdoDisk (macOS / Linux)"
echo "============================================"

OS_NAME="$(uname -s)"
ARCH_NAME="$(uname -m)"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

BIN_SRC=""
for candidate in \
  "$SCRIPT_DIR/OrdoDisk-Linux-x64" \
  "$SCRIPT_DIR/OrdoDisk-macOS-AppleSilicon" \
  "$SCRIPT_DIR/OrdoDisk-macOS-Intel" \
  "$ROOT_DIR/ordodisk_rs/target/release/ordodisk"; do
  if [ -f "$candidate" ]; then
    BIN_SRC="$candidate"
    break
  fi
done

if [ -z "$BIN_SRC" ]; then
  if command -v cargo >/dev/null 2>&1; then
    echo "[INFO] Compilation locale avec Cargo..."
    (cd "$ROOT_DIR/ordodisk_rs" && cargo build --release)
    BIN_SRC="$ROOT_DIR/ordodisk_rs/target/release/ordodisk"
  else
    echo "[ERREUR] Binaire introuvable et Cargo non installe."
    exit 1
  fi
fi

if [ "$OS_NAME" = "Darwin" ]; then
  APP_DIR="$HOME/Applications/OrdoDisk.app/Contents"
  mkdir -p "$APP_DIR/MacOS" "$APP_DIR/Resources"
  cp "$BIN_SRC" "$APP_DIR/MacOS/OrdoDisk"
  chmod +x "$APP_DIR/MacOS/OrdoDisk"
  cat > "$APP_DIR/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>OrdoDisk</string>
  <key>CFBundleExecutable</key><string>OrdoDisk</string>
  <key>CFBundleIdentifier</key><string>com.ordodisk.app</string>
  <key>CFBundleVersion</key><string>2.0.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
  echo "[OK] OrdoDisk.app installe dans ~/Applications/OrdoDisk.app ($ARCH_NAME)"
else
  INSTALL_BIN="$HOME/.local/bin"
  APP_SHARE="$HOME/.local/share/applications"
  ICON_SHARE="$HOME/.local/share/icons/hicolor/256x256/apps"
  mkdir -p "$INSTALL_BIN" "$APP_SHARE" "$ICON_SHARE"
  cp "$BIN_SRC" "$INSTALL_BIN/ordodisk"
  chmod +x "$INSTALL_BIN/ordodisk"
  if [ -f "$ROOT_DIR/logo.png" ]; then
    cp "$ROOT_DIR/logo.png" "$ICON_SHARE/ordodisk.png"
  fi
  cat > "$APP_SHARE/ordodisk.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=OrdoDisk
Comment=Organisateur intelligent de disque
Exec=$INSTALL_BIN/ordodisk
Icon=ordodisk
Terminal=false
Categories=Utility;System;
EOF
  echo "[OK] OrdoDisk installe dans $INSTALL_BIN/ordodisk"
fi
