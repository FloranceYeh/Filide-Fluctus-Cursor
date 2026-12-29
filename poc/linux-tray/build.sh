#!/usr/bin/env bash
set -euo pipefail

SRC="$(cd "$(dirname "$0")" && pwd)"
BUILD="$SRC/build"
mkdir -p "$BUILD"

QT_CFLAGS="$(pkg-config --cflags Qt6Core Qt6Gui Qt6Widgets Qt6DBus)"
QT_LIBS="$(pkg-config --libs Qt6Core Qt6Gui Qt6Widgets Qt6DBus)"
KF6_INC=${KF6_INC:--I/usr/include/KF6/KStatusNotifierItem -I/usr/include/KF6/KConfigCore -I/usr/include/KF6/KCoreAddons -I/usr/include/KF6/KWindowSystem}

g++ -std=c++20 -O2 -fPIC \
    $KF6_INC $QT_CFLAGS \
    "$SRC/tray.cpp" \
    -o "$BUILD/fluctus-cursor-tray" \
    -lKF6StatusNotifierItem $QT_LIBS

echo "built: $BUILD/fluctus-cursor-tray"
