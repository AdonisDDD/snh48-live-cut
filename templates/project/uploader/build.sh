#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
exec sh .tools/snh48-live-cut/scripts/uploader/build.sh "$@"
