pub mod abi;
#[cfg(target_os = "android")]
pub mod android;
pub mod audio;
pub mod input;
pub mod nav;
pub mod storage;
pub mod transfer;
pub mod viewport;
pub mod window_settings;

use abi::HostInput;
use repame_shell::{MotionPoller, MotionSource};
use repose_core::input::{GamepadEvent, GamepadId, GamepadPad};
use repose_core::runtime::Scheduler;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use viewport::{Frame, GameViewport, TextureSource};
use web_time::{Duration, Instant};

pub trait Game {
    fn init(&mut self, width: u32, height: u32, media: &Path);
    fn tick(&mut self, input: &HostInput, dt_secs: f64);
    fn frame(&mut self, out: &mut Vec<u8>) -> (u32, u32);
    fn shutdown(&mut self);
    fn finished(&self) -> bool { false }
    fn pause(&self, _paused: bool) {}
    fn gyro(&mut self, _angular_velocity: glam::Vec3) {}
    fn accel(&mut self, _acceleration: glam::Vec3) {}
    fn audio(&self) -> Option<audio::Source> { None }
    fn resize(&mut self, _width: u32, _height: u32) {}
    fn size(&self) -> (u32, u32) { (0, 0) }
}

pub struct Runtime {
    frame: Arc<Mutex<Frame>>,
    screen: Arc<AtomicU64>,
    source: Option<TextureSource>,
    last: Instant,
    pointer: Option<(f32, f32)>,
    wait_release: bool,
    motion: MotionPoller,
    motion_sample: Option<repame_shell::MotionSample>,
    pads: HashMap<u32, String>,
    audio: audio::Output,
}

impl Runtime {
    pub fn new(source: Option<TextureSource>) -> Self {
        Self {
            frame: Arc::default(),
            screen: Arc::default(),
            source,
            last: Instant::now(),
            pointer: None,
            wait_release: false,
            motion: MotionPoller::new(),
            motion_sample: None,
            pads: HashMap::new(),
            audio: audio::Output::default(),
        }
    }

    pub fn viewport(&self) -> GameViewport {
        GameViewport::new(self.frame.clone(), self.screen.clone(), self.source)
    }

    pub fn screen_size(&self) -> (u32, u32) {
        let value = self.screen.load(Ordering::Relaxed);
        ((value >> 32) as u32, value as u32)
    }

    pub fn motion(&self) -> Option<repame_shell::MotionSample> {
        self.motion_sample
    }

    pub fn sample(&mut self, sched: &Scheduler, force_focus: bool) -> HostInput {
        self.sync_motion(&sched.gamepads);
        input::sample(sched, &mut self.pointer, force_focus)
    }

    pub fn sample_pad(
        &mut self,
        sched: &Scheduler,
        force_focus: bool,
        pad: Option<&console_input::PadStatus>,
    ) -> HostInput {
        self.sync_motion(&sched.gamepads);
        input::sample_pad(sched, &mut self.pointer, force_focus, pad)
    }

    fn sync_motion(&mut self, pads: &[GamepadPad]) {
        self.pads.retain(|id, name| {
            if pads.iter().any(|pad| pad.id == *id && pad.name == *name) {
                return true;
            }
            self.motion.feed_gamepad(&[GamepadEvent::Disconnected { id: GamepadId(*id) }]);
            false
        });
        for pad in pads {
            if cfg!(target_os = "android") && pad.id == 0 { continue; }
            if let std::collections::hash_map::Entry::Vacant(entry) = self.pads.entry(pad.id) {
                entry.insert(pad.name.clone());
                self.motion.feed_gamepad(&[GamepadEvent::Connected {
                    id: GamepadId(pad.id),
                    name: pad.name.clone(),
                    vendor_id: pad.vendor_id,
                    product_id: pad.product_id,
                }]);
            }
        }
        self.motion.poll();
    }

    pub fn accept_input(&mut self, input: &mut HostInput, blocked: bool, other_held: bool) -> bool {
        self.wait_release |= blocked;
        if !self.wait_release { return true; }
        if !blocked && !other_held && input.buttons == 0 && input.ext_button == 0
            && input.trigger_l < 32 && input.trigger_r < 32
            && [input.stick_x, input.stick_y, input.cstick_x, input.cstick_y]
                .into_iter().all(|axis| axis.unsigned_abs() < 32)
        {
            self.wait_release = false;
        }
        *input = HostInput::default();
        false
    }

    pub fn tick(&mut self, game: &mut dyn Game, input: &HostInput, pad: Option<&GamepadPad>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).min(Duration::from_millis(250));
        self.last = now;
        let reading = pad.and_then(|pad| self.motion.source(GamepadId(pad.id)).sample());
        #[cfg(target_os = "android")]
        let reading = reading.or_else(|| self.motion.source(GamepadId(0)).sample());
        let reading = reading.filter(|_| input.focused != 0);
        if let Some(motion) = reading {
            game.gyro(motion.angular_velocity);
            game.accel(motion.acceleration);
        } else if self.motion_sample.is_some() {
            game.gyro(glam::Vec3::ZERO);
            game.accel(glam::Vec3::ZERO);
        }
        self.motion_sample = reading;
        game.tick(input, dt.as_secs_f64());
        self.audio.update(game.audio());
        if self.source.is_none() {
            let mut frame = self.frame.lock().unwrap();
            (frame.width, frame.height) = game.frame(&mut frame.rgba);
        }
    }

    pub fn shutdown(&mut self, game: &mut dyn Game) {
        self.audio.stop();
        game.shutdown();
    }
}
