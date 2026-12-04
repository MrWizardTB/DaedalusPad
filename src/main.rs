//! Daedalus Pad: a fast, light text editor on the Daedalus editor core.
//! `daedalus-pad [FILE…]` opens the files in tabs after the last session.

// Release builds on Windows: no console window behind the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod files;
mod menu;
mod session;

fn main() -> eframe::Result {
    let files: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Daedalus Pad")
            .with_app_id("dev.daedalus.Pad")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../DaedalusRust/packaging/icons/daedalus-256.png"
                ))
                .unwrap_or_default(),
            )
            .with_drag_and_drop(true)
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Daedalus Pad",
        options,
        Box::new(|cc| Ok(Box::new(app::PadApp::new(&cc.egui_ctx, files)))),
    )
}
