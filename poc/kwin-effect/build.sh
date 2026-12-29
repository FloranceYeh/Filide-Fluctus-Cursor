#!/usr/bin/env bash
set -euo pipefail

SRC="$(cd "$(dirname "$0")" && pwd)"
BUILD="$SRC/build"
MOC=${MOC:-/usr/lib/qt6/moc}
mkdir -p "$BUILD"

QT_CFLAGS="$(pkg-config --cflags Qt6Core Qt6Gui Qt6Widgets Qt6DBus Qt6Qml Qt6Quick)"
QT_LIBS="$(pkg-config --libs Qt6Core Qt6Gui)"
KF6_INC=${KF6_INC:--I/usr/include/KF6/KCoreAddons -I/usr/include/KF6/KConfigCore -I/usr/include/KF6/KConfig -I/usr/include/KF6/KWindowSystem}
INC="-I$SRC -I$BUILD -I${KWIN_INC:-/usr/include/kwin} $KF6_INC $QT_CFLAGS"

"$MOC" $INC "$SRC/fluctus_cursor_effect.h" -o "$BUILD/moc_fluctus_cursor_effect.cpp"
"$MOC" $INC "$SRC/main.cpp" -o "$BUILD/main.moc"

g++ -std=c++23 -O2 -fPIC -shared \
    -ffile-prefix-map="$SRC"=. \
    $INC \
    "$SRC/fluctus_cursor_effect.cpp" "$SRC/main.cpp" "$BUILD/moc_fluctus_cursor_effect.cpp" \
    -o "$BUILD/fluctuscursor.so" \
    -Wl,--no-as-needed -lkwin $QT_LIBS -Wl,--as-needed

echo "built: $BUILD/fluctuscursor.so"
