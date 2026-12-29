//! The window over the list where a task is prepared, and where it tells how
//! it goes.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, ComboBox, Margin, RichText, ScrollArea, Stroke, Ui};

use crate::job::{Job, Outcome};
use crate::list::List;
use crate::operations::{self, Action, Call, Control, Input, Operation, Scope, Task, Values};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, Look};
use crate::worker::GameInfo;

pub enum Dialog {
    Task(Box<Form>),
    Job,
}

/// What the user wants of the program.
pub enum Wish {
    /// The calls, the folder where the result will be, and the one for the
    /// files of every game.
    Start(Vec<Call>, PathBuf, PathBuf),
    Stop,
    Close,
}

pub struct Form {
    action: Action,
    operation: &'static Operation,
    values: Values,
    scope: Scope,
    /// The pack that the files came from, by its number.
    original: Option<usize>,
    folder: PathBuf,
    pub output: PathBuf,
    /// The folder and the output proposed, which the user may have changed.
    proposed: (PathBuf, PathBuf),
    /// For the files of every game.
    base: PathBuf,
    error: Option<String>,
    /// The next frame starts it.
    pub is_started: bool,
}

pub fn outcome_text(texts: &Texts, outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Done => texts.done,
        Outcome::Failed => texts.failed,
        Outcome::Stopped => texts.stopped,
    }
}

/// The name of a game for its folder: that of the folder with the packs, or
/// the one before if it says nothing.
fn game_name(game: &GameInfo) -> String {
    let folder = operations::packs_folder(game).unwrap_or(&game.path);
    let names = folder.ancestors().filter_map(Path::file_name);
    let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
    let name = names.iter().find(|name| !name.eq_ignore_ascii_case("data"));
    name.map_or_else(|| "game".to_owned(), |name| name.clone().into_owned())
}

impl Dialog {
    pub fn prepare(
        action: Action,
        game: &GameInfo,
        list: &List,
        settings: &Settings,
    ) -> Option<Dialog> {
        let all = operations::of(game.engine, action);
        // The one for the files in sight.
        let chosen = list.chosen.first().copied();
        let place = chosen
            .or(list.current)
            .or_else(|| list.rows.first().copied());
        let category = place.map(|(pack, member)| game.packs[pack].members[member].category);
        let is_chosen = !list.chosen.is_empty() || list.category.is_some() || list.pack.is_some();
        let operation = (all.iter())
            .find(|o| is_chosen && category.is_some_and(|category| o.is_for(category)))
            .or(all.first())?;
        let scope = match list.pack {
            _ if !list.chosen.is_empty() => Scope::Chosen,
            Some(pack) => Scope::Pack(pack),
            None => Scope::Game,
        };
        let mut form = Form {
            action,
            operation,
            values: Values::new(),
            scope,
            original: list.pack.or(list.current.map(|(pack, _)| pack)).or(Some(0)),
            folder: PathBuf::new(),
            output: PathBuf::new(),
            proposed: (PathBuf::new(), PathBuf::new()),
            base: settings.output_folder(),
            error: None,
            is_started: false,
        };
        form.choose(operation, game);
        Some(Dialog::Task(Box::new(form)))
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        texts: &Texts,
        game: &GameInfo,
        list: &List,
        job: Option<&Job>,
    ) -> Option<Wish> {
        let frame = egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0, theme::border()))
            .corner_radius(12)
            .inner_margin(Margin::same(18));
        let id = egui::Id::unique("task");
        let modal = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(150));
        let shown = modal.show(ctx, |ui| {
            let width = (ctx.content_rect().width() - 120.0).min(720.0);
            ui.set_width(width);
            match (&mut *self, job) {
                (Dialog::Task(form), _) => form.ui(ui, texts, game, list),
                (Dialog::Job, Some(job)) => progress(ui, texts, job),
                (Dialog::Job, None) => Some(Wish::Close),
            }
        });
        if shown.inner.is_none() && shown.should_close() {
            return Some(Wish::Close);
        }
        shown.inner
    }
}

/// A folder or a file, to write or to look for. Tells whether it changed.
fn path_field(
    ui: &mut Ui,
    texts: &Texts,
    name: &str,
    path: &mut PathBuf,
    browse: impl FnOnce(&Path) -> Option<PathBuf>,
) -> bool {
    label(ui, name);
    ui.horizontal(|ui| {
        let mut text = path.to_string_lossy().into_owned();
        let field = egui::TextEdit::singleline(&mut text)
            .margin(Margin::symmetric(10, 7))
            .desired_width(ui.available_width() - 130.0);
        let mut changed = false;
        if ui.add(field).changed() {
            *path = PathBuf::from(text);
            changed = true;
        }
        if theme::button(ui, texts.browse, Look::Plain, true).clicked()
            && let Some(found) = browse(path)
        {
            *path = found;
            changed = true;
        }
        changed
    })
    .inner
}

fn label(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(13.0).color(theme::MUTED));
}

/// The closest folder that exists, to start looking there.
fn existing(path: &Path) -> PathBuf {
    let mut folders = path.ancestors();
    let found = folders.find(|folder| folder.is_dir());
    found.map(Path::to_owned).unwrap_or_default()
}

fn browse_folder(path: &Path) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_directory(existing(path))
        .pick_folder()
}

impl Form {
    fn choose(&mut self, operation: &'static Operation, game: &GameInfo) {
        self.operation = operation;
        self.values = operation.defaults();
        self.error = None;
        self.propose(game);
    }

    /// Fills the paths that the user did not change.
    fn propose(&mut self, game: &GameInfo) {
        let (folder, output) = self.usual_paths(game);
        if self.folder == self.proposed.0 {
            self.folder.clone_from(&folder);
        }
        if self.output == self.proposed.1 {
            self.output.clone_from(&output);
        }
        self.proposed = (folder, output);
    }

    /// The usual folder and output for the operation and the pack.
    fn usual_paths(&self, game: &GameInfo) -> (PathBuf, PathBuf) {
        let name = game_name(game);
        // Files as they are do not go together with the converted ones.
        let kind = if self.operation.is_raw(&self.values) {
            operations::RAW_FOLDER
        } else {
            self.operation.folder
        };
        let files = self.base.join(format!("{name}{kind}"));
        if self.action == Action::Extract {
            return (PathBuf::new(), files);
        }
        let pack = self.original.and_then(|pack| game.packs.get(pack));
        let pack = pack.map_or("", |pack| &pack.name[..]);
        let folder = if self.operation.finds_folder() {
            files
        } else {
            files.join(operations::stem(pack))
        };
        if self.operation.is_encoder() {
            // Back over the files that the pictures came from.
            return (folder.join("_png"), folder);
        }
        let mut output = self.base.join(format!("{name} (new)"));
        if self.operation.writes.is_some() {
            output.push(self.operation.file_name(game, pack, &self.values));
        }
        (folder, output)
    }

    fn ui(&mut self, ui: &mut Ui, texts: &Texts, game: &GameInfo, list: &List) -> Option<Wish> {
        let title = match self.action {
            Action::Extract => texts.extract,
            Action::Repack => texts.repack,
        };
        theme::heading(ui, title.trim_end_matches('…'));
        let height = (ui.ctx().content_rect().height() - 190.0).max(200.0);
        ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| self.fields(ui, texts, game, list));
        if let Some(error) = &self.error {
            ui.add_space(6.0);
            ui.label(RichText::new(error).color(theme::ERROR));
        }
        ui.add_space(12.0);
        let mut wish = None;
        ui.horizontal(|ui| {
            let start = theme::button(ui, texts.start, Look::Chosen, true).clicked();
            if start || std::mem::take(&mut self.is_started) {
                wish = self.start(texts, game, list);
            }
            if theme::button(ui, texts.close, Look::Plain, true).clicked() {
                wish = Some(Wish::Close);
            }
        });
        wish
    }

    fn start(&mut self, texts: &Texts, game: &GameInfo, list: &List) -> Option<Wish> {
        let task = Task {
            operation: self.operation,
            game,
            scope: self.scope,
            chosen: &list.chosen,
            original: self.original,
            folder: self.folder.clone(),
            output: self.output.clone(),
            values: &self.values,
        };
        match task.calls(texts) {
            Ok(calls) => {
                let folder = match self.operation.writes {
                    Some(_) => self.output.parent().unwrap_or(&self.output).to_owned(),
                    None => self.output.clone(),
                };
                // What is chosen for one game is proposed for the next ones.
                let base = match (self.action, self.output.parent()) {
                    (Action::Extract, Some(base)) => base.to_owned(),
                    _ => self.base.clone(),
                };
                Some(Wish::Start(calls, folder, base))
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    fn fields(&mut self, ui: &mut Ui, texts: &Texts, game: &GameInfo, list: &List) {
        let all = operations::of(game.engine, self.action);
        if all.len() > 1 {
            ui.add_space(4.0);
            for operation in all {
                let is_chosen = std::ptr::eq(operation, self.operation);
                let look = if is_chosen { Look::Chosen } else { Look::Plain };
                let name = (operation.name)(texts);
                if theme::wide_button(ui, name, look).clicked() && !is_chosen {
                    self.choose(operation, game);
                }
            }
        }
        if self.action == Action::Extract {
            label(ui, texts.what);
            ui.horizontal_wrapped(|ui| {
                let mut scopes = vec![(Scope::Game, texts.whole_game.to_owned())];
                if let Some(pack) = list.pack {
                    scopes.push((Scope::Pack(pack), game.packs[pack].name.clone()));
                }
                if !list.chosen.is_empty() {
                    let name = format!("{} ({})", texts.selection, list.chosen.len());
                    scopes.push((Scope::Chosen, name));
                }
                for (scope, name) in scopes {
                    let is_chosen = self.scope == scope;
                    let look = if is_chosen { Look::Chosen } else { Look::Plain };
                    if theme::button(ui, &name, look, true).clicked() {
                        self.scope = scope;
                    }
                }
            });
        } else {
            self.sources(ui, texts, game);
        }
        let writes = self.operation.writes;
        path_field(ui, texts, texts.output, &mut self.output, |path| {
            let Some(extension) = writes else {
                return browse_folder(path);
            };
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            rfd::FileDialog::new()
                .set_directory(existing(path))
                .set_file_name(name)
                .add_filter(extension, &[extension])
                .save_file()
        });
        if writes.is_some() && self.output.is_file() {
            ui.label(
                RichText::new(texts.will_replace)
                    .size(13.0)
                    .color(theme::ACCENT),
            );
        }
        self.settings(ui, texts, game);
    }

    /// What a pack is made from.
    fn sources(&mut self, ui: &mut Ui, texts: &Texts, game: &GameInfo) {
        // Without it, the pack still tells the names proposed.
        if self.operation.writes.is_some() || self.operation.is_encoder() {
            label(ui, texts.original);
            let name = |pack: usize| game.packs.get(pack).map_or("", |pack| &pack.name[..]);
            let mut changed = false;
            ComboBox::from_id_salt("original")
                .width(300.0)
                .selected_text(self.original.map_or("", name))
                .show_ui(ui, |ui| {
                    for pack in 0..game.packs.len() {
                        let value = ui.selectable_value(&mut self.original, Some(pack), name(pack));
                        changed |= value.changed();
                    }
                });
            if changed {
                self.propose(game);
            }
        }
        if self.operation.inputs.contains(&Input::Folder) {
            path_field(ui, texts, texts.folder, &mut self.folder, browse_folder);
        }
    }

    fn settings(&mut self, ui: &mut Ui, texts: &Texts, game: &GameInfo) {
        if self.operation.settings.is_empty() {
            return;
        }
        label(ui, texts.options);
        // The boxes are hard to see on the panel without a line around.
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, theme::border());
        let mut has_other_paths = false;
        for (setting, value) in self.operation.settings.iter().zip(&mut self.values) {
            let name = (setting.name)(texts);
            let response = match setting.control {
                Control::Check | Control::Checked | Control::Original => {
                    let mut is_on = !value.is_empty();
                    let response = ui.checkbox(&mut is_on, name);
                    if response.changed() {
                        *value = if is_on { "x" } else { "" }.to_owned();
                        has_other_paths |= matches!(setting.flag, "--patch" | "--raw");
                    }
                    response
                }
                Control::Number(from, to, default) => {
                    let options = std::iter::once(String::new());
                    let options = options.chain((from..=to).map(|n| n.to_string()));
                    let empty = match default {
                        Some(default) => format!("{} ({default})", texts.automatic),
                        None => texts.automatic.to_owned(),
                    };
                    choice(ui, setting.flag, name, value, &empty, options)
                }
                Control::Choice(all) => {
                    let options = std::iter::once("").chain(all.iter().copied());
                    let options = options.map(str::to_owned);
                    choice(ui, setting.flag, name, value, texts.automatic, options)
                }
                Control::Text => {
                    let row = ui.horizontal(|ui| {
                        ui.label(name);
                        let field = egui::TextEdit::singleline(value);
                        ui.add(field.desired_width(f32::INFINITY));
                    });
                    row.response
                }
            };
            response.on_hover_text(setting.flag);
        }
        if has_other_paths {
            self.propose(game);
        }
    }
}

/// One value of several, where the empty one has a name of its own.
fn choice(
    ui: &mut Ui,
    id: &str,
    name: &str,
    value: &mut String,
    empty: &str,
    options: impl Iterator<Item = String>,
) -> egui::Response {
    let row = ui.horizontal(|ui| {
        let shown = if value.is_empty() { empty } else { &value[..] };
        ComboBox::from_id_salt(id)
            .width(150.0)
            .selected_text(shown.to_owned())
            .show_ui(ui, |ui| {
                for option in options {
                    let text = if option.is_empty() { empty } else { &option };
                    let text = text.to_owned();
                    ui.selectable_value(value, option, text);
                }
            });
        ui.label(name);
    });
    row.response
}

/// Shows a folder in the system's file manager.
fn open_folder(folder: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    // Without one there is nothing to show.
    let _ = std::process::Command::new(program).arg(folder).spawn();
}

fn progress(ui: &mut Ui, texts: &Texts, job: &Job) -> Option<Wish> {
    let title = match job.outcome {
        None => texts.working,
        Some(outcome) => outcome_text(texts, outcome),
    };
    theme::heading(ui, title);
    ui.add_space(6.0);
    let bar = egui::ProgressBar::new(job.fraction()).fill(theme::ACCENT);
    ui.add(bar.desired_height(14.0));
    let mut text = match job.progress {
        Some((done, total)) => format!("{done} / {total}"),
        None => String::new(),
    };
    if job.calls > 1 {
        let packs = format!("{} {} / {}", texts.packs, job.call + 1, job.calls);
        text = format!("{packs}  ·  {text}");
    }
    ui.label(RichText::new(text).size(13.0).color(theme::MUTED));
    ui.add_space(4.0);
    let size = theme::SMALL_SIZE;
    let height = (ui.ctx().content_rect().height() - 300.0).clamp(120.0, 340.0);
    egui::Frame::new()
        .fill(theme::BACKDROP)
        .corner_radius(6)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            let row = ui.fonts_mut(|fonts| fonts.row_height(&egui::FontId::monospace(size)));
            ScrollArea::both()
                .auto_shrink([false, false])
                .max_height(height)
                .stick_to_bottom(true)
                .show_rows(ui, row, job.lines.len(), |ui, rows| {
                    for line in &job.lines[rows] {
                        let is_error = line.starts_with("error") || line.starts_with(" ! ");
                        let color = if is_error { theme::ERROR } else { theme::TEXT };
                        let line = RichText::new(line).monospace().size(size).color(color);
                        ui.add(egui::Label::new(line).selectable(true).extend());
                    }
                });
        });
    ui.add_space(10.0);
    let mut wish = None;
    ui.horizontal(|ui| {
        if job.outcome.is_none() {
            let can_stop = !job.is_stopping();
            if theme::button(ui, texts.stop, Look::Plain, can_stop).clicked() && can_stop {
                wish = Some(Wish::Stop);
            }
            if theme::button(ui, texts.hide, Look::Plain, true).clicked() {
                wish = Some(Wish::Close);
            }
            return;
        }
        if theme::button(ui, texts.close, Look::Chosen, true).clicked() {
            wish = Some(Wish::Close);
        }
        if job.output.is_dir() && theme::button(ui, texts.open_folder, Look::Plain, true).clicked()
        {
            open_folder(&job.output);
        }
    });
    wish
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::{Category, Game};
    use crate::texts::Language;

    /// Changes a pixel of a picture of the folder, but for those only to look
    /// at.
    fn edit(folder: &Path) -> bool {
        let mut items: Vec<_> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .map(|item| item.unwrap().path())
            .collect();
        items.sort();
        items.into_iter().any(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                return !matches!(&name[..], "_composed" | "_sprites" | "_frames") && edit(&path);
            }
            if !name.ends_with(".png") && !name.ends_with(".bmp") {
                return false;
            }
            let mut picture = image::open(&path).unwrap().into_rgba8();
            for value in &mut picture.get_pixel_mut(0, 0).0 {
                *value ^= 0xf0;
            }
            // As the pictures of games without opacity ask for.
            if picture.pixels().all(|pixel| pixel.0[3] >= 0x0f) {
                image::DynamicImage::from(picture)
                    .into_rgb8()
                    .save(&path)
                    .unwrap();
            } else {
                picture.save(&path).unwrap();
            }
            true
        })
    }

    /// Extracts a small pack with pictures, edits one and makes the pack
    /// again, with every way of repacking and the paths that the window
    /// proposes. Skipped without the variable of the game's folder and
    /// `VNTOOLS_GUI_PROGRAM`, the program.
    fn go_round(variable: &str) {
        let program = std::env::var_os("VNTOOLS_GUI_PROGRAM");
        let (Some(folder), Some(program)) = (std::env::var_os(variable), program) else {
            return;
        };
        let texts = Language::English.texts();
        let game = GameInfo::new(
            folder.clone().into(),
            &Game::open(Path::new(&folder)).unwrap(),
        );
        let is_picture = |c: Category| c == Category::Picture;
        let pack = (0..game.packs.len())
            .filter(|&p| game.packs[p].members.iter().any(|m| is_picture(m.category)))
            .min_by_key(|&p| game.packs[p].members.iter().map(|m| m.size).sum::<u64>())
            .unwrap();
        let mut list = List::default();
        list.pack = Some(pack);
        list.update(&game.packs);
        let root =
            std::env::temp_dir().join(format!("vntools-round-{variable}-{}", std::process::id()));
        let mut settings = Settings::default();
        settings.output = Some(root.clone());
        if game.engine == "SiglusEngine" {
            // Its pictures are all in one folder.
            list.chosen.extend((0..4).map(|member| (pack, member)));
        }
        let form = |action| match Dialog::prepare(action, &game, &list, &settings) {
            Some(Dialog::Task(form)) => *form,
            _ => unreachable!("every engine has both actions"),
        };
        let run = |form: &mut Form| {
            let Some(Wish::Start(calls, output, _)) = form.start(texts, &game, &list) else {
                panic!("{:?}", form.error);
            };
            let mut job = Job::start(program.clone().into(), calls, output, || {});
            job.wait();
            let name = (form.operation.name)(texts);
            assert_eq!(job.outcome, Some(Outcome::Done), "{name}: {:#?}", job.lines);
        };
        let original = std::fs::read(&game.packs[pack].path).ok();
        for operation in operations::of(game.engine, Action::Repack) {
            let name = (operation.name)(texts);
            let is_raw = operation.folder == operations::RAW_FOLDER;
            let mut extract = form(Action::Extract);
            if is_raw {
                let all = operations::of(game.engine, Action::Extract);
                let raw = all.iter().rfind(|o| o.folder == operations::RAW_FOLDER);
                match raw {
                    Some(raw) => extract.choose(raw, &game),
                    None => {
                        let settings = extract.operation.settings;
                        let at = settings.iter().position(|s| s.flag == "--raw").unwrap();
                        extract.values[at] = "x".to_owned();
                        extract.propose(&game);
                    }
                }
            }
            // `encode` leaves its result for the `pack` that follows it.
            let follows = game.engine == "FVP" && !operation.is_encoder();
            if !follows {
                run(&mut extract);
            }
            let is_edited = !is_raw && !follows && edit(&extract.output);
            let mut repack = form(Action::Repack);
            repack.choose(operation, &game);
            run(&mut repack);
            println!("{} {name}: edited {is_edited}", game.packs[pack].name);
            if operation.writes.is_none() {
                assert!(repack.output.is_dir());
                continue;
            }
            let new = std::fs::read(&repack.output).unwrap();
            // A patch has only the changes.
            let is_patch = game.engine == "KiriKiri 2" && !is_raw;
            if !is_patch {
                let is_same = Some(&new) == original.as_ref();
                assert_eq!(is_same, !is_edited && !follows, "{name}");
            }
            // The new pack opens and has the same files.
            let copy = Game::open(&repack.output).unwrap();
            assert_eq!(copy.engine, game.engine);
            if !is_patch {
                assert_eq!(copy.packs[0].members.len(), game.packs[pack].members.len());
            }
        }
        drop(list);
        std::fs::remove_dir_all(&root).unwrap();
    }

    macro_rules! rounds {
        ($($name:ident $variable:literal;)*) => {
            $(#[test]
            fn $name() {
                go_round($variable);
            })*
        };
    }

    rounds! {
        round_advhd "ADVHD_GAME_DIR";
        round_bgi "BGI_GAME_DIR";
        round_cs2 "CS2_GAME_DIR";
        round_fs "FS_GAME_DIR";
        round_fvp "FVP_GAME_DIR";
        round_krkr "KRKR_GAME_DIR";
        round_nexas "NEXAS_GAME_DIR";
        round_siglus "SIGLUS_GAME_DIR";
        round_yeti "YETI_GAME_DIR";
    }
}
