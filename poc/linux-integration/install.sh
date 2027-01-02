#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
APP_DIR="$DATA_HOME/applications"
ICON_DIR="$DATA_HOME/icons/hicolor/256x256/apps"
AUTOSTART_DIR="$CONFIG_HOME/autostart"

APP_BIN="$BIN_DIR/Filide-Fluctus-Cursor"
TRAY_BIN="$BIN_DIR/fluctus-cursor-tray"
ICON_PATH="$ICON_DIR/filide-fluctus-cursor.png"

echo "==> building tray"
"$ROOT/poc/linux-tray/build.sh"

echo "==> installing binaries"
mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR" "$AUTOSTART_DIR"
install -Dm755 "$ROOT/poc/linux-tray/build/fluctus-cursor-tray" "$TRAY_BIN"
APP_BUILT="$ROOT/target/release/Filide-Fluctus-Cursor"
if [ -x "$APP_BUILT" ]; then
    install -Dm755 "$APP_BUILT" "$APP_BIN"
    echo "    installed settings binary: $APP_BIN"
elif [ -x "$APP_BIN" ]; then
    echo "    settings binary present: $APP_BIN"
else
    echo "    warning: $APP_BIN is missing; build it with:" >&2
    echo "      cargo build --release -p filide-fluctus-cursor" >&2
fi

echo "==> installing icon"
install -Dm644 "$ROOT/assets/app-icon.png" "$ICON_PATH"

echo "==> installing desktop entry"
cat > "$APP_DIR/filide-fluctus-cursor.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Filide Fluctus Cursor
Name[zh_CN]=Filide Fluctus Cursor
Comment=Dynamic vector cursor engine for Filide Cursor
Comment[zh_CN]=Filide 动态矢量光标引擎与设置
Comment[pt_BR]=Mecanismo de cursores vetoriais animados e configurações
Exec="$TRAY_BIN" --launch %f
Icon=$ICON_PATH
Terminal=false
Categories=Utility;Settings;
StartupNotify=false
Keywords=cursor;filide;fluctus;settings;tray;
Actions=Settings;

[Desktop Action Settings]
Name=Open Settings
Name[zh_CN]=打开设置
Name[pt_BR]=Abrir configurações
Exec="$APP_BIN" --gui
Icon=$ICON_PATH
EOF

echo "==> installing tray autostart"
cat > "$AUTOSTART_DIR/filide-fluctus-cursor-tray.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Filide Fluctus Cursor Tray
Comment=System tray controls for the Filide Fluctus Cursor KWin effect
Exec="$TRAY_BIN"
Icon=$ICON_PATH
Terminal=false
NoDisplay=true
X-KDE-autostart-after=panel
EOF

echo "installed:"
echo "  settings binary: $APP_BIN"
echo "  desktop entry  : $APP_DIR/filide-fluctus-cursor.desktop"
echo "  tray binary    : $TRAY_BIN"
echo "  tray autostart : $AUTOSTART_DIR/filide-fluctus-cursor-tray.desktop"
echo "  icon           : $ICON_PATH"
echo
echo "System pieces (engine + KWin effect plugin) still need root:"
echo "  cargo build --release --locked -p cursor-kwin-engine && $ROOT/poc/kwin-effect/build.sh"
echo "  sudo $ROOT/poc/linux-integration/install-system.sh"
