use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use repame_shell::audio::AudioOutput;

static OUTPUT: OnceLock<Mutex<Option<AudioOutput>>> = OnceLock::new();
static FILL: OnceLock<unsafe extern "C" fn(*mut f32, u32, u32)> = OnceLock::new();
static CHANNELS: OnceLock<unsafe extern "C" fn() -> i32> = OnceLock::new();
static BUILT_FOR: OnceLock<Mutex<Option<u16>>> = OnceLock::new();
static STOPPED: AtomicBool = AtomicBool::new(false);
static LAST_ATTEMPT: OnceLock<Mutex<Instant>> = OnceLock::new();

const CORE_SAMPLE_RATE: u32 = 48000;
/// Retry delay after a failed build, so a device that cannot match the core's
/// channel count does not get probed once per frame.
const RETRY: Duration = Duration::from_secs(2);

fn slot() -> &'static Mutex<Option<AudioOutput>> {
    OUTPUT.get_or_init(|| Mutex::new(None))
}

fn built_for() -> &'static Mutex<Option<u16>> {
    BUILT_FOR.get_or_init(|| Mutex::new(None))
}

fn last_attempt() -> &'static Mutex<Instant> {
    LAST_ATTEMPT.get_or_init(|| Mutex::new(Instant::now() - RETRY))
}

/// Publishes the core's audio entry points so the output device can pull them.
pub fn bind(
    fill: unsafe extern "C" fn(*mut f32, u32, u32),
    channels: unsafe extern "C" fn() -> i32,
) {
    let _ = FILL.set(fill);
    let _ = CHANNELS.set(channels);
}

/// Opens or rebuilds the output device for the channels the core currently
/// renders. Rebuilt only when that count changes, since the device's own
/// channel count is what it offers rather than what the core asked for.
pub fn ensure_output() {
    let Some(fill) = FILL.get().copied() else {
        return;
    };
    let channels = CHANNELS.get().map(|f| unsafe { f() }).unwrap_or(0);
    if channels <= 0 || channels > u16::MAX as i32 {
        return;
    }
    let channels = channels as u16;

    let built = match built_for().lock() {
        Ok(guard) => *guard,
        Err(poisoned) => *poisoned.into_inner(),
    };
    if built == Some(channels) && slot().lock().map(|s| s.is_some()).unwrap_or(false) {
        return;
    }

    let attempt = match last_attempt().lock() {
        Ok(guard) => *guard,
        Err(poisoned) => *poisoned.into_inner(),
    };
    if attempt.elapsed() < RETRY {
        return;
    }
    if let Ok(mut guard) = last_attempt().lock() {
        *guard = Instant::now();
    }

    let mut output = match slot().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(previous) = output.take() {
        previous.pause();
    }
    if let Ok(mut guard) = built_for().lock() {
        *guard = Some(channels);
    }
    STOPPED.store(false, Ordering::SeqCst);

    match AudioOutput::new(channels, CORE_SAMPLE_RATE, move |data| {
        if STOPPED.load(Ordering::SeqCst) {
            data.fill(0.0);
            return;
        }
        if channels == 0 {
            return;
        }
        let frames = (data.len() / channels as usize) as u32;
        unsafe { fill(data.as_mut_ptr(), frames, channels as u32) }
    }) {
        Ok(stream) => {
            if stream.channels() != channels {
                // The device cannot serve the core's channel layout; anything
                // else would interleave into the wrong stride.
                log::error!(
                    "audio: device outputs {} channels, core wants {channels}",
                    stream.channels()
                );
                drop(stream);
                if let Ok(mut guard) = built_for().lock() {
                    *guard = None;
                }
                return;
            }
            log::info!(
                "audio: pulled by host at {} Hz, {} channels",
                stream.sample_rate(),
                stream.channels()
            );
            *output = Some(stream);
        }
        Err(error) => {
            log::error!("audio: host output device unavailable: {error:?}");
        }
    }
}

/// Stops the output device for good. Called before the core's audio heap goes
/// away, because a live device keeps pulling blocks the core can no longer
/// render. Sets the stopped flag first so a callback already in flight writes
/// silence instead of touching the core.
pub fn stop() {
    STOPPED.store(true, Ordering::SeqCst);
    let previous = match slot().lock() {
        Ok(mut guard) => guard.take(),
        Err(poisoned) => poisoned.into_inner().take(),
    };
    if let Some(output) = previous {
        output.pause();
    }
    if let Ok(mut guard) = built_for().lock() {
        *guard = None;
    }
    if let Ok(mut guard) = last_attempt().lock() {
        *guard = Instant::now();
    }
}

/// Pauses the output device, which is what a backgrounded app needs: SDL's
/// logical pause does not stop the hardware stream.
pub fn set_paused(paused: bool) {
    if STOPPED.load(Ordering::SeqCst) {
        return;
    }
    let guard = match slot().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(output) = guard.as_ref() {
        if paused {
            output.pause();
        } else {
            output.resume();
        }
    }
}