# CLAUDE.md

topdrawer：仿 Unclutter 的下拉面板，从屏幕顶端拉出，并排三栏——剪贴板历史、文件暂存、笔记。

目的是学 Rust 和 GPUI，不是做产品。只做 macOS。

## 先读

- 开发方案、每一步的验证方法和进度：`docs/plan.md`
- 动手前看方案里当前步骤；做法要偏离方案时，先改方案再改代码

## 技术栈

- Rust（edition 2024）+ `gpui` / `gpui_platform`，版本写死，`gpui-component` 也写死了 GPUI 版本，三个一起升级
- 系统集成用 `objc2` 系列直接调 AppKit
- 查 GPUI 的 API 时，看 docs.rs 上与 `Cargo.lock` 一致的版本，不看 latest；GPUI 还没到 1.0，版本间接口会变

## 目录约定

| 路径 | 放什么 |
| --- | --- |
| `src/main.rs` | 启动与装配，不写逻辑 |
| `src/text.rs` | 界面语言 |
| `src/app/` | 应用状态、面板开合，平台无关 |
| `src/ui/` | GPUI 视图：面板和三栏 |
| `src/store/` | 持久化：剪贴板历史、笔记、文件暂存目录 |
| `src/platform/` | 平台接口（trait）和 `macos/` 实现 |
| `docs/` | 方案和设计文档 |
| `docs/images/` | README 的配图，不手改：截图和动图由 `cargo test readme_images -- --ignored` 生成，图标由 `scripts/draw-icons.swift` 生成。只用演示内容，不截真实桌面 |
| `scripts/` | 打包、画图标、验证用的脚本 |
| `assets/` | 应用图标和菜单栏图标，由 `scripts/draw-icons.swift` 生成，不手改 |
| `assets/icons/` | 界面里的图标，从 Lucide 原样拷来，不手改 |
| `.github/workflows/` | 检查（`ci.yml`）和发布（`release.yml`） |

## 规则

- `objc2`、`unsafe`、任何 AppKit 调用只出现在 `src/platform/macos/`。其他模块只依赖 `src/platform/` 里的 trait。
- 用户看得到的文字都用 `text::tr(中文, 英文)`，两种写在一起。日志不翻译。
- 每个 `unsafe` 块上方写一行说明它依赖的前提。
- 不为跨平台预留代码。trait 这一层就是全部的预留。
- 运行数据放 `~/Library/Application Support/topdrawer/`，不放仓库里。
- 测试不碰用户的剪贴板、废纸篓和数据目录：废纸篓用假的 `FileOps`，剪贴板用 GPUI 测试平台自带的或 `pasteboardWithUniqueName`，目录用 `tempfile`。
- 用户的文件不硬删除：从暂存区移除走废纸篓，拖入默认复制。
- 仓库是公开的。更新签名的私钥只放钥匙串和 GitHub Secrets，不进仓库和日志。
- `README.md` 是英文，GitHub 默认显示它；`README.zh-CN.md` 是中文。内容一致，改一份就改另一份。
- 用户说发布某个版本，就一直做到公开：流程建好草稿后，核对安装包的版本、代码签名和更新签名，写好更新说明，直接公开，不用再问。核对不过就停下，不公开。

## 命令

```sh
cargo run                 # 运行
cargo test                # 单元测试和视图测试，不弹窗口
cargo test screenshot -- --ignored   # 离屏截图，存到 target/screenshots/
cargo clippy --all-targets -- -D warnings
cargo fmt --check
scripts/bundle.sh         # 打成 target/bundle/topdrawer.app
```

本机只装了 Command Line Tools，没有完整 Xcode，所以 `gpui_platform` 必须开 `runtime_shaders`，否则构建时找不到 `metal` 编译器。

本机内存紧张，首次全量编译用 `cargo build -j 4`。

## 一步做完的标准

1. `cargo clippy --all-targets -- -D warnings` 和 `cargo test` 通过
2. `docs/plan.md` 里该步骤的验证清单逐项实测，结果写进该步骤的「验证记录」
3. 更新该步骤的状态

界面和系统行为靠手工清单验证，清单里写明看到什么算通过。纯逻辑写单元测试。

用户平时就在这台机器上工作。能用测试窗口和离屏截图验证的，不要在桌面上启动应用；必须上桌面的项目留给用户手测，或者先问。

## 不入库

`target/`、运行数据、`.DS_Store`。
