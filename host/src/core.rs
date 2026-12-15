#[cfg(feature = "real-core")]
use crate::abi::HostInput;
#[cfg(not(feature = "real-core"))]
use crate::abi::{self, HostInput};

pub trait Core {
    fn init(&mut self, width: u32, height: u32);
    fn tick(&mut self, input: &HostInput, dt_secs: f64);
    fn frame(&mut self, out: &mut Vec<u8>) -> (u32, u32);
    fn shutdown(&mut self);
    fn finished(&self) -> bool { false }
    fn touch(&self, _id: u64, _phase: u32, _x: f32, _y: f32) {}
    fn gyro(&mut self, _angular_velocity: glam::Vec3) {}
    fn accel(&mut self, _acceleration: glam::Vec3) {}
    fn toggle_menu(&self) {}
    /// Hands the core's audio entry points to the host's output device.
    fn ensure_audio(&mut self) {}
    /// Moves the core to a window size it was not created with.
    fn resize(&mut self, _width: u32, _height: u32) {}
    /// The window size the core is rendering at.
    fn size(&self) -> (u32, u32) { (0, 0) }
}

fn log_core_state(input: &HostInput) {
    static LAST: std::sync::Mutex<(u32, i8, i8, u8, u8)> =
        std::sync::Mutex::new((0, 0, 0, 0, 0));
    let state = (
        input.buttons,
        input.stick_x,
        input.stick_y,
        input.trigger_l,
        input.trigger_r,
    );
    if let Ok(path) = std::env::var("DUSK_CORE_STATE_LOG") {
        if let Ok(mut last) = LAST.lock() {
            if *last != state {
                *last = state;
                use std::io::Write;
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                {
                    let _ = writeln!(
                        file,
                        "buttons={} stick_x={} stick_y={} trigger_l={} trigger_r={}",
                        state.0, state.1, state.2, state.3, state.4
                    );
                }
            }
        }
    }
}

#[cfg(not(feature = "real-core"))]
pub struct MockCore {
    width: u32,
    height: u32,
    ticks: u64,
}

#[cfg(not(feature = "real-core"))]
impl Default for MockCore {
    fn default() -> Self {
        Self {
            width: 640,
            height: 360,
            ticks: 0,
        }
    }
}

#[cfg(not(feature = "real-core"))]
impl Core for MockCore {
    fn init(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
    }

    fn tick(&mut self, input: &HostInput, _dt_secs: f64) {
        log_core_state(input);
        if input.focused != 0 && input.pressed(abi::BUTTON_A) {
            self.ticks = self.ticks.wrapping_add(2);
        } else {
            self.ticks = self.ticks.wrapping_add(1);
        }
    }

    fn frame(&mut self, out: &mut Vec<u8>) -> (u32, u32) {
        let width = self.width;
        let height = self.height;
        out.resize((width as usize) * (height as usize) * 4, 0);
        let phase = (self.ticks % 256) as u32;
        for y in 0..height {
            for x in 0..width {
                let cell = ((x / 32 + y / 32 + phase / 8) & 1) != 0;
                let i = ((y as usize) * (width as usize) + (x as usize)) * 4;
                out[i] = if cell { 24 } else { 208 };
                out[i + 1] = if cell { 30 } else { 92 };
                out[i + 2] = if cell { 42 } else { 116 };
                out[i + 3] = 255;
            }
        }
        (width, height)
    }

    fn shutdown(&mut self) {}
}

#[cfg(feature = "real-core")]
pub struct FfiCore {
    width: u32,
    height: u32,
    _library: libloading::Library,
}

#[cfg(feature = "real-core")]
impl FfiCore {
    fn load() -> Self {
        let path = std::env::var("DUSK_CORE_LIB").unwrap_or_else(|_| {
            #[cfg(target_os = "android")]
            {
                "libdusk_core_bridge.so".to_string()
            }
            #[cfg(not(target_os = "android"))]
            {
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../build/paired-linux/libdusk_core_bridge.so"
                )
                .to_string()
            }
        });
        let library = unsafe { libloading::Library::new(path) }.expect("dusk core library");
        #[cfg(target_os = "android")]
        if let Ok(set_context) = unsafe {
            library.get::<unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void)>(
                b"dusk_core_set_jni_context\0",
            )
        } {
            let context = ndk_context::android_context();
            unsafe { set_context(context.vm(), context.context()) };
        }
        Self {
            width: 1,
            height: 1,
            _library: library,
        }
    }

    fn init_fn(&self) -> unsafe extern "C" fn(u32, u32) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(u32, u32)>(b"dusk_core_init\0")
                .unwrap()
        }
    }

    fn tick_fn(&self) -> unsafe extern "C" fn(*const HostInput, f64) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(*const HostInput, f64)>(b"dusk_core_tick\0")
                .unwrap()
        }
    }

    fn frame_fn(&self) -> unsafe extern "C" fn(*mut u8, u32, u32) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(*mut u8, u32, u32)>(b"dusk_core_frame\0")
                .unwrap()
        }
    }

    fn shutdown_fn(&self) -> unsafe extern "C" fn() {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn()>(b"dusk_core_shutdown\0")
                .unwrap()
        }
    }

    fn resize_fn(&self) -> unsafe extern "C" fn(u32, u32) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(u32, u32)>(b"dusk_core_resize\0")
                .unwrap()
        }
    }

    fn frame_size_fn(&self) -> unsafe extern "C" fn(*mut u32, *mut u32) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(*mut u32, *mut u32)>(b"dusk_core_frame_size\0")
                .unwrap()
        }
    }

    fn audio_fill_fn(&self) -> unsafe extern "C" fn(*mut f32, u32, u32) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(*mut f32, u32, u32)>(b"dusk_core_audio_fill\0")
                .unwrap()
        }
    }

    fn gyro_fn(&self) -> unsafe extern "C" fn(f32, f32, f32) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(f32, f32, f32)>(b"dusk_host_gyro\0")
                .unwrap()
        }
    }

    fn accel_fn(&self) -> unsafe extern "C" fn(f32, f32, f32) {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn(f32, f32, f32)>(b"dusk_host_accel\0")
                .unwrap()
        }
    }

    fn audio_channels_fn(&self) -> unsafe extern "C" fn() -> i32 {
        unsafe {
            *self
                ._library
                .get::<unsafe extern "C" fn() -> i32>(b"dusk_core_audio_channels\0")
                .unwrap()
        }
    }
}

#[cfg(feature = "real-core")]
impl Core for FfiCore {
    fn init(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
        unsafe { self.init_fn()(self.width, self.height) }
    }

    fn tick(&mut self, input: &HostInput, dt_secs: f64) {
        log_core_state(input);
        unsafe { self.tick_fn()(input, dt_secs) }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        unsafe { self.resize_fn()(width, height) }
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn frame(&mut self, out: &mut Vec<u8>) -> (u32, u32) {
        let mut width = 0u32;
        let mut height = 0u32;
        unsafe { self.frame_size_fn()(&mut width, &mut height) }
        if width != 0 && height != 0 {
            self.width = width;
            self.height = height;
        }
        out.resize((self.width as usize) * (self.height as usize) * 4, 0);
        unsafe { self.frame_fn()(out.as_mut_ptr(), self.width, self.height) }
        (self.width, self.height)
    }

    fn shutdown(&mut self) {
        // The output device pulls blocks out of the core's audio heap, so it has
        // to stop before that heap is torn down.
        crate::audio::stop();
        unsafe { self.shutdown_fn()() }
    }

    fn ensure_audio(&mut self) {
        crate::audio::bind(self.audio_fill_fn(), self.audio_channels_fn());
        crate::audio::ensure_output();
    }


    fn gyro(&mut self, angular_velocity: glam::Vec3) {
        unsafe {
            self.gyro_fn()(angular_velocity.x, angular_velocity.y, angular_velocity.z)
        }
    }

    fn accel(&mut self, acceleration: glam::Vec3) {
        unsafe { self.accel_fn()(acceleration.x, acceleration.y, acceleration.z) }
    }

    fn finished(&self) -> bool {
        unsafe {
            let finished = self._library.get::<unsafe extern "C" fn() -> bool>(
                b"dusk_core_finished\0",
            ).unwrap();
            finished()
        }
    }

    fn touch(&self, id: u64, phase: u32, x: f32, y: f32) {
        unsafe {
            let send = self._library.get::<unsafe extern "C" fn(u64, u32, f32, f32)>(
                b"dusk_host_touch\0",
            ).unwrap();
            send(id, phase, x, y);
        }
    }

    fn toggle_menu(&self) {
        unsafe {
            let send = self._library.get::<unsafe extern "C" fn(u32, u32)>(
                b"dusk_host_push_key\0",
            ).unwrap();
            const SDL_SCANCODE_F1: u32 = 58;
            send(SDL_SCANCODE_F1, 1);
            send(SDL_SCANCODE_F1, 0);
        }
    }
}

#[cfg(not(feature = "real-core"))]
pub fn default_core() -> MockCore {
    MockCore::default()
}

#[cfg(feature = "real-core")]
pub fn default_core() -> FfiCore {
    FfiCore::load()
}
