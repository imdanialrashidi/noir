#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
./packaging/bundle.sh
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
name="noir-linux-$(uname -m)"
tar -C "$tmp" -xzf "target/$name.tar.gz"
export HOME="$tmp/my home & photos"
export XDG_DATA_HOME="$tmp/custom data"
cd "$tmp/$name"
mkdir -p "$HOME/.config/noir"
touch "$HOME/.config/noir/project.json"
./install.sh
./install.sh
entry="$XDG_DATA_HOME/applications/noir.desktop"
grep -Fx "Exec=\"$HOME/.local/bin/noir\" gui -- %F" "$entry"
"$HOME/.local/bin/noir" --version
for icon in scalable/apps/noir.svg 256x256/apps/noir.png; do
    cmp "packaging/${icon##*/}" "$XDG_DATA_HOME/icons/hicolor/$icon"
done
./install.sh --uninstall
test ! -e "$entry"
test ! -e "$HOME/.local/bin/noir"
test ! -e "$XDG_DATA_HOME/icons/hicolor/256x256/apps/noir.png"
test ! -e "$XDG_DATA_HOME/icons/hicolor/scalable/apps/noir.svg"
test -e "$HOME/.config/noir/project.json"
echo unrelated > "$HOME/.local/bin/noir"
if ./install.sh; then exit 1; fi
if ./install.sh --uninstall; then exit 1; fi
grep -Fx unrelated "$HOME/.local/bin/noir"
