#!/bin/bash
# ./build.sh          build ra ../dist/TShot.exe, dùng được trên macOS và Linux
# ./build.sh test     chạy unit test trên máy đang dùng (macOS hoặc Linux)
# ./build.sh release  build rồi gắn chữ ký vào 64 byte cuối của TShot.exe. Chỉ phát hành file đã ký,
#                     nếu không thì app đã cài không tự cập nhật.
# ./build.sh key      tạo khóa ký mới; chỉ dùng một lần, vì app đã cài chỉ nhận khóa cũ
# Cần clang và Rust có target x86_64-pc-windows-msvc.
set -euo pipefail
cd "$(dirname "$0")"
KEY=../.signing/update.pem

if [ "${1:-}" = test ]; then
    exec cargo test --locked --target "$(rustc -vV | sed -n 's/^host: //p')"
fi
if [ "${1:-}" = key ]; then
    if [ -e "$KEY" ]; then echo "Đã có $KEY"; exit 1; fi
    mkdir -p ../.signing && chmod 700 ../.signing
    (umask 077; openssl ecparam -name prime256v1 -genkey -noout -out "$KEY")
    openssl ec -in "$KEY" -pubout -outform DER 2>/dev/null | tail -c 64 > update.pub
    exit
fi

cargo build --locked --release
mkdir -p ../dist
cp .build/x86_64-pc-windows-msvc/release/tshot.exe ../dist/TShot.exe
ls -l ../dist/TShot.exe

if [ "${1:-}" = release ]; then
    if ! openssl ec -in "$KEY" -pubout -outform DER 2>/dev/null | tail -c 64 | cmp -s - update.pub; then
        echo "$KEY không khớp với update.pub"; exit 1
    fi
    VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
    # Chữ ký DER là hai số nguyên; Windows cần hai số đó nối nhau, mỗi số 32 byte.
    HEX=$({ echo "$VERSION"; cat ../dist/TShot.exe; } | openssl dgst -sha256 -sign "$KEY" -binary | openssl asn1parse -inform DER |
        sed -n 's/.*INTEGER *://p' | while read -r n; do printf '%64s' "$n" | tr ' ' 0; done)
    [ ${#HEX} = 128 ]
    printf "$(sed 's/../\\x&/g' <<< "$HEX")" >> ../dist/TShot.exe
    echo "Đã ký $VERSION"
fi
