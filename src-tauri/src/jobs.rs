//! De wachtrij: twee opdrachten tegelijk, op eigen threads.
use crate::converter::{self, Error, Options};
use crate::formats::Format;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

pub enum Source {
    Url(String),
    File(PathBuf),
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Wacht,
    Bijwerken,
    Downloaden,
    Omzetten,
    Klaar,
    Mislukt,
    Geannuleerd,
}

#[derive(Clone, Serialize)]
pub struct View {
    pub id: u32,
    pub title: String,
    pub format: &'static str,
    pub state: State,
    pub progress: f64,
    pub error: Option<String>,
    pub size: Option<u64>,
    pub output: Option<PathBuf>,
}

pub struct Job {
    source: Source,
    fmt: &'static Format,
    height: u32,
    bitrate: u32,
    folder: PathBuf,
    cancel: AtomicBool,
    view: Mutex<View>,
}

impl Job {
    fn set(&self, change: impl FnOnce(&mut View)) {
        change(&mut self.view.lock().unwrap());
    }
    fn phase(&self, state: State) {
        self.set(|v| (v.state, v.progress) = (state, 0.0));
    }
}

pub struct Queue {
    jobs: Mutex<Vec<Arc<Job>>>,
    send: mpsc::Sender<Arc<Job>>,
    next: Mutex<u32>,
    updated: Mutex<bool>,
    update_done: Condvar,
    temp: Mutex<Option<tempfile::TempDir>>,
}

impl Queue {
    pub fn new(update: bool) -> std::io::Result<Arc<Self>> {
        let (send, receive) = mpsc::channel::<Arc<Job>>();
        let temp = tempfile::Builder::new().prefix("kronos-").tempdir()?;
        let root = temp.path().to_path_buf();
        let queue = Arc::new(Queue {
            jobs: Mutex::default(),
            send,
            next: Mutex::new(1),
            updated: Mutex::new(!update),
            update_done: Condvar::new(),
            temp: Mutex::new(Some(temp)),
        });
        let receive = Arc::new(Mutex::new(receive));
        for _ in 0..2 {
            let (queue, receive, root) = (queue.clone(), receive.clone(), root.clone());
            std::thread::spawn(move || loop {
                let next = receive.lock().unwrap().recv();
                let Ok(job) = next else { return };
                queue.work(&job, &root);
            });
        }
        if update {
            let queue = queue.clone();
            std::thread::spawn(move || {
                converter::update_downloader();
                *queue.updated.lock().unwrap() = true;
                queue.update_done.notify_all();
            });
        }
        Ok(queue)
    }

    pub fn add(&self, source: Source, fmt: &'static Format, height: u32, bitrate: u32, folder: PathBuf) -> u32 {
        let id = {
            let mut next = self.next.lock().unwrap();
            *next += 1;
            *next - 1
        };
        let title = match &source {
            Source::Url(url) => url.clone(),
            Source::File(path) => path.file_stem().unwrap_or_default().to_string_lossy().into(),
        };
        let view = View { id, title, format: fmt.id, state: State::Wacht, progress: 0.0, error: None, size: None, output: None };
        let job = Arc::new(Job { source, fmt, height, bitrate, folder, cancel: AtomicBool::new(false), view: Mutex::new(view) });
        self.jobs.lock().unwrap().push(job.clone());
        let _ = self.send.send(job);
        id
    }

    pub fn views(&self) -> Vec<View> {
        self.jobs.lock().unwrap().iter().map(|j| j.view.lock().unwrap().clone()).collect()
    }

    /// Annuleert een lopende opdracht, of haalt een afgeronde uit de lijst. Het resultaat blijft staan.
    pub fn remove(&self, id: u32) {
        self.jobs.lock().unwrap().retain(|job| {
            let view = job.view.lock().unwrap();
            if view.id != id {
                return true;
            }
            job.cancel.store(true, SeqCst);
            !matches!(view.state, State::Klaar | State::Mislukt | State::Geannuleerd)
        });
    }

    pub fn shutdown(&self) {
        for job in self.jobs.lock().unwrap().iter() {
            job.cancel.store(true, SeqCst);
        }
        crate::tools::kill_all();
        // Windows geeft bestanden pas vrij als de programma's echt weg zijn.
        std::thread::sleep(Duration::from_millis(300));
        drop(self.temp.lock().unwrap().take());
    }

    fn work(&self, job: &Job, root: &Path) {
        let result = self.process(job, root);
        job.set(|v| match result {
            Ok(path) => {
                v.size = path.metadata().ok().map(|m| m.len());
                v.output = Some(path);
                v.state = State::Klaar;
            }
            Err(Error::Cancelled) => v.state = State::Geannuleerd,
            Err(Error::Failed(text)) => {
                v.error = Some(text);
                v.state = State::Mislukt;
            }
        });
    }

    fn process(&self, job: &Job, root: &Path) -> Result<PathBuf, Error> {
        let stop = || job.cancel.load(SeqCst);
        let progress = |p: f64| job.set(|v| v.progress = p);
        if stop() {
            return Err(Error::Cancelled);
        }
        let dir = tempfile::tempdir_in(root)?;
        let mut artist = None;
        let source = match &job.source {
            Source::File(path) => path.clone(),
            Source::Url(url) => {
                let mut updated = self.updated.lock().unwrap();
                while !*updated {
                    job.phase(State::Bijwerken);
                    updated = self.update_done.wait_timeout(updated, Duration::from_millis(200)).unwrap().0;
                    if stop() {
                        return Err(Error::Cancelled);
                    }
                }
                drop(updated);
                job.phase(State::Downloaden);
                let got = converter::download(url, job.fmt, job.height, dir.path(), &stop, &progress)?;
                if let Some(title) = got.title {
                    job.set(|v| v.title = title);
                }
                artist = got.channel;
                got.filepath
            }
        };
        job.phase(State::Omzetten);
        let title = job.view.lock().unwrap().title.clone();
        let result = dir.path().join(format!("resultaat.{}", job.fmt.ext));
        let options = Options {
            height: job.height,
            bitrate: job.bitrate,
            title: artist.is_some().then_some(title.as_str()), // eigen bestanden houden hun eigen titel
            artist: artist.as_deref(),
        };
        converter::convert(&source, &result, job.fmt, &options, &stop, &progress)?;
        converter::save(&result, &job.folder, &title, job.fmt.ext)
    }
}
