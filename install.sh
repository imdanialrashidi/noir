#!/bin/sh
set -eu
cd "$(dirname "$0")"
exec ./packaging/install.sh "$@"
