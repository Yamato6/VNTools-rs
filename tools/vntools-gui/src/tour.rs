//! Drives the real window through the games at hand and saves what it shows,
//! to check how it looks:
//!
//! ```text
//! VNTOOLS_SHOT_DIR=shots SIGLUS_GAME_DIR=… cargo test -p vntools-gui -- --ignored interface_tour
//! ```

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Event, Key, Modifiers, Ui};

use crate::app::App;
use crate::browse::Category;
use crate::dialog::Tab;
use crate::operations::Action;
use crate::settings::Settings;
use crate::texts::Language;

enum Step {
    Language(Language),
    Open(PathBuf),
    /// Files of a kind, in one pack or in all.
    Show(Option<Category>, Option<&'static str>),
    Press(Key, usize),
    Home,
    About,
    /// Chooses this many files.
    Toggle(usize),
    /// Opens the window of a task.
    Prepare(Action),
    /// Starts it, with its result in this folder, or closes it.
    Answer(Option<PathBuf>),
    Report(Option<Tab>),
    /// Plays the sound chosen, without volume.
    Play,
    /// Waits until some of it was played.
    Listen,
    Shot(String),
}

struct Tour {
    app: App,
    steps: VecDeque<Step>,
    keys: usize,
    key: Key,
    folder: PathBuf,
    /// Frames drawn since the last step.
    drawn: usize,
    /// A picture of the window was asked for and is not here yet.
    is_waiting: Option<Arc<AtomicBool>>,
}

impl Tour {
    fn step(&mut self, ctx: &egui::Context) {
        if let Some(done) = &self.is_waiting {
            if !done.load(Ordering::Acquire) {
                return;
            }
            self.is_waiting = None;
        }
        // Panels take a few frames to settle, and files a while to be read.
        self.drawn += 1;
        if self.drawn < 5 || self.keys > 0 || self.app.is_busy() {
            return;
        }
        self.drawn = 0;
        match self.steps.pop_front() {
            None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Some(Step::Language(language)) => self.app.set_language(language),
            Some(Step::Open(path)) => self.app.open(path),
            Some(Step::Show(category, pack)) => self.app.show(category, pack),
            Some(Step::Home) => self.app.go_home(),
            Some(Step::About) => self.app.show_about(),
            Some(Step::Toggle(count)) => self.app.toggle_rows(count),
            Some(Step::Report(tab)) => self.app.show_report(tab),
            Some(Step::Play) => self.app.play(),
            Some(Step::Listen) if self.app.was_heard() => {}
            Some(Step::Listen) => self.steps.push_front(Step::Listen),
            Some(Step::Prepare(action)) => self.app.prepare(action),
            Some(Step::Answer(output)) => {
                let output_folder = output.as_deref().unwrap_or(Path::new(""));
                self.app.answer(output.is_some(), output_folder);
            }
            Some(Step::Press(key, times)) => (self.key, self.keys) = (key, times),
            Some(Step::Shot(name)) => {
                let file = self.folder.join(format!("{name}.png"));
                let done = Arc::new(AtomicBool::new(false));
                self.is_waiting = Some(done.clone());
                ctx.request_screenshot(move |picture| {
                    let [width, height] = picture.resolution().map(|n| n as u32);
                    let data = picture.as_raw();
                    let color = image::ColorType::Rgba8;
                    image::save_buffer(file, data, width, height, color).unwrap();
                    done.store(true, Ordering::Release);
                });
            }
        }
    }
}

impl eframe::App for Tour {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        let ctx = ui.ctx().clone();
        self.step(&ctx);
        ctx.request_repaint();
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.keys > 0 {
            self.keys -= 1;
            input.events.push(Event::Key {
                key: self.key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
    }
}

#[test]
#[ignore = "opens a window; needs VNTOOLS_SHOT_DIR and game folders"]
fn interface_tour() {
    let Some(folder) = std::env::var_os("VNTOOLS_SHOT_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).unwrap();
    let pictures = Some(Category::Picture);
    let mut steps = VecDeque::from([
        Step::Shot("home-empty".to_owned()),
        Step::About,
        Step::Shot("about".to_owned()),
        Step::Press(Key::Escape, 1),
        Step::Shot("about-closed".to_owned()),
    ]);
    for (variable, pack, downs) in [
        ("ADVHD_GAME_DIR", Some("Chip_E.arc"), 3),
        ("BGI_GAME_DIR", None, 9),
        ("CS2_GAME_DIR", Some("image01.int"), 12),
        ("FS_GAME_DIR", Some("cg.pd"), 20),
        ("FVP_GAME_DIR", Some("graph_vis.bin"), 9),
        ("KRKR_GAME_DIR", Some("fgimage.xp3"), 1387),
        ("NEXAS_GAME_DIR", Some("Visual.pac"), 9),
        ("SIGLUS_GAME_DIR", Some("g00"), 1747),
        ("YETI_GAME_DIR", Some("bg.cpk"), 40),
        ("ADV2_GAME_DIR", Some("GRAPHIC.DAT"), 700),
        ("PBOX_GAME_DIR", Some(""), 3),
        ("ADV3_GAME_DIR", Some("GRAPHIC.DAT"), 9),
        ("LPP_GAME_DIR", Some("GRAPHIC.DAT"), 200),
        ("MAINSYSTEM_GAME_DIR", Some("EVDATA.cmp"), 9),
        ("SUMMER_RADISH_GAME_DIR", Some("GRAPHIC.cmp"), 200),
        ("TCD3_GAME_DIR", Some("DATA.TCD"), 100),
    ] {
        let Some(game) = std::env::var_os(variable) else {
            continue;
        };
        let name = variable.trim_end_matches("_GAME_DIR").to_lowercase();
        let sounds = match variable {
            "SIGLUS_GAME_DIR" => Some("koe"),
            "YETI_GAME_DIR" => Some("bgm.cpk"),
            _ => None,
        };
        // One of the games shows a task that is done.
        let output = (variable == "ADVHD_GAME_DIR").then(|| folder.join("out"));
        steps.extend([
            Step::Open(game.into()),
            Step::Show(pictures, pack),
            Step::Press(Key::ArrowDown, downs),
            Step::Toggle(4),
            Step::Shot(format!("{name}-picture")),
            Step::Prepare(Action::Extract),
            Step::Shot(format!("{name}-extract")),
            Step::Answer(output),
            Step::Shot(format!("{name}-extracted")),
            Step::Answer(None),
            Step::Prepare(Action::Repack),
            Step::Shot(format!("{name}-repack")),
            Step::Answer(None),
            Step::Prepare(Action::Text),
            Step::Shot(format!("{name}-text")),
            Step::Answer(None),
            Step::Show(Some(Category::Script), None),
            Step::Press(Key::ArrowDown, 3),
            Step::Shot(format!("{name}-script")),
            Step::Show(Some(Category::Sound), sounds),
            Step::Press(Key::ArrowDown, 2),
            Step::Play,
            Step::Listen,
            Step::Shot(format!("{name}-sound")),
        ]);
    }
    steps.extend([
        Step::Report(None),
        Step::Shot("report-problems".to_owned()),
        Step::Report(Some(Tab::Scripts)),
        Step::Shot("report-scripts".to_owned()),
        Step::Answer(None),
        Step::Language(Language::Spanish),
        Step::Show(None, None),
        Step::Shot("all-es".to_owned()),
        Step::About,
        Step::Shot("about-es".to_owned()),
        Step::Press(Key::Escape, 1),
        Step::Language(Language::Japanese),
        Step::Home,
        Step::Shot("home-ja".to_owned()),
        Step::About,
        Step::Shot("about-ja".to_owned()),
    ]);
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 760.0]),
        ..Default::default()
    };
    // Tests do not run in the main thread.
    #[cfg(windows)]
    {
        use winit::platform::windows::EventLoopBuilderExtWindows;
        options.event_loop_builder = Some(Box::new(|builder| {
            builder.with_any_thread(true);
        }));
    }
    let start = move |creation: &eframe::CreationContext| {
        let mut settings = Settings::default();
        settings.volume = 0;
        let app = App::new(&creation.egui_ctx, settings, None);
        let tour = Tour {
            app,
            steps,
            keys: 0,
            key: Key::ArrowDown,
            folder,
            drawn: 0,
            is_waiting: None,
        };
        Ok(Box::new(tour) as Box<dyn eframe::App>)
    };
    eframe::run_native("VNTools", options, Box::new(start)).unwrap();
}
