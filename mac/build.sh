#!/bin/bash
# ./mac/build.sh          build ra build/TShot.app
# ./mac/build.sh install  build rồi cài vào /Applications và mở
# ./mac/build.sh test     chạy test giao diện, không cần quyền ghi màn hình
set -euo pipefail
cd "$(dirname "$0")/.."
WEBP=$(brew --prefix webp)
mkdir -p build

# Một số bản Command Line Tools còn sót module.modulemap cũ, trùng với bridging.modulemap, làm swiftc
# báo "redefinition of module 'SwiftBridging'" và dịch rất chậm. Che file đó đi, không sửa hệ thống.
VFS=()
INC=/Library/Developer/CommandLineTools/usr/include/swift
if [ -f "$INC/module.modulemap" ] && [ -f "$INC/bridging.modulemap" ]; then
    : > build/empty.modulemap
    echo "{\"version\":0,\"roots\":[{\"type\":\"directory\",\"name\":\"$INC\",\"contents\":[{\"type\":\"file\",\"name\":\"module.modulemap\",\"external-contents\":\"$PWD/build/empty.modulemap\"}]}]}" > build/vfs.yaml
    VFS=(-vfsoverlay build/vfs.yaml -Xcc -ivfsoverlay -Xcc build/vfs.yaml)
fi

clang -Os -c shared/webp.c -I"$WEBP/include" -mmacosx-version-min=15.0 -o build/webp.o
compile() { # <output> <file main>
    local out=$1 main=$2
    swiftc -swift-version 5 -target arm64-apple-macos15.0 -Osize -wmo ${VFS[@]+"${VFS[@]}"} \
        -import-objc-header shared/webp.h \
        $(ls mac/Sources/*.swift | grep -v main.swift) "$main" build/webp.o \
        "$WEBP/lib/libwebp.a" "$WEBP/lib/libsharpyuv.a" \
        -Xlinker -dead_strip -o "$out"
}

if [ "${1:-}" = test ]; then
    mkdir -p build/test
    compile build/test/run mac/Tests/main.swift
    exec build/test/run build/test
fi

APP=build/TShot.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
compile "$APP/Contents/MacOS/TShot" mac/Sources/main.swift
strip -x "$APP/Contents/MacOS/TShot"
cp mac/Info.plist "$APP/Contents/"
cp mac/AppIcon.icns "$APP/Contents/Resources/"
cp "$WEBP/COPYING" "$APP/Contents/Resources/libwebp-LICENSE.txt" # giấy phép BSD yêu cầu kèm theo bản phân phối

# Chứng chỉ tự ký cố định để macOS không hỏi lại quyền sau mỗi lần build.
KC="$PWD/.signing/tshot.keychain-db"
if [ ! -f "$KC" ]; then
    mkdir -p .signing && chmod 700 .signing
    PASS=$(uuidgen); (umask 077; echo "$PASS" > .signing/password)
    /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 7300 -subj "/CN=TShot Local" \
        -keyout .signing/key.pem -out .signing/cert.pem \
        -config <(printf '[req]\ndistinguished_name=d\nx509_extensions=e\n[d]\n[e]\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,codeSigning\nbasicConstraints=critical,CA:false\n') 2>/dev/null
    /usr/bin/openssl pkcs12 -export -inkey .signing/key.pem -in .signing/cert.pem -out .signing/id.p12 -passout "pass:$PASS"
    security create-keychain -p "$PASS" "$KC"
    security import .signing/id.p12 -k "$KC" -P "$PASS" -T /usr/bin/codesign >/dev/null
    security set-key-partition-list -S apple-tool:,apple: -s -k "$PASS" "$KC" >/dev/null
    rm .signing/key.pem .signing/id.p12
fi
security unlock-keychain -p "$(cat .signing/password)" "$KC"
HASH=$(/usr/bin/openssl x509 -in .signing/cert.pem -noout -fingerprint -sha1 | cut -d= -f2 | tr -d :)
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
