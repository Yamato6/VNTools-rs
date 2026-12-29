//! `vntools-gui`: a window to browse the data of visual novels, whatever
//! their engine, and see their files before extracting them.
//!
//! A game's folder or a pack can be given as an argument.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod browse;
mod list;
mod preview;
mod settings;
mod texts;
mod theme;
mod worker;

#[cfg(test)]
mod tour;

use eframe::egui;

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(Into::into);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VNTools")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([900.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "VNTools",
        options,
        Box::new(|creation| {
            Ok(Box::new(app::App::new(
                &creation.egui_ctx,
                settings::Settings::load(),
                path,
            )))
        }),
    )
}
