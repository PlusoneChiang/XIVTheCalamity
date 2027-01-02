#!/bin/bash
set -euo pipefail
if [[ $# != 1 || ! -x "$1" ]]; then
    echo '請指定一個可執行的 AppImage。' >&2
    exit 2
fi

# Exercise the real runtime without FUSE. Keep all test settings and logs
# separate from the user's launcher profile, even when running locally.
ulimit -c 0
shopt -s nullglob
scratch=$(mktemp -d)
cleanup() {
    if [[ -n ${pid:-} ]]; then
        kill -TERM -- "-$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$scratch"
}
trap cleanup EXIT
export XIVTC_RUST_DATA_DIR="$scratch/profile" TMPDIR="$scratch"
mkdir "$XIVTC_RUST_DATA_DIR"
printf '%s\n' '{"developmentMode":true,"gameSetupDeferred":true,"gamePath":""}' > "$XIVTC_RUST_DATA_DIR/global.json"

# The ready message is emitted after WebKit loads the login HTML and IPC
# returns to Rust. No account, CAPTCHA or successful network request is needed.
setsid "$1" --appimage-extract-and-run >"$scratch/console.log" 2>&1 &
pid=$!
for _ in {1..60}; do
    sleep 1
    kill -0 "$pid" 2>/dev/null || break
    logs=("$XIVTC_RUST_DATA_DIR"/logs/backend-*.log)
    if (( ${#logs[@]} )) && grep -Fq 'Login card ready:' "${logs[@]}"; then
        sleep 2
        if kill -0 "$pid" 2>/dev/null; then
            echo 'AppImage 已啟動，登入卡片已載入。'
            exit 0
        fi
        break
    fi
done
echo 'AppImage 提早結束或登入卡片未在期限內載入。' >&2
tail -n 40 "$scratch/console.log" "$XIVTC_RUST_DATA_DIR"/logs/backend-*.log >&2 || true
exit 1
