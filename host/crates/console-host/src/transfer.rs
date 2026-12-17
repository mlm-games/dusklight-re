use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, mpsc, atomic::{AtomicBool, AtomicU64, Ordering}};
use std::time::Duration;
use tempfile::{Builder, NamedTempFile};

fn client(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(timeout))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(10)))
        .build().into()
}

pub fn fetch_json(url: &str, query: &[(String, String)], headers: &[(&str, &str)], limit: usize, canceled: &AtomicBool) -> Result<serde_json::Value> {
    ensure!(!canceled.load(Ordering::Relaxed), "Canceled");
    let mut request = client(Duration::from_secs(20)).get(url);
    for (key, value) in query { request = request.query(key.as_str(), value.as_str()); }
    for &(key, value) in headers { request = request.header(key, value); }
    let mut response = request.header("Accept", "application/json").call()?;
    let mut bytes = Vec::new();
    let mut reader = response.body_mut().as_reader();
    let mut buffer = [0; 16384];
    loop {
        ensure!(!canceled.load(Ordering::Relaxed), "Canceled");
        let count = reader.read(&mut buffer)?;
        if count == 0 { break; }
        ensure!(count <= limit - bytes.len(), "Catalog response is too large.");
        bytes.extend_from_slice(&buffer[..count]);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

#[derive(Clone)]
pub enum Source {
    Local(PathBuf),
    Download { url: String, size: u64, sha256: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Pause, Resume, Retry, Cancel, Clear }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    Running,
    Paused,
    Installing,
    Installed,
    Failed(String),
    Canceled,
}

#[derive(Default)]
struct Control {
    command: Mutex<Option<Action>>,
    changed: Condvar,
    completed: AtomicU64,
}

impl Control {
    fn signal(&self, value: Option<Action>) {
        *self.command.lock().unwrap() = value;
        self.changed.notify_all();
    }

    fn checkpoint(&self) -> Result<()> {
        let command = self.changed.wait_while(self.command.lock().unwrap(), |v| *v == Some(Action::Pause)).unwrap();
        ensure!(*command != Some(Action::Cancel), "Canceled");
        Ok(())
    }
}

pub struct Job {
    pub id: String,
    pub name: String,
    pub version: String,
    pub total: u64,
    pub status: Status,
    source: Source,
    control: Arc<Control>,
    worker: Option<mpsc::Receiver<Result<NamedTempFile>>>,
}

impl Job {
    pub fn completed(&self) -> u64 { self.control.completed.load(Ordering::Relaxed) }

    fn start(&mut self, dir: &Path, suffix: &'static str) {
        let dir = dir.to_owned();
        let source = self.source.clone();
        let total = self.total;
        self.control = Arc::default();
        let control = self.control.clone();
        let (send, recv) = mpsc::channel();
        self.worker = Some(recv);
        self.status = Status::Running;
        std::thread::spawn(move || {
            let _ = send.send(stage(&dir, suffix, source, total, &control));
        });
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.control.signal(Some(Action::Cancel));
    }
}

fn stage(dir: &Path, suffix: &str, source: Source, total: u64, control: &Control) -> Result<NamedTempFile> {
    fs::create_dir_all(dir)?;
    let mut file = Builder::new().suffix(suffix).tempfile_in(dir)?;
    control.checkpoint()?;
    let (mut input, expected): (Box<dyn Read>, _) = match source {
        Source::Local(path) => (Box::new(File::open(path)?), None),
        Source::Download { url, sha256, .. } => {
            let response = client(Duration::from_secs(900)).get(&url).call()?;
            (Box::new(response.into_body().into_reader()), Some(sha256))
        }
    };
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut completed = 0u64;
    loop {
        control.checkpoint()?;
        let count = input.read(&mut buffer)?;
        if count == 0 { break; }
        completed += count as u64;
        ensure!(completed <= total, "Package exceeds the expected size.");
        file.write_all(&buffer[..count])?;
        if expected.is_some() { hash.update(&buffer[..count]); }
        control.completed.store(completed, Ordering::Relaxed);
    }
    ensure!(completed == total, "Package size mismatch.");
    if let Some(expected) = expected {
        let digest = hash.finalize();
        ensure!(digest.iter().enumerate().all(|(i, &byte)| {
            u8::from_str_radix(&expected[2 * i..2 * i + 2], 16) == Ok(byte)
        }), "Package SHA-256 mismatch.");
    }
    file.as_file().sync_all()?;
    Ok(file)
}

#[derive(Default)]
pub struct Queue {
    jobs: Vec<Job>,
}

impl Queue {
    pub fn cancel_all(&mut self) {
        self.jobs.clear();
    }

    pub fn jobs(&self) -> &[Job] { &self.jobs }

    pub fn enqueue(&mut self, id: String, name: String, version: String, source: Source) -> Result<()> {
        let total = match &source {
            Source::Local(path) => path.metadata()?.len(),
            Source::Download { url, size, sha256 } => {
                ensure!(url.starts_with("https://") && sha256.len() == 64
                    && sha256.bytes().all(|b| b.is_ascii_hexdigit()), "Invalid download details.");
                *size
            }
        };
        ensure!(total > 0 && !id.is_empty() && !version.is_empty(), "Missing package details.");
        self.act(&id, Action::Clear);
        ensure!(!self.jobs.iter().any(|j| j.id == id), "This package is already queued.");
        self.jobs.push(Job { id, name, version, total, source, status: Status::Queued, worker: None, control: Arc::default() });
        Ok(())
    }

    pub fn act(&mut self, id: &str, action: Action) {
        use Status::*;
        let Some(index) = self.jobs.iter().position(|job| job.id == id) else { return };
        let job = &mut self.jobs[index];
        match (action, &job.status) {
            (Action::Pause, Running | Queued) => {
                job.control.signal(Some(Action::Pause));
                job.status = Paused;
            }
            (Action::Resume, Paused) => {
                job.control.signal(None);
                job.status = if job.worker.is_some() { Running } else { Queued };
            }
            (Action::Cancel, Running | Queued | Paused) => {
                job.control.signal(Some(Action::Cancel));
                job.worker = None;
                job.status = Canceled;
            }
            (Action::Retry, Failed(_) | Canceled) => job.status = Queued,
            (Action::Clear, Installed | Failed(_) | Canceled) => { self.jobs.remove(index); }
            _ => {}
        }
    }

    pub fn finish(&mut self, id: &str, result: Result<()>) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id && j.status == Status::Installing) {
            job.status = match result {
                Ok(()) => Status::Installed,
                Err(err) => Status::Failed(format!("{err:#}")),
            };
        }
    }

    pub fn poll(&mut self, dir: &Path, suffix: &'static str) -> Option<(String, String, NamedTempFile)> {
        if self.jobs.iter().any(|j| j.status == Status::Installing) { return None; }
        for job in &mut self.jobs {
            if job.status != Status::Running { continue; }
            let result = match job.worker.as_ref()?.try_recv() {
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(mpsc::TryRecvError::Disconnected) => Err(anyhow::anyhow!("Transfer interrupted.")),
                Ok(result) => result,
            };
            job.worker = None;
            match result {
                Ok(file) => {
                    job.status = Status::Installing;
                    return Some((job.id.clone(), job.version.clone(), file));
                }
                Err(err) => job.status = Status::Failed(format!("{err:#}")),
            }
        }
        if !self.jobs.iter().any(|j| j.status == Status::Running)
            && let Some(next) = self.jobs.iter_mut().find(|j| j.status == Status::Queued)
        {
            next.start(dir, suffix);
        }
        None
    }
}
