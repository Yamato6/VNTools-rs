//! Runs the calls of a task in another process, which is this program as
//! `vntools`: a fault does not close the window, and it can be stopped.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use vntools_cli::progress::{self, Note};

use crate::operations::Call;

/// The first argument of the program when it has to be `vntools`.
pub const AS_COMMAND: &str = "--as-vntools";

/// The last lines of the output that are kept.
const MAX_LINES: usize = 5000;

enum Message {
    /// The number of a call that starts.
    Call(usize),
    Note(Note),
    Line(String),
    End(Outcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Some call told of errors.
    Failed,
    Stopped,
}

/// How much of a script is translated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub name: String,
    pub translated: usize,
    pub total: usize,
}

/// Where a translation has a problem, and which.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub place: String,
    pub text: String,
}

impl Problem {
    fn new(text: &str) -> Self {
        let (place, text) = text.split_once(": ").unwrap_or(("", text));
        Problem {
            place: place.to_owned(),
            text: text.to_owned(),
        }
    }
}

pub struct Job {
    messages: Receiver<Message>,
    is_stopping: Arc<AtomicBool>,
    /// The call that is running, from 0, and how many there are.
    pub call: usize,
    pub calls: usize,
    /// Of the call that is running: files done and total.
    pub progress: Option<(usize, usize)>,
    pub lines: Vec<String>,
    /// The report on a translation.
    pub scripts: Vec<Script>,
    pub problems: Vec<Problem>,
    pub outcome: Option<Outcome>,
    /// The folder where the result is.
    pub output: PathBuf,
}

impl Job {
    /// `wake` is called when there is something new.
    pub fn start(
        program: PathBuf,
        calls: Vec<Call>,
        output: PathBuf,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Job {
        let (send, messages) = channel();
        let is_stopping = Arc::new(AtomicBool::new(false));
        let count = calls.len();
        let stopping = is_stopping.clone();
        let wake = Arc::new(wake);
        thread::spawn(move || {
            let mut outcome = Outcome::Done;
            for (i, call) in calls.iter().enumerate() {
                let _ = send.send(Message::Call(i));
                match run(&program, call, &send, &stopping, &wake) {
                    Ok(true) => {}
                    // A pack that fails does not stop the others.
                    Ok(false) => outcome = Outcome::Failed,
                    Err(e) => {
                        let _ = send.send(Message::Line(format!("error: {e}")));
                        outcome = Outcome::Failed;
                    }
                }
                if stopping.load(Ordering::Relaxed) {
                    outcome = Outcome::Stopped;
                    break;
                }
            }
            let _ = send.send(Message::End(outcome));
            wake();
        });
        Job {
            messages,
            is_stopping,
            call: 0,
            calls: count,
            progress: None,
            lines: Vec::new(),
            scripts: Vec::new(),
            problems: Vec::new(),
            outcome: None,
            output,
        }
    }

    pub fn stop(&self) {
        self.is_stopping.store(true, Ordering::Relaxed);
    }

    pub fn is_stopping(&self) -> bool {
        self.is_stopping.load(Ordering::Relaxed)
    }

    /// Takes the news of the process.
    pub fn update(&mut self) {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Call(call) => (self.call, self.progress) = (call, None),
                Message::Note(Note::Progress(done, total)) => self.progress = Some((done, total)),
                Message::Note(Note::Script {
                    name,
                    translated,
                    total,
                }) => self.scripts.push(Script {
                    name,
                    translated,
                    total,
                }),
                Message::Note(Note::Problem(text)) => self.problems.push(Problem::new(&text)),
                Message::Line(line) => self.lines.push(line),
                Message::End(outcome) => self.outcome = Some(outcome),
            }
        }
        if self.lines.len() > MAX_LINES {
            self.lines.drain(..self.lines.len() - MAX_LINES);
        }
    }

    /// One that ended with a report, to see how it looks.
    #[cfg(test)]
    pub fn example() -> Job {
        let mut job = Job::start(PathBuf::new(), Vec::new(), PathBuf::new(), || {});
        job.wait();
        job.outcome = Some(Outcome::Failed);
        job.lines = vec!["error: 40 problems found".to_owned()];
        job.scripts = (0..60)
            .map(|n| Script {
                name: format!("００{n}_共通ルート.bin"),
                translated: n % 7 * 10,
                total: 60 + n,
            })
            .collect();
        let text = "a.bin:12: original changed (translated \"一\", game has \"二\"); skipped";
        job.problems = vec![Problem::new(text); 40];
        job
    }

    #[cfg(test)]
    pub fn wait(&mut self) {
        while self.outcome.is_none() {
            self.update();
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// From 0 to 1, over all the calls.
    pub fn fraction(&self) -> f32 {
        // With errors too, every call ended.
        if matches!(self.outcome, Some(Outcome::Done | Outcome::Failed)) {
            return 1.0;
        }
        let part = match self.progress {
            Some((done, total)) if total > 0 => done as f32 / total as f32,
            _ => 0.0,
        };
        (self.call as f32 + part) / self.calls.max(1) as f32
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
        // The process ends before the window does.
        while self.outcome.is_none() {
            match self.messages.recv_timeout(Duration::from_secs(2)) {
                Ok(Message::End(outcome)) => self.outcome = Some(outcome),
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
}

/// A file that is deleted when it is no longer needed.
struct Temporary(PathBuf);

impl Temporary {
    fn new(names: &[String]) -> Result<Temporary, String> {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("vntools-{}-{number}.txt", std::process::id());
        let file = Temporary(std::env::temp_dir().join(name));
        std::fs::write(&file.0, names.join("\n"))
            .map_err(|e| format!("{}: {e}", file.0.display()))?;
        Ok(file)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Runs a call and tells whether it went well.
fn run(
    program: &Path,
    call: &Call,
    send: &Sender<Message>,
    is_stopping: &AtomicBool,
    wake: &Arc<impl Fn() + Send + Sync + 'static>,
) -> Result<bool, String> {
    let members = call.members.as_deref().map(Temporary::new).transpose()?;
    let error = |e: std::io::Error| format!("{}: {e}", program.display());
    // Where the command writes until the file is complete. It is only ours to
    // delete if it was not there before.
    let unfinished = call.file.as_ref().map(|file| {
        let mut name = file.as_os_str().to_owned();
        name.push(".tmp");
        PathBuf::from(name)
    });
    let unfinished = unfinished.filter(|file| !file.exists());
    if let Some(folder) = call.file.as_ref().and_then(|file| file.parent()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let mut command = Command::new(program);
    command.arg(AS_COMMAND).args(&call.args);
    if let Some(members) = &members {
        command.args([OsString::from("--members"), members.0.clone().into()]);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(error)?;
    let output = child.stdout.take().expect("the output is piped");
    let errors = child.stderr.take().expect("the errors are piped");
    let readers = [
        read(output, send.clone(), wake.clone()),
        read(errors, send.clone(), wake.clone()),
    ];
    let status = loop {
        if let Some(status) = child.try_wait().map_err(error)? {
            break status;
        }
        if is_stopping.load(Ordering::Relaxed) {
            // It may have just ended.
            let _ = child.kill();
            break child.wait().map_err(error)?;
        }
        thread::sleep(Duration::from_millis(30));
    };
    for reader in readers {
        let _ = reader.join();
    }
    if let Some(unfinished) = unfinished.filter(|_| !status.success()) {
        let _ = std::fs::remove_file(unfinished);
    }
    Ok(status.success())
}

fn read(
    from: impl Read + Send + 'static,
    send: Sender<Message>,
    wake: Arc<impl Fn() + Send + Sync + 'static>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut from = BufReader::new(from);
        let mut line = Vec::new();
        while from.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            let text = String::from_utf8_lossy(&line);
            let text = text.trim_end();
            let message = match progress::parse(text) {
                Some(note) => Some(Message::Note(note)),
                None if text.is_empty() => None,
                None => Some(Message::Line(text.to_owned())),
            };
            line.clear();
            if message.is_some_and(|message| send.send(message).is_err()) {
                break;
            }
            wake();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn problems_tell_their_place() {
        let problem = Problem::new("a.wsc:3: codes: \"%n\"");
        assert_eq!(problem.place, "a.wsc:3");
        assert_eq!(problem.text, "codes: \"%n\"");
        assert_eq!(Problem::new("odd").text, "odd");
    }

    /// Skipped without the variables of the program and the game's folder.
    #[test]
    fn a_job_is_stopped() {
        let variable = |name| std::env::var_os(name).map(PathBuf::from);
        let program = variable("VNTOOLS_GUI_PROGRAM");
        let (Some(program), Some(game)) = (program, variable("FVP_GAME_DIR")) else {
            return;
        };
        let output = std::env::temp_dir().join(format!("vntools-stop-{}", std::process::id()));
        let args = ["fvp", "extract"].map(OsString::from).into_iter();
        let args = args.chain([
            game.join("voice.bin").into(),
            "--output".into(),
            output.clone().into(),
        ]);
        let call = Call {
            args: args.collect(),
            ..Call::default()
        };
        let mut job = Job::start(program, vec![call], output.clone(), || {});
        while job.progress.is_none() && job.outcome.is_none() {
            job.update();
            thread::sleep(Duration::from_millis(1));
        }
        job.stop();
        job.wait();
        std::fs::remove_dir_all(&output).unwrap();
        assert_eq!(job.outcome, Some(Outcome::Stopped), "{:?}", job.lines);
        assert!(job.fraction() < 1.0);
    }
}
