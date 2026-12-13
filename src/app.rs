//! Pad's shell around the shared editor: menus, keys, file dialogs, the
//! status bar, background file loading and the session.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use daedalus_core::edition::Dirs;
use daedalus_core::state::EditorTab;
use daedalus_core::updates::AutoUpdate;
use daedalus_core::{AppState, Command, CommandBus, TextBuffer};
use daedalus_ui::theme;
use daedalus_ui::widgets::{self, UpdateAction};
use egui::{Frame, Margin, Panel, RichText, ViewportCommand};

use crate::files::{FileDialog, Mode, Outcome};
use crate::menu::{self, Item, PadCmd};
use crate::session::{SavedTab, Session};

const DIR_NAME: &str = "daedalus-pad";
const DEFAULT_FONT: u32 = 14;
type Loaded = (PathBuf, Option<usize>, std::io::Result<EditorTab>);

/// The exit prompt: files with unsaved edits.
struct QuitPrompt {
    dirty: Vec<String>,
}

pub struct PadApp {
    state: AppState,
    bus: CommandBus,
    keymap: Vec<(egui::KeyboardShortcut, PadCmd)>,
    pad_cmds: Vec<PadCmd>,
    session: Session,
    session_path: Option<PathBuf>,
    session_saved: Option<Session>,
    session_check: Instant,
    session_tabs: usize,
    dialog: Option<FileDialog>,
    /// Close this tab once Save As finishes (Close › Save on an untitled tab).
    close_after_save: Option<usize>,
    quit: Option<QuitPrompt>,
    allow_close: bool,
    about: bool,
    loaded_tx: Sender<Loaded>,
    loaded_rx: Receiver<Loaded>,
    started: Instant,
    first_frame_ms: Option<u128>,
    /// Automatic updates (daily check at startup, install on click).
    updates: Option<AutoUpdate>,
}

impl PadApp {
    pub fn new(ctx: &egui::Context, files: Vec<PathBuf>) -> Self {
        theme::install(ctx);
        let dirs = Dirs::resolve(DIR_NAME, &|k| std::env::var_os(k));
        let session_path = dirs.as_ref().map(|d| d.config.join("session.json"));
        let session = session_path
            .as_deref()
            .map(Session::load)
            .unwrap_or_default();
        let mut state = AppState::default();
        state.config.editor.font_size = session.font_size.unwrap_or(DEFAULT_FONT);
        state.config.editor.show_minimap = session.minimap;
        state.config.editor.show_whitespace = session.whitespace;
        // Pad edits files as they are: no save-time cleanup.
        state.config.editor.trim_trailing_whitespace = false;
        state.config.editor.ensure_final_newline = false;
        let (loaded_tx, loaded_rx) = channel();
        let mut app = PadApp {
            state,
            bus: CommandBus::default(),
            keymap: menu::keymap(),
            pad_cmds: Vec::new(),
            session,
            session_path,
            session_saved: None,
            session_check: Instant::now(),
            session_tabs: 0,
            dialog: None,
            close_after_save: None,
            quit: None,
            allow_close: false,
            about: false,
            loaded_tx,
            loaded_rx,
            started: Instant::now(),
            first_frame_ms: None,
            updates: dirs.as_ref().map(|d| {
                let repaint = ctx.clone();
                AutoUpdate::for_app("pad", env!("CARGO_PKG_VERSION"), d, move || {
                    repaint.request_repaint()
                })
            }),
        };
        app.restore(files);
        app
    }

    /// Reopen the last session, then the files given on the command line.
    fn restore(&mut self, files: Vec<PathBuf>) {
        let tabs = std::mem::take(&mut self.session.tabs);
        for t in tabs {
            match t {
                SavedTab::Untitled { title, text } => {
                    let mut tab = EditorTab::new(title, None, TextBuffer::from_text(""));
                    // Typed into a fresh buffer, so it counts as unsaved.
                    tab.buffer.insert(0, &text);
                    tab.buffer.set_cursor(0, false);
                    tab.sync_syntax();
                    self.state.editors.push(tab);
                }
                SavedTab::File { path, line } if path.is_file() => {
                    self.bus.push(Command::OpenFileAt { path, line });
                }
                SavedTab::File { .. } => {}
            }
        }
        if !self.state.editors.is_empty() {
            self.state.active_editor = Some(0);
        }
        let active = self.session.active;
        for f in files {
            let f = std::path::absolute(&f).unwrap_or(f);
            self.bus.push(Command::OpenFile(f));
        }
        if let Some(a) = active {
            self.pad_cmds.push(PadCmd::Core(Command::ActivateTab(a)));
        }
    }

    fn snapshot(&self) -> Session {
        let mut s = self.session.clone();
        s.tabs = self
            .state
            .editors
            .iter()
            .map(|t| match &t.path {
                Some(p) => SavedTab::File {
                    path: p.clone(),
                    line: t.buffer.cursor_line_col().line,
                },
                None => SavedTab::Untitled {
                    title: t.title.clone(),
                    text: t.buffer.rope().to_string(),
                },
            })
            .collect();
        s.active = self.state.active_editor;
        s.font_size = Some(self.state.config.editor.font_size);
        s.minimap = self.state.config.editor.show_minimap;
        s.whitespace = self.state.config.editor.show_whitespace;
        s
    }

    fn save_session(&mut self) {
        let snap = self.snapshot();
        if self.session_saved.as_ref() == Some(&snap) {
            return;
        }
        if let Some(p) = &self.session_path {
            if let Err(e) = snap.save(p) {
                self.state
                    .report(format!("Cannot save the session: {e}"), true);
            }
            self.session_saved = Some(snap);
        }
    }

    fn untitled_name(&self) -> String {
        let n = (1..)
            .find(|n| {
                !self
                    .state
                    .editors
                    .iter()
                    .any(|t| t.path.is_none() && t.title == format!("new {n}"))
            })
            .unwrap_or(1);
        format!("new {n}")
    }

    fn start_dir(&self) -> PathBuf {
        let from_tab = self
            .state
            .active_editor
            .and_then(|i| self.state.editors.get(i))
            .and_then(|t| t.path.as_deref())
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        from_tab
            .or_else(|| self.session.last_dir.clone().filter(|d| d.is_dir()))
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn pad(&mut self, ctx: &egui::Context, c: PadCmd) {
        match c {
            PadCmd::Core(c) => self.bus.push(c),
            PadCmd::New => {
                let tab = EditorTab::new(self.untitled_name(), None, TextBuffer::default());
                self.state.editors.push(tab);
                self.state.active_editor = Some(self.state.editors.len() - 1);
            }
            PadCmd::Open => {
                self.dialog = Some(FileDialog::new(Mode::Open, self.start_dir(), String::new()))
            }
            PadCmd::OpenRecent(p) => self.bus.push(Command::OpenFile(p)),
            PadCmd::SaveAs => {
                if let Some(i) = self.state.active_editor {
                    self.save_as_dialog(i);
                }
            }
            PadCmd::Reload => {
                let Some(i) = self.state.active_editor else {
                    return;
                };
                let Some(path) = self.state.editors[i].path.clone() else {
                    return;
                };
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        let t = &mut self.state.editors[i];
                        t.buffer.replace_all(&text);
                        t.buffer.mark_saved();
                        t.sync_syntax();
                        let msg = format!("Reloaded {}", t.title);
                        self.state.report(msg, false);
                    }
                    Err(e) => self.state.report(format!("Cannot reload: {e}"), true),
                }
            }
            PadCmd::CloseOthers => {
                let Some(keep) = self.state.active_editor else {
                    return;
                };
                // Close clean tabs only; the ones with edits stay open.
                let mut i = self.state.editors.len();
                while i > 0 {
                    i -= 1;
                    if i != keep && !self.state.editors[i].buffer.is_dirty() {
                        self.state.apply(Command::CloseTab(i));
                    }
                }
            }
            PadCmd::ToggleMinimap => {
                let e = &mut self.state.config.editor;
                e.show_minimap = !e.show_minimap;
            }
            PadCmd::ToggleWhitespace => {
                let e = &mut self.state.config.editor;
                e.show_whitespace = !e.show_whitespace;
            }
            PadCmd::Zoom(d) => {
                let e = &mut self.state.config.editor;
                e.font_size = e.font_size.saturating_add_signed(d).clamp(8, 40);
            }
            PadCmd::ZoomReset => self.state.config.editor.font_size = DEFAULT_FONT,
            PadCmd::Exit => self.request_quit(ctx),
            PadCmd::About => self.about = true,
            PadCmd::CheckUpdates => match &mut self.updates {
                Some(up) => up.check_now(),
                None => self
                    .state
                    .report("No settings folder: updates are off", true),
            },
            PadCmd::ToggleAutoUpdate => {
                if let Some(up) = &mut self.updates {
                    let on = !up.auto();
                    up.set_auto(on);
                    let msg = if on { "on" } else { "off" };
                    self.state
                        .report(format!("Check for updates at startup: {msg}"), false);
                }
            }
        }
    }

    fn save_as_dialog(&mut self, i: usize) {
        let name = self.state.editors.get(i).map(|t| match &t.path {
            Some(p) => p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            None => format!("{}.txt", t.title),
        });
        self.dialog = Some(FileDialog::new(
            Mode::SaveAs(i),
            self.start_dir(),
            name.unwrap_or_default(),
        ));
    }

    /// Write tab `i` to `path` and reopen it from there (new name, new
    /// language).
    fn save_as(&mut self, i: usize, path: PathBuf) {
        let Some(tab) = self.state.editors.get(i) else {
            return;
        };
        let text = tab.buffer.rope().to_string();
        let line = tab.buffer.cursor_line_col().line;
        if let Err(e) = std::fs::write(&path, text) {
            self.state
                .report(format!("Cannot save {}: {e}", path.display()), true);
            return;
        }
        match EditorTab::open(&path) {
            Ok(mut t) => {
                let at = t.buffer.char_idx(daedalus_core::LineCol { line, col: 0 });
                t.buffer.set_cursor(at, false);
                self.state.editors[i] = t;
                self.state.active_editor = Some(i);
                self.session.remember(&path);
                self.state
                    .report(format!("Saved {}", path.display()), false);
            }
            Err(e) => self
                .state
                .report(format!("Saved, but cannot reopen: {e}"), true),
        }
    }

    fn request_quit(&mut self, ctx: &egui::Context) {
        let dirty: Vec<String> = self
            .state
            .editors
            .iter()
            .filter(|t| t.path.is_some() && t.buffer.is_dirty())
            .map(|t| t.title.clone())
            .collect();
        if dirty.is_empty() {
            self.close_now(ctx);
        } else {
            self.quit = Some(QuitPrompt { dirty });
        }
    }

    fn close_now(&mut self, ctx: &egui::Context) {
        self.save_session();
        self.allow_close = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || self.quit.is_some() || self.state.pending_close.is_some() {
            return;
        }
        let keymap = &self.keymap;
        let mut hit = Vec::new();
        ctx.input_mut(|i| {
            for (k, c) in keymap {
                if i.consume_shortcut(k) {
                    hit.push(c.clone());
                }
            }
        });
        self.pad_cmds.extend(hit);
        // Files dropped on the window open in tabs.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        for p in dropped {
            if p.is_file() {
                self.bus.push(Command::OpenFile(p));
            }
        }
    }

    fn process(&mut self, ctx: &egui::Context) {
        for c in std::mem::take(&mut self.pad_cmds) {
            self.pad(ctx, c);
        }
        for _ in 0..8 {
            if self.bus.is_empty() {
                break;
            }
            let cmds: Vec<Command> = self.bus.drain().collect();
            for c in cmds {
                // Remember what gets opened.
                if let Command::OpenFile(p) | Command::OpenFileAt { path: p, .. } = &c {
                    self.session.remember(p);
                }
                // Saving an untitled tab means choosing a name.
                if c == Command::Save
                    && let Some(i) = self.state.active_editor
                    && self.state.editors.get(i).is_some_and(|t| t.path.is_none())
                {
                    self.save_as_dialog(i);
                    continue;
                }
                for fx in self.state.apply(c) {
                    self.effect(ctx, fx);
                }
            }
        }
        if let Some(text) = self.state.clipboard_out.take() {
            ctx.copy_text(text);
        }
        while let Ok((path, line, tab)) = self.loaded_rx.try_recv() {
            for fx in self.state.file_loaded(&path, line, tab) {
                self.effect(ctx, fx);
            }
            ctx.request_repaint();
        }
    }

    /// Effects Pad acts on. The rest (language servers, indexing, version
    /// control, runs) belong to the IDE and are dropped on purpose.
    fn effect(&mut self, ctx: &egui::Context, c: Command) {
        match c {
            Command::PasteFromClipboard => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Command::ForceQuit => self.close_now(ctx),
            Command::LoadFile { path, line } => {
                let tx = self.loaded_tx.clone();
                let repaint = ctx.clone();
                let spawned =
                    std::thread::Builder::new()
                        .name("pad-open".into())
                        .spawn(move || {
                            let tab = EditorTab::open(&path);
                            let _ = tx.send((path, line, tab));
                            repaint.request_repaint();
                        });
                if let Err(e) = spawned {
                    self.state
                        .report(format!("Cannot open the file: {e}"), true);
                }
            }
            _ => {}
        }
    }

    fn intercept_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.request_quit(ctx);
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        fn items(ui: &mut egui::Ui, list: &[Item], recent: &[PathBuf], out: &mut Vec<PadCmd>) {
            for item in list {
                match item {
                    Item::Cmd(label, c, k) => {
                        let mut b = egui::Button::new(label.as_str());
                        if let Some(k) = k {
                            b = b.shortcut_text(ui.ctx().format_shortcut(k));
                        }
                        if ui.add(b).clicked() {
                            out.push(c.clone());
                            ui.close();
                        }
                    }
                    Item::Sep => {
                        ui.separator();
                    }
                    Item::Sub(label, v) => {
                        ui.menu_button(*label, |ui| items(ui, v, recent, out));
                    }
                    Item::Recent => {
                        ui.add_enabled_ui(!recent.is_empty(), |ui| {
                            ui.menu_button("Open Recent", |ui| {
                                for p in recent {
                                    if ui.button(p.display().to_string()).clicked() {
                                        out.push(PadCmd::OpenRecent(p.clone()));
                                        ui.close();
                                    }
                                }
                            });
                        });
                    }
                }
            }
        }
        let recent: Vec<PathBuf> = self
            .session
            .recent
            .iter()
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        let mut out = Vec::new();
        Panel::top("pad_menu")
            .frame(
                Frame::new()
                    .fill(theme::bg_bar())
                    .inner_margin(Margin::symmetric(6, 2)),
            )
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    for (title, list) in menu::menus() {
                        ui.menu_button(title, |ui| {
                            ui.set_min_width(240.0);
                            items(ui, &list, &recent, &mut out);
                        });
                    }
                });
            });
        self.pad_cmds.extend(out);
    }

    fn update_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(up) = &mut self.updates else {
            return;
        };
        up.poll();
        if !up.should_show() {
            return;
        }
        let mut action = None;
        Panel::top("pad_update").show(ui, |ui| action = widgets::update_bar(ui, up.state()));
        match action {
            Some(UpdateAction::Install) => up.install(),
            Some(UpdateAction::Dismiss) => up.dismiss(),
            Some(UpdateAction::Restart) => match up.restart() {
                Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Err(e) => self.state.report(e, true),
            },
            None => {}
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let tab = self
            .state
            .active_editor
            .and_then(|i| self.state.editors.get(i));
        Panel::bottom("pad_status")
            .exact_size(24.0)
            .frame(
                Frame::new()
                    .fill(theme::bg_bar())
                    .inner_margin(Margin::symmetric(10, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let st = &self.state.status;
                    let c = if st.error {
                        theme::error()
                    } else {
                        theme::text_secondary()
                    };
                    ui.label(RichText::new(&st.activity).size(12.0).color(c));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dim =
                            |s: String| RichText::new(s).size(12.0).color(theme::text_secondary());
                        let pct = self.state.config.editor.font_size * 100 / DEFAULT_FONT;
                        ui.label(dim(format!("{pct}%")));
                        if let Some(t) = tab {
                            let b = &t.buffer;
                            ui.label(dim(t.language.display_name().to_owned()));
                            ui.label(dim("UTF-8".into()));
                            ui.label(dim(b.line_ending().label().into()));
                            let lc = b.cursor_line_col();
                            let sel = b.selection().map_or(0, |r| r.len());
                            let pos = if sel > 0 {
                                format!("Ln {}, Col {}  ({sel} selected)", lc.line + 1, lc.col + 1)
                            } else {
                                format!("Ln {}, Col {}", lc.line + 1, lc.col + 1)
                            };
                            ui.label(dim(pos));
                            ui.label(dim(format!(
                                "{} lines, {} chars",
                                b.len_lines(),
                                b.len_chars()
                            )));
                        }
                    });
                });
            });
    }

    fn prompts(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.dialog {
            match d.show(ctx) {
                Outcome::None => {}
                Outcome::Cancel => {
                    self.dialog = None;
                    self.close_after_save = None;
                }
                Outcome::Open(p) => {
                    self.dialog = None;
                    self.bus.push(Command::OpenFile(p));
                }
                Outcome::SaveAs(i, p) => {
                    self.dialog = None;
                    self.save_as(i, p);
                    if self.close_after_save.take() == Some(i) {
                        self.state.editors[i].buffer.mark_saved();
                        self.bus.push(Command::CloseTab(i));
                    }
                }
            }
        }
        if let Some(i) = self.state.pending_close {
            let title = self
                .state
                .editors
                .get(i)
                .map(|t| t.title.clone())
                .unwrap_or_default();
            modal(
                ctx,
                "Unsaved changes",
                &format!("Save the changes to {title}?"),
                |ui| {
                    if ui.button("Save").clicked() {
                        if self.state.editors.get(i).is_some_and(|t| t.path.is_none()) {
                            self.bus.push(Command::CancelPendingClose);
                            self.close_after_save = Some(i);
                            self.save_as_dialog(i);
                        } else {
                            self.bus.push(Command::ConfirmCloseTab { save: true });
                        }
                    }
                    if ui.button("Don't Save").clicked() {
                        self.bus.push(Command::ConfirmCloseTab { save: false });
                    }
                    if ui.button("Cancel").clicked() {
                        self.bus.push(Command::CancelPendingClose);
                    }
                },
            );
        }
        if let Some(q) = &self.quit {
            let msg = format!(
                "Save the changes to {}?\nUntitled tabs are kept for next time either way.",
                q.dirty.join(", ")
            );
            let mut choice = None;
            modal(ctx, "Exit Daedalus Pad", &msg, |ui| {
                if ui.button("Save All").clicked() {
                    choice = Some(1);
                }
                if ui.button("Don't Save").clicked() {
                    choice = Some(2);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(0);
                }
            });
            match choice {
                Some(1) => {
                    self.quit = None;
                    for fx in self.state.apply(Command::SaveAll) {
                        self.effect(ctx, fx);
                    }
                    self.request_quit(ctx);
                }
                Some(2) => {
                    self.quit = None;
                    self.close_now(ctx);
                }
                Some(_) => self.quit = None,
                None => {}
            }
        }
        if self.about {
            let startup = self
                .first_frame_ms
                .map(|ms| format!("\nThis start: first frame in {ms} ms."))
                .unwrap_or_default();
            let msg = format!(
                "Daedalus Pad {}\nA fast text editor on the Daedalus editor core: syntax colours for {} languages, \
                 find and replace, line operations, session restore.\nOffline, no AI. MIT or Apache-2.0.{startup}",
                env!("CARGO_PKG_VERSION"),
                daedalus_core::Language::ALL.len(),
            );
            modal(ctx, "About", &msg, |ui| {
                if ui.button("Close").clicked() {
                    self.about = false;
                }
            });
        }
    }
}

fn modal(ctx: &egui::Context, title: &str, text: &str, buttons: impl FnOnce(&mut egui::Ui)) {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(text);
            ui.add_space(8.0);
            ui.horizontal(buttons);
        });
}

impl eframe::App for PadApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.intercept_close(&ctx);
        self.handle_keys(&ctx);
        self.menu_bar(ui);
        self.update_bar(ui, &ctx);
        self.status_bar(ui);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::bg_editor()))
            .show(ui, |ui| {
                if self.state.editors.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Ctrl+N new file  ·  Ctrl+O open  ·  or drop files here")
                                .color(theme::text_dim()),
                        );
                    });
                } else {
                    daedalus_ui::editor_view::show(ui, &self.state, &mut self.bus);
                }
            });
        self.prompts(&ctx);
        self.process(&ctx);
        if self.first_frame_ms.is_none() {
            self.first_frame_ms = Some(self.started.elapsed().as_millis());
        }
        // Keep untitled text safe against crashes: save the session when it
        // changed, at most every few seconds.
        // Opening or closing a tab saves at once.
        let tabs = self.state.editors.len();
        if self.session_check.elapsed() > Duration::from_secs(3) || tabs != self.session_tabs {
            self.session_check = Instant::now();
            self.session_tabs = tabs;
            self.save_session();
        }
        ctx.request_repaint_after(Duration::from_secs(3));
    }

    fn on_exit(&mut self) {
        self.save_session();
    }
}
