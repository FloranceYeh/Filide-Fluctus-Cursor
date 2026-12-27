#!/bin/sh
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d "${TMPDIR:-/tmp}/ffc-fixture.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
bundle="$work/FfcCursorFixture.app/Contents"
mkdir -p "$bundle/MacOS"
cat > "$bundle/Info.plist" <<'PLIST'
<?xml version="1.0"?><plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.filide.cursor.fixture</string>
<key>CFBundleName</key><string>FFC Cursor Fixture</string>
<key>CFBundleExecutable</key><string>fixture</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
xcrun clang -fobjc-arc -framework AppKit cursor_fixture.m -o "$bundle/MacOS/fixture"
"$bundle/MacOS/fixture" "$@"
