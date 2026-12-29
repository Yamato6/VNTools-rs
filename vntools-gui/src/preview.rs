//! The preview of a member: its pictures, with the opacity seen over
//! squares, its sounds, or its text.

use eframe::egui::{
    self, Color32, ColorImage, Rect, RichText, Sense, TextureHandle, TextureOptions, Ui, Vec2, vec2,
};

use crate::browse::{Frame, Track, View};
use crate::list::Place;
use crate::player::{Player, State};
use crate::texts::Texts;
use crate::theme::{self, Look};

const MAX_ZOOM: f32 = 16.0;

/// What the arrows move a sound.
const JUMP_SECONDS: isize = 5;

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
    player: Player,
    track: usize,
    /// Sounds are heard as soon as they are chosen.
    pub plays_alone: bool,
}

/// `1:02:03`, or `2:03` without hours.
fn format_time(frames: usize, rate: u32) -> String {
    let seconds = frames / rate.max(1) as usize;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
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
    pub fn new(volume: u8, plays_alone: bool) -> Self {
        Preview {
            place: None,
            view: None,
            is_waiting: false,
            frame: 0,
            texture: None,
            zoom: None,
            offset: Vec2::ZERO,
            player: Player::new(volume),
            track: 0,
            plays_alone,
        }
    }

    /// Out of 100.
    pub fn volume(&self) -> u8 {
        self.player.volume
    }

    /// Nothing is shown nor heard.
    pub fn clear(&mut self) {
        (self.place, self.view, self.texture) = (None, None, None);
        (self.is_waiting, self.frame) = (false, 0);
        self.player.clear();
    }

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
            self.player.clear();
            self.load(0, self.plays_alone);
        }
    }

    /// Takes one of the sounds, if there are.
    fn load(&mut self, index: usize, play: bool) {
        self.track = index;
        if let Some(Ok(view)) = &self.view
            && let Some(track) = view.tracks.get(index)
        {
            self.player.load(track);
            if play {
                self.player.play();
            }
        }
    }

    /// Plays the sound, or stops it where it is.
    pub fn toggle_sound(&mut self) {
        self.player.toggle();
    }

    /// Whether some of the sound was heard, or it cannot be.
    #[cfg(test)]
    pub fn was_heard(&self) -> bool {
        (self.player.state()).is_none_or(|state| !state.is_playing || state.position > 20_000)
    }

    pub fn stop(&mut self) {
        if self.player.is_playing() {
            self.player.toggle();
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

    fn tracks(&self) -> &[Track] {
        match &self.view {
            Some(Ok(view)) => &view.tracks,
            _ => &[],
        }
    }

    /// Goes to the picture or the sound some places away, around the end. A
    /// sound alone moves some seconds.
    pub fn step(&mut self, steps: isize) {
        let count = self.tracks().len();
        if steps != 0 && count > 1 {
            let index = (self.track as isize + steps).rem_euclid(count as isize);
            let play = self.plays_alone || self.player.is_playing();
            self.load(index as usize, play);
        } else if steps != 0
            && let Some(track) = self.tracks().first()
            && let Some(state) = self.player.state()
        {
            let jump = steps * JUMP_SECONDS * track.head.rate as isize;
            let end = state.frames.saturating_sub(1);
            self.player
                .seek(state.position.saturating_add_signed(jump).min(end));
        }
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
        } else if let Some(track) = self.tracks().get(self.track) {
            facts.push(format!("{} Hz", track.head.rate));
            facts.push(match track.head.channels {
                1 => texts.mono.to_owned(),
                2 => texts.stereo.to_owned(),
                count => format!("{count} {}", texts.channels),
            });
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
            Some(Ok(view)) if !view.tracks.is_empty() => self.sound(ui, texts),
            Some(Ok(view)) => match &view.text {
                Some(text) => show_text(ui, text),
                None => {
                    ui.label(RichText::new(texts.no_pictures).color(theme::MUTED));
                }
            },
        }
    }

    fn sound(&mut self, ui: &mut Ui, texts: &Texts) {
        let Some(state) = self.player.state() else {
            return;
        };
        let (rate, has_loop) = match self.tracks().get(self.track) {
            Some(track) => (track.head.rate, track.head.loop_start.is_some()),
            None => return,
        };
        if state.is_playing || !state.is_done {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
        }
        ui.horizontal_wrapped(|ui| {
            let look = |is_on| if is_on { Look::Chosen } else { Look::Plain };
            let play = if state.is_playing {
                texts.pause
            } else {
                texts.play
            };
            if theme::button(ui, play, Look::Chosen, true).clicked() {
                self.player.toggle();
            }
            let hint = if has_loop {
                texts.loop_from_mark
            } else {
                texts.loop_whole
            };
            let is_looping = self.player.is_looping;
            if theme::button(ui, texts.repeat, look(is_looping), true)
                .on_hover_text(hint)
                .clicked()
            {
                self.player.is_looping = !is_looping;
            }
            if theme::button(ui, texts.play_alone, look(self.plays_alone), true)
                .on_hover_text(texts.play_alone_hint)
                .clicked()
            {
                self.plays_alone = !self.plays_alone;
            }
        });
        for error in [&self.player.error, &state.error].into_iter().flatten() {
            ui.add(egui::Label::new(RichText::new(error).color(theme::ERROR)).wrap());
        }
        if let Some(to) = wave(ui, &state) {
            self.player.seek(to);
        }
        ui.horizontal(|ui| {
            ui.label(format_time(state.position, rate));
            let whole = format!("/ {}", format_time(state.frames, rate));
            ui.label(RichText::new(whole).color(theme::MUTED));
            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| {
                let volume = egui::Slider::new(&mut self.player.volume, 0..=100);
                ui.add(volume.show_value(false));
                ui.label(RichText::new(texts.volume).color(theme::MUTED));
            });
        });
        self.player.update();
        if self.tracks().len() > 1
            && let Some(index) = track_list(ui, self.tracks(), self.track)
        {
            self.load(index, true);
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

/// The drawing of a sound, which gives the moment that is pressed.
fn wave(ui: &mut Ui, state: &State) -> Option<usize> {
    let size = vec2(ui.available_width(), 110.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 4, theme::BACKDROP);
    let part = |frames: usize| frames as f32 / state.frames.max(1) as f32;
    let now = rect.left() + rect.width() * part(state.position);
    let width = rect.width() * state.part;
    let half = rect.height() / 2.0 - 4.0;
    for (i, &(low, high)) in state.peaks.iter().enumerate() {
        let x = rect.left() + width * (i as f32 + 0.5);
        let y = |sample: i16| rect.center().y - f32::from(sample) / 32768.0 * half;
        let color = if x < now { theme::ACCENT } else { theme::MUTED };
        // Silence is a thin line.
        let ends = y(high) - 0.5..=y(low) + 0.5;
        painter.vline(x, ends, (width.max(1.0), color));
    }
    painter.vline(now, rect.y_range(), (1.5, theme::TEXT));
    let pressed = (response.clicked() || response.dragged())
        .then(|| response.interact_pointer_pos())
        .flatten()?;
    let at = ((pressed.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let end = state.frames.saturating_sub(1);
    Some(((at * state.frames as f32) as usize).min(end))
}

/// The sounds of an archive, which gives the one that is clicked.
fn track_list(ui: &mut Ui, tracks: &[Track], current: usize) -> Option<usize> {
    const ROW: f32 = 26.0;
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, ROW, tracks.len(), |ui, rows| {
            for i in rows {
                let size = vec2(ui.available_width(), ROW);
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                let look = if i == current {
                    Look::Chosen
                } else {
                    Look::Plain
                };
                let painter = ui.painter();
                theme::item_back(painter, rect, look, &response);
                let Track { label, head, .. } = &tracks[i];
                let font = theme::font(theme::TEXT_SIZE);
                let left = rect.left_center() + vec2(12.0, 0.0);
                painter.text(
                    left,
                    egui::Align2::LEFT_CENTER,
                    label,
                    font.clone(),
                    theme::TEXT,
                );
                let time = format_time(head.frames, head.rate);
                let right = rect.right_center() - vec2(12.0, 0.0);
                painter.text(right, egui::Align2::RIGHT_CENTER, time, font, theme::MUTED);
                if response.clicked() {
                    clicked = Some(i);
                }
            }
        });
    clicked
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
        let mut preview = Preview::new(0, false);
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

    #[test]
    fn times_are_read_easily() {
        assert_eq!(format_time(44_100 * 62 + 9, 44_100), "1:02");
        assert_eq!(format_time(3723, 1), "1:02:03");
    }

    #[test]
    fn arrows_move_sounds() {
        let file = crate::browse::wav_file(1, 8, &[0; 80_000]);
        let coded = crate::browse::Coded::Wav;
        let track = Track::new(String::new(), coded, file).unwrap();
        let view = |count: usize| View {
            tracks: vec![track.clone(); count],
            ..View::default()
        };
        let position = |preview: &Preview| preview.player.state().unwrap().position;
        let mut preview = Preview::new(0, false);
        preview.wait((0, 0));
        preview.set((0, 0), Ok(view(1)));
        // At 8000 Hz, of 10 seconds.
        for (steps, wanted) in [(1, 40_000), (1, 79_999), (-1, 39_999), (-1, 0)] {
            preview.step(steps);
            assert_eq!(position(&preview), wanted);
        }
        preview.wait((0, 1));
        preview.set((0, 1), Ok(view(3)));
        preview.step(-1);
        assert_eq!((preview.track, position(&preview)), (2, 0));
        preview.wait((0, 2));
        preview.set((0, 2), Ok(View::default()));
        assert!(preview.player.state().is_none());
    }
}
