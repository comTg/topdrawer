#!/bin/sh
# 把打好的 .app 压成 zip，生成签过名的 appcast.xml，都放在 target/dist/。
# 私钥从标准输入读，不出现在参数和日志里：
#   printf '%s' "$SPARKLE_PRIVATE_KEY" | scripts/package.sh
set -eu
cd "$(dirname "$0")/.."

app=target/bundle/topdrawer.app
version=$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")
sparkle=$(scripts/fetch-sparkle.sh)
dist=target/dist

rm -rf "$dist"
mkdir -p "$dist"
# 框架里有符号链接，要用 ditto，普通的 zip 会弄坏签名。
ditto -c -k --sequesterRsrc --keepParent "$app" "$dist/topdrawer-$version-arm64.zip"
"$sparkle/bin/generate_appcast" --ed-key-file - \
    --download-url-prefix "https://github.com/comTg/topdrawer/releases/download/v$version/" \
    "$dist"
# 私钥和应用里的公钥不是一对时，上面只警告，不算失败。
swift scripts/verify-appcast.swift "$app" "$dist"
