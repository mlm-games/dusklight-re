use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::abi::HostInput;

pub mod controls;

pub mod ffi {
    use super::c_void;

    #[link(name = "dl")]
    unsafe extern "C" {
        pub fn dlsym(handle: *mut c_void, symbol: *const std::ffi::c_char) -> *mut c_void;
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct PairU32 {
        pub x: u32,
        pub y: u32,
    }

    unsafe extern "C" {
        pub fn aurora_set_frame_callback(callback: extern "C" fn());
        pub fn aurora_read_swapchain_rgba8(
            dst: *mut u8,
            capacity: u32,
            width: *mut u32,
            height: *mut u32,
        ) -> bool;

        #[link_name = "_ZN6aurora6device12set_host_padEPK9PADStatus"]
        pub fn aurora_set_host_pad(pad: *const console_input::PadStatus);
        #[link_name = "_ZN4dusk12menu_pointer6activeEv"]
        pub fn menu_active() -> bool;
        #[link_name = "_ZN4dusk12menu_pointer26handle_fallthrough_pointerEffNS0_5PhaseEbi"]
        pub fn menu_pointer(x: f32, y: f32, phase: i32, touch: bool, button: i32) -> bool;
        #[link_name = "_ZN4dusk12touch_camera9add_deltaEff"]
        pub fn camera_delta(x: f32, y: f32);
        #[link_name = "_ZN4dusk12touch_camera5clearEv"]
        pub fn clear_camera();
        #[link_name = "_ZN9dCamera_c11isAimActiveEv"]
        pub fn is_aiming() -> bool;
        #[link_name = "_ZN4dusk20setVirtualActionBindENS_11ActionBindsEjbb"]
        pub fn virtual_action(action: i32, port: u32, pressed: bool, available: bool);
        #[link_name = "_ZN6aurora6device15set_host_rumbleEPFvtttE"]
        pub fn aurora_set_host_rumble(callback: extern "C" fn(u16, u16, u16));
        #[link_name = "_ZN6aurora6device22set_host_sensor_sampleE14SDL_SensorTypePKf"]
        pub fn aurora_set_sensor_sample(sensor_type: i32, data: *const f32);
        #[link_name = "_ZN6aurora6device22set_sensor_orientationEii"]
        pub fn aurora_set_sensor_orientation(natural: i32, current: i32);
        #[link_name = "_ZN6aurora6window15set_window_sizeEjj"]
        pub fn aurora_set_window_size(width: u32, height: u32);
        #[link_name = "_ZN6aurora6window15set_host_pausedEb"]
        pub fn aurora_set_host_paused(paused: bool);
        #[link_name = "_ZN6aurora6window20set_host_safe_insetsEiiii"]
        pub fn aurora_set_safe_insets(left: i32, top: i32, right: i32, bottom: i32);
        #[link_name = "_ZN6aurora2vi18configured_fb_sizeEv"]
        pub fn aurora_configured_fb_size() -> PairU32;
        #[link_name = "_Z9game_mainiPPc"]
        pub fn game_main(argc: i32, argv: *const *mut std::ffi::c_char) -> i32;
        #[link_name = "_ZN4dusk5mouse15set_host_motionEffb"]
        pub fn mouse_motion(dx: f32, dy: f32, active: bool);
        pub fn PADSetVirtualStatus(port: u32, status: *const console_input::PadStatus);
        pub fn PADClearVirtualStatus(port: u32);
    }

    unsafe extern "C" {
        pub static MEM1Start: *mut u8;
        pub static MEM1End: *mut u8;
    }
}

const SENSOR_ACCEL: i32 = 1;
const SENSOR_GYRO: i32 = 2;

static GAME_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static FINISHED: AtomicBool = AtomicBool::new(false);
static SIZE: Mutex<(u32, u32)> = Mutex::new((1, 1));
static FRAME: Mutex<(Vec<u8>, u32, u32)> = Mutex::new((Vec::new(), 0, 0));
static READBACK: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static NEXT_FRAME_TICKS: AtomicI64 = AtomicI64::new(0);
static SHOT_FRAMES: AtomicU32 = AtomicU32::new(0);
static SHOT_CONFIG: OnceLock<(Option<String>, u32)> = OnceLock::new();
static PROCESS_START: OnceLock<std::time::Instant> = OnceLock::new();
static TOUCH_CONTEXT: Mutex<crate::touch::Context> = Mutex::new(crate::touch::Context {
    menu: false, aiming: false, top: 0.0, bottom: 0.0,
});

#[derive(Default)]
struct Inputs {
    pad: console_input::HostPadLatch,
    gestures: crate::touch::Gestures,
    cancel_pointer: bool,
    last_buttons: u16,
    action_pressed: [u16; 4],
    action_available: [u16; 4],
    mouse_dx: f32,
    mouse_dy: f32,
    mouse_active: bool,
}

static INPUTS: std::sync::LazyLock<Mutex<Inputs>> = std::sync::LazyLock::new(Default::default);
static START_MODE: Mutex<Option<bool>> = Mutex::new(None);
static VIRTUAL_PADS: Mutex<[Option<console_input::PadStatus>; 4]> = Mutex::new([None; 4]);
static STOP: AtomicBool = AtomicBool::new(false);
static RETURN_AFTER_RESET: AtomicBool = AtomicBool::new(false);
static COMMANDS: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());
static CONSOLE_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn defer(command: impl FnOnce() + Send + 'static) {
    COMMANDS.lock().unwrap().push(Box::new(command));
}

#[derive(Default)]
struct Snapshot {
    requested: AtomicBool,
    latest: Mutex<Option<serde_json::Value>>,
}

impl Snapshot {
    fn request(&self) -> Option<serde_json::Value> {
        self.requested.store(true, Ordering::Release);
        self.latest.lock().unwrap().take()
    }

    fn publish(&self, read: fn() -> Option<serde_json::Value>) {
        if self.requested.swap(false, Ordering::AcqRel) {
            let value = read();
            *self.latest.lock().unwrap() = value;
        }
    }
}

static EDITOR: std::sync::LazyLock<Snapshot> = std::sync::LazyLock::new(Default::default);
static ACHIEVEMENTS: std::sync::LazyLock<Snapshot> = std::sync::LazyLock::new(Default::default);

pub fn editor_snapshot() -> Option<serde_json::Value> { EDITOR.request() }
pub fn achievements_snapshot() -> Option<serde_json::Value> { ACHIEVEMENTS.request() }

pub fn console_exec(command: String) {
    defer(move || {
        let lines = crate::game_api::console_exec(&command);
        CONSOLE_LINES.lock().unwrap().extend(lines);
    });
}

pub fn console_lines() -> Vec<String> {
    std::mem::take(&mut *CONSOLE_LINES.lock().unwrap())
}

pub fn request_reset(prelaunch: bool) {
    defer(move || {
        if crate::game_api::reset_game() {
            RETURN_AFTER_RESET.store(prelaunch, Ordering::Release);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn dusk_host_reset_accepted() {
    if RETURN_AFTER_RESET.swap(false, Ordering::AcqRel) {
        crate::return_to_prelaunch();
    }
}

pub fn touch_context() -> crate::touch::Context {
    *TOUCH_CONTEXT.lock().unwrap()
}

pub fn gestures(events: crate::touch::Gestures) {
    let mut state = INPUTS.lock().unwrap();
    state.gestures.camera += events.camera;
    state.gestures.actions |= events.actions;
    state.gestures.pointer.extend(events.pointer);
}

pub fn action_bindings(pressed: &[u16; 4], available: &[u16; 4]) {
    let mut state = INPUTS.lock().unwrap();
    state.action_pressed = *pressed;
    state.action_available = *available;
}

pub fn set_virtual_pads(pads: &[Option<console_input::PadStatus>; 4]) {
    *VIRTUAL_PADS.lock().unwrap() = *pads;
}

pub fn tick(input: &HostInput) {
    let mut state = INPUTS.lock().unwrap();
    if input.focused == 0 {
        state.pad.clear();
        state.gestures = Default::default();
        state.cancel_pointer = true;
        state.mouse_dx = 0.;
        state.mouse_dy = 0.;
        state.mouse_active = false;
    } else {
        state.pad.set(Some(&crate::input::host_to_pad(input)));
        state.mouse_dx += input.mouse_dx as f32;
        state.mouse_dy += input.mouse_dy as f32;
        state.mouse_active = true;
    }
}

fn set_env(key: &str, value: &str) {
    unsafe { std::env::set_var(key, value) };
}

#[cfg(feature = "recko-shared")]
extern "C" fn mem1_info() -> recko_gxapi::cabi::Mem1Info {
    let begin = unsafe { ffi::MEM1Start };
    let end = unsafe { ffi::MEM1End };
    let size = if begin.is_null() || end.is_null() {
        0
    } else {
        (end as usize).saturating_sub(begin as usize)
    };
    recko_gxapi::cabi::Mem1Info {
        base: begin as usize,
        size,
    }
}

fn dump_shot_if_due(width: u32, height: u32, rgba: &[u8]) {
    let (path, shot_frame) = SHOT_CONFIG.get_or_init(|| {
        let path = std::env::var("DUSK_SHOT_PATH").ok().filter(|p| !p.is_empty());
        let frame = std::env::var("DUSK_SHOT_FRAME")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(300);
        (path, frame)
    });
    let Some(path) = path else { return };
    if SHOT_FRAMES.fetch_add(1, Ordering::Relaxed) + 1 < *shot_frame || width == 0 || height == 0 {
        return;
    }
    use std::io::Write;
    if let Ok(mut file) = std::fs::File::create(path) {
        let _ = write!(file, "P6\n{width} {height}\n255\n");
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                if i + 2 < rgba.len() {
                    let _ = file.write_all(&rgba[i..i + 3]);
                }
            }
        }
        eprintln!("DUSK_SHOT wrote {path} ({width}x{height})");
    }
}

extern "C" fn frame_callback() {
    crate::overlay::game_frame();
    let mut context = TOUCH_CONTEXT.lock().unwrap();
    context.menu = unsafe { ffi::menu_active() };
    context.aiming = unsafe { ffi::is_aiming() };
    let aiming = context.aiming;
    drop(context);
    controls::update(aiming);
    #[cfg(feature = "recko-shared")]
    {
        let size = unsafe { ffi::aurora_configured_fb_size() };
        recko_gxapi::cabi::recko_gx_present(size.x, size.y);
    }
    #[cfg(not(feature = "recko-shared"))]
    {
        let capacity = (4096usize * 2160 * 4) as u32;
        let (width, height, need) = {
            let mut pixels = READBACK.lock().unwrap();
            if pixels.len() < capacity as usize {
                pixels.resize(capacity as usize, 0);
            }
            let (mut width, mut height) = (0u32, 0u32);
            let ready = readback_ready(pixels.as_mut_ptr(), capacity, &mut width, &mut height);
            if !ready || width == 0 || height == 0 {
                return;
            }
            let need = (width as usize) * (height as usize) * 4;
            if need > pixels.len() {
                return;
            }
            dump_shot_if_due(width, height, &pixels[..need]);
            (width, height, need)
        };
        let mut frame = FRAME.lock().unwrap();
        let mut pixels = READBACK.lock().unwrap();
        frame.0.clear();
        frame.0.extend_from_slice(&pixels[..need]);
        frame.1 = width;
        frame.2 = height;
    }
}

fn pace_frame() {
    let fps = crate::game_api::preferred_frame_rate() as f64;
    #[cfg(target_os = "android")]
    PREFERRED_FPS.store((fps as f32).to_bits(), Ordering::Relaxed);
    let interval_ns = if fps > 0.0 {
        (1.0 / fps * 1e9) as i64
    } else {
        0
    };
    if interval_ns <= 0 {
        NEXT_FRAME_TICKS.store(0, Ordering::Relaxed);
        return;
    }
    let planned = NEXT_FRAME_TICKS.load(Ordering::Relaxed);
    let now = PROCESS_START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_nanos() as i64;
    let next = if planned == 0 {
        now + interval_ns
    } else {
        std::cmp::max(now, planned + interval_ns)
    };
    if now < next {
        std::thread::sleep(std::time::Duration::from_nanos((next - now) as u64));
    }
    NEXT_FRAME_TICKS.store(next, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "C" fn dusk_host_frame() -> bool {
    if STOP.load(Ordering::Acquire) { return false; }
    pace_frame();
    if let Some(speedrun) = START_MODE.lock().unwrap().take() {
        crate::game_api::restore_mode(speedrun);
    }
    crate::game_api::sync_settings();
    let commands = std::mem::take(&mut *COMMANDS.lock().unwrap());
    for command in commands { command(); }
    EDITOR.publish(crate::editor::snapshot);
    ACHIEVEMENTS.publish(crate::game_api::achievements_snapshot);
    crate::mods::sync_game();
    let (pad, events, cancel, previous, action_pressed, action_available, mouse) = {
        let mut state = INPUTS.lock().unwrap();
        let pad = state.pad.sample();
        let previous = std::mem::replace(&mut state.last_buttons, pad.map_or(0, |p| p.button));
        (
            pad,
            std::mem::take(&mut state.gestures),
            std::mem::take(&mut state.cancel_pointer),
            previous,
            state.action_pressed,
            state.action_available,
            (std::mem::take(&mut state.mouse_dx), std::mem::take(&mut state.mouse_dy), state.mouse_active),
        )
    };
    crate::game_api::update_timer(pad.map_or(0, |p| p.button), previous);
    unsafe {
        ffi::mouse_motion(mouse.0, mouse.1, mouse.2);
        ffi::aurora_set_host_pad(pad.as_ref().map_or(std::ptr::null(), |pad| pad as *const _));
        let virtual_pads = *VIRTUAL_PADS.lock().unwrap();
        for port in 1..4 {
            match virtual_pads[port].as_ref() {
                Some(virtual_pad) => ffi::PADSetVirtualStatus(port as u32, virtual_pad as *const _),
                None => ffi::PADClearVirtualStatus(port as u32),
            }
        }
        if cancel {
            ffi::clear_camera();
            if ffi::menu_active() {
                ffi::menu_pointer(0., 0., 3, true, -1);
            }
        }
        for (position, phase) in events.pointer {
            ffi::menu_pointer(position.x, position.y, phase, true, -1);
        }
        if events.camera != glam::Vec2::ZERO {
            ffi::camera_delta(events.camera.x, events.camera.y);
        }
        for port in 0..4 {
            for action in 0..6 {
                let touch = port == 0 && matches!(action, 0 | 2 | 3) && events.actions & (1 << action) != 0;
                let pressed = action_pressed[port] & (1 << action) != 0 || touch;
                let available = action_available[port] & (1 << action) != 0 || touch;
                ffi::virtual_action(action, port as u32, pressed, available);
            }
        }
    }
    true
}

#[cfg(target_os = "android")]
pub static PREFERRED_FPS: AtomicU32 = AtomicU32::new(0);

static RUMBLE: Mutex<Option<(u16, u16, u32)>> = Mutex::new(None);

extern "C" fn rumble_callback(low: u16, high: u16, duration_ms: u16) {
    let duration = if duration_ms == 0 && (low != 0 || high != 0) {
        u16::MAX as u32
    } else {
        duration_ms as u32
    };
    *RUMBLE.lock().unwrap() = Some((low, high, duration));
}

pub fn take_rumble() -> Option<(u16, u16, u32)> {
    RUMBLE.lock().unwrap().take()
}

#[cfg(target_os = "android")]
fn dlsym_required(name: &str) -> *mut c_void {
    let symbol = std::ffi::CString::new(name).unwrap_or_default();
    unsafe { ffi::dlsym(std::ptr::null_mut(), symbol.as_ptr()) }
}

#[cfg(target_os = "android")]
fn register_sdl_natives(env: *mut jni::sys::JNIEnv, class: jni::sys::jclass, symbol: &str) {
    let setup = dlsym_required(symbol);
    if setup.is_null() {
        return;
    }
    let name = std::ffi::CString::new("nativeSetupJNI").unwrap();
    let signature = std::ffi::CString::new("()V").unwrap();
    let method = jni::sys::JNINativeMethod {
        name: name.as_ptr() as *mut _,
        signature: signature.as_ptr() as *mut _,
        fnPtr: setup as *mut c_void,
    };
    unsafe {
        let register = (**env).v1_1.RegisterNatives;
        let _ = register(env, class, &method, 1);
        let call: extern "C" fn(*mut jni::sys::JNIEnv, jni::sys::jclass) =
            std::mem::transmute(setup);
        call(env, class);
    }
    std::mem::forget((name, signature));
}

#[cfg(target_os = "android")]
fn load_class<'local>(
    env: &mut jni::Env<'local>,
    loader: &jni::objects::JObject<'_>,
    name: &str,
) -> Result<jni::objects::JClass<'local>, jni::errors::Error> {
    use jni::objects::{JClass, JValue};
    let name_value = env.new_string(name)?;
    let class = env
        .call_method(
            loader,
            jni::jni_str!("loadClass"),
            jni::jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name_value)],
        )?
        .l()?;
    Ok(unsafe { JClass::from_raw(env, class.as_raw() as jni::sys::jclass) })
}

#[cfg(target_os = "android")]
fn setup_sdl_jni() {
    let Ok(context) = std::panic::catch_unwind(ndk_context::android_context) else {
        return;
    };
    let vm = unsafe { jni::JavaVM::from_raw(context.vm() as *mut jni::sys::JavaVM) };
    let _ = vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
        use jni::objects::{JClass, JObject, JValue};
        use jni::sys::jobject;
        let activity = unsafe { JObject::from_raw(env, context.context() as jobject) };
        let loader = env
            .call_method(
                &activity,
                jni::jni_str!("getClassLoader"),
                jni::jni_sig!("()Ljava/lang/ClassLoader;"),
                &[],
            )?
            .l()?;
        let env_ptr = env.get_raw();
        if let Ok(sdl_init) = load_class(env, &loader, "dev.twilitrealm.duskhost.SdlInit") {
            let _ = env.call_static_method(
                &sdl_init,
                jni::jni_str!("setup"),
                jni::jni_sig!("()V"),
                &[],
            );
        }
        if let Ok(sdl_class) = load_class(env, &loader, "org.libsdl.app.SDL") {
            let _ = env.call_static_method(
                &sdl_class,
                jni::jni_str!("setContext"),
                jni::jni_sig!("(Landroid/app/Activity;)V"),
                &[JValue::Object(&activity)],
            );
        }
        if let Ok(sdl_activity) = load_class(env, &loader, "org.libsdl.app.SDLActivity") {
            register_sdl_natives(
                env_ptr,
                sdl_activity.as_raw() as jni::sys::jclass,
                "Java_org_libsdl_app_SDLActivity_nativeSetupJNI",
            );
        }
        for manager in [
            "org.libsdl.app.SDLControllerManager",
            "org.libsdl.app.SDLAudioManager",
        ] {
            if let Ok(class) = load_class(env, &loader, manager) {
                let symbol = format!(
                    "Java_{}_nativeSetupJNI",
                    manager.replace('.', "_")
                );
                register_sdl_natives(
                    env_ptr,
                    class.as_raw() as jni::sys::jclass,
                    &symbol,
                );
                let _ = env.call_static_method(
                    &class,
                    jni::jni_str!("initialize"),
                    jni::jni_sig!("()V"),
                    &[],
                );
            }
        }
        let ready = dlsym_required("SDL_SetMainReady");
        if !ready.is_null() {
            let call: extern "C" fn() = unsafe { std::mem::transmute(ready) };
            call();
        }
        Ok(())
    });
}

pub fn init(width: u32, height: u32, disc: &std::path::Path) {
    {
        let thread = GAME_THREAD.lock().unwrap();
        if thread.is_some() {
            return;
        }
    }
    let config = crate::preferences::snapshot();
    let disc = disc.to_string_lossy().into_owned();
    FINISHED.store(false, Ordering::Release);
    STOP.store(false, Ordering::Release);
    RETURN_AFTER_RESET.store(false, Ordering::Release);
    NEXT_FRAME_TICKS.store(0, Ordering::Relaxed);
    *INPUTS.lock().unwrap() = Inputs::default();
    *START_MODE.lock().unwrap() = Some(config["game.speedrunMode"] == true
        && config["game.lastSelectedGameModeId"] == "vanilla_speedrun");
    controls::reset();
    #[cfg(target_os = "android")]
    setup_sdl_jni();
    set_env("DUSK_CORE_HIDDEN", "1");
    set_env("DUSK_HOST_HIDDEN", "1");
    unsafe {
        ffi::aurora_set_host_rumble(rumble_callback);
    }
    crate::game_api::audio_set_host_audio(true);
    let width = if width > 0 { width } else { 640 };
    let height = if height > 0 { height } else { 360 };
    *SIZE.lock().unwrap() = (width, height);
    unsafe { ffi::aurora_set_frame_callback(frame_callback) };
    #[cfg(feature = "recko-shared")]
    recko_gxapi::cabi::recko_gx_set_mem1_provider(mem1_info);
    let handle = std::thread::spawn(move || {
        let backend = std::env::var("DUSK_CORE_BACKEND")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| config["backend.graphicsBackend"].as_str().unwrap_or("auto").into());
        let args = [
            "dusklight".to_string(),
            "--backend".to_string(),
            backend,
            "--cvar".to_string(),
            "video.rememberWindowSize=true".to_string(),
            "--cvar".to_string(),
            format!("video.lastWindowWidth={width}"),
            "--cvar".to_string(),
            format!("video.lastWindowHeight={height}"),
            "--dvd".into(),
            disc,
        ];
        let mut strings = args.map(|arg| std::ffi::CString::new(arg).unwrap().into_bytes_with_nul());
        let mut argv: Vec<*mut c_char> = strings.iter_mut().map(|arg| arg.as_mut_ptr().cast()).collect();
        argv.push(std::ptr::null_mut());
        unsafe { ffi::game_main(strings.len() as i32, argv.as_ptr()) };
        crate::mods::shutdown_game();
        FINISHED.store(true, Ordering::Release);
    });
    *GAME_THREAD.lock().unwrap() = Some(handle);
}

pub fn pause(paused: bool) {
    unsafe { ffi::aurora_set_host_paused(paused) };
}

pub fn gyro(angular_velocity: glam::Vec3) {
    let data = [angular_velocity.x, angular_velocity.y, angular_velocity.z];
    unsafe { ffi::aurora_set_sensor_sample(SENSOR_GYRO, data.as_ptr()) };
}

pub fn accel(acceleration: glam::Vec3) {
    let data = [acceleration.x, acceleration.y, acceleration.z];
    unsafe { ffi::aurora_set_sensor_sample(SENSOR_ACCEL, data.as_ptr()) };
}

pub fn resize(width: u32, height: u32) {
    if width == 0 || height == 0 {
        return;
    }
    *SIZE.lock().unwrap() = (width, height);
    unsafe { ffi::aurora_set_window_size(width, height) };
}

pub fn set_safe_insets(left: i32, top: i32, right: i32, bottom: i32) {
    let mut context = TOUCH_CONTEXT.lock().unwrap();
    context.top = top.max(0) as f32;
    context.bottom = bottom.max(0) as f32;
    drop(context);
    unsafe { ffi::aurora_set_safe_insets(left, top, right, bottom) };
}

pub fn size() -> (u32, u32) {
    *SIZE.lock().unwrap()
}

pub fn frame_size() -> (u32, u32) {
    let frame = FRAME.lock().unwrap();
    (frame.1, frame.2)
}

pub fn frame_into(out: &mut [u8], width: u32, height: u32) {
    let frame = FRAME.lock().unwrap();
    let (pixels, frame_width, frame_height) = (&frame.0, frame.1, frame.2);
    if width < frame_width || height < frame_height || frame_width == 0 || frame_height == 0 {
        return;
    }
    let need = (frame_width as usize) * (frame_height as usize) * 4;
    if pixels.len() < need || out.len() < (width as usize) * (height as usize) * 4 {
        return;
    }
    if frame_width == width && frame_height == height {
        out[..need].copy_from_slice(&pixels[..need]);
        return;
    }
    let src_stride = (frame_width * 4) as usize;
    let dst_stride = (width * 4) as usize;
    for y in 0..height {
        let sy = (y * frame_height / height) as usize;
        let src_row = &pixels[sy * src_stride..(sy + 1) * src_stride];
        let dst_row = &mut out[(y as usize) * dst_stride..(y as usize + 1) * dst_stride];
        for x in 0..width {
            let sx = (x * frame_width / width) as usize;
            dst_row[(x as usize) * 4..(x as usize) * 4 + 4]
                .copy_from_slice(&src_row[sx * 4..sx * 4 + 4]);
        }
    }
}

pub fn finished() -> bool {
    FINISHED.load(Ordering::Acquire)
}

pub fn shutdown() {
    let handle = GAME_THREAD.lock().unwrap().take();
    if let Some(handle) = handle {
        if !finished() {
            STOP.store(true, Ordering::Release);
            pause(false);
        }
        let _ = handle.join();
        COMMANDS.lock().unwrap().clear();
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_dev_twilitrealm_duskhost_SdlInit_setup(
    env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
) {
    let on_load = dlsym_required("JNI_OnLoad");
    if on_load.is_null() || env.is_null() {
        return;
    }
    let mut vm: *mut jni::sys::JavaVM = std::ptr::null_mut();
    let get_vm = unsafe { (**env).v1_1.GetJavaVM };
    if get_vm(env, &mut vm) != jni::sys::JNI_OK || vm.is_null() {
        return;
    }
    let call: extern "C" fn(*mut jni::sys::JavaVM, *mut c_void) -> i32 =
        std::mem::transmute(on_load);
    call(vm, std::ptr::null_mut());
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_dev_twilitrealm_duskhost_DuskCoreActivity_duskCoreSetSensorOrientation(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    natural: i32,
    current: i32,
) {
    unsafe { ffi::aurora_set_sensor_orientation(natural, current) };
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_dev_twilitrealm_duskhost_DuskCoreActivity_nativeSetSafeInsets(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    set_safe_insets(left, top, right, bottom);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_dev_twilitrealm_duskhost_DuskCoreActivity_nativeSetPaused(
    env: *mut jni::sys::JNIEnv,
    class: jni::sys::jclass,
    paused: i32,
) {
    console_host::audio::set_paused(paused != 0);
    if paused != 0 {
        console_host::android::clear();
        rlobkit_app_events::vibrator::stop();
        *RUMBLE.lock().unwrap() = None;
        *INPUTS.lock().unwrap() = Inputs::default();
        *VIRTUAL_PADS.lock().unwrap() = [None; 4];
    }
    let symbol = if paused != 0 {
        "Java_org_libsdl_app_SDLActivity_nativePause"
    } else {
        "Java_org_libsdl_app_SDLActivity_nativeResume"
    };
    let native = dlsym_required(symbol);
    if !native.is_null() {
        let call: extern "C" fn(*mut jni::sys::JNIEnv, jni::sys::jclass) =
            std::mem::transmute(native);
        call(env, class);
    }
    pause(paused != 0);
}

fn readback_ready(dst: *mut u8, capacity: u32, width: *mut u32, height: *mut u32) -> bool {
    static RECKO_READBACK: OnceLock<usize> = OnceLock::new();
    let recko_fn = *RECKO_READBACK.get_or_init(|| {
        let symbol = std::ffi::CString::new("recko_gx_readback_rgba8").unwrap();
        unsafe { ffi::dlsym(std::ptr::null_mut(), symbol.as_ptr()) as usize }
    });
    if recko_fn != 0 {
        let call: unsafe extern "C" fn(*mut u8, u32, *mut u32, *mut u32) -> i32 =
            unsafe { std::mem::transmute(recko_fn) };
        if unsafe { call(dst, capacity, width, height) } == 0 {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(6));
        return true;
    }
    unsafe { ffi::aurora_read_swapchain_rgba8(dst, capacity, width, height) }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GxRenderModeObjMirror {
    pub vi_tvmode: u32,
    pub fb_width: u16,
    pub efb_height: u16,
    pub xfb_height: u16,
    pub vi_x_origin: u16,
    pub vi_y_origin: u16,
    pub vi_width: u16,
    pub vi_height: u16,
    pub xfb_mode: u32,
    pub field_rendering: u8,
    pub aa: u8,
    pub _pad: [u8; 6],
    pub sample_pattern: [[u8; 2]; 12],
    pub vfilter: [u8; 7],
    pub _pad2: u8,
}
const _: () = assert!(std::mem::size_of::<GxRenderModeObjMirror>() == 64);
const _: () = assert!(std::mem::offset_of!(GxRenderModeObjMirror, sample_pattern) == 32);
const _: () = assert!(std::mem::offset_of!(GxRenderModeObjMirror, vfilter) == 56);

const SAMPLE_PATTERN: [[u8; 2]; 12] = [[6, 6], [6, 6], [6, 6], [6, 6], [6, 6], [6, 6], [6, 6], [6, 6], [6, 6], [6, 6], [6, 6], [6, 6]];

#[unsafe(no_mangle)]
pub static mut GXNtsc480IntDf: GxRenderModeObjMirror = GxRenderModeObjMirror {
    vi_tvmode: 0,
    fb_width: 640,
    efb_height: 480,
    xfb_height: 480,
    vi_x_origin: 40,
    vi_y_origin: 0,
    vi_width: 640,
    vi_height: 480,
    xfb_mode: 1,
    field_rendering: 0,
    aa: 0,
    _pad: [0; 6],
    sample_pattern: SAMPLE_PATTERN,
    vfilter: [8, 8, 10, 12, 10, 8, 8],
    _pad2: 0,
};

#[unsafe(no_mangle)]
pub static mut GXNtsc480Int: GxRenderModeObjMirror = GxRenderModeObjMirror {
    vi_tvmode: 0,
    fb_width: 640,
    efb_height: 480,
    xfb_height: 480,
    vi_x_origin: 40,
    vi_y_origin: 0,
    vi_width: 640,
    vi_height: 480,
    xfb_mode: 1,
    field_rendering: 0,
    aa: 0,
    _pad: [0; 6],
    sample_pattern: SAMPLE_PATTERN,
    vfilter: [0, 0, 21, 22, 21, 0, 0],
    _pad2: 0,
};

#[unsafe(export_name = "_ZN6aurora2gx8copy_texEPKvb")]
pub extern "C" fn aurora_gx_copy_tex_stub(_tex: *const c_void, _instant: bool) {}


