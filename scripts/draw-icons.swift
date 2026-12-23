#!/usr/bin/env swift
// 画应用图标和菜单栏图标，存到 assets/；README 用的那张存到 docs/images/。改了图案就重跑一次：swift scripts/draw-icons.swift
//
// 图案就是这个应用：底板是屏幕，顶上一条是菜单栏，下面垂着三栏面板。
// 菜单栏图标是同一个图形的简化：屏幕框里垂下一块面板。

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

func rounded(_ rect: CGRect, _ radius: CGFloat) -> CGPath {
    CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)
}

/// 从上沿垂下来的面板，只有下面两个角是圆的。
func hanging(_ rect: CGRect, _ radius: CGFloat) -> CGPath {
    let (topLeft, topRight) = (CGPoint(x: rect.minX, y: rect.maxY), CGPoint(x: rect.maxX, y: rect.maxY))
    let (left, right) = (CGPoint(x: rect.minX, y: rect.minY), CGPoint(x: rect.maxX, y: rect.minY))
    let path = CGMutablePath()
    path.move(to: topLeft)
    path.addLine(to: topRight)
    path.addArc(tangent1End: right, tangent2End: left, radius: radius)
    path.addArc(tangent1End: left, tangent2End: topLeft, radius: radius)
    path.closeSubpath()
    return path
}

extension CGContext {
    func fill(_ path: CGPath, _ color: CGColor) {
        addPath(path)
        setFillColor(color)
        fillPath()
    }

    func fill(_ rect: CGRect, _ color: CGColor) {
        setFillColor(color)
        fill(rect)
    }

    /// 把 `path` 填成从上到下的渐变，之后画的都裁在它里面。
    func fillScreen(_ path: CGPath) {
        let box = path.boundingBox
        addPath(path)
        clip()
        let gradient = CGGradient(
            colorsSpace: CGColorSpace(name: CGColorSpace.sRGB), colors: [screenTop, screenBottom] as CFArray,
            locations: [0, 1])!
        drawLinearGradient(
            gradient, start: CGPoint(x: box.midX, y: box.maxY), end: CGPoint(x: box.midX, y: box.minY),
            options: [])
    }
}

let screenTop = color(0x4a9bff)
let screenBottom = color(0x0a4fb4)
let menuBar = color(0x062f70, 0.5)
let white = color(0xffffff)
let blue = color(0x2b7cf0)
let gray = color(0xc3ccd8)
let divider = color(0xdde3ea)

// 菜单栏图标，18pt 的 2 倍。模板图片，颜色由系统按菜单栏深浅来定。
let statusIcon = bitmap(36) { context, _ in
    let screen = CGRect(x: 3, y: 5, width: 30, height: 26)
    context.setStrokeColor(color(0))
    context.setLineWidth(2)
    context.addPath(rounded(screen.insetBy(dx: 1, dy: 1), 5.5))
    context.strokePath()
    context.fill(hanging(CGRect(x: 8, y: 16, width: 20, height: 14), 3), color(0))
}
try statusIcon.write(to: assets.appendingPathComponent("status-icon.png"))

func appIcon(_ context: CGContext, _ side: CGFloat) {
    switch side {
    case 16: tinyIcon(context)
    case 32: smallIcon(context)
    default: fullIcon(context, side)
    }
}

/// 16 像素：从大图缩下来会糊，按像素格子画，只留面板、选中的一条和一道分隔。
func tinyIcon(_ context: CGContext) {
    context.fillScreen(rounded(CGRect(x: 1, y: 1, width: 14, height: 14), 3.2))
    context.fill(CGRect(x: 1, y: 13, width: 14, height: 2), menuBar)
    context.fill(hanging(CGRect(x: 3, y: 6, width: 10, height: 7), 1.5), white)
    context.fill(CGRect(x: 4, y: 10, width: 3, height: 2), blue)
    context.fill(CGRect(x: 8, y: 7, width: 1, height: 6), gray)
}

/// 32 像素：同样按像素格子画，放得下三栏。
func smallIcon(_ context: CGContext) {
    context.fillScreen(rounded(CGRect(x: 2, y: 2, width: 28, height: 28), 6.4))
    context.fill(CGRect(x: 2, y: 26, width: 28, height: 4), menuBar)
    context.fill(hanging(CGRect(x: 6, y: 12, width: 20, height: 14), 3), white)
    for x in [12, 19] {
        context.fill(CGRect(x: x, y: 12, width: 1, height: 14), gray)
    }
    context.fill(CGRect(x: 7, y: 21, width: 4, height: 3), blue)
    context.fill(CGRect(x: 7, y: 17, width: 4, height: 2), gray)
    context.fill(CGRect(x: 14, y: 20, width: 4, height: 4), gray)
    context.fill(CGRect(x: 21, y: 22, width: 4, height: 2), gray)
    context.fill(CGRect(x: 21, y: 18, width: 3, height: 2), gray)
}

func fullIcon(_ context: CGContext, _ side: CGFloat) {
    // macOS 的图标网格：1024 的画布上，底板 824，圆角 185。阴影不跟着缩放，要自己乘。
    let scale = side / 1024
    context.scaleBy(x: scale, y: scale)
    let screen = rounded(CGRect(x: 100, y: 100, width: 824, height: 824), 185)
    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -10 * scale), blur: 24 * scale, color: color(0, 0.3))
    context.fill(screen, screenBottom)
    context.restoreGState()

    context.fillScreen(screen)
    context.fill(CGRect(x: 100, y: 816, width: 824, height: 108), menuBar)

    let panel = CGRect(x: 184, y: 384, width: 656, height: 432)
    context.saveGState()
    context.setShadow(
        offset: CGSize(width: 0, height: -20 * scale), blur: 56 * scale, color: color(0x00102a, 0.5))
    context.fill(hanging(panel, 76), white)
    context.restoreGState()

    let column = panel.width / 3
    for index in 1...2 {
        let x = panel.minX + column * CGFloat(index)
        context.fill(CGRect(x: x - 5, y: panel.minY, width: 10, height: panel.height), divider)
    }
    let margin: CGFloat = 36
    let width = column - 2 * margin
    /// 第 `index` 栏里的一块，`part` 是占栏宽的多少。
    func block(_ index: CGFloat, y: CGFloat, height: CGFloat, part: CGFloat = 1, radius: CGFloat = 18, _ color: CGColor) {
        let x = panel.minX + column * index + margin
        context.fill(rounded(CGRect(x: x, y: y, width: width * part, height: height), radius), color)
    }
    // 剪贴板：几条，选中一条。
    block(0, y: 708, height: 60, blue)
    block(0, y: 620, height: 36, gray)
    block(0, y: 550, height: 36, part: 0.7, gray)
    block(0, y: 480, height: 36, part: 0.86, gray)
    // 文件：两个图标。
    block(1, y: 628, height: width, radius: 30, blue)
    block(1, y: 480, height: 108, radius: 30, gray)
    // 笔记：几行字。
    block(2, y: 732, height: 36, gray)
    block(2, y: 662, height: 36, part: 0.8, gray)
    block(2, y: 592, height: 36, part: 0.5, gray)
}

try bitmap(256, appIcon).write(
    to: assets.deletingLastPathComponent().appendingPathComponent("docs/images/icon.png"))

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
