//! The window: the games opened before, or the open game with its packs,
//! their files and the preview.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align2, Key, Panel, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};

use crate::about;
use crate::browse::{self, Category};
use crate::dialog::{Dialog, Start, Wish};
use crate::job::Job;
use crate::list::{List, Order};
use crate::operations::{self, Action};
use crate::preview::Preview;
use crate::settings::{Recent, Settings};
use crate::texts::Texts;
use crate::theme::{self, Look};
use crate::worker::{Event, GameInfo, Request, Worker};

const ROW: f32 = 24.0;
/// The place of the box of a row, at its left.
const BOX: f32 = 32.0;

/// What a click on a row does.
#[derive(Clone, Copy)]
enum Click {
    Show,
    Toggle,
    Range,
}

pub struct App {
    settings: Settings,
    worker: Worker,
    game: Option<GameInfo>,
    list: List,
    preview: Preview,
    is_opening: bool,
    error: Option<String>,
    /// The list has to show the current row.
    follow: bool,
    /// The task being prepared or shown.
    dialog: Option<Dialog>,
    /// The last task, until it ends and its result was seen.
    job: Option<Job>,
    /// What the program is, over the rest.
    is_about_open: bool,
}

fn format_size(size: u64) -> String {
    let mut value = size as f64;
    for unit in ["B", "KB", "MB"] {
        if value < 1024.0 {
            return if unit == "B" {
                format!("{size} B")
            } else {
                format!("{value:.1} {unit}")
            };
        }
        value /= 1024.0;
    }
    format!("{value:.2} GB")
}

/// A number with its thousands apart.
fn format_count(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(digit);
    }
    out
}

/// What a game is called: its folder.
fn title(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Loose files have no name of their own.
fn pack_name<'a>(name: &'a str, texts: &Texts) -> &'a str {
    if name.is_empty() {
        texts.loose_files
    } else {
        name
    }
}

impl App {
    pub fn new(ctx: &egui::Context, settings: Settings, path: Option<PathBuf>) -> Self {
        theme::apply(ctx);
        let wake = ctx.clone();
        let mut app = App {
            worker: Worker::start(move || wake.request_repaint()),
            game: None,
            list: List::default(),
            preview: Preview::new(settings.volume, settings.plays_alone),
            is_opening: false,
            error: None,
            follow: false,
            dialog: None,
            job: None,
            is_about_open: false,
            settings,
        };
        if let Some(path) = path {
            app.open(path);
        }
        app
    }

    pub fn open(&mut self, path: PathBuf) {
        self.is_opening = true;
        self.error = None;
        // With its whole path, to find it again from anywhere.
        let path = std::path::absolute(&path).unwrap_or(path);
        self.worker.send(Request::Open(path));
    }

    pub fn go_home(&mut self) {
        self.game = None;
        self.error = None;
        self.preview.stop();
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save() {
            self.error = Some(e);
        }
    }

    /// Asks for the preview of the current row.
    fn view_current(&mut self) {
        if let Some((pack, member)) = self.list.current {
            self.preview.wait((pack, member));
            self.worker.send(Request::View(pack, member));
        }
    }

    fn update_list(&mut self) {
        if let Some(game) = &self.game {
            self.list.update(&game.packs);
        }
    }

    fn receive(&mut self) {
        while let Ok(event) = self.worker.events.try_recv() {
            match event {
                Event::Opened(Err(e)) => {
                    self.is_opening = false;
                    self.error = Some(e);
                }
                Event::Opened(Ok(game)) => {
                    self.is_opening = false;
                    self.settings.remember(game.path.clone(), game.engine);
                    self.save_settings();
                    self.game = Some(game);
                    // It was about the packs of the game before.
                    self.dialog = None;
                    self.list = List::default();
                    self.preview.clear();
                    self.update_list();
                }
                Event::Viewed(pack, member, view) => self.preview.set((pack, member), view),
            }
        }
    }

    /// Prepares a task, or shows the one that is running.
    pub fn prepare(&mut self, action: Action) {
        if self.job.is_some() {
            self.dialog = Some(Dialog::Job(None));
        } else if let Some(game) = &self.game {
            self.dialog = Dialog::prepare(action, game, &self.list, &self.settings);
        }
    }

    fn dialog(&mut self, ctx: &egui::Context) {
        if let Some(job) = &mut self.job {
            job.update();
        }
        let (Some(dialog), Some(game)) = (&mut self.dialog, &self.game) else {
            return;
        };
        let texts = self.settings.language.texts();
        match dialog.show(ctx, texts, game, &self.list, self.job.as_ref()) {
            None => {}
            Some(Wish::Start(start)) => {
                let Start {
                    calls,
                    output,
                    base,
                    translations,
                } = start;
                self.settings.translations = translations;
                if self.settings.output != Some(base.clone()) {
                    self.settings.output = Some(base);
                    self.save_settings();
                }
                match program() {
                    Ok(program) => {
                        let wake = ctx.clone();
                        let wake = move || wake.request_repaint();
                        self.job = Some(Job::start(program, calls, output, wake));
                        self.dialog = Some(Dialog::Job(None));
                    }
                    Err(e) => (self.error, self.dialog) = (Some(e), None),
                }
            }
            Some(Wish::Stop) => self.job.iter().for_each(Job::stop),
            Some(Wish::Close) => {
                self.dialog = None;
                if self.job.as_ref().is_some_and(|job| job.outcome.is_some()) {
                    self.job = None;
                }
            }
        }
    }

    /// Keys and dropped files, but for what a text field takes.
    fn input(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || self.is_about_open {
            return;
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
        if let Some(path) = dropped {
            self.open(path);
        }
        if self.game.is_none() || ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Enter)) {
            self.preview.toggle_sound();
        }
        let (steps, frames, all, range, toggle) = ctx.input(|i| {
            let pressed = |key, by| if i.key_pressed(key) { by } else { 0 };
            let steps = pressed(Key::ArrowDown, 1) - pressed(Key::ArrowUp, 1)
                + pressed(Key::PageDown, 20)
                - pressed(Key::PageUp, 20)
                + pressed(Key::End, isize::MAX / 2)
                - pressed(Key::Home, isize::MAX / 2);
            let frames = pressed(Key::ArrowRight, 1) - pressed(Key::ArrowLeft, 1);
            let all = i.modifiers.command && i.key_pressed(Key::A);
            let toggle = i.key_pressed(Key::Space);
            (steps, frames, all, i.modifiers.shift, toggle)
        });
        self.preview.step(frames);
        if all {
            self.list.toggle_all();
        }
        if toggle && let Some(row) = self.list.current_row() {
            self.list.toggle(row);
        }
        if steps != 0
            && let Some(row) = self.list.row_after(steps)
        {
            if range {
                self.list.choose_to(row);
            } else {
                self.list.show(row);
            }
            self.follow = true;
            self.view_current();
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        let texts = self.settings.language.texts();
        ui.horizontal(|ui| {
            let (seal, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
            theme::seal(ui.painter(), seal, "蔵");
            let (rect, _) = ui.allocate_exact_size(
                vec2((ui.available_width() - 640.0).max(120.0), 44.0),
                Sense::hover(),
            );
            let subtitle = match &self.game {
                Some(game) => format!("{}  ·  {}", game.engine, title(&game.path)),
                None => texts.games.to_owned(),
            };
            let painter = ui.painter();
            let left = rect.left_top() + vec2(4.0, -4.0);
            let size = theme::font(theme::TITLE_SIZE);
            painter.text(left, Align2::LEFT_TOP, "VNTools", size, theme::TEXT);
            let subtitle = theme::fit(painter, &subtitle, 13.0, rect.width());
            let left = rect.left_bottom() + vec2(5.0, 3.0);
            let size = theme::font(13.0);
            painter.text(left, Align2::LEFT_BOTTOM, subtitle, size, theme::MUTED);

            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| {
                if theme::button(ui, texts.about, Look::Plain, true).clicked() {
                    self.is_about_open = true;
                }
                let language = self.settings.language;
                if theme::button(ui, language.name(), Look::Plain, true).clicked() {
                    self.settings.language = language.next();
                    self.save_settings();
                }
                if self.game.is_some()
                    && theme::button(ui, texts.games, Look::Plain, true).clicked()
                {
                    self.go_home();
                }
                if theme::button(ui, texts.open_pack, Look::Plain, true).clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_file()
                {
                    self.open(path);
                }
                if theme::button(ui, texts.open_game, Look::Chosen, true).clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                {
                    self.open(path);
                }
            });
        });
    }

    fn status(&mut self, ui: &mut Ui) {
        let texts = self.settings.language.texts();
        let (text, color) = if let Some(error) = &self.error {
            (error.clone(), theme::ERROR)
        } else if self.is_opening {
            (texts.opening.to_owned(), theme::ACCENT)
        } else if let Some(game) = &self.game {
            let chosen = self.list.chosen.iter();
            let size: u64 = chosen.map(|&(p, m)| game.packs[p].members[m].size).sum();
            let mut text = format!(
                "{} {}  ·  {} {} ({})",
                format_count(self.list.rows.len()),
                texts.files,
                format_count(self.list.chosen.len()),
                texts.chosen,
                format_size(size)
            );
            if !game.warnings.is_empty() {
                let count = game.warnings.len();
                text = format!("{text}  ·  {count} {}", texts.unread_packs);
            }
            (text, theme::MUTED)
        } else {
            (String::new(), theme::MUTED)
        };
        let text = RichText::new(text).size(13.0).color(color);
        let label = ui.add(egui::Label::new(text).truncate());
        if let Some(game) = self.game.as_ref().filter(|game| !game.warnings.is_empty()) {
            label.on_hover_text(game.warnings.join("\n"));
        }
    }

    /// Without a game: the ones opened before.
    fn home(&mut self, ui: &mut Ui) {
        let texts = self.settings.language.texts();
        let mut wanted = None;
        theme::panel(ui, |ui| {
            theme::heading(ui, texts.recent);
            ui.label(RichText::new(texts.drop_here).color(theme::MUTED));
            ui.add_space(4.0);
            let engines: Vec<&str> = browse::engine_names().collect();
            let engines = format!("{}: {}", texts.engines, engines.join("  ·  "));
            ui.label(RichText::new(engines).small().color(theme::MUTED));
            ui.add_space(10.0);
            if self.settings.recent.is_empty() {
                ui.label(RichText::new(texts.no_recent).color(theme::DISABLED));
            }
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for game in &self.settings.recent {
                        if recent_card(ui, game).clicked() {
                            wanted = Some(game.path.clone());
                        }
                    }
                });
        });
        if let Some(path) = wanted {
            self.open(path);
        }
    }

    fn packs(&mut self, ui: &mut Ui) {
        let texts = self.settings.language.texts();
        let Some(game) = &self.game else { return };
        let mut wanted = None;
        let mut action = None;
        theme::panel(ui, |ui| {
            theme::heading(ui, texts.packs);
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height((ui.available_height() - 120.0).max(60.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let total = game.packs.iter().map(|pack| pack.members.len()).sum();
                    let all = std::iter::once((None, texts.all_packs, total));
                    let packs = game.packs.iter().enumerate();
                    let packs =
                        packs.map(|(i, p)| (Some(i), pack_name(&p.name, texts), p.members.len()));
                    for (pack, name, count) in all.chain(packs) {
                        if pack_row(ui, name, count, self.list.pack == pack) {
                            wanted = Some(pack);
                        }
                    }
                });
            ui.add_space(4.0);
            if let Some(job) = &self.job {
                let bar = egui::ProgressBar::new(job.fraction()).fill(theme::ACCENT);
                ui.add(bar.desired_height(8.0));
                let name = match job.outcome {
                    None => texts.working,
                    Some(outcome) => crate::dialog::outcome_text(texts, outcome),
                };
                if theme::wide_button(ui, name, Look::Chosen).clicked() {
                    action = Some(Action::Extract);
                }
                return;
            }
            for (name, look, one) in [
                (texts.extract, Look::Chosen, Action::Extract),
                (texts.repack, Look::Plain, Action::Repack),
                (texts.text, Look::Plain, Action::Text),
            ] {
                // Not every engine has all of them.
                if operations::of(game.engine, one).is_empty() {
                    continue;
                }
                if theme::wide_button(ui, name, look).clicked() {
                    action = Some(one);
                }
            }
        });
        if let Some(action) = action {
            self.prepare(action);
        }
        if let Some(pack) = wanted {
            self.list.pack = pack;
            self.update_list();
            self.follow = true;
        }
    }

    fn files(&mut self, ui: &mut Ui) {
        let texts = self.settings.language.texts();
        let mut changed = false;
        let mut clicked = None;
        theme::panel(ui, |ui| {
            let field = egui::TextEdit::singleline(&mut self.list.filter)
                .hint_text(RichText::new(texts.filter).color(theme::DISABLED))
                .margin(egui::Margin::symmetric(10, 7))
                .desired_width(f32::INFINITY);
            changed |= ui.add(field).changed();
            ui.horizontal_wrapped(|ui| {
                let total = self.list.counts.iter().sum();
                let all = std::iter::once((None, texts.all, total));
                let tabs = Category::ALL.into_iter().map(|category| {
                    let count = self.list.counts[category as usize];
                    (Some(category), texts.category(category), count)
                });
                for (category, name, count) in all.chain(tabs) {
                    let is_chosen = self.list.category == category;
                    if count == 0 && !is_chosen && category.is_some() {
                        continue;
                    }
                    let look = if is_chosen { Look::Chosen } else { Look::Plain };
                    let text = format!("{name}  {}", format_count(count));
                    if theme::button(ui, &text, look, true).clicked() {
                        self.list.category = category;
                        changed = true;
                    }
                }
            });
            changed |= self.titles(ui);
            clicked = self.rows(ui);
        });
        if changed {
            self.update_list();
        }
        if let Some((row, click)) = clicked {
            match click {
                Click::Show => self.list.show(row),
                Click::Toggle => self.list.toggle(row),
                Click::Range => self.list.choose_to(row),
            }
            // A box does not change what is in the preview.
            if !matches!(click, Click::Toggle) {
                self.view_current();
            }
        }
    }

    /// The titles of the columns. Tells whether the order changed.
    fn titles(&mut self, ui: &mut Ui) -> bool {
        let texts = self.settings.language.texts();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        let middle = columns(rect).1 - 60.0;
        let mut changed = false;
        let area = rect.with_max_x(rect.left() + BOX - 10.0);
        let response = ui.interact(area, ui.scope_id().with("all"), Sense::click());
        theme::check_box(
            ui.painter(),
            box_center(rect),
            self.list.is_all_chosen,
            &response,
        );
        if response.on_hover_text(texts.choose_all).clicked() {
            self.list.toggle_all();
        }
        for (order, name) in [(Order::Name, texts.name), (Order::Size, texts.size)] {
            let (area, align) = match order {
                Order::Size => (rect.with_min_x(middle), Align2::RIGHT_CENTER),
                _ => (
                    rect.with_max_x(middle).with_min_x(rect.left() + BOX - 10.0),
                    Align2::LEFT_CENTER,
                ),
            };
            let response = ui.interact(area, ui.scope_id().with(name), Sense::click());
            if response.clicked() {
                self.list.sort_by(order);
                changed = true;
            }
            let is_sorted = self.list.order == order;
            let mark = match (is_sorted, self.list.reversed) {
                (false, _) => "",
                (true, false) => " ▲",
                (true, true) => " ▼",
            };
            let color = if is_sorted || response.hovered() {
                theme::ACCENT
            } else {
                theme::MUTED
            };
            let at = align.pos_in_rect(&area.shrink2(vec2(10.0, 0.0)));
            let text = format!("{name}{mark}");
            let size = theme::font(theme::SMALL_SIZE);
            ui.painter().text(at, align, text, size, color);
        }
        let line = (1.0, theme::border());
        ui.painter().hline(rect.x_range(), rect.bottom(), line);
        changed
    }

    /// The files, only those in sight. Gives the row clicked, and for what.
    fn rows(&mut self, ui: &mut Ui) -> Option<(usize, Click)> {
        let texts = self.settings.language.texts();
        let game = self.game.as_ref()?;
        if self.list.rows.is_empty() {
            ui.label(RichText::new(texts.nothing_found).color(theme::MUTED));
            return None;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        let mut area = ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.follow) {
            let row = self.list.current_row().unwrap_or(0) as f32 * (ROW + 2.0);
            area = area.vertical_scroll_offset((row - ui.available_height() / 2.0).max(0.0));
        }
        let mut clicked = None;
        area.show_rows(ui, ROW, self.list.rows.len(), |ui, rows| {
            for row in rows {
                let place = self.list.rows[row];
                let pack = &game.packs[place.0];
                let member = &pack.members[place.1];
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                let is_current = self.list.current == Some(place);
                let is_chosen = self.list.chosen.contains(&place);
                let painter = ui.painter();
                if is_current {
                    theme::item_back(painter, rect, Look::Chosen, &response);
                } else if is_chosen {
                    painter.rect_filled(rect, 6, theme::ACCENT.gamma_multiply(0.35));
                } else if response.hovered() {
                    theme::item_back(painter, rect, Look::Plain, &response);
                }
                let (pack_at, size_at) = columns(rect);
                let shows_pack = self.list.pack.is_none() && game.packs.len() > 1;
                let end = if shows_pack { pack_at } else { size_at - 80.0 };
                theme::check_box(painter, box_center(rect), is_chosen, &response);
                let left = rect.left_center() + vec2(BOX, 0.0);
                let quiet = if is_current {
                    theme::TEXT
                } else {
                    theme::MUTED
                };
                let width = end - left.x - 10.0;
                let name = theme::fit(painter, &member.name, theme::TEXT_SIZE, width);
                let size = theme::font(theme::TEXT_SIZE);
                painter.text(left, Align2::LEFT_CENTER, name, size, theme::TEXT);
                let small = theme::font(theme::SMALL_SIZE);
                if shows_pack {
                    let width = size_at - 80.0 - pack_at;
                    let name = theme::fit(
                        painter,
                        pack_name(&pack.name, texts),
                        theme::SMALL_SIZE,
                        width,
                    );
                    let at = pos2(pack_at, rect.center().y);
                    painter.text(at, Align2::LEFT_CENTER, name, small.clone(), quiet);
                }
                let at = pos2(size_at, rect.center().y);
                painter.text(
                    at,
                    Align2::RIGHT_CENTER,
                    format_size(member.size),
                    small,
                    quiet,
                );
                if response.clicked() {
                    let keys = ui.input(|i| i.modifiers);
                    let at = response.interact_pointer_pos();
                    let is_box = at.is_some_and(|at| at.x < rect.left() + BOX);
                    let click = if keys.shift {
                        Click::Range
                    } else if keys.command || is_box {
                        Click::Toggle
                    } else {
                        Click::Show
                    };
                    clicked = Some((row, click));
                }
            }
        });
        clicked
    }
}

/// The program that runs the tasks: this one.
fn program() -> Result<PathBuf, String> {
    // Tests are another program.
    if cfg!(test)
        && let Some(program) = std::env::var_os("VNTOOLS_GUI_PROGRAM")
    {
        return Ok(program.into());
    }
    std::env::current_exe().map_err(|e| e.to_string())
}

/// For the tour of the interface.
#[cfg(test)]
impl App {
    /// Something asked for is not here yet.
    pub fn is_busy(&self) -> bool {
        let is_working = self.job.as_ref().is_some_and(|job| job.outcome.is_none());
        is_working || self.is_opening || (self.list.current.is_some() && !self.preview.is_ready())
    }

    /// Presses the button that starts the task prepared, or closes it.
    pub fn answer(&mut self, start: bool, output: &Path) {
        match &mut self.dialog {
            Some(Dialog::Task(form)) if start => {
                form.output = output.to_owned();
                form.is_started = true;
            }
            _ => (self.dialog, self.job) = (None, None),
        }
    }

    /// Plays the sound of the preview.
    pub fn play(&mut self) {
        self.preview.toggle_sound();
    }

    pub fn was_heard(&self) -> bool {
        self.preview.was_heard()
    }

    /// Shows an example of a report.
    pub fn show_report(&mut self, tab: Option<crate::dialog::Tab>) {
        self.job = Some(Job::example());
        self.dialog = Some(Dialog::Job(tab));
    }

    pub fn show_about(&mut self) {
        self.is_about_open = true;
    }

    pub fn set_language(&mut self, language: crate::texts::Language) {
        self.settings.language = language;
    }

    /// Chooses some of the first rows.
    pub fn toggle_rows(&mut self, count: usize) {
        (0..count).for_each(|row| self.list.toggle(row * 2));
    }

    /// Shows the files of a kind, in the pack with a name or in all.
    pub fn show(&mut self, category: Option<Category>, pack: Option<&str>) {
        let packs = self.game.iter().flat_map(|game| &game.packs);
        let mut packs = packs.enumerate();
        self.list.pack = pack.map(|pack| packs.find(|(_, p)| p.name == pack).unwrap().0);
        self.list.category = category;
        self.list.current = None;
        self.update_list();
    }
}

fn box_center(row: Rect) -> egui::Pos2 {
    row.left_center() + vec2(BOX / 2.0, 0.0)
}

/// Where the pack's name starts and the size ends in a row.
fn columns(row: Rect) -> (f32, f32) {
    (row.left() + row.width() * 0.62, row.right() - 12.0)
}

fn recent_card(ui: &mut Ui, game: &Recent) -> egui::Response {
    let size = vec2(ui.available_width() - 8.0, 52.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    theme::item_back(painter, rect, Look::Plain, &response);
    let left = rect.left_top() + vec2(16.0, 7.0);
    let width = rect.width() - 180.0;
    let name = theme::fit(painter, &title(&game.path), 17.0, width);
    painter.text(left, Align2::LEFT_TOP, name, theme::font(17.0), theme::TEXT);
    let path = game.path.to_string_lossy();
    let path = theme::fit(painter, &path, theme::SMALL_SIZE, width);
    let left = rect.left_bottom() + vec2(16.0, -7.0);
    let small = theme::font(theme::SMALL_SIZE);
    painter.text(left, Align2::LEFT_BOTTOM, path, small, theme::MUTED);
    let right = rect.right_center() - vec2(16.0, 0.0);
    let size = theme::font(theme::TEXT_SIZE);
    painter.text(
        right,
        Align2::RIGHT_CENTER,
        &game.engine,
        size,
        theme::ACCENT,
    );
    response
}

fn pack_row(ui: &mut Ui, name: &str, count: usize, is_chosen: bool) -> bool {
    let size = vec2(ui.available_width(), 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let look = if is_chosen { Look::Chosen } else { Look::Plain };
    let painter = ui.painter();
    theme::item_back(painter, rect, look, &response);
    let color = if is_chosen { theme::TEXT } else { theme::MUTED };
    let right = rect.right_center() - vec2(10.0, 0.0);
    let small = theme::font(theme::SMALL_SIZE);
    let count = painter.text(
        right,
        Align2::RIGHT_CENTER,
        format_count(count),
        small,
        color,
    );
    let left = rect.left_center() + vec2(12.0, 0.0);
    let name = theme::fit(painter, name, theme::TEXT_SIZE, count.left() - left.x - 8.0);
    let size = theme::font(theme::TEXT_SIZE);
    painter.text(left, Align2::LEFT_CENTER, name, size, theme::TEXT);
    response.clicked()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive();
        self.input(&ctx);
        theme::backdrop(ui.painter(), ctx.content_rect());
        let edge = |panel: Panel, x, y| panel.frame(theme::margin(x, y)).show_separator_line(false);
        edge(Panel::top("header").exact_size(72.0), 16, 14).show(ui, |ui| self.header(ui));
        edge(Panel::bottom("status").exact_size(30.0), 20, 5).show(ui, |ui| self.status(ui));
        if self.is_about_open {
            self.is_about_open = about::show(&ctx, self.settings.language.texts());
        }
        if self.game.is_none() {
            let central = egui::CentralPanel::default().frame(theme::margin(12, 0));
            central.show(ui, |ui| self.home(ui));
            return;
        }
        let packs = Panel::left("packs")
            .default_size(230.0)
            .size_range(170.0..=360.0);
        edge(packs, 0, 0).show(ui, |ui| self.packs(ui));
        let preview = Panel::right("preview")
            .default_size(500.0)
            .size_range(300.0..=1400.0);
        edge(preview, 0, 0).show(ui, |ui| {
            let texts = self.settings.language.texts();
            let member = self.game.as_ref().zip(self.list.current).map(|(game, at)| {
                let member = &game.packs[at.0].members[at.1];
                (&member.name[..], format_size(member.size))
            });
            theme::panel(ui, |ui| self.preview.ui(ui, texts, member));
        });
        let sound = (self.preview.volume(), self.preview.plays_alone);
        // The volume is saved when its button is left.
        if sound != (self.settings.volume, self.settings.plays_alone)
            && !ctx.input(|i| i.pointer.any_down())
        {
            (self.settings.volume, self.settings.plays_alone) = sound;
            self.save_settings();
        }
        let central = egui::CentralPanel::default().frame(theme::margin(0, 0));
        central.show(ui, |ui| self.files(ui));
        self.dialog(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_easily() {
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(3 << 30), "3.00 GB");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_234_567), "1\u{a0}234\u{a0}567");
    }
}
