<p align="center"><img src="docs/images/icon.png" width="112" alt=""></p>

<h1 align="center">topdrawer</h1>

<p align="center">A pull-down drawer for macOS: clipboard history, a file shelf and notes, side by side.</p>

<p align="center"><a href="https://github.com/comTg/topdrawer/releases/latest"><b>Download</b></a> · <a href="README.zh-CN.md">中文</a></p>

<p>
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/en/opening-dark.png">
<img src="docs/images/en/opening-light.png" alt="Scrolling down on the menu bar pulls out a panel with three columns: clipboard, files and notes. Clicking a clipboard entry closes it.">
</picture>
</p>

<table>
<tr>
<td width="50%">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/en/clipboard-dark.png">
<img src="docs/images/en/clipboard-light.png" alt="Clipboard history, with copy, delete and pin buttons on the row under the pointer">
</picture>
</td>
<td>

### Clipboard

- Click an entry to copy it and close the panel, then press `⌘V` in the app you came from
- Pin what you use often: new copies never push it out, and clearing the history keeps it
- Anything your password manager marks as “do not save” is skipped

</td>
</tr>
<tr>
<td width="50%">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/en/files-dark.png">
<img src="docs/images/en/files-light.png" alt="Files on the shelf, two of them selected">
</picture>
</td>
<td>

### Files

- Drag a file to the top of the screen, the panel opens, and you drop it in
- Select several and drag them together into Finder, an email or a browser
- The shelf keeps copies, so your originals stay put; deleted files go to the Trash

</td>
</tr>
<tr>
<td width="50%">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/images/en/notes-dark.png">
<img src="docs/images/en/notes-light.png" alt="A list of notes next to the one being written">
</picture>
</td>
<td>

### Notes

- Just start typing, it saves by itself
- Keep as many notes as you like, and hide the list when you don't need it
- Each note is a plain `.md` file that any editor can open

</td>
</tr>
</table>

## Install

You need a Mac with Apple silicon and macOS 13 or later. The interface is in English or Chinese. It follows your system language, and you can change it in the settings.

1. Download the zip from [Releases](https://github.com/comTg/topdrawer/releases/latest) and unzip it.
2. Move `topdrawer.app` to Applications **before** you open it. If you run it from Downloads, it can't update itself.
3. macOS blocks the first launch because the app isn't notarized by Apple. Click Done, go to System Settings → Privacy & Security, scroll down to topdrawer and click Open Anyway.

There is no Dock icon, only one in the menu bar. The app tells you when there is an update, or you can choose Check for Updates… from its menu.

## Use

| Do this | What happens |
| --- | --- |
| Move the pointer to the menu bar and scroll down | Opens the panel; scroll up to close it |
| `⌃⌥D` | Opens or closes the panel; you can change it in the settings |
| `Tab` | Moves between the three columns |
| `⌘F` | Searches the clipboard history; press Return to copy the selected entry |
| `⌘N` | Starts a new note; `⌃Tab` switches between notes |
| `⌫` | Deletes the selected history entry, or moves the selected files to the Trash |
| `Esc` | Closes the panel |

Everything is stored in `~/Library/Application Support/topdrawer/` as plain, unencrypted files. Nothing is uploaded.

## Develop

Modeled on [Unclutter](https://unclutterapp.com) and written in Rust with [GPUI](https://gpui.rs), as a way to learn both.

You don't need the full Xcode, just the Command Line Tools and rustup.

```sh
cargo run
cargo test
scripts/bundle.sh   # builds target/bundle/topdrawer.app
cargo test readme_images -- --ignored   # redraws the images above after a UI change
```

The design and progress are in [docs/plan.md](docs/plan.md), and the conventions in [CLAUDE.md](CLAUDE.md), both in Chinese.

## Release

1. Change the version in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, then commit and push.
2. Push a tag with the same version, for example `git tag v0.1.1 && git push origin v0.1.1`.
3. Wait for Actions to create a draft release. Download it, try it, and publish it if it works. Nobody gets the update until you publish.

## License

[MIT](LICENSE). The interface icons come from [Lucide](https://lucide.dev); see [assets/icons/LICENSE](assets/icons/LICENSE) for their license.
