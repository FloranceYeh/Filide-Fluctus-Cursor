#!/usr/bin/env bash
set -euo pipefail

# Installs the system-wide pieces of the KDE Plasma Wayland route:
#   - fluctuscursor-kwin-engine -> /usr/local/bin
#   - fluctuscursor.so          -> /usr/lib/qt6/plugins/kwin/effects/plugins
# Build the artifacts first (as your normal user):
#   cargo build --release --locked -p cursor-kwin-engine
#   poc/kwin-effect/build.sh
# Then run: sudo poc/linux-integration/install-system.sh

if [ "${EUID:-$(id -u)}" -ne 0 ]; then
    echo "error: this script must run as root (sudo $0)" >&2
    exit 1
fi

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ENGINE_SRC="$ROOT/target/release/fluctuscursor-kwin-engine"
PLUGIN_SRC="$ROOT/poc/kwin-effect/build/fluctuscursor.so"
ENGINE_DST="${FLUCTUS_ENGINE_DST:-/usr/local/bin/fluctuscursor-kwin-engine}"
PLUGIN_DST="${FLUCTUS_PLUGIN_DST:-/usr/lib/qt6/plugins/kwin/effects/plugins/fluctuscursor.so}"

missing=0
if [ ! -x "$ENGINE_SRC" ]; then
    echo "error: missing $ENGINE_SRC" >&2
    echo "       build it with: cargo build --release --locked -p cursor-kwin-engine" >&2
    missing=1
fi
if [ ! -f "$PLUGIN_SRC" ]; then
    echo "error: missing $PLUGIN_SRC" >&2
    echo "       build it with: poc/kwin-effect/build.sh" >&2
    missing=1
fi
if [ "$missing" -ne 0 ]; then
    exit 1
fi

echo "==> installing engine"
install -Dm755 "$ENGINE_SRC" "$ENGINE_DST"

echo "==> installing KWin effect plugin"
install -Dm755 "$PLUGIN_SRC" "$PLUGIN_DST"

echo "installed:"
echo "  engine : $ENGINE_DST"
echo "  plugin : $PLUGIN_DST"
echo
echo "Enable the effect in your desktop session (as your user, not root):"
echo "  kwriteconfig6 --file kwinrc --group Plugins --key fluctuscursorEnabled true"
echo "  qdbus6 org.kde.KWin /Effects loadEffect fluctuscursor"
echo
echo "Note: the plugin ABI is tied to the installed KWin version; rebuild and"
echo "reinstall fluctuscursor.so after KWin upgrades. A running kwin_wayland keeps"
echo "the previously loaded plugin in memory until it is restarted or you relogin."
