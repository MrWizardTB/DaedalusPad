//! Pad's menus and the shortcuts they bind: one table drives both.

use daedalus_core::text_ops::FindAction;
use daedalus_core::{Command, EditorAction};
use daedalus_ui::actions::MenuEntry;
use egui::{Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Debug, PartialEq)]
pub enum PadCmd {
    /// Handled by the shared editor state.
    Core(Command),
    New,
    Open,
    OpenRecent(std::path::PathBuf),
    SaveAs,
    Reload,
    CloseOthers,
    ToggleMinimap,
    ToggleWhitespace,
    Zoom(i32),
    ZoomReset,
    Exit,
    About,
    CheckUpdates,
    ToggleAutoUpdate,
}

pub enum Item {
    Cmd(String, PadCmd, Option<KeyboardShortcut>),
    Sep,
    Sub(&'static str, Vec<Item>),
    /// File › Recent, filled in when drawn.
    Recent,
}

const CTRL: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;

fn ks(m: Modifiers, k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(m, k))
}

fn cmd(label: &str, c: PadCmd, k: Option<KeyboardShortcut>) -> Item {
    Item::Cmd(label.to_owned(), c, k)
}

fn core(label: &str, c: Command, k: Option<KeyboardShortcut>) -> Item {
    cmd(label, PadCmd::Core(c), k)
}

fn from_shared(entries: Vec<MenuEntry>) -> Vec<Item> {
    entries
        .into_iter()
        .map(|e| match e {
            MenuEntry::Action(a) => core(a.label, a.command, a.shortcut),
            MenuEntry::Separator => Item::Sep,
            MenuEntry::Submenu(l, v) => Item::Sub(l, from_shared(v)),
        })
        .collect()
}

pub fn menus() -> Vec<(&'static str, Vec<Item>)> {
    let shift_ctrl = Modifiers {
        shift: true,
        ..CTRL
    };
    vec![
        (
            "File",
            vec![
                cmd("New", PadCmd::New, ks(CTRL, Key::N)),
                cmd("Open…", PadCmd::Open, ks(CTRL, Key::O)),
                Item::Recent,
                Item::Sep,
                core("Save", Command::Save, ks(CTRL, Key::S)),
                cmd("Save As…", PadCmd::SaveAs, ks(shift_ctrl, Key::S)),
                core(
                    "Save All",
                    Command::SaveAll,
                    ks(
                        Modifiers {
                            alt: true,
                            ..shift_ctrl
                        },
                        Key::S,
                    ),
                ),
                cmd("Reload from Disk", PadCmd::Reload, None),
                Item::Sep,
                core("Close", Command::CloseActiveTab, ks(CTRL, Key::W)),
                cmd("Close Others", PadCmd::CloseOthers, None),
                Item::Sep,
                cmd("Exit", PadCmd::Exit, ks(CTRL, Key::Q)),
            ],
        ),
        (
            "Edit",
            vec![
                core("Undo", Command::Edit(EditorAction::Undo), ks(CTRL, Key::Z)),
                core(
                    "Redo",
                    Command::Edit(EditorAction::Redo),
                    ks(shift_ctrl, Key::Z),
                ),
                Item::Sep,
                core("Cut", Command::Cut, None),
                core("Copy", Command::Copy, None),
                core("Paste", Command::PasteFromClipboard, None),
                core(
                    "Select All",
                    Command::Edit(EditorAction::SelectAll),
                    ks(CTRL, Key::A),
                ),
                Item::Sep,
                core(
                    "Toggle Line Comment",
                    Command::Edit(EditorAction::ToggleLineComment),
                    ks(CTRL, Key::Slash),
                ),
                core(
                    "Toggle Block Comment",
                    Command::Edit(EditorAction::ToggleBlockComment),
                    None,
                ),
                Item::Sub(
                    "Line Operations",
                    from_shared(daedalus_ui::actions::line_ops()),
                ),
            ],
        ),
        (
            "Search",
            vec![
                core(
                    "Find…",
                    Command::Find(FindAction::Open { replace: false }),
                    ks(CTRL, Key::F),
                ),
                core(
                    "Replace…",
                    Command::Find(FindAction::Open { replace: true }),
                    ks(CTRL, Key::H),
                ),
                core(
                    "Find Next",
                    Command::Find(FindAction::Next),
                    ks(Modifiers::NONE, Key::F3),
                ),
                core(
                    "Find Previous",
                    Command::Find(FindAction::Prev),
                    ks(SHIFT, Key::F3),
                ),
                Item::Sep,
                core(
                    "Go to Line…",
                    Command::Find(FindAction::GoToLine),
                    ks(CTRL, Key::G),
                ),
            ],
        ),
        (
            "View",
            vec![
                cmd("Zoom In", PadCmd::Zoom(1), ks(CTRL, Key::Equals)),
                cmd("Zoom Out", PadCmd::Zoom(-1), ks(CTRL, Key::Minus)),
                cmd("Reset Zoom", PadCmd::ZoomReset, ks(CTRL, Key::Num0)),
                Item::Sep,
                cmd("Document Map", PadCmd::ToggleMinimap, None),
                cmd("Show Whitespace", PadCmd::ToggleWhitespace, None),
                Item::Sep,
                core("Next Tab", Command::NextTab, ks(CTRL, Key::Tab)),
                core("Previous Tab", Command::PrevTab, ks(shift_ctrl, Key::Tab)),
            ],
        ),
        (
            "Help",
            vec![
                cmd("Check for Updates…", PadCmd::CheckUpdates, None),
                cmd(
                    "Check for Updates at Startup (On/Off)",
                    PadCmd::ToggleAutoUpdate,
                    None,
                ),
                Item::Sep,
                cmd("About Daedalus Pad", PadCmd::About, None),
            ],
        ),
    ]
}

/// Every bound shortcut, most modifiers first (so Ctrl+Shift+S is tried
/// before Ctrl+S consumes it).
pub fn keymap() -> Vec<(KeyboardShortcut, PadCmd)> {
    fn walk(items: Vec<Item>, out: &mut Vec<(KeyboardShortcut, PadCmd)>) {
        for i in items {
            match i {
                Item::Cmd(_, c, Some(k)) => out.push((k, c)),
                Item::Sub(_, v) => walk(v, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (_, items) in menus() {
        walk(items, &mut out);
    }
    let weight = |m: Modifiers| u8::from(m.shift) + u8::from(m.alt) + u8::from(m.command || m.ctrl);
    out.sort_by_key(|(k, _)| std::cmp::Reverse(weight(k.modifiers)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_shortcut_is_bound_twice() {
        let keys = keymap();
        for (i, (a, ca)) in keys.iter().enumerate() {
            for (b, cb) in &keys[i + 1..] {
                assert!(a != b, "{a:?} bound to {ca:?} and {cb:?}");
            }
        }
        assert!(keys.iter().any(|(_, c)| *c == PadCmd::SaveAs));
        // Ctrl+Shift+S must be tried before Ctrl+S.
        let pos = |c: &PadCmd| keys.iter().position(|(_, x)| x == c).unwrap();
        assert!(pos(&PadCmd::SaveAs) < pos(&PadCmd::Core(Command::Save)));
    }
}
