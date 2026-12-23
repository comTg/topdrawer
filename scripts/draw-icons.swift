#!/usr/bin/env swift
// 画应用图标和菜单栏图标，存到 assets/。改了图案就重跑一次：swift scripts/draw-icons.swift
//
// 图案是从屏幕顶端拉下来的抽屉：一个圆角框，上半截填实，中间留出拉手。

import AppKit

let assets = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("assets")

func bitmap(_ pixels: Int, _ draw: (CGContext, CGFloat) -> Void) -> Data {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    let context = NSGraphicsContext(bitmapImageRep: rep)!.cgContext
    draw(context, CGFloat(pixels))
    return rep.representation(using: .png, properties: [:])!
}

func color(_ hex: Int, _ alpha: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat(hex >> 16 & 0xff) / 255, green: CGFloat(hex >> 8 & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255, alpha: alpha)
}

/// 在 `box` 里画图案，线宽是 `line`。
func drawer(_ context: CGContext, in box: CGRect, line: CGFloat, radius: CGFloat, _ fill: CGColor) {
    context.saveGState()
    context.setFillColor(fill)
    context.setStrokeColor(fill)
    context.setLineWidth(line)
    let frame = box.insetBy(dx: line / 2, dy: line / 2)
    let outline = CGPath(
        roundedRect: frame, cornerWidth: radius, cornerHeight: radius, transform: nil)
    context.addPath(outline)
    context.strokePath()

    // 抽屉占上面一半，拉手是一道空隙。
    let front = CGRect(x: box.minX, y: box.midY, width: box.width, height: box.height / 2)
    let handle = CGRect(
        x: box.midX - box.width * 0.17, y: front.midY - line * 0.75,
        width: box.width * 0.34, height: line * 1.2)
    context.addPath(outline)
    context.clip()
    context.addRect(front)
    context.addPath(
        CGPath(
            roundedRect: handle, cornerWidth: handle.height / 2, cornerHeight: handle.height / 2,
            transform: nil))
    context.fillPath(using: .evenOdd)
    context.restoreGState()
}

let statusIcon = bitmap(36) { context, _ in
    // 模板图片，颜色由系统按菜单栏深浅来定。
    drawer(context, in: CGRect(x: 3, y: 5, width: 30, height: 26), line: 3, radius: 5, color(0))
}
try statusIcon.write(to: assets.appendingPathComponent("status-icon.png"))

func appIcon(_ context: CGContext, _ side: CGFloat) {
    // macOS 的图标网格：1024 的画布上，底板 824，圆角 185。
    context.scaleBy(x: side / 1024, y: side / 1024)
    let plate = CGPath(
        roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824),
        cornerWidth: 185, cornerHeight: 185, transform: nil)
    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -10 * side / 1024), blur: 24 * side / 1024, color: color(0, 0.3))
    context.addPath(plate)
    context.setFillColor(color(0x0a64d8))
    context.fillPath()
    context.restoreGState()

    context.saveGState()
    context.addPath(plate)
    context.clip()
    let gradient = CGGradient(
        colorsSpace: CGColorSpace(name: CGColorSpace.sRGB),
        colors: [color(0x3f93ff), color(0x0a4fb4)] as CFArray, locations: [0, 1])!
    context.drawLinearGradient(
        gradient, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 100), options: [])
    context.restoreGState()

    drawer(
        context, in: CGRect(x: 272, y: 304, width: 480, height: 416), line: 44, radius: 72,
        color(0xffffff))
}

let iconset = FileManager.default.temporaryDirectory
    .appendingPathComponent("topdrawer-\(ProcessInfo.processInfo.processIdentifier).iconset")
try FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: iconset) }
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let suffix = scale == 2 ? "@2x" : ""
        try bitmap(points * scale, appIcon).write(
            to: iconset.appendingPathComponent("icon_\(points)x\(points)\(suffix).png"))
    }
}
let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = [
    "--convert", "icns", "--output", assets.appendingPathComponent("AppIcon.icns").path,
    iconset.path,
]
try iconutil.run()
iconutil.waitUntilExit()
precondition(iconutil.terminationStatus == 0, "iconutil 失败")
