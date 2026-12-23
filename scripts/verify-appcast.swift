#!/usr/bin/env swift
// 用应用里的公钥验 appcast.xml 里的签名，老用户的 Sparkle 也是这么验的：
//   swift scripts/verify-appcast.swift <.app> <放着 zip 和 appcast.xml 的目录>

import CryptoKit
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

guard CommandLine.arguments.count == 3 else { fail("用法：verify-appcast.swift <.app> <目录>") }
let app = URL(fileURLWithPath: CommandLine.arguments[1])
let dist = URL(fileURLWithPath: CommandLine.arguments[2])

let info = try PropertyListSerialization.propertyList(
    from: Data(contentsOf: app.appendingPathComponent("Contents/Info.plist")), format: nil)
guard let text = (info as? [String: Any])?["SUPublicEDKey"] as? String,
    let raw = Data(base64Encoded: text),
    let key = try? Curve25519.Signing.PublicKey(rawRepresentation: raw)
else { fail("Info.plist 里没有能用的 SUPublicEDKey") }

let appcast = try XMLDocument(contentsOf: dist.appendingPathComponent("appcast.xml"))
let enclosures = try appcast.nodes(forXPath: "//enclosure").compactMap { $0 as? XMLElement }
guard !enclosures.isEmpty else { fail("appcast.xml 里没有安装包") }
for enclosure in enclosures {
    func attribute(_ name: String) -> String? { enclosure.attribute(forName: name)?.stringValue }
    guard let link = attribute("url").flatMap(URL.init(string:)) else { fail("安装包没有下载地址") }
    let archive = try Data(contentsOf: dist.appendingPathComponent(link.lastPathComponent))
    guard let signature = attribute("sparkle:edSignature").flatMap({ Data(base64Encoded: $0) }),
        key.isValidSignature(signature, for: archive),
        attribute("length") == String(archive.count)
    else { fail("\(link.lastPathComponent) 的签名对不上") }
    print("签名有效 \(link)")
}
