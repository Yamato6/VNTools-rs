//! The preview of a member: its pictures, with the opacity seen over
//! squares, or its text.

use eframe::egui::{
    self, Color32, ColorImage, Rect, RichText, Sense, TextureHandle, TextureOptions, Ui, Vec2, vec2,
};

use crate::browse::{Frame, View};
use crate::list::Place;
use crate::texts::Texts;
use crate::theme::{self, Look};

const MAX_ZOOM: f32 = 16.0;

#[derive(Default)]
pub struct Preview {
    /// What was asked for, and what it gave when it is here.
    place: Option<Place>,
    view: Option<Result<View, String>>,
    /// The view is still that of the member before.
    is_waiting: bool,
    frame: usize,
    texture: Option<TextureHandle>,
    /// Points per pixel, or fitted to the panel.
    zoom: Option<f32>,
    /// From the centre of the panel.
    offset: Vec2,
}

/// The picture as a texture that the graphics card takes: one that is too
/// large loses rows and columns.
fn texture_image(frame: &Frame, max_side: usize) -> ColorImage {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let step = width.max(height).div_ceil(max_side.max(1)).max(1);
    if step == 1 {
        return ColorImage::from_rgba_unmultiplied([width, height], &frame.rgba);
    }
    let mut pixels = Vec::new();
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            let at = (y * width + x) * 4;
            pixels.extend_from_slice(&frame.rgba[at..at + 4]);
        }
    }
    let size = [width.div_ceil(step), height.div_ceil(step)];
    ColorImage::from_rgba_unmultiplied(size, &pixels)
}

impl Preview {
    /// Waits for the view of another member. The picture that is shown stays
    /// until then.
    pub fn wait(&mut self, place: Place) {
        self.place = Some(place);
        self.is_waiting = true;
    }

    pub fn set(&mut self, place: Place, view: Result<View, String>) {
        if self.place == Some(place) {
            self.view = Some(view);
            self.is_waiting = false;
            self.frame = 0;
            self.texture = None;
            self.offset = Vec2::ZERO;
        }
    }

    /// Whether what was asked for is here.
    #[cfg(test)]
    pub fn is_ready(&self) -> bool {
        self.view.is_some() && !self.is_waiting
    }

    fn frames(&self) -> &[Frame] {
        match &self.view {
            Some(Ok(view)) => &view.frames,
            _ => &[],
        }
    }

    /// Goes to the picture some places away, around the end.
    pub fn step(&mut self, steps: isize) {
        let count = self.frames().len();
        if count > 1 {
            self.frame = (self.frame as isize + steps).rem_euclid(count as isize) as usize;
            self.texture = None;
        }
    }

    /// `name` is the member's, if one is chosen, and `size` its bytes.
    pub fn ui(&mut self, ui: &mut Ui, texts: &Texts, member: Option<(&str, String)>) {
        let Some((name, size)) = member else {
            theme::heading(ui, texts.preview);
            ui.label(RichText::new(texts.choose_file).color(theme::MUTED));
            return;
        };
        theme::heading(ui, name);
        let mut facts = vec![size];
        let mut steps = 0;
        if self.is_waiting && self.view.is_some() {
            // The picture under it is not this file's yet.
            facts.push(texts.reading.to_owned());
        } else if let Some(frame) = self.frames().get(self.frame) {
            facts.push(format!("{} × {}", frame.width, frame.height));
        }
        ui.label(RichText::new(facts.join("  ·  ")).color(theme::MUTED));
        if let Some(Ok(view)) = &self.view {
            for note in view.notes.iter().take(3) {
                ui.label(RichText::new(note).small().color(theme::MUTED));
            }
        }
        let count = self.frames().len();
        if count > 0 {
            ui.horizontal(|ui| {
                if count > 1 {
                    if theme::button(ui, "◀", Look::Plain, true).clicked() {
                        steps = -1;
                    }
                    let mut shown = format!("{} / {count}", self.frame + 1);
                    let label = &self.frames()[self.frame].label;
                    if !label.is_empty() {
                        shown = format!("{shown}  ·  {label}");
                    }
                    ui.label(RichText::new(shown).color(theme::ACCENT));
                    if theme::button(ui, "▶", Look::Plain, true).clicked() {
                        steps = 1;
                    }
                }
                let right = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(right, |ui| {
                    let look = |is_chosen| if is_chosen { Look::Chosen } else { Look::Plain };
                    let natural = 1.0 / ui.ctx().pixels_per_point();
                    if theme::button(ui, "100 %", look(self.zoom == Some(natural)), true).clicked()
                    {
                        (self.zoom, self.offset) = (Some(natural), Vec2::ZERO);
                    }
                    if theme::button(ui, texts.fit, look(self.zoom.is_none()), true).clicked() {
                        (self.zoom, self.offset) = (None, Vec2::ZERO);
                    }
                });
            });
        }
        self.step(steps);
        match &self.view {
            None => {
                ui.label(RichText::new(texts.reading).color(theme::MUTED));
            }
            Some(Err(e)) => {
                ui.add(egui::Label::new(RichText::new(e).color(theme::ERROR)).wrap());
            }
            Some(Ok(view)) if !view.frames.is_empty() => self.picture(ui),
            Some(Ok(view)) => match &view.text {
                Some(text) => show_text(ui, text),
                None => {
                    ui.label(RichText::new(texts.no_pictures).color(theme::MUTED));
                }
            },
        }
    }

    fn picture(&mut self, ui: &mut Ui) {
        let Some(frame) = self.frames().get(self.frame) else {
            return;
        };
        let size = vec2(frame.width as f32, frame.height as f32);
        if size.x == 0.0 || size.y == 0.0 {
            return;
        }
        let texture = match &self.texture {
            Some(texture) => texture.clone(),
            None => {
                let max_side = ui.input(|i| i.max_texture_side);
                let image = texture_image(frame, max_side);
                let options = TextureOptions {
                    magnification: egui::TextureFilter::Nearest,
                    ..TextureOptions::LINEAR
                };
                let texture = ui.ctx().load_texture("preview", image, options);
                self.texture = Some(texture.clone());
                texture
            }
        };
        let panel = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(panel, Sense::click_and_drag());
        // Fitted, a small picture is not made larger than its pixels.
        let natural = 1.0 / ui.ctx().pixels_per_point();
        let fitted = (rect.width() / size.x)
            .min(rect.height() / size.y)
            .min(natural);
        let mut zoom = self.zoom.unwrap_or(fitted);
        if let Some(pointer) = response.hover_pos() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                let new = (zoom * (wheel / 300.0).exp()).clamp(fitted.min(natural), MAX_ZOOM);
                // What is under the pointer stays there.
                let from_centre = pointer - rect.center() - self.offset;
                self.offset += from_centre * (1.0 - new / zoom);
                self.zoom = Some(new);
                zoom = new;
            }
        }
        self.offset += response.drag_delta();
        let shown = size * zoom;
        // The picture cannot be dragged out of sight.
        let room = ((shown - rect.size()) / 2.0).max(Vec2::ZERO);
        self.offset = self.offset.clamp(-room, room);
        if room != Vec2::ZERO {
            response.on_hover_cursor(egui::CursorIcon::Grab);
        }
        let at = Rect::from_center_size(rect.center() + self.offset, shown);
        let painter = ui.painter().with_clip_rect(rect);
        theme::checkers(&painter, at);
        let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(texture.id(), at, whole, Color32::WHITE);
    }
}

fn show_text(ui: &mut Ui, text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    let font = egui::FontId::monospace(13.0);
    let height = ui.fonts_mut(|fonts| fonts.row_height(&font)).max(18.0);
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show_rows(ui, height, lines.len(), |ui, rows| {
            for line in &lines[rows] {
                // Lines keep their width, and scroll sideways.
                let line = RichText::new(*line).font(font.clone());
                ui.add_sized_line(line, height);
            }
        });
}

trait Line {
    fn add_sized_line(&mut self, text: RichText, height: f32);
}

impl Line for Ui {
    fn add_sized_line(&mut self, text: RichText, height: f32) {
        let galley = egui::WidgetText::from(text).into_galley(
            self,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Monospace,
        );
        let (rect, _) = self.allocate_exact_size(vec2(galley.size().x, height), Sense::hover());
        self.painter().galley(rect.min, galley, theme::TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> Frame {
        let rgba = (0..width * height)
            .flat_map(|i| [i as u8, 0, 0, 255])
            .collect();
        Frame {
            label: String::new(),
            width,
            height,
            rgba,
        }
    }

    #[test]
    fn large_pictures_fit_in_a_texture() {
        let image = texture_image(&frame(5, 3), 2);
        assert_eq!(image.resolution(), [2, 1]);
        assert_eq!(image.pixels()[1].r(), 3);
        assert_eq!(texture_image(&frame(5, 3), 5).resolution(), [5, 3]);
    }

    #[test]
    fn only_the_view_asked_for_is_shown() {
        let mut preview = Preview::default();
        preview.wait((0, 2));
        preview.set((0, 1), Err("late".to_owned()));
        assert!(preview.view.is_none() && !preview.is_ready());
        preview.set(
            (0, 2),
            Ok(View::pictures(vec![frame(1, 1), frame(1, 1), frame(1, 1)])),
        );
        preview.step(-1);
        assert_eq!(preview.frame, 2);
        preview.step(1);
        assert_eq!(preview.frame, 0);
        assert!(preview.is_ready());
        preview.wait((0, 3));
        assert!(!preview.is_ready() && preview.view.is_some());
    }
}
