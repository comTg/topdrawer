#!/bin/sh
# 打成 target/bundle/topdrawer.app，并做 ad-hoc 签名。
set -eu
cd "$(dirname "$0")/.."

bundle_id=io.github.comtg.topdrawer
version=$(cargo pkgid | sed 's/.*[#@]//')
app=target/bundle/topdrawer.app

sparkle=$(scripts/fetch-sparkle.sh)
cargo build --release --locked

# 从空目录开始，免得留下上个版本的文件，签名会对不上。
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
cp target/release/topdrawer "$app/Contents/MacOS/"
cp assets/AppIcon.icns "$app/Contents/Resources/"

# XPCServices 只有沙盒应用才用得上。
framework=$app/Contents/Frameworks/Sparkle.framework
ditto "$sparkle/Sparkle.framework" "$framework"
rm -rf "$framework/XPCServices" "$framework/Versions/B/XPCServices"

# 13.0 是 SMAppService（开机启动）的最低要求。
# SUPublicEDKey 换掉以后，装着旧版的用户就更新不了了。
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>topdrawer</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>$bundle_id</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleLocalizations</key>
    <array>
        <string>en</string>
        <string>zh-Hans</string>
    </array>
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
    <key>SUEnableAutomaticChecks</key>
    <true/>
    <key>SUFeedURL</key>
    <string>https://github.com/comTg/topdrawer/releases/latest/download/appcast.xml</string>
    <key>SUPublicEDKey</key>
    <string>auu2d9F01OraBiuGdtvbuji8Zrx9YE59pwiHyyRlovE=</string>
    <key>SUVerifyUpdateBeforeExtraction</key>
    <true/>
</dict>
</plist>
PLIST
plutil -lint -s "$app/Contents/Info.plist"

# 从里到外签。不加 --options runtime：它会启用库验证，ad-hoc 签名的应用就加载不了 Sparkle。
for code in "$framework/Versions/B/Autoupdate" "$framework/Versions/B/Updater.app" \
    "$framework" "$app"; do
    codesign --force --sign - "$code"
done
codesign --verify --deep --strict "$app"
echo "$app $version"
