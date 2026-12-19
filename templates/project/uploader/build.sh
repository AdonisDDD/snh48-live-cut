#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
skill=$(./idolcut --skill-dir)
exec sh "$skill/scripts/uploader/build.sh" "$@"
