#!/bin/bash
# ./sign.sh 1.2.3 TShot.exe [khóa.pem]   gắn chữ ký vào 64 byte cuối của TShot.exe
# App đã cài chỉ nhận bản ký bằng .signing/windows-update.pem. Phải sao lưu khóa này; không bao giờ commit.
set -euo pipefail
key=${3:-$(dirname "$0")/../.signing/windows-update.pem}
{ printf %s "$1"; cat "$2"; } | openssl dgst -sha256 -sign "$key" | python3 -c '
import sys
der = sys.stdin.buffer.read()
# SEQUENCE { INTEGER r, INTEGER s } → mỗi số 32 byte
def number(i): return i + 2 + der[i + 1], int.from_bytes(der[i + 2 : i + 2 + der[i + 1]], "big").to_bytes(32, "big")
i, r = number(2)
sys.stdout.buffer.write(r + number(i)[1])' >> "$2"
