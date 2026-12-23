# 开发方案

## 一、目标与范围

做一个仿 Unclutter 的 macOS 小工具：鼠标移到屏幕顶端向下滚动，从菜单栏下方拉出一个面板，里面并排三栏——剪贴板历史、文件暂存、笔记。

目的是学 Rust 和 GPUI。

代码公开在 <https://github.com/comTg/topdrawer>，用 GitHub Actions 检查和打包，应用能自动更新。

不做的事：

- 跨平台。难点都在系统集成，每个平台要各写一遍，而且这个交互依赖 macOS 的顶部菜单栏。
- Developer ID 签名、公证、上架。只做 ad-hoc 签名，等真有别人用了再补。
- iCloud 同步、收藏夹等超出三栏基本功能的东西。

## 二、已核实的事实

2026-12-22 对照 crates.io 上的 `gpui 0.3.0`、`gpui_platform_macos 0.3.0` 源码核实。升级 GPUI 后要重新核对这张表。

| 需要的能力 | GPUI 0.3.0 提供什么 | 缺口怎么补 |
| --- | --- | --- |
| 弹出面板 | `WindowKind::PopUp`：macOS 上是 `NSPanel` + `NonactivatingPanel`，层级 `NSPopUpWindowLevel`（101，高于菜单栏的 24），`CanJoinAllSpaces \| FullScreenAuxiliary` | 窗口带 `Titled` 样式，有圆角、阴影和出现动画，用 `objc2` 去掉 |
| 无 Dock 图标 | `Application::with_windowing(WindowingRequest::Headless)`，在 macOS 上等于启动前设为 `Accessory`，图标不会闪；启动后再切用 `App::set_activation_policy` | 无 |
| 关掉面板不退出 | `QuitMode::Explicit` | 无 |
| 透明、毛玻璃背景 | `WindowBackgroundAppearance::Transparent` / `Blurred` | `Blurred` 铺满整个窗口，不能跟着内容滑动，所以面板用不透明底色 |
| 面板定位 | `cx.displays()`、`PlatformDisplay::visible_bounds()` | 没有窗口时拿不到鼠标位置，用 `NSEvent.mouseLocation` 判断在哪块屏幕 |
| 窗口显示与隐藏 | 没有 show/hide；有 `remove_window`、`resize`。`Window::set_bounds` 在主干上，0.3.0 没有 | 每次开合重建窗口，或拿原生窗口调 `orderOut` |
| 原生窗口句柄 | `Window` 实现了 `HasWindowHandle`，macOS 返回 `NSView` 指针 | 无 |
| 文件拖入 | `on_drop::<ExternalPaths>` | 无 |
| 文件拖出 | `on_drag` 之后接 `external_drag_payload`，返回 `ExternalDragPayload::Files`；macOS 有实现 | 无 |
| 剪贴板读写 | `cx.read_from_clipboard()` / `write_to_clipboard()`，条目类型有文本、图片、文件路径，按「文件 > 文本 > 图片」只取一种 | 没有变更通知，轮询 `NSPasteboard.changeCount` |
| 失焦通知 | `observe_window_activation` | 无 |
| 动画 | `with_animation` | 不能从半路折返，滑入滑出的位置自己算 |
| 单行截断 | `truncate()` | 中文标点按半宽估算，总宽偏小，省略号会跑到可见范围外；列表改用右侧渐隐 |
| 无窗口测试 | `TestAppContext`；`HeadlessAppContext` 能离屏截图 | 无 |
| 文本输入控件 | 只有示例代码 | `gpui-component 1.1.0`，它依赖 `gpui =0.3.0`。输入状态绑定窗口，窗口重建要跟着重建；它把 `Tab` 绑成缩进，要在它之后重新绑定 |
| 菜单栏图标 | 无 | `tray-icon` |
| 全局快捷键 | 无 | `global-hotkey` |
| 全局鼠标、滚轮监听 | 无 | `NSEvent` 全局监听，`objc2` 手写 |

本机环境：macOS 15.7.3，M2，24GB 内存；全局 `rustc 1.95.0`，本项目固定 1.100.0；只有 Command Line Tools，`xcrun metal` 不可用。

发布与更新，2026-12-22 对照 Sparkle 2.11.0 的文档和源码、GitHub 的 runner 镜像列表核实：

- 更新包的 EdDSA 签名对得上就允许更新，Apple 签名身份变了也行，前提是新版本自己的代码签名完好。所以现在用 ad-hoc，以后换成 Developer ID，老用户能接着更新。
- 老版本有代码签名、新版本没有，会被拒绝。每个版本都要签，ad-hoc 即可。
- 没有 Developer ID 时，EdDSA 私钥丢了就无法轮换，老用户只能手动重装。
- 应用从「下载」文件夹直接运行会触发 App Translocation，Sparkle 更新不了，默认也不提示。
- `generate_appcast` 能用 `--ed-key-file -` 从标准输入读私钥，用 `--download-url-prefix` 指定下载地址前缀。
- `macos-15` 是 arm64 的标准 runner，与本机系统大版本一致。

## 三、架构

```
src/
  main.rs          启动与装配
  app/             应用状态、面板开合
  ui/              面板和三栏视图
  store/           持久化
  platform/        trait
    macos/         objc2 实现
```

平台层对外只有五个接口，`objc2` 和 `unsafe` 不出这一层：

| 接口 | 职责 |
| --- | --- |
| `Trigger` | 全局快捷键、顶端滚动，对外只发事件，不知道面板现在是开是合 |
| `ClipboardWatcher` | 轮询变更计数，发「剪贴板变了」事件，判断是否该跳过 |
| `StatusItem` | 菜单栏图标和菜单 |
| `PanelWindow` | GPUI 做不到的窗口调整 |
| `Updater` | 加载 Sparkle，手动和定时检查更新 |

平台事件从各自的线程或回调进来，统一转成消息投到 GPUI 的前台执行器，视图只读写 `app/` 里的状态。

数据都是普通文件，放 `~/Library/Application Support/topdrawer/`：

```
clipboard/history.json     历史条目
clipboard/blobs/           图片原图
clipboard/blobs/thumbs/    缩略图
notes.md                   笔记
session.json               上次停在哪一栏
files/                     暂存的文件
```

都是明文。目录权限 0700、文件 0600，只有本人能读。写盘先写临时文件再改名；读不了的文件改名成 `.broken-时间戳` 留着，不会被新内容覆盖。

## 四、决策

| 决策 | 理由 |
| --- | --- |
| 用 crates.io 的 0.3.0，不跟主干 | `gpui-component` 写死 `=0.3.0`；主干已在往 0.4.0 改接口 |
| `gpui_platform` 开 `font-kit` 和 `runtime_shaders` | 前者是 macOS 画文字必需；后者让着色器在运行时编译，免装完整 Xcode |
| 快捷键和菜单栏图标用现成 crate，其余原生调用手写 | 这两样是样板代码，学不到东西；滚轮监听和剪贴板轮询才是这个应用特有的 |
| 面板窗口固定不动，滑入动画做在窗口内容上 | 0.3.0 没有 `set_bounds`；窗口上沿贴着菜单栏，内容从上沿滑出，观感就是从菜单栏下面拉出来 |
| 不用数据库 | 50 条历史、一份笔记、一个文件夹，普通文件就够，还能直接打开看 |
| 点剪贴板条目就写回并收起面板 | 点它就是为了粘贴；收起后焦点回到原来的应用，直接 ⌘V |
| 访达里复制的文件不进剪贴板历史 | 附带的文字只是文件名，GPUI 也不能把文件写回剪贴板；文件归文件栏管 |
| 笔记里 `Tab` 也是切换栏，不是缩进 | 否则键盘进了笔记就出不来 |
| 拖入默认复制，移除走废纸篓 | 学习项目不该有弄丢文件的可能 |
| 自动更新用 Sparkle，不自己写 | 下载、校验、替换、重启它都包了；自己写替换和重启容易出错，也不是这个项目想学的 |
| 运行时用 `NSBundle` 加载 Sparkle，不在编译期链接 | `cargo run` 和 `cargo test` 不需要这个框架；没打包时找不到它，就不显示「检查更新」 |
| 更新清单和安装包都放 GitHub Releases | 不需要服务器；清单地址固定为 `releases/latest/download/appcast.xml` |
| 发布流程只建草稿，由人点公开 | `latest` 不包含草稿，点公开之前老用户收不到更新，留一次试装的机会 |
| 只出 arm64 包 | 手上只有 M2 能实测 |

## 五、步骤

按风险从高到低排。每一步都能单独运行和验证，前一步没通过不做后一步。

状态：未开始 / 进行中 / 完成。

### 第 0 步：环境与脚手架

状态：完成

做什么：

1. `cargo init`，加依赖 `gpui = "=0.3.0"`、`gpui_platform = { version = "=0.3.0", features = ["font-kit", "runtime_shaders"] }`
2. 把官方 quick start 的 hello world 放进 `main.rs`
3. 按 `CLAUDE.md` 建好空的模块目录
4. 加 `rust-toolchain.toml` 固定 Rust 1.100.0，本机和 Actions 用同一个。这是 GPUI 仓库自己固定的版本；它只装进 rustup，不改全局默认工具链
5. 加 `.github/workflows/ci.yml`：推送到 `main` 和提 PR 时，在 `macos-15` 上跑 `fmt`、`clippy`、`test`；只给读权限，缓存编译产物

验证：

- [x] `cargo build -j 4` 成功，没有 Metal 或 Xcode 相关报错
- [x] `cargo run` 弹出窗口，文字正常显示
- [x] `cargo tree -d --depth 0 | grep gpui` 没有输出（不加 `--depth 0` 会把 gpui 作为别的重复包的使用者列出来）
- [x] 记下首次全量编译耗时和二进制体积
- [x] 推送后 Actions 上的检查通过；记下无缓存和有缓存各跑多久
- [x] 开一个故意留了 `clippy` 警告的 PR，检查变红；看完关掉，不合并

风险与退路：

- `runtime_shaders` 不能用：只能装完整 Xcode，先问。

验证记录：

2026-12-22。

| 项目 | 结果 |
| --- | --- |
| 首次全量编译（`-j 4`，调试版） | 67 秒，二进制 51MB，`target/` 1.9GB |
| Actions，无缓存 | 全程 4 分 30 秒，其中 `clippy` 88 秒、`test` 127 秒 |
| Actions，有缓存 | `clippy` 10 秒、`test` 9 秒 |

- 窗口里中英文都正常显示。
- 留了 `clippy` 警告的 PR #2 检查变红，已关闭，没有合并。
- 第一次推送的检查显示失败，但没有执行任何步骤：GitHub 的 arm64 macOS 机器紧张，等了 15 分钟没分到。遇到这种情况重跑即可。

### 第 1 步：面板窗口

状态：完成

这一步决定 GPUI 能不能做这个应用。不过就停下来重新评估。

做什么：

1. 启动前设为 `Accessory`，`QuitMode::Explicit`
2. 启动时在鼠标所在屏幕打开一个 `WindowKind::PopUp` 窗口：无标题栏、透明背景、整屏宽、高约 280pt、上沿贴 `visible_bounds` 顶部
3. 面板里显示最近按下的按键，`Esc` 关闭面板

验证：

- [x] Dock 和 ⌘Tab 里都没有它
- [x] 面板紧贴菜单栏下沿，横跨整屏，菜单栏没被盖住
- [x] 面板出现后，原来前台应用的菜单栏标题不变，窗口不变灰
- [x] 不点击面板，直接按字母键，面板里能显示按键
- [x] 切到另一个桌面，面板还在
- [x] 在全屏应用上方能显示
- [x] 按 `Esc` 面板消失，`pgrep -x topdrawer` 仍有进程

风险与退路：

- 面板拿不到键盘焦点，或抢了前台应用的激活状态：通过 `HasWindowHandle` 拿到 `NSWindow`，用 `objc2` 调整。
- 原生调整也解决不了：停，改成 Swift 写外壳或换框架，回来改这份方案。

验证记录：

2026-12-22，主屏 2048×1152pt。结论：GPUI 能做这个应用，继续往下走。

- 激活策略是 `accessory`。面板在 `y=25`、宽 2048、高 280、层级 101，出现前后前台应用和菜单栏归属都没变。
- 按键用辅助工具直接发给进程，面板收到了；真实键盘没有单独测。
- 「切到另一个桌面」和「全屏应用上方」由用户手测通过。

### 第 2 步：常驻与唤出

状态：完成

做什么：

1. 菜单栏图标，菜单两项：显示/隐藏、退出
2. 全局快捷键开合面板，默认 `⌃⌥D`
3. 失焦、点面板外、`Esc` 都收起；收起到一半再按快捷键，从当前位置折返
4. 内容滑入滑出动画，约 150ms
5. 开合先用「重建窗口」实现，状态放在 `app/`，不放在窗口视图里

验证：

- [x] 在任意应用里按快捷键都能开合
- [x] 日志里「收到快捷键」到「第一帧画完」的间隔，记下数值；超过 100ms 就改用原生 `orderOut` / `orderFront` 保留窗口
- [x] 连续开合 50 次，`ps -o rss= -p $(pgrep -x topdrawer)` 前后差距不超过几 MB
- [x] 面板收起后静置 1 分钟，`ps -o %cpu= -p $(pgrep -x topdrawer)` 接近 0
- [x] 菜单里点退出，进程结束

风险与退路：

- `tray-icon`、`global-hotkey` 和 GPUI 的事件循环配合不上：这两样改用 `objc2` 手写（`NSStatusItem`、Carbon 热键）。

验证记录：

2026-12-22。下表的开合事件由临时测试代码从标准输入发出，走的是和快捷键相同的处理路径。

| 项目 | 结果 |
| --- | --- |
| 唤出延迟（到第一帧上屏） | release：首次 83ms，之后平均 43ms；调试版首次 259ms，慢在编译着色器 |
| 内存 | RSS 开始 46MB，开合 50 / 100 / 150 次后 50 / 50 / 51MB |
| 静置 1 分钟的 CPU | 累计 CPU 时间没有增加，0.0% |
| release 二进制 | 11MB |

- 延迟低于 100ms，保留「重建窗口」。
- 记录到 24 次失焦收起，23 次在真实点击后 20ms 内，1 次是切换前台应用，没有误触发。
- `⌃⌥D` 注册成功，注册用的是独占方式，说明没有和别的应用冲突；用户手测在别的应用里能开合。
- 菜单栏图标在两块屏幕上都出现了；「显示/隐藏」和「退出」由用户手测通过。

### 第 3 步：三栏骨架

状态：完成

做什么：

1. 面板分三栏：剪贴板、文件、笔记，先填假数据
2. 三栏的状态模型放 `app/`
3. 跟随系统深浅色
4. `Tab` / `Shift-Tab` 在三栏之间切换焦点，`↑` `↓` 或点击选中条目

验证：

- [x] 三栏布局在每块屏幕上都不错位
- [x] 系统切换深浅色，面板跟着变
- [x] 收起再打开，各栏的选中项和滚动位置还在
- [x] `cargo test` 覆盖状态模型

验证记录：

2026-12-22。先用测试窗口和离屏截图验证，再由用户在桌面上手测。

- 14 个测试通过：状态机、三栏模型、按键和点击、重建窗口后选中项 / 滚动位置 / 焦点都还在、`Esc` 和失焦会移除窗口。
- 窗口宽 1280、1512、2048、3440 时三栏都等宽且铺满。用户在两块外接屏上手测，不错位；没有在内建屏幕上试过。
- 离屏截图里深浅两套配色都正常；切换系统外观由用户手测通过。

### 第 4 步：剪贴板历史

状态：完成

做什么：

1. `ClipboardWatcher`：每 500ms 读一次 `NSPasteboard.general.changeCount`，变了才读内容
2. 带 `org.nspasteboard.ConcealedType`、`TransientType`、`AutoGeneratedType` 标记的内容不记录，这是密码管理器用来声明「别存我」的约定
3. 历史模型：去重、新的在前、上限 50 条、持久化；图片存成文件，列表里显示缩略图。空白内容、超过 1MB 的文字、超过 32MB 的图片不记
4. 点击条目或选中后回车：写回剪贴板，移到最前，收起面板；自己写回的那次不重复记录

验证：

- [x] 终端执行 `for s in a b c; do printf $s | pbcopy; sleep 1; done`，面板里依次出现 c、b、a
- [x] 同一段文字复制两次，只有一条
- [x] 截图到剪贴板（⌃⇧⌘4），出现带缩略图的图片条目
- [x] 执行 `swift scripts/copy-concealed.swift 密码`，不出现在历史里
- [x] 点击某条后到文本编辑里 ⌘V，粘贴的是它
- [x] 退出重开，历史还在
- [x] 静置时 CPU 占用低于 0.5%
- [x] 运行期间系统有没有弹「粘贴」相关的隐私提示，记下来
- [x] `cargo test` 覆盖去重、上限、排序、读写往返

风险与退路：

- 系统对后台读剪贴板弹隐私提示：Apple 在 macOS 15.4 预览过这个机制。出现的话先只读类型不读内容，等面板打开时再读。

验证记录：

2026-12-22。先在测试窗口里验证，没有碰系统剪贴板；清单里要上桌面的项目由用户手测通过。

- 测试覆盖：去重、上限、排序、读写往返、「别保存」的三种标记、图片存取和淘汰后删除、点击和回车写回、重启后历史还在。
- 轮询一次 3.3 微秒，每秒两次，对 CPU 的影响可以忽略。静置占用由用户手测，低于 0.5%，没有记具体数值。
- 本机的剪贴板访问策略是「总允许」（`NSPasteboard.accessBehavior`，用命令行进程查的），用户手测时也没有弹隐私提示。

### 第 5 步：笔记

状态：完成

做什么：

1. 引入 `gpui-component 1.1.0`，用它的多行输入组件
2. 有改动后 500ms 内自动存到 `notes.md`，连续打字时也每 500ms 存一次；退出前把没存的写掉
3. 先只做一份笔记
4. 收起再打开，光标和滚动位置还在；撤销记录不保留，因为输入框随窗口重建

验证：

- [x] 用中文输入法打字，候选框跟着光标，上屏正常
- [x] 选中、复制、粘贴、撤销、重做都正常
- [x] 输入后 `cat ~/Library/Application\ Support/topdrawer/notes.md` 内容一致
- [x] 退出重开，内容和光标所在的栏都对
- [x] 贴入 1 万行文本，滚动不卡

风险与退路：

- `gpui-component` 太重，或在不激活应用的面板里输入法失灵：改用 GPUI 仓库 `examples/input.rs` 和 `examples/view_example` 的代码自己拼一个。

验证记录：

2026-12-22。验证方式同第 4 步。

- 测试覆盖：输入中文和换行、全选 / 复制 / 剪切 / 粘贴 / 撤销 / 重做、500ms 后落盘、没到时间就退出也不丢、重启后内容和所在的栏都对、重建窗口后光标还在、笔记里 `Tab` 和 `Esc` 有效。
- 1 万行、调试版、测试窗口：粘贴一次性花 121ms；打字每次 4.8ms，滚动每次 6.0ms，都在一帧（16ms）之内。用 `cargo test long_notes -- --ignored --nocapture` 复测。
- 中文输入法由用户手测通过：在不激活应用的面板里，候选框跟随光标，上屏正常。
- release 二进制从 11MB 涨到 26MB，主要来自 `gpui-component`。可以接受，不换方案。

### 第 6 步：文件暂存

状态：未开始

做什么：

1. 列出 `files/` 目录的内容，显示文件名和类型
2. 从访达拖入：`on_drop::<ExternalPaths>`，复制进 `files/`，重名加序号
3. 拖出：`on_drag` + `external_drag_payload`
4. 双击用系统默认程序打开；右键菜单：在访达中显示、移到废纸篓
5. 拖拽进行中不触发「点面板外收起」

验证：

- [ ] 从访达拖一个文件进面板，列表里出现，`files/` 里有这个文件，原文件还在
- [ ] 拖同名文件进来，不覆盖
- [ ] 从面板拖到桌面，桌面上得到副本
- [ ] 从面板拖到浏览器的上传区、邮件正文，对方能接住
- [ ] 一次拖多个文件、拖文件夹，进出都正常
- [ ] 移除的文件在废纸篓里能找到
- [ ] 往外拖的过程中面板不收起，松手后才收起
- [ ] `cargo test` 覆盖重名处理

验证记录：

### 第 7 步：顶端滚动触发

状态：未开始

做什么：

1. `NSEvent` 全局监听滚轮事件：指针在某块屏幕的菜单栏高度内，且向下滚动累计超过阈值，就打开
2. 面板打开时在面板上沿向上滚，收起
3. 忽略触控板的惯性滚动，处理「自然滚动」方向
4. 拖着文件移到屏幕顶端时自动打开面板

验证：

- [ ] 在任意应用里，指针移到菜单栏上向下滚，面板打开
- [ ] 指针不在顶端时怎么滚都不触发
- [ ] 鼠标滚轮和触控板都能触发；系统里切换「自然滚动」后方向仍然对
- [ ] 外接屏幕上同样有效
- [ ] 从访达拖文件到屏幕顶端，面板自动打开并能接住文件
- [ ] 首次运行有没有要求辅助功能权限，记下来

风险与退路：

- 全局监听需要辅助功能权限：印象里只有键盘事件需要，鼠标和滚轮不需要，没核实。需要的话在菜单里加引导。

验证记录：

### 第 8 步：收尾

状态：未开始

做什么：

1. 写 `scripts/bundle.sh` 打成 `.app` 并做 ad-hoc 签名，`Info.plist` 里设 `LSUIElement`；版本号取自 `Cargo.toml`。第 9 步的 Actions 也用这个脚本
2. 设置项：快捷键、历史条数、开机启动
3. 应用图标和菜单栏图标

验证：

- [ ] 双击 `.app` 能运行，不带终端窗口，没有 Dock 图标
- [ ] 改快捷键后立即生效，重启后保留
- [ ] `codesign --verify --deep --strict` 对 `.app` 通过
- [ ] 记录收尾数据：空闲内存、空闲 CPU、唤出延迟、二进制体积

验证记录：

### 第 9 步：发布与自动更新

状态：未开始

准备（由你操作，私钥不经过仓库和对话）：

1. 用 Sparkle 自带的 `generate_keys` 生成密钥对，私钥会存进本机钥匙串
2. 导出私钥，离线备份一份，再存进 GitHub Secrets，名字 `SPARKLE_PRIVATE_KEY`
3. 公钥可以公开，写进 `Info.plist` 的 `SUPublicEDKey`

做什么：

1. `scripts/bundle.sh` 下载固定版本的 Sparkle，核对 SHA-256 后放进 `Contents/Frameworks/`；签名从里到外：Sparkle 的辅助程序、框架、应用
2. 不开 Hardened Runtime：它会启用库验证，ad-hoc 签名的应用可能加载不了 Sparkle
3. `Info.plist` 加 `SUFeedURL`、`SUPublicEDKey`，`CFBundleVersion` 每版递增
4. `Updater` 接口和 Sparkle 实现，菜单栏菜单加「检查更新」
5. 加 `.github/workflows/release.yml`：推 `v*` 标签触发，依次核对标签与 `Cargo.toml` 版本一致、跑测试、打包成 zip、用 `generate_appcast` 生成并签名 `appcast.xml`、建草稿 Release 并上传两个文件
6. 私钥只传给生成清单的那一步；这个流程里只用 GitHub 官方的 action，并固定到提交号
7. 写 `README.md`：先拖进「应用程序」再打开，以及首次打开被系统拦下时怎么放行

验证：

- [ ] 标签和 `Cargo.toml` 版本不一致时，流程失败，不产生 Release
- [ ] 推 `v0.1.0`，得到草稿 Release，里面有 zip 和 `appcast.xml`；日志里没有私钥
- [ ] 用浏览器下载 zip，照 `README.md` 操作能装上并打开
- [ ] 发布 `v0.1.1` 后，在 `0.1.0` 里点「检查更新」，能更新并自动重启到 `0.1.1`，且没有再次被系统拦下
- [ ] 不手动检查，等定时检查发现新版本，提示窗口能看见，不会被其他窗口挡住
- [ ] 把 `appcast.xml` 里的签名改掉一个字符，更新被拒绝，原应用不受影响
- [ ] 更新后剪贴板历史、笔记、暂存文件、设置都还在
- [ ] 更新后快捷键、顶端滚动、开机启动仍然有效；需要重新授权的记下来
- [ ] `cargo run` 正常运行，菜单里没有「检查更新」

风险与退路：

- 私钥丢失：老用户收不到更新，只能手动重装。所以准备阶段必须离线备份。
- 每次更新后系统要求重新授权：ad-hoc 签名没有固定身份，换版本就像换了一个应用。影响使用的话，再上 Developer ID 签名和公证。
- Sparkle 的窗口或重启和 GPUI 的事件循环配合不上：退到只检查版本，有新版就打开 Releases 页面，由用户手动下载。

验证记录：

## 六、待定

| 事项 | 现状 |
| --- | --- |
| 项目名 | `topdrawer` 是工作名；要改就在第 9 步首次发布前改 |
| Bundle ID | 拟用 `io.github.comtg.topdrawer`，第 8 步打包前定；发布后再改，系统会当成另一个应用 |
| 开源许可证 | 还没有 `LICENSE`，别人默认无权使用；建议 MIT |
| 默认快捷键 | `⌃⌥D`。原定的 `⌃⌥Space` 是系统的「选择下一个输入法」，默认启用，不能用 |

## 七、参考

- GPUI 文档：<https://gpui.rs/docs/>，API 查 <https://docs.rs/gpui/0.3.0>
- GPUI 示例：<https://github.com/zed-industries/gpui/tree/main/crates/gpui/examples>，相关的有 `window.rs`、`window_positioning.rs`、`drag_drop.rs`、`input.rs`、`animation.rs`、`view_example/`。示例在主干上，接口可能比 0.3.0 新。
- 输入组件：<https://github.com/longbridge/gpui-kit>
- Sparkle 文档：<https://sparkle-project.org/documentation/>，不用 Xcode 时看其中的 programmatic setup 一页
