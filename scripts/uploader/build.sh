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
for path in .tmp .tmp/zone "$target" .tools .tools/upload; do
    [ ! -L "$path" ] || { echo "构建路径不能是链接 $path" >&2; exit 1; }
done
if [ -e .tools/upload ]; then
    [ -f .tools/upload ] && [ "$(find .tools/upload -type f -links 1 -print)" = .tools/upload ] || exit 1
fi
mkdir -p "$target" .tools
IDOLCUT_SOURCES=$(cd "$here" && find biliup upload.rs ../login.rs ../integrity.rs Cargo.toml Cargo.lock -type f -exec cksum {} + | LC_ALL=C sort | cksum)
export IDOLCUT_SOURCES
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked "$@" --manifest-path "$here/Cargo.toml" \
    --target-dir "$target" --bin upload
tmp=$(mktemp .tools/.upload.XXXXXXXX)
trap 'rm -f "$tmp"' EXIT
cp "$target/debug/upload" "$tmp"
chmod 755 "$tmp"
[ "$("$tmp" --permit-version)" = upload-v2 ] || exit 1
mv "$tmp" .tools/upload
