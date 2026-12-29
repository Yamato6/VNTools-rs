//! `vntools-gui`: a window to browse the data of visual novels, whatever
//! their engine, see their files, and extract and repack them.
//!
//! A game's folder or a pack can be given as an argument.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod app;
mod browse;
mod dialog;
mod job;
mod list;
mod operations;
mod player;
mod preview;
mod settings;
mod texts;
mod theme;
mod worker;

#[cfg(test)]
mod tour;

use std::process::ExitCode;

use eframe::egui;

/// The icon of the window. Windows shows it small, where only the seal can
/// be told.
const ICON: &[u8] = if cfg!(windows) {
    include_bytes!("../assets/vntools-seal.png")
} else {
    include_bytes!("../assets/vntools-256.png")
};

fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(ICON).expect("the icon in the program is a PNG")
}

fn main() -> ExitCode {
    let mut args = std::env::args_os();
    let program = args.next();
    let first = args.next();
    if first.as_deref() == Some(job::AS_COMMAND.as_ref()) {
        vntools_cli::progress::turn_on();
        return vntools_cli::run(program.into_iter().chain(args));
    }
    let path = first.map(Into::into);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VNTools")
            .with_icon(icon())
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([900.0, 520.0]),
        ..Default::default()
    };
    let window = eframe::run_native(
        "VNTools",
        options,
        Box::new(|creation| {
            Ok(Box::new(app::App::new(
                &creation.egui_ctx,
                settings::Settings::load(),
                path,
            )))
        }),
    );
    match window {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_can_be_read() {
        let icon = super::icon();
        assert_eq!(icon.width, icon.height);
        assert_eq!(icon.rgba.len() as u32, icon.width * icon.height * 4);
    }
}
