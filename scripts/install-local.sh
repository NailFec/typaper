#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_DIR/applications"
ICON_DIR="$DATA_DIR/icons/hicolor/scalable/apps"

NO_BUILD=0
SET_DEFAULT=0
UNINSTALL=0

for arg in "$@"; do
    case "$arg" in
        --no-build) NO_BUILD=1 ;;
        --set-default) SET_DEFAULT=1 ;;
        --uninstall) UNINSTALL=1 ;;
        -h|--help)
            cat <<'EOF'
Usage: scripts/install-local.sh [OPTIONS]

Install or uninstall typaper locally for the current user (no root required).

Options:
  --no-build     Skip `cargo build --release` and install target/release/typaper directly
  --set-default  Register typaper as the default handler for text/markdown
  --uninstall    Remove installed binary, icon, and desktop entry
  -h, --help     Show this help message
EOF
            exit 0
            ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 1
            ;;
    esac
done

if [ "$UNINSTALL" -eq 1 ]; then
    rm -f "$BIN_DIR/typaper" "$APP_DIR/typaper.desktop" "$ICON_DIR/typaper.svg"
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    echo "Uninstalled typaper from $HOME/.local"
    exit 0
fi

if [ "$NO_BUILD" -eq 0 ]; then
    echo "Building typaper (release)..."
    cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml"
fi

BINARY="$ROOT_DIR/target/release/typaper"
if [ ! -x "$BINARY" ]; then
    echo "Release binary not found at $BINARY" >&2
    exit 1
fi

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
install -m 755 "$BINARY" "$BIN_DIR/typaper"
install -m 644 "$ROOT_DIR/assets/typaper.svg" "$ICON_DIR/typaper.svg"
install -m 644 "$ROOT_DIR/assets/typaper.desktop" "$APP_DIR/typaper.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
fi

if [ "$SET_DEFAULT" -eq 1 ] && command -v xdg-mime >/dev/null 2>&1; then
    xdg-mime default typaper.desktop text/x-typst
    echo "Set typaper as default Typst handler."
fi

echo "Installed typaper to $BIN_DIR/typaper"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Note: add $BIN_DIR to your PATH to run 'typaper' directly." ;;
esac
