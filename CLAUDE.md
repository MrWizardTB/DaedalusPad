# Daedalus Pad

Fast, light text editor of the Daedalus family (a Notepad++ alternative). A separate app
like Daedalus HUB and Learn: it depends on `../../IDEs/DaedalusRust/crates/daedalus-{core,ui}` by
path and drives the IDE's `AppState` + `editor_view` directly, with its own shell.
- No project, no language servers, no indexing, no terminals: open files and edit.
- Zero AI, offline. Never runs code from opened files.
- Plan + ask before multi-file or large edits; ask before adding a dependency.
- Build only via `../../IDEs/DaedalusRust/scripts/cargo-safe ... --offline`, never two builds at once.
- Clippy `-D warnings` clean; `unsafe_code = "forbid"`.
- Commit identity `daedalus <daedalus@localhost>`.

Layout: `main.rs` (window, file args), `app.rs` (state, effects, keys, session),
`menu.rs` (menu bar + shortcuts), `files.rs` (Open / Save As dialog), `session.rs`
(open files and unsaved untitled text, restored on start).

Not the same as Daedalus Lite: Lite is the full IDE built as the all-languages edition;
Pad is a separate, much smaller editor.
