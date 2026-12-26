#!/bin/bash
# ./build.sh          build ra ../dist/TShot.app
# ./build.sh install  build rồi cài vào /Applications và mở
# ./build.sh test     chạy test giao diện, không cần quyền ghi màn hình
# ./build.sh package  đóng gói ../dist/TShot.app đã build thành .build/TShot.dmg (người dùng tải) và
#                     .build/TShot.zip (app tự cập nhật bằng file này). Mỗi release phải có cả hai.
set -euo pipefail
cd "$(dirname "$0")"
WEBP=$(brew --prefix webp)
mkdir -p .build ../dist

# Một số bản Command Line Tools còn sót module.modulemap cũ, trùng với bridging.modulemap, làm swiftc
# báo "redefinition of module 'SwiftBridging'" và dịch rất chậm. Che file đó đi, không sửa hệ thống.
VFS=()
INC=/Library/Developer/CommandLineTools/usr/include/swift
if [ -f "$INC/module.modulemap" ] && [ -f "$INC/bridging.modulemap" ]; then
    : > .build/empty.modulemap
    echo "{\"version\":0,\"roots\":[{\"type\":\"directory\",\"name\":\"$INC\",\"contents\":[{\"type\":\"file\",\"name\":\"module.modulemap\",\"external-contents\":\"$PWD/.build/empty.modulemap\"}]}]}" > .build/vfs.yaml
    VFS=(-vfsoverlay .build/vfs.yaml -Xcc -ivfsoverlay -Xcc .build/vfs.yaml)
fi

clang -Os -c ../shared/webp.c -I"$WEBP/include" -mmacosx-version-min=15.0 -o .build/webp.o
compile() { # <output> <file main>
    local out=$1 main=$2
    swiftc -swift-version 5 -target arm64-apple-macos15.0 -Osize -wmo ${VFS[@]+"${VFS[@]}"} \
        -import-objc-header ../shared/webp.h \
        $(ls Sources/*.swift | grep -v main.swift) "$main" .build/webp.o \
        "$WEBP/lib/libwebp.a" "$WEBP/lib/libsharpyuv.a" \
        -Xlinker -dead_strip -o "$out"
}

if [ "${1:-}" = test ]; then
    mkdir -p .build/test
    compile .build/test/run Tests/main.swift
    exec .build/test/run .build/test
fi

APP=../dist/TShot.app
if [ "${1:-}" = package ]; then
    codesign --verify --strict "$APP"
    rm -rf .build/dmg .build/TShot.dmg .build/TShot.zip
    ditto -c -k --norsrc --keepParent "$APP" .build/TShot.zip
    mkdir .build/dmg
    cp -R "$APP" .build/dmg/
    ln -s /Applications .build/dmg/Applications
    # ULMO (LZMA) nhỏ nhất, cần macOS 10.15 trở lên. Tạo thẳng ULMO thì file nặng gần gấp đôi so với convert.
    hdiutil create -quiet -ov -srcfolder .build/dmg -volname TShot -fs APFS -format UDRW .build/raw.dmg
    hdiutil convert -quiet .build/raw.dmg -format ULMO -o .build/TShot.dmg
    rm -rf .build/dmg .build/raw.dmg
    ls -l .build/TShot.dmg .build/TShot.zip
    exit
fi
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
compile "$APP/Contents/MacOS/TShot" Sources/main.swift
strip -x "$APP/Contents/MacOS/TShot"
cp Resources/Info.plist "$APP/Contents/"
cp Resources/AppIcon.icns "$APP/Contents/Resources/"
cp "$WEBP/COPYING" "$APP/Contents/Resources/libwebp-LICENSE.txt" # giấy phép BSD yêu cầu kèm theo bản phân phối

# Chứng chỉ tự ký cố định để macOS không hỏi lại quyền sau mỗi lần build.
SIGNING="$(dirname "$PWD")/.signing"
KC="$SIGNING/tshot.keychain-db"
if [ ! -f "$KC" ]; then
    mkdir -p "$SIGNING" && chmod 700 "$SIGNING"
    PASS=$(uuidgen); (umask 077; echo "$PASS" > "$SIGNING"/password)
    /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 7300 -subj "/CN=TShot Local" \
        -keyout "$SIGNING"/key.pem -out "$SIGNING"/cert.pem \
        -config <(printf '[req]\ndistinguished_name=d\nx509_extensions=e\n[d]\n[e]\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,codeSigning\nbasicConstraints=critical,CA:false\n') 2>/dev/null
    /usr/bin/openssl pkcs12 -export -inkey "$SIGNING"/key.pem -in "$SIGNING"/cert.pem -out "$SIGNING"/id.p12 -passout "pass:$PASS"
    security create-keychain -p "$PASS" "$KC"
    security import "$SIGNING"/id.p12 -k "$KC" -P "$PASS" -T /usr/bin/codesign >/dev/null
    security set-key-partition-list -S apple-tool:,apple: -s -k "$PASS" "$KC" >/dev/null
    rm "$SIGNING"/key.pem "$SIGNING"/id.p12
fi
security unlock-keychain -p "$(cat "$SIGNING"/password)" "$KC"
HASH=$(/usr/bin/openssl x509 -in "$SIGNING"/cert.pem -noout -fingerprint -sha1 | cut -d= -f2 | tr -d :)
# codesign chỉ thấy keychain nằm trong danh sách tìm kiếm: thêm tạm rồi trả lại.
OLD=()
while IFS= read -r line; do OLD+=("$line"); done < <(security list-keychains -d user | sed -E 's/^ *"(.*)"$/\1/')
trap 'security list-keychains -d user -s "${OLD[@]}"' EXIT
security list-keychains -d user -s "${OLD[@]}" "$KC"
codesign --force --sign "$HASH" --keychain "$KC" "$APP"
security list-keychains -d user -s "${OLD[@]}"
trap - EXIT
du -sh "$APP"

if [ "${1:-}" = install ]; then
    pkill -x TShot && sleep 1 || true
    rm -rf /Applications/TShot.app
    cp -R "$APP" /Applications/
    open /Applications/TShot.app
fi
