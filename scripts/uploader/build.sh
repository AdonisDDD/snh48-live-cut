#!/bin/sh
set -eu
# 只从随包 Rust 工程构建。Cargo.lock 固定通用依赖，缓存齐全时可用 --offline。
here=$(CDPATH= cd "$(dirname "$0")" && pwd)
case "${1-}" in
    ""|--offline) ;;
    *) echo "用法 sh uploader/build.sh [--offline]" >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || exit 2
target="$PWD/.tmp/zone/target"
mkdir -p "$target" .tools
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked "$@" --manifest-path "$here/Cargo.toml" \
    --target-dir "$target" --bin single_zone
install -m 755 "$target/debug/single_zone" .tools/single_zone
