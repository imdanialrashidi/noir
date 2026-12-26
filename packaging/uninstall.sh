#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
. ./packaging/desktop.sh
rm -f -- "$bin" "$icons/scalable/apps/noir.svg" "$icons/256x256/apps/noir.png" "$apps/noir.desktop"
refresh_desktop
echo 'Removed NOIR. Photos, presets and settings retained.'
