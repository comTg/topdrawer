#!/bin/sh
# 打成 target/bundle/topdrawer.app，并做 ad-hoc 签名。
set -eu
cd "$(dirname "$0")/.."

bundle_id=io.github.comtg.topdrawer
version=$(cargo pkgid | sed 's/.*[#@]//')
app=target/bundle/topdrawer.app

cargo build --release --locked

# 从空目录开始，免得留下上个版本的文件，签名会对不上。
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/topdrawer "$app/Contents/MacOS/"
cp assets/AppIcon.icns "$app/Contents/Resources/"

# 13.0 是 SMAppService（开机启动）的最低要求。
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh-Hans</string>
    <key>CFBundleExecutable</key>
    <string>topdrawer</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>$bundle_id</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>topdrawer</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
plutil -lint -s "$app/Contents/Info.plist"

codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "$app $version"
