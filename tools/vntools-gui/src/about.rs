//! What the program is, its version, and where its pages are.

use eframe::egui::{self, RichText, Sense, Ui, vec2};

use crate::dialog;
use crate::texts::Texts;
use crate::theme::{self, Look};

const WEBSITE: &str = "https://yamato6.github.io/VNRevival-web/vntools/";
const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
const AUTHOR: &str = env!("CARGO_PKG_AUTHORS");

/// Shows it over the window. Tells whether it goes on open.
pub fn show(ctx: &egui::Context, texts: &Texts) -> bool {
    let shown = theme::modal(ctx, "about", 600.0, |ui| contents(ui, texts));
    !shown.inner && !shown.should_close()
}

/// Tells whether it was closed.
fn contents(ui: &mut Ui, texts: &Texts) -> bool {
    ui.horizontal(|ui| {
        let (seal, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
        theme::seal(ui.painter(), seal, "蔵");
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new("VNTools").size(theme::TITLE_SIZE));
            let version = concat!("v", env!("CARGO_PKG_VERSION"));
            ui.label(RichText::new(version).color(theme::MUTED));
        });
    });
    ui.add_space(8.0);
    ui.label(texts.tagline);
    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    ui.painter()
        .hline(rule.x_range(), rule.center().y, (1.0, theme::border()));
    let grid = egui::Grid::new("about facts")
        .num_columns(2)
        .spacing([28.0, 8.0]);
    grid.show(ui, |ui| {
        let name = |ui: &mut Ui, name| ui.label(RichText::new(name).color(theme::MUTED));
        name(ui, texts.author);
        ui.label(AUTHOR);
        ui.end_row();
        name(ui, texts.license);
        let license = env!("CARGO_PKG_LICENSE");
        ui.label(format!("{license} · Copyright © 2026 {AUTHOR}"));
        ui.end_row();
        for (what, address) in [(texts.website, WEBSITE), (texts.source_code, SOURCE)] {
            name(ui, what);
            let short = address.trim_start_matches("https://").trim_end_matches('/');
            if ui.link(short).clicked() {
                dialog::open(address);
            }
            ui.end_row();
        }
    });
    ui.add_space(8.0);
    ui.label(RichText::new(texts.no_games).small().color(theme::MUTED));
    ui.add_space(8.0);
    let right = egui::Layout::right_to_left(egui::Align::Center);
    let row = vec2(ui.available_width(), 32.0);
    let row = ui.allocate_ui_with_layout(row, right, |ui| {
        theme::button(ui, texts.close, Look::Chosen, true).clicked()
    });
    row.inner
}
