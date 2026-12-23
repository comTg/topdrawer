<p align="center"><img src="docs/images/icon.png" width="112" alt=""></p>

<h1 align="center">topdrawer</h1>

<p align="center">从 macOS 屏幕顶端拉下来的抽屉：剪贴板历史、文件暂存、笔记，三栏并排。</p>

<p align="center"><a href="https://github.com/comTg/topdrawer/releases/latest"><b>下载最新版</b></a> · <a href="README.en.md">English</a></p>

<p>
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/zh/opening-dark.png">
<img src="docs/images/zh/opening-light.png" alt="指针移到菜单栏向下滚，面板拉出来，并排三栏：剪贴板、文件、笔记；点一条历史，面板收起">
</picture>
</p>

<table>
<tr>
<td width="50%">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/zh/clipboard-dark.png">
<img src="docs/images/zh/clipboard-light.png" alt="剪贴板历史，鼠标所在的一条显示复制、删除、置顶按钮">
</picture>
</td>
<td>

### 剪贴板

- 点一条就复制并收起，回到原来的应用直接 `⌘V`
- 常用的置顶，不会被新内容挤掉，清空历史也留着
- 密码管理器标记为「不要保存」的内容不会记

</td>
</tr>
<tr>
<td width="50%">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/zh/files-dark.png">
<img src="docs/images/zh/files-light.png" alt="暂存的文件，选中了两个">
</picture>
</td>
<td>

### 文件

- 拖着文件移到屏幕顶端，面板自动打开，松手就存进来
- 选中几个，一起拖到访达、邮件或浏览器里
- 存的是副本，原文件不动；删除的进废纸篓

</td>
</tr>
<tr>
<td width="50%">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/zh/notes-dark.png">
<img src="docs/images/zh/notes-light.png" alt="几份笔记的列表，和正在写的一份">
</picture>
</td>
<td>

### 笔记

- 打开就能写，自动保存
- 可以有多份，左侧列表能隐藏
- 一份就是一个 `.md` 文件，用别的编辑器也能打开

</td>
</tr>
</table>

## 安装

需要 Apple 芯片的 Mac，macOS 13 或更新。界面有中文和英文，跟随系统语言，可以在设置里改。

1. 从 [Releases](https://github.com/comTg/topdrawer/releases/latest) 下载 zip，解压。
2. 把 `topdrawer.app` 拖进「应用程序」，**再**打开。留在「下载」里直接打开的话，以后收不到更新。
3. 第一次打开会被系统拦下，因为应用没有经过 Apple 公证。点「完成」，然后到「系统设置 → 隐私与安全性」，往下翻到 topdrawer，点「仍要打开」。

它没有 Dock 图标，只在菜单栏里。更新会自动提示，也可以在菜单里点「检查更新…」。

## 使用

| 操作 | 效果 |
| --- | --- |
| 指针移到菜单栏，向下滚 | 打开；向上滚收起 |
| `⌃⌥D` | 打开或收起，可以在设置里改 |
| `Tab` | 在三栏之间切换 |
| `⌘F` | 搜索剪贴板历史，回车复制选中的那条 |
| `⌘N` | 新建一份笔记，`⌃Tab` 在几份之间切换 |
| `⌫` | 删掉选中的历史，或把选中的文件移到废纸篓 |
| `Esc` | 收起 |

数据都在 `~/Library/Application Support/topdrawer/`，是没有加密的普通文件，不会上传。

## 开发

仿 [Unclutter](https://unclutterapp.com)，用 Rust 和 [GPUI](https://gpui.rs) 写，目的是学这两样。

不需要完整的 Xcode，有 Command Line Tools 和 rustup 就行。

```sh
cargo run
cargo test
scripts/bundle.sh   # 打成 target/bundle/topdrawer.app
cargo test readme_images -- --ignored   # 界面改了，重新生成上面的配图
```

设计和进度见 [docs/plan.md](docs/plan.md)，约定见 [CLAUDE.md](CLAUDE.md)。

## 发布

1. 改 `Cargo.toml` 里的版本号，跑一次 `cargo check` 更新 `Cargo.lock`，提交并推送。
2. 推同名标签，比如 `git tag v0.1.1 && git push origin v0.1.1`。
3. 等 Actions 建好草稿 Release，下载试装，没问题再点公开。公开之前，老用户收不到更新。

## 许可证

[MIT](LICENSE)。界面图标来自 [Lucide](https://lucide.dev)，许可证见 [assets/icons/LICENSE](assets/icons/LICENSE)。
