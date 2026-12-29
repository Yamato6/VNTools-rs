//! The look of the window, the one of VNRevival's interface: dark ink
//! panels with a double rule like a seal's, cream text, and vermilion for
//! focus and values.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    Painter, Pos2, Rect, Response, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

/// Ink: the background, darker at the bottom.
pub const BACKDROP: Color32 = Color32::from_rgb(17, 19, 28);
pub const BACKDROP_TOP: Color32 = Color32::from_rgb(28, 31, 45);
pub const PANEL: Color32 = Color32::from_rgb(24, 27, 40);
/// Paper.
pub const TEXT: Color32 = Color32::from_rgb(243, 235, 221);
pub const MUTED: Color32 = Color32::from_rgb(167, 159, 148);
pub const DISABLED: Color32 = Color32::from_rgb(94, 90, 87);
/// Vermilion: focus and values.
pub const ACCENT: Color32 = Color32::from_rgb(232, 92, 66);
pub const ERROR: Color32 = Color32::from_rgb(255, 150, 130);

/// Rules and separators: paper, see-through.
pub fn border() -> Color32 {
    Color32::from_rgba_unmultiplied(243, 235, 221, 48)
}

/// An item at rest.
pub fn item() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 248, 235, 12)
}

/// An item with the focus.
pub fn hover() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 248, 235, 26)
}

/// A chosen tab or item: the seal's vermilion.
pub fn active() -> Color32 {
    Color32::from_rgba_unmultiplied(205, 64, 44, 225)
}

pub const TITLE_SIZE: f32 = 26.0;
pub const TEXT_SIZE: f32 = 15.0;
pub const SMALL_SIZE: f32 = 12.5;

const PANEL_RADIUS: u8 = 12;
const ITEM_RADIUS: u8 = 6;

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Where a Japanese font may be: beside the program, then the system's.
fn font_files() -> Vec<(PathBuf, u32)> {
    let mut folders = Vec::new();
    if let Ok(program) = std::env::current_exe()
        && let Some(folder) = program.parent()
    {
        folders.push(folder.join("fonts"));
        folders.push(folder.join("../Resources/fonts"));
        folders.push(folder.join("../share/vntools/fonts"));
    }
    if let Some(windows) = std::env::var_os("WINDIR") {
        folders.push(PathBuf::from(windows).join("Fonts"));
    }
    for folder in [
        "/System/Library/Fonts",
        "/Library/Fonts",
        "/usr/share/fonts/opentype/noto",
        "/usr/share/fonts/noto-cjk",
        "/usr/share/fonts/google-noto-cjk",
        "/usr/share/fonts/truetype/noto",
    ] {
        folders.push(PathBuf::from(folder));
    }
    let names = [
        "NotoSansJP-VF.ttf",
        "NotoSansJP-Regular.ttf",
        "NotoSansJP-Regular.otf",
        "NotoSansCJKjp-Regular.otf",
        "NotoSansCJK-Regular.ttc",
        "YuGothR.ttc",
        "meiryo.ttc",
        "msgothic.ttc",
        "ヒラギノ角ゴシック W3.ttc",
    ];
    let paths = names.iter().flat_map(|name| {
        let paths = folders.iter().map(|folder| (folder.join(name), 0));
        paths.collect::<Vec<_>>()
    });
    paths.collect()
}

/// Sets the fonts and the style of the toolkit's own widgets.
pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let file = (font_files().into_iter())
        .find_map(|(path, index)| Some((std::fs::read(path).ok()?, index)));
    if let Some((data, index)) = file {
        let mut data = FontData::from_owned(data);
        data.index = index;
        // Variable fonts are thin unless told otherwise.
        data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", 400.0)]);
        fonts
            .font_data
            .insert("japanese".to_owned(), Arc::new(data));
        let family = |fonts: &mut FontDefinitions, family, place| {
            let names = fonts.families.entry(family).or_default();
            let place = names.len().min(place);
            names.insert(place, "japanese".to_owned());
        };
        family(&mut fonts, FontFamily::Proportional, 0);
        // After the Latin one, for columns that line up.
        family(&mut fonts, FontFamily::Monospace, 1);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 6.0);
        for (kind, size) in [
            (egui::TextStyle::Body, TEXT_SIZE),
            (egui::TextStyle::Button, TEXT_SIZE),
            (egui::TextStyle::Small, SMALL_SIZE),
        ] {
            style.text_styles.insert(kind, font(size));
        }
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = PANEL;
        visuals.window_stroke = Stroke::new(1.0, border());
        visuals.extreme_bg_color = BACKDROP;
        visuals.selection.bg_fill = active();
        visuals.selection.stroke = Stroke::new(1.0, TEXT);
        visuals.hyperlink_color = ACCENT;
        visuals.error_fg_color = ERROR;
        let widgets = &mut visuals.widgets;
        for (widget, fill) in [
            (&mut widgets.noninteractive, PANEL),
            (&mut widgets.inactive, item()),
            (&mut widgets.hovered, hover()),
            (&mut widgets.active, active()),
            (&mut widgets.open, hover()),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.corner_radius = CornerRadius::same(ITEM_RADIUS);
            widget.bg_stroke = Stroke::NONE;
            widget.fg_stroke = Stroke::new(1.0, TEXT);
        }
        // Scroll bars take the colour of the text they stand for.
        style.spacing.scroll.foreground_color = true;
    });
}

/// The background of the window: ink, lighter at the top.
pub fn backdrop(painter: &Painter, rect: Rect) {
    let mut mesh = egui::Mesh::default();
    for (corner, color) in [
        (rect.left_top(), BACKDROP_TOP),
        (rect.right_top(), BACKDROP_TOP),
        (rect.right_bottom(), BACKDROP),
        (rect.left_bottom(), BACKDROP),
    ] {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// A panel over the whole of `ui`: ink with a double rule, over a shadow.
/// `contents` gets what is left inside.
pub fn panel<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let whole = ui.available_rect_before_wrap();
    let rect = whole.shrink(4.0);
    let painter = ui.painter();
    let shadow = Shadow {
        offset: [0, 4],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(PANEL_RADIUS)));
    let rule = |rect: Rect, radius: u8, color| {
        let stroke = Stroke::new(1.0, color);
        painter.rect(rect, radius, PANEL, stroke, StrokeKind::Inside);
    };
    rule(rect, PANEL_RADIUS, border());
    rule(
        rect.shrink(4.0),
        PANEL_RADIUS - 4,
        Color32::from_rgba_unmultiplied(243, 235, 221, 22),
    );
    let inside = egui::UiBuilder::new().max_rect(rect.shrink(14.0));
    let mut inner = ui.new_child(inside);
    inner.set_clip_rect(rect.intersect(ui.clip_rect()));
    let result = contents(&mut inner);
    // With its margin, or a panel that can be resized would shrink by it in
    // every frame.
    ui.allocate_rect(whole, Sense::hover());
    result
}

/// A window over the others, with the rest of them darker. It is as wide as
/// `width`, or as what the window leaves.
pub fn modal<R>(
    ctx: &egui::Context,
    name: &str,
    width: f32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    let frame = egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(PANEL_RADIUS)
        .inner_margin(Margin::same(18));
    let id = egui::Id::unique(name);
    let modal = egui::Modal::new(id)
        .area(egui::Modal::default_area(id).fade_in(false))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(150));
    modal.show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 120.0).min(width));
        contents(ui)
    })
}

/// The title of a panel, after a small seal, with a rule below.
pub fn heading(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let painter = ui.painter();
    let seal = Rect::from_center_size(rect.left_center() + vec2(5.0, -3.0), Vec2::splat(8.0));
    painter.rect_filled(seal, 2, ACCENT);
    let at = rect.left_center() + vec2(18.0, -3.0);
    let text = fit(painter, text, 17.0, rect.width() - 18.0);
    painter.text(at, Align2::LEFT_CENTER, text, font(17.0), TEXT);
    painter.hline(rect.x_range(), rect.bottom() - 2.0, (1.0, border()));
}

/// The program's seal: vermilion with a paper rule and a character.
pub fn seal(painter: &Painter, rect: Rect, text: &str) {
    let radius = (rect.width() / 8.0) as u8;
    painter.rect_filled(rect, radius, ACCENT);
    painter.rect_stroke(
        rect.shrink(rect.width() / 14.0),
        radius.saturating_sub(2),
        (1.0, TEXT),
        StrokeKind::Inside,
    );
    let size = rect.width() * 0.6;
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font(size), TEXT);
}

/// Text cut with `…` to fit `width`.
pub fn fit(painter: &Painter, text: &str, size: f32, width: f32) -> String {
    let measure = |text: String| {
        let galley = painter.layout_no_wrap(text, font(size), TEXT);
        galley.size().x
    };
    if measure(text.to_owned()) <= width {
        return text.to_owned();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    // The longest start that fits, by halves.
    let fits = ends.partition_point(|&end| measure(format!("{}…", &text[..end])) <= width);
    format!("{}…", &text[..ends[fits.saturating_sub(1)]])
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// Chosen, or the main action of a screen.
    Chosen,
}

/// The background of an item: with the focus, lighter and marked by a
/// vermilion bar at its left.
pub fn item_back(painter: &Painter, rect: Rect, look: Look, response: &Response) {
    let is_focused = response.hovered() || response.has_focus();
    let fill = match (look, is_focused) {
        (Look::Plain, false) => item(),
        (Look::Plain, true) => hover(),
        (Look::Chosen, false) => active(),
        (Look::Chosen, true) => ACCENT,
    };
    painter.rect_filled(rect, ITEM_RADIUS, fill);
    if look == Look::Plain && is_focused {
        let height = (rect.height() - 12.0).max(rect.height() / 2.0);
        let bar =
            Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, height));
        painter.rect_filled(bar, 1, ACCENT);
    }
}

/// A button as wide as the place it is in.
pub fn wide_button(ui: &mut Ui, text: &str, look: Look) -> Response {
    sized_button(ui, text, look, true, ui.available_width())
}

/// A button as wide as its text.
pub fn button(ui: &mut Ui, text: &str, look: Look, enabled: bool) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(TEXT_SIZE), TEXT);
    let width = galley.size().x + 28.0;
    sized_button(ui, text, look, enabled, width)
}

fn sized_button(ui: &mut Ui, text: &str, look: Look, enabled: bool, width: f32) -> Response {
    let size = vec2(width, 32.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if enabled {
        item_back(ui.painter(), rect, look, &response);
    } else {
        ui.painter().rect_filled(rect, ITEM_RADIUS, item());
    }
    let color = if enabled { TEXT } else { DISABLED };
    let at = rect.center();
    ui.painter()
        .text(at, Align2::CENTER_CENTER, text, font(TEXT_SIZE), color);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text.to_owned()));
    response
}

/// A box to choose something, over an item that `response` is of.
pub fn check_box(painter: &Painter, center: Pos2, is_on: bool, response: &Response) {
    let rect = Rect::from_center_size(center, Vec2::splat(15.0));
    let (fill, line) = match (is_on, response.hovered()) {
        (true, _) => (ACCENT, TEXT),
        (false, true) => (BACKDROP, TEXT),
        (false, false) => (BACKDROP, MUTED),
    };
    painter.rect(rect, 3, fill, (1.0, line), StrokeKind::Inside);
    if is_on {
        let mark = [vec2(-4.0, 0.0), vec2(-1.0, 3.5), vec2(4.0, -3.5)];
        let mark = mark.map(|to| center + to).to_vec();
        painter.line(mark, Stroke::new(2.0, TEXT));
    }
}

/// The squares under what can be seen through.
pub fn checkers(painter: &Painter, rect: Rect) {
    const SIDE: f32 = 12.0;
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    painter.rect_filled(rect, 0, Color32::from_gray(58));
    let visible = rect.intersect(painter.clip_rect());
    let count = |length: f32| (length / SIDE).ceil() as i32;
    let start = |from: f32, seen: f32| ((seen - from) / SIDE).floor() as i32;
    let (x0, y0) = (
        start(rect.left(), visible.left()),
        start(rect.top(), visible.top()),
    );
    for y in y0..=y0 + count(visible.height()) {
        for x in x0..=x0 + count(visible.width()) {
            if (x + y) % 2 == 0 {
                let at: Pos2 = rect.min + vec2(x as f32 * SIDE, y as f32 * SIDE);
                let square = Rect::from_min_size(at, Vec2::splat(SIDE));
                painter.rect_filled(square, 0, Color32::from_gray(76));
            }
        }
    }
}

pub fn margin(x: i8, y: i8) -> egui::Frame {
    egui::Frame::NONE.inner_margin(Margin::symmetric(x, y))
}
