use repame_shell::audio::AudioOutput;
use repame_shell::portal::lifecycle::{self, AppLifecycle};
use std::sync::{Arc, Mutex, Once, RwLock, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub struct Source {
    pub channels: u16,
    pub sample_rate: u32,
    pub fill: fn(&mut [f32], u16),
}

struct Stream {
    output: AudioOutput,
    active: Arc<RwLock<bool>>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        *self.active.write().unwrap() = false;
        self.output.pause();
    }
}

#[derive(Default)]
pub struct Output {
    stream: Option<Arc<Mutex<Stream>>>,
    retry: Option<Instant>,
    fill: Arc<RwLock<Option<fn(&mut [f32], u16)>>>,
}

static CURRENT: Mutex<Weak<Mutex<Stream>>> = Mutex::new(Weak::new());
static PAUSED: AtomicBool = AtomicBool::new(false);

pub fn watch_lifecycle() {
    static WATCH: Once = Once::new();
    WATCH.call_once(|| {
        lifecycle::watch();
        set_paused(lifecycle::backgrounded());
        lifecycle::add_listener(Box::new(|state| set_paused(state == AppLifecycle::Background)));
    });
}

pub fn paused() -> bool { PAUSED.load(Ordering::Acquire) }

pub fn set_paused(value: bool) {
    if PAUSED.swap(value, Ordering::AcqRel) == value { return; }
    let current = CURRENT.lock().unwrap().upgrade();
    if let Some(current) = current {
        let stream = current.lock().unwrap();
        if paused() { stream.output.pause(); } else { stream.output.resume(); }
    }
}

impl Output {
    pub fn stop(&mut self) {
        if let Some(stream) = self.stream.take() {
            *stream.lock().unwrap().active.write().unwrap() = false;
        }
        self.retry = None;
    }

    pub fn update(&mut self, source: Option<Source>) {
        let Some(Source { channels, sample_rate, fill }) = source.filter(|s| s.channels != 0 && s.sample_rate != 0) else {
            self.stop();
            return;
        };
        *self.fill.write().unwrap() = Some(fill);
        if let Some(current) = &self.stream {
            let stream = current.lock().unwrap();
            if stream.output.channels() == channels && stream.output.sample_rate() == sample_rate { return; }
        }
        if paused() || self.retry.is_some_and(|until| Instant::now() < until) { return; }
        self.stop();
        self.retry = Some(Instant::now() + Duration::from_secs(2));
        let active = Arc::new(RwLock::new(false));
        let running = active.clone();
        let current_fill = self.fill.clone();
        let output = AudioOutput::new(channels, sample_rate, move |samples| {
            let Ok(enabled) = running.try_read() else { samples.fill(0.); return };
            let Ok(fill) = current_fill.try_read() else { samples.fill(0.); return };
            match *fill {
                Some(fill) if *enabled && !paused() => fill(samples, channels),
                _ => samples.fill(0.),
            }
        });
        match output {
            Ok(output) if output.channels() == channels && output.sample_rate() == sample_rate => {
                *active.write().unwrap() = true;
                let stream = Arc::new(Mutex::new(Stream { output, active }));
                *CURRENT.lock().unwrap() = Arc::downgrade(&stream);
                if paused() { stream.lock().unwrap().output.pause(); }
                self.stream = Some(stream);
                self.retry = None;
            }
            Ok(output) => log::error!("Unsupported output format: {} channels at {} Hz", output.channels(), output.sample_rate()),
            Err(err) => log::error!("Audio output unavailable: {err}"),
        }
    }
}
