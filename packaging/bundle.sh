#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked --target-dir target
name="noir-linux-$(uname -m)"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
dir="$tmp/$name"
install -Dm755 target/release/noir "$dir/bin/noir"
mkdir "$dir/packaging" "$dir/licenses"
cp install.sh README.md "$dir/"
cp packaging/desktop.sh packaging/install.sh packaging/uninstall.sh packaging/noir.* "$dir/packaging/"
cp assets/PICO-LICENSE assets/Vazirmatn-OFL.txt "$dir/licenses/"
tar -C "$tmp" -czf "target/$name.tar.gz" "$name"
echo "Created target/$name.tar.gz"
