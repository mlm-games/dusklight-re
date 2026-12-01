use std::sync::Mutex;
use std::sync::OnceLock;

use repame_shell::audio::AudioOutput;

static OUTPUT: OnceLock<Mutex<Option<AudioOutput>>> = OnceLock::new();
static FILL: OnceLock<unsafe extern "C" fn(*mut f32, u32, u32)> = OnceLock::new();
static CHANNELS: OnceLock<unsafe extern "C" fn() -> i32> = OnceLock::new();

const CORE_SAMPLE_RATE: u32 = 48000;

fn slot() -> &'static Mutex<Option<AudioOutput>> {
    OUTPUT.get_or_init(|| Mutex::new(None))
}

/// Publishes the core's audio entry points so the output device can pull them.
pub fn bind(
    fill: unsafe extern "C" fn(*mut f32, u32, u32),
    channels: unsafe extern "C" fn() -> i32,
) {
    let _ = FILL.set(fill);
    let _ = CHANNELS.set(channels);
}

/// Opens or rebuilds the output device so it matches the channels the core
/// currently renders. Rebuilt rather than shared, because the DSP channel
/// count follows the speaker setting.
pub fn ensure_output() {
    let Some(fill) = FILL.get().copied() else {
        return;
    };
    let channels = CHANNELS.get().map(|f| unsafe { f() }).unwrap_or(0);
    if channels <= 0 || channels > u16::MAX as i32 {
        return;
    }
    let channels = channels as u16;

    let mut output = match slot().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if output.as_ref().map(|o| o.channels()) == Some(channels) {
        return;
    }
    *output = None;
    match AudioOutput::new(channels, CORE_SAMPLE_RATE, move |data| {
        if channels == 0 {
            return;
        }
        let frames = (data.len() / channels as usize) as u32;
        unsafe { fill(data.as_mut_ptr(), frames, channels as u32) }
    }) {
        Ok(stream) => {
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

/// Pauses the output device, which is what a backgrounded app needs: SDL's
/// logical pause does not stop the hardware stream.
pub fn set_paused(paused: bool) {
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