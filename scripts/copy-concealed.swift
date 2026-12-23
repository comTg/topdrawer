// 往系统剪贴板写一条带「别保存」标记的文字，模拟密码管理器。会覆盖当前剪贴板。
// 用法：swift scripts/copy-concealed.swift 文字
import AppKit

guard CommandLine.arguments.count == 2 else {
    print("用法：swift scripts/copy-concealed.swift 文字")
    exit(1)
}
let concealed = NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType")
let pasteboard = NSPasteboard.general
pasteboard.declareTypes([.string, concealed], owner: nil)
pasteboard.setString(CommandLine.arguments[1], forType: .string)
pasteboard.setString("", forType: concealed)
print("已复制，这一条不该出现在 topdrawer 的历史里")
