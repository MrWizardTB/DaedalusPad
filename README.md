<p align="center"><img src="brand/banner.svg" alt="Daedalus Pad" width="100%"></p>

<p align="center">
  <img src="brand/icon-64.png" alt="" width="40" align="middle">&nbsp;
  <b>Daedalus Pad</b>: a fast, light text editor.
</p>

Daedalus Pad is the small editor of the Daedalus family, for the moments an IDE is too much: open a
file, change it, close it. It is built on the same editor core as the Daedalus IDEs (text buffer,
syntax colouring, find and replace, line operations, theme), with its own small shell: no projects,
no language servers, no indexing. Native (Rust + egui), offline, AI-free.

Not to be confused with **Daedalus Lite**, which is the full IDE built with every language.

## What it does

- Tabs; open files from the command line (`daedalus-pad a.txt b.rs`), the Open dialog, Open Recent,
  or by dropping them on the window.
- Syntax colours for every language the IDEs know (tree-sitter grammars plus simple colouring for the rest).
- Find and Replace (Ctrl+F, Ctrl+H; F3 / Shift+F3; match case, whole words), Go to Line (Ctrl+G, `line:column`).
- Line operations: duplicate (Ctrl+Shift+D), delete (Ctrl+Y), move up/down (Alt+Shift+↑/↓), sort,
  remove duplicates, trim trailing spaces, upper/lower case, convert line endings (LF / CRLF).
- Session: open files, the active tab and the text of untitled tabs come back on the next start,
  like Notepad++. The session is saved every few seconds and on exit.
- Status bar: lines and characters, line and column, selection size, line ending, encoding, language, zoom.
- Document map (View › Document Map), show whitespace, zoom (Ctrl+= / Ctrl+- / Ctrl+0).

Files are read and written as UTF-8; a file in another encoding is refused rather than damaged.
Pad saves exactly what you typed (no trimming, no added final newline).

## Build

```sh
../../IDEs/DaedalusRust/scripts/cargo-safe build --release --offline   # ./target/release/daedalus-pad
../../IDEs/DaedalusRust/scripts/cargo-safe test --offline
```

Pad uses `../../IDEs/DaedalusRust/crates/daedalus-{core,ui}` by path, like Daedalus HUB and Learn.

## License

MIT or Apache-2.0, at your option.
