<div align="center">

<img src="assets/logo_wide.png" alt="Noto" width="420">

A small, fast note-taking app for Windows.<br>
Your notes are plain Markdown files on your own computer.

**Version 1.0** · created by **Osen**

<br>

<img src="assets/screenshot.png" alt="Noto in split view with groups and a rendered Markdown note" width="800">

</div>

## Features

- Groups, with drag and drop to move notes between them
- Plain text, split and rendered Markdown views
- Light, warm and dark themes, with customizable colors
- Autosave; deleted notes go to the recycle bin
- Zoom with `Ctrl` + mouse wheel or `Ctrl` + `+` / `-` / `0`
- English and Spanish interface (`ES / EN` button; Spanish by default)

## Install

Download `noto.exe` from the latest release and run it. There is no installer.
The executable is not code-signed, so Windows SmartScreen may warn you the first time.

## Where your data lives

| What | Where |
|---|---|
| Notes (`.md`, one folder per group) | `Documents\Notas`, or the folder set in `NOTAS_DIR` |
| Preferences | `%APPDATA%\Noto\ajustes.txt` |

## Build from source

Requires Rust 1.95 or later.

```sh
cargo build --release
```

The executable is written to `target/release/noto.exe`.

## License

[MIT](LICENSE)

## Credits

Built with [egui](https://github.com/emilk/egui). The [Outfit](assets/fonts/OFL.txt) typeface is
distributed under the SIL Open Font License.
