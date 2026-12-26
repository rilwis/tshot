#!/bin/bash
# ./build.sh       build ra ../dist/TShot.exe, dùng được trên macOS và Linux
# ./build.sh test  chạy unit test trên máy đang dùng (macOS hoặc Linux)
# Cần clang và Rust có target x86_64-pc-windows-msvc. Bản phát hành phải ký thêm bằng sign.sh.
set -euo pipefail
cd "$(dirname "$0")"

if [ "${1:-}" = test ]; then
    exec cargo test --locked --target "$(rustc -vV | sed -n 's/^host: //p')"
fi

cargo build --locked --release
mkdir -p ../dist
cp .build/x86_64-pc-windows-msvc/release/tshot.exe ../dist/TShot.exe
ls -l ../dist/TShot.exe
