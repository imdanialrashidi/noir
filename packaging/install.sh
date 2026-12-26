#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
case "${1:-}" in
    --uninstall) exec ./packaging/uninstall.sh ;;
    --help|-h) echo 'Usage: ./install.sh [--uninstall]' ; exit 0 ;;
    '') ;;
    *) echo 'Usage: ./install.sh [--uninstall]' >&2; exit 2 ;;
esac
. ./packaging/desktop.sh

if [ -f Cargo.toml ]; then
    command -v cargo >/dev/null || {
        echo 'Install stable Rust and the dependencies in README.md or use a prebuilt NOIR archive.' >&2
        exit 1
    }
    cargo build --locked --release --target-dir target
    source_bin=target/release/noir
else
    source_bin=bin/noir
fi
# Check the host loader and shared libraries before replacing an installation.
"$source_bin" --version
mkdir -p "$apps" "$HOME/.local/bin"
tmp=$(mktemp -d "$apps/.noir.XXXXXX")
stage=$(mktemp -d "$HOME/.local/bin/.noir.XXXXXX")
trap 'rm -rf -- "$tmp" "$stage"' EXIT
# Desktop entries interpret backslashes twice and % introduces a field code.
escaped=$(printf %s "$bin" | sed 's/\\/\\\\\\\\/g; s/["`$]/\\\\&/g; s/%/%%/g; s/[\\&|]/\\&/g')
sed "s|^Exec=noir |Exec=\"$escaped\" |" packaging/noir.desktop > "$tmp/noir.desktop"
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$tmp/noir.desktop"
fi
install -m755 "$source_bin" "$stage/noir"
install -Dm644 packaging/noir.svg "$icons/scalable/apps/noir.svg"
install -Dm644 packaging/noir.png "$icons/256x256/apps/noir.png"
mv -fT "$stage/noir" "$bin"
mv -fT "$tmp/noir.desktop" "$apps/noir.desktop"
refresh_desktop
printf 'Installed %s\nOpen NOIR from the applications menu or run "%s" gui\n' "$bin" "$bin"
