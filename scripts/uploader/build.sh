#!/bin/sh
set -eu
# 只从随包 Rust 工程构建。Cargo.lock 固定通用依赖，缓存齐全时可用 --offline。
here=$(CDPATH= cd "$(dirname "$0")" && pwd)
IDOLCUT_SOURCES=$(cd "$here" && find biliup upload.rs replace.rs ../login.rs ../integrity.rs ../replacement.rs ../titles.rs ../domain ../../references/kpop.csv Cargo.toml Cargo.lock -type f -exec cksum {} + | LC_ALL=C sort | cksum)
export IDOLCUT_SOURCES
bin=upload
case "${1-}" in
    --source-key) printf '%s\n' "$IDOLCUT_SOURCES"; exit 0 ;;
    --replace) bin=replace; shift ;;
esac
case "${1-}" in
    ""|--offline) ;;
    *) echo "用法 sh uploader/build.sh [--replace] [--offline]" >&2; exit 2 ;;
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
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked "$@" --manifest-path "$here/Cargo.toml" \
    --target-dir "$target" --bin "$bin"
if [ "$bin" = replace ]; then exit 0; fi
tmp=$(mktemp .tools/.upload.XXXXXXXX)
trap 'rm -f "$tmp"' EXIT
cp "$target/debug/upload" "$tmp"
chmod 755 "$tmp"
[ "$("$tmp" --permit-version)" = upload-v3+nav+stages ] || exit 1
mv "$tmp" .tools/upload
