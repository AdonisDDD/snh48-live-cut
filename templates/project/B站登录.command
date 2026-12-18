#!/bin/zsh
set -eu
umask 077
cli="${0:A:h}/.tools/biliup"
account="$HOME/.config/IdolCut"
mkdir -p "$account"
chmod 700 "$account"
cd "$account"
work=$(mktemp -d "$account/login.XXXXXXXX")
trap 'rm -f "$work/qrcode.png"; rmdir "$work" 2>/dev/null || true' EXIT
cd "$work"
echo '请选择第 3 项「扫码登录」，用哔哩哔哩手机客户端扫码并确认。本窗口只登录，不投稿。'
"$cli" --user-cookie "$account/cookies.json" login
chmod 600 "$account/cookies.json"
