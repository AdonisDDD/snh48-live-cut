#!/bin/sh
set -eu
cd "$(dirname "$0")"
exec ./idolcut account manage "$@"
