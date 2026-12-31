#!/usr/bin/env bash
set -euo pipefail

# Build and verify an Arch Linux (.pkg.tar.zst) package and SHA-256 checksum
# from this repository checkout.
#
# Usage:
#   ./scripts/package-arch.sh [--version X.Y.Z] [--out-dir DIR] [--run-tests]
#
# Install the resulting package with:
#   sudo pacman -U dist/Filide-Fluctus-Cursor-v<version>-archlinux-x86_64.pkg.tar.zst

usage() {
    cat <<'EOF'
Usage: ./scripts/package-arch.sh [options]

Options:
  --version <X.Y.Z>  Override package version (defaults to workspace version in Cargo.toml)
  --out-dir <DIR>    Output directory for .pkg.tar.zst and .sha256 (default: <repo>/dist)
  --run-tests        Run `cargo test --workspace --locked` before packaging
  -h, --help         Show this help message
EOF
}

if [ "${EUID:-$(id -u)}" -eq 0 ]; then
    echo "error: makepkg cannot run as root; run as a normal user (or via runuser -u builder -- ...)" >&2
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION=""
OUT_DIR="$REPO_ROOT/dist"
RUN_TESTS=0

while [ "$#" -gt 0 ]; do
    case "$1" in
        --version)
            if [ "$#" -lt 2 ]; then
                echo "error: --version requires a value" >&2
                exit 2
            fi
            VERSION="$2"
            shift 2
            ;;
        --out-dir)
            if [ "$#" -lt 2 ]; then
                echo "error: --out-dir requires a value" >&2
                exit 2
            fi
            OUT_DIR="$2"
            shift 2
            ;;
        --run-tests)
            RUN_TESTS=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [ -z "$VERSION" ]; then
    VERSION="$(awk '
        /^\[workspace\.package\]/ { in_section = 1; next }
        /^\[/ { in_section = 0 }
        in_section && /^version[[:space:]]*=/ {
            gsub(/.*=[[:space:]]*"|".*/, "")
            print
            exit
        }
    ' "$REPO_ROOT/Cargo.toml")"
fi

if [ -z "$VERSION" ]; then
    echo "error: failed to resolve workspace version from $REPO_ROOT/Cargo.toml" >&2
    exit 1
fi

if ! [[ "$VERSION" =~ ^[0-9A-Za-z._+]+$ ]]; then
    echo "error: invalid Arch pkgver: $VERSION" >&2
    exit 1
fi

if [ -z "${FFC_GIT_SHA:-}" ] && command -v git >/dev/null 2>&1; then
    FFC_GIT_SHA="$(git -C "$REPO_ROOT" rev-parse --short=8 HEAD 2>/dev/null || true)"
fi

for cmd in makepkg pacman tar sha256sum ldd; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "error: required command not found: $cmd" >&2
        exit 1
    fi
done

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT

if [ "$RUN_TESTS" -eq 1 ]; then
    echo "==> Running workspace tests (cargo test --workspace --locked)"
    (
        cd "$REPO_ROOT"
        FFC_GIT_SHA="${FFC_GIT_SHA:-}" CARGO_TARGET_DIR="$TMPDIR/target" cargo test --workspace --locked
    )
fi

PKGBUILD_DIR="$TMPDIR/pkgbuild"
mkdir -p "$PKGBUILD_DIR" "$TMPDIR/build" "$TMPDIR/out"
cp "$REPO_ROOT/packaging/arch/PKGBUILD" "$PKGBUILD_DIR/PKGBUILD"
cp "$REPO_ROOT/packaging/arch/filide-fluctus-cursor.install" "$PKGBUILD_DIR/filide-fluctus-cursor.install"
sed -i -E "s/^pkgver=.*/pkgver=${VERSION}/" "$PKGBUILD_DIR/PKGBUILD"

MAKEPKG_ARGS=(-f)
if pacman -Qq rust >/dev/null 2>&1; then
    echo "==> Using Arch rust package; makepkg will verify all dependencies"
elif command -v cargo >/dev/null 2>&1 && command -v rustc >/dev/null 2>&1; then
    echo "==> Arch 'rust' package not installed; using rustup/PATH toolchain and checking non-Rust deps via pacman -T"
    mapfile -t NON_RUST_DEPS < <(
        bash -c '
            set -euo pipefail
            source "$1"
            for dep in "${depends[@]}" "${makedepends[@]}"; do
                if [ "$dep" != "rust" ]; then
                    printf "%s\n" "$dep"
                fi
            done
        ' _ "$PKGBUILD_DIR/PKGBUILD"
    )
    if missing="$(pacman -T "${NON_RUST_DEPS[@]}" 2>&1)"; then
        :
    else
        echo "error: missing required Arch packages:" >&2
        echo "$missing" >&2
        exit 1
    fi
    MAKEPKG_ARGS+=(--nodeps)
else
    echo "error: neither the Arch 'rust' package nor cargo/rustc in PATH was found" >&2
    exit 1
fi

echo "==> Building Arch Linux package for version $VERSION"
(
    cd "$PKGBUILD_DIR"
    FFC_GIT_SHA="${FFC_GIT_SHA:-}" \
    FLUCTUS_REPO_ROOT="$REPO_ROOT" \
    BUILDDIR="$TMPDIR/build" \
    PKGDEST="$TMPDIR/out" \
    makepkg "${MAKEPKG_ARGS[@]}"
)

BUILT_PKGS=("$TMPDIR/out"/filide-fluctus-cursor-"${VERSION}"-*-x86_64.pkg.tar.zst)
if [ "${#BUILT_PKGS[@]}" -ne 1 ] || [ ! -f "${BUILT_PKGS[0]}" ]; then
    echo "error: expected exactly one built package in $TMPDIR/out, found: ${BUILT_PKGS[*]}" >&2
    exit 1
fi

PKG_NAME="Filide-Fluctus-Cursor-v${VERSION}-archlinux-x86_64.pkg.tar.zst"
PKG_PATH="$OUT_DIR/$PKG_NAME"
SHA_PATH="$PKG_PATH.sha256"

cp -f "${BUILT_PKGS[0]}" "$PKG_PATH"
(
    cd "$OUT_DIR"
    sha256sum "$PKG_NAME" > "$PKG_NAME.sha256"
    sha256sum -c "$PKG_NAME.sha256"
)

echo "==> Verifying package archive contents and runtime linkage"
VERIFY_DIR="$TMPDIR/verify"
mkdir -p "$VERIFY_DIR"
tar --zstd -xf "$PKG_PATH" -C "$VERIFY_DIR"

if ! grep -q "^pkgver = ${VERSION}-" "$VERIFY_DIR/.PKGINFO"; then
    echo "error: .PKGINFO pkgver does not match expected version $VERSION" >&2
    grep '^pkgver' "$VERIFY_DIR/.PKGINFO" >&2 || true
    exit 1
fi

for exec_path in \
    "usr/bin/Filide-Fluctus-Cursor" \
    "usr/bin/fluctuscursor-kwin-engine" \
    "usr/bin/fluctus-cursor-tray"; do
    test -x "$VERIFY_DIR/$exec_path" || {
        echo "error: missing executable in package: /$exec_path" >&2
        exit 1
    }
done

test -L "$VERIFY_DIR/usr/bin/filide-fluctus-cursor" || {
    echo "error: missing symlink in package: /usr/bin/filide-fluctus-cursor" >&2
    exit 1
}

for file_path in \
    "usr/lib/qt6/plugins/kwin/effects/plugins/fluctuscursor.so" \
    "usr/share/filide-fluctus-cursor/kwin-abi-version" \
    "usr/share/icons/hicolor/256x256/apps/filide-fluctus-cursor.png" \
    "usr/share/applications/filide-fluctus-cursor.desktop" \
    "etc/xdg/autostart/filide-fluctus-cursor-tray.desktop"; do
    test -f "$VERIFY_DIR/$file_path" || {
        echo "error: missing file in package: /$file_path" >&2
        exit 1
    }
done
test -s "$VERIFY_DIR/usr/share/filide-fluctus-cursor/kwin-abi-version" || {
    echo "error: empty kwin-abi-version metadata file" >&2
    exit 1
}
grep -q '^Exec=fluctus-cursor-tray --launch' "$VERIFY_DIR/usr/share/applications/filide-fluctus-cursor.desktop" || {
    echo "error: desktop entry does not use unified fluctus-cursor-tray --launch command" >&2
    exit 1
}
grep -q '^\[Desktop Action Settings\]' "$VERIFY_DIR/usr/share/applications/filide-fluctus-cursor.desktop" || {
    echo "error: desktop entry is missing [Desktop Action Settings]" >&2
    exit 1
}

for bin_path in \
    "$VERIFY_DIR/usr/lib/qt6/plugins/kwin/effects/plugins/fluctuscursor.so" \
    "$VERIFY_DIR/usr/bin/fluctus-cursor-tray"; do
    if ldd "$bin_path" | grep -F "not found"; then
        echo "error: unresolved shared library dependency in $bin_path" >&2
        exit 1
    fi
done

CAP_OUT="$("$VERIFY_DIR/usr/bin/Filide-Fluctus-Cursor" --capabilities)"
if ! printf '%s\n' "$CAP_OUT" | grep -q "NativeRuntimePlanned"; then
    echo "error: unexpected --capabilities output:" >&2
    echo "$CAP_OUT" >&2
    exit 1
fi

PKG_SIZE="$(du -h "$PKG_PATH" | awk '{print $1}')"
echo "==> Done! Package verified:"
echo "  package : $PKG_PATH ($PKG_SIZE)"
echo "  checksum: $SHA_PATH"
echo
echo "Install with:"
echo "  sudo pacman -U \"$PKG_PATH\""
