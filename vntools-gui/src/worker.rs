//! Reads the games in a thread of its own, so that the window never waits.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use crate::browse::{Game, Member, View};

pub enum Request {
    Open(PathBuf),
    /// A member of the open game, by the number of its pack and its own.
    View(usize, usize),
}

pub struct PackInfo {
    pub name: String,
    pub path: PathBuf,
    pub members: Vec<Member>,
    /// As in [`crate::browse::OpenPack`].
    pub is_loose: bool,
}

pub struct GameInfo {
    pub path: PathBuf,
    pub engine: &'static str,
    pub packs: Vec<PackInfo>,
    pub warnings: Vec<String>,
}

impl GameInfo {
    pub fn new(path: PathBuf, game: &Game) -> Self {
        let packs = game.packs.iter().map(|pack| PackInfo {
            name: pack.name.clone(),
            path: pack.path.clone(),
            members: pack.members.clone(),
            is_loose: pack.is_loose,
        });
        GameInfo {
            path,
            engine: game.engine,
            packs: packs.collect(),
            warnings: game.warnings.clone(),
        }
    }
}

pub enum Event {
    Opened(Result<GameInfo, String>),
    Viewed(usize, usize, Result<View, String>),
}

pub struct Worker {
    requests: Sender<Request>,
    pub events: Receiver<Event>,
}

/// What is left to do of the requests waiting: only the last game, and the
/// last view asked for after it.
fn latest(first: Request, waiting: impl Iterator<Item = Request>) -> Vec<Request> {
    let (mut open, mut view) = (None, None);
    for request in std::iter::once(first).chain(waiting) {
        match request {
            Request::Open(_) => {
                open = Some(request);
                view = None;
            }
            Request::View(..) => view = Some(request),
        }
    }
    open.into_iter().chain(view).collect()
}

/// A fault in a decoder is an error of that file, not the end of the thread.
fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err("the reader failed on this file".to_owned()))
}

impl Worker {
    /// `wake` is called after each event.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let (requests, incoming) = channel();
        let (outgoing, events) = channel();
        thread::spawn(move || {
            let mut game: Option<Game> = None;
            while let Ok(first) = incoming.recv() {
                for request in latest(first, incoming.try_iter()) {
                    let event = match request {
                        Request::Open(path) => {
                            let opened = guarded(|| Game::open(&path));
                            Event::Opened(opened.map(|opened| {
                                let info = GameInfo::new(path, &opened);
                                game = Some(opened);
                                info
                            }))
                        }
                        Request::View(pack, member) => {
                            let Some(game) = &mut game else { continue };
                            let view = guarded(|| game.view(pack, member));
                            Event::Viewed(pack, member, view)
                        }
                    };
                    if outgoing.send(event).is_err() {
                        return;
                    }
                    wake();
                }
            }
        });
        Worker { requests, events }
    }

    pub fn send(&self, request: Request) {
        // The thread only ends with the window.
        let _ = self.requests.send(request);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_requests_are_dropped() {
        let open = |name: &str| Request::Open(PathBuf::from(name));
        let requests = vec![
            Request::View(0, 2),
            open("a"),
            Request::View(0, 3),
            open("b"),
            Request::View(0, 4),
            Request::View(0, 5),
        ];
        let left = latest(Request::View(0, 1), requests.into_iter());
        assert!(matches!(&left[0], Request::Open(path) if path.as_os_str() == "b"));
        assert!(matches!(left[1], Request::View(0, 5)));
        assert_eq!(left.len(), 2);
    }

    #[test]
    fn faults_are_errors() {
        assert!(guarded::<()>(|| panic!("fault")).is_err());
    }
}
