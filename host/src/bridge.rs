//! Direct linkage to the game library (`libdusklight_game.so`).
//!
//! The game thread, frame pacing, touch queue, pad/key injection, sensors,
//! rumble and frame readback that used to live in the C++ bridge now live
//! here. The game side only exposes small `extern "C"` producers from the
//! subsystems that own the data (settings, prelaunch, mods, editor labels,
//! audio, presentation, save invalidation).

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::abi::HostInput;

pub mod ffi {
    use super::c_void;

    #[link(name = "dl")]
    unsafe extern "C" {
        pub fn dlsym(handle: *mut c_void, symbol: *const std::ffi::c_char) -> *mut c_void;
    }

    unsafe extern "C" {
        pub fn aurora_set_frame_callback(callback: extern "C" fn());
        pub fn SDL_PushEvent(event: *const u8) -> bool;
        pub fn SDL_GetKeyFromScancode(scancode: i32, modstate: u16, key_event: bool) -> i32;
        pub fn SDL_GetModState() -> u16;

        pub fn dusk_host_run_game(argc: i32, argv: *const *mut std::ffi::c_char) -> i32;
        pub fn dusk_host_request_stop();
        pub fn dusk_host_configured_fb_size(width: *mut u32, height: *mut u32);
        pub fn dusk_host_dispatch_sdl_events(events: *const u8, count: u32);
        pub fn dusk_host_set_pad(
            buttons: u32,
            stick_x: i32,
            stick_y: i32,
            cstick_x: i32,
            cstick_y: i32,
            trigger_l: u32,
            trigger_r: u32,
            focused: u8,
        );
        pub fn dusk_host_set_rumble_callback(callback: extern "C" fn(u16, u16, u16));
        pub fn dusk_host_set_sensor_sample(sensor_type: i32, data: *const f32);
        pub fn dusk_host_set_sensor_orientation(natural_quarters: i32, current_quarters: i32);
        pub fn dusk_host_set_window_size(width: u32, height: u32);
        pub fn dusk_host_set_paused(paused: i32);
        pub fn dusk_host_set_safe_insets(left: i32, top: i32, right: i32, bottom: i32);
        pub fn dusk_host_render_size(width: *mut u32, height: *mut u32);
        pub fn dusk_host_readback_rgba8(
            dst: *mut u8,
            capacity: u32,
            width: *mut u32,
            height: *mut u32,
        ) -> bool;

        pub fn dusk_prelaunch_apply_disc_result();

        pub fn dusk_core_audio_fill(out: *mut f32, frames: u32, channels: u32);
        pub fn dusk_core_audio_channels() -> i32;
        pub fn dusk_audio_set_host_audio(enabled: bool);
        pub fn dusk_core_preferred_frame_rate() -> f32;

        pub fn dusk_core_touch_snapshot(out: *mut crate::touch::TouchSnapshot) -> bool;
        pub fn dusk_core_touch_icon(
            which: u32,
            dst: *mut u8,
            cap: u32,
            width: *mut u32,
            height: *mut u32,
            rev: *mut u64,
        ) -> bool;
        pub fn dusk_core_touch_layout_begin();
        pub fn dusk_core_touch_layout_get_all(
            out: *mut crate::touch::TouchLayoutEntry,
            cap: u32,
        ) -> u32;
        pub fn dusk_core_touch_layout_set(
            index: u32,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            scale: f32,
            anchor: i32,
        ) -> bool;
        pub fn dusk_core_touch_layout_commit();
        pub fn dusk_core_touch_layout_cancel();
        pub fn dusk_core_touch_layout_reset_working() -> bool;

        pub fn dusk_settings_snapshot(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_settings_set(name: *const u8, json_text: *const u8) -> bool;
        pub fn dusk_settings_save();
        pub fn dusk_restore_window_size();
        pub fn dusk_open_data_path() -> bool;
        pub fn dusk_speedrun_active() -> bool;

        pub fn dusk_prelaunch_info(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_prelaunch_set_disc(path: *const u8) -> bool;
        pub fn dusk_prelaunch_cycle_mode(delta: i32) -> bool;
        pub fn dusk_prelaunch_confirm_mismatch() -> bool;
        pub fn dusk_prelaunch_try_play() -> i32;

        pub fn dusk_mods_snapshot(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_mod_set_enabled(id: *const u8, enabled: bool);
        pub fn dusk_mod_uninstall(id: *const u8) -> bool;
        pub fn dusk_mod_install(path: *const u8) -> bool;
        pub fn dusk_mod_reload(id: *const u8) -> bool;
        pub fn dusk_queue_action(key: *const u8, action: i32);

        pub fn dusk_catalog_fetch(search: *const u8, category: *const u8, sort: i32, page: i32);
        pub fn dusk_catalog_poll(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_catalog_detail(id: *const u8);
        pub fn dusk_catalog_detail_poll(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_catalog_install() -> bool;

        pub fn dusk_console_exec(cmd: *const u8, buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_console_history(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_logs_tail(count: i32, buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_logs_clear();

        pub fn dusk_warp_stages(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_warp_go(file: *const u8, point: i32, room: i32, layer: i32) -> bool;

        pub fn dusk_binds_snapshot(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_bind_set(port: i32, action: i32, value: i32) -> bool;
        pub fn dusk_bind_clear_port(port: i32) -> bool;

        pub fn dusk_toasts_snapshot(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_achievements_snapshot(buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_achievement_clear(key: *const u8) -> bool;
        pub fn dusk_achievements_clear();

        pub fn dusk_reset_game() -> bool;
        pub fn dusk_reset_to_prelaunch();
        pub fn dusk_quit_game();
        pub fn dusk_reset_run() -> bool;

        pub fn dusk_sentry_available() -> bool;
        pub fn dusk_sentry_get() -> i32;
        pub fn dusk_sentry_set(enabled: bool);

        pub fn dusk_editor_stage_label(file: *const u8, internal: bool, buf: *mut u8, cap: u32) -> u32;
        pub fn dusk_editor_set_clothes(value: u8);

        pub fn dusk_saves_card_idle() -> bool;
        pub fn dusk_saves_invalidate_save(save_name: *const u8);
        pub fn dusk_mod_version(id: *const u8, buf: *mut u8, cap: u32) -> u32;
    }

    unsafe extern "C" {
        pub static MEM1Start: *mut u8;
        pub static MEM1End: *mut u8;
    }
}

const EVENT_KEY_DOWN: u32 = 0x300;
const EVENT_KEY_UP: u32 = 0x301;
const EVENT_FINGER_DOWN: u32 = 0x700;
const EVENT_FINGER_UP: u32 = 0x701;
const EVENT_FINGER_MOTION: u32 = 0x702;
const EVENT_FINGER_CANCELED: u32 = 0x703;
const SENSOR_ACCEL: i32 = 1;
const SENSOR_GYRO: i32 = 2;

static GAME_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static FINISHED: AtomicBool = AtomicBool::new(false);
static SIZE: Mutex<(u32, u32)> = Mutex::new((1, 1));
static FRAME: Mutex<(Vec<u8>, u32, u32)> = Mutex::new((Vec::new(), 0, 0));
static READBACK: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static TOUCH_QUEUE: Mutex<Vec<[u8; 128]>> = Mutex::new(Vec::new());
static NEXT_FRAME_TICKS: AtomicI64 = AtomicI64::new(0);
static SHOT_FRAMES: AtomicU32 = AtomicU32::new(0);
static SHOT_CONFIG: OnceLock<(Option<String>, u32)> = OnceLock::new();
static KEYS_HELD: Mutex<[bool; 9]> = Mutex::new([false; 9]);
static PROCESS_START: OnceLock<std::time::Instant> = OnceLock::new();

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
    unsafe { ffi::dusk_prelaunch_apply_disc_result() };
    #[cfg(feature = "recko-shared")]
    {
        let (mut width, mut height) = (0u32, 0u32);
        unsafe { ffi::dusk_host_configured_fb_size(&mut width, &mut height) };
        recko_gxapi::cabi::recko_gx_present(width, height);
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
            let ready = unsafe {
                ffi::dusk_host_readback_rgba8(
                    pixels.as_mut_ptr(),
                    capacity,
                    &mut width,
                    &mut height,
                )
            };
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
    let fps = unsafe { ffi::dusk_core_preferred_frame_rate() } as f64;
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

/// Called by the game loop once per frame (the Aurora window loop in the
/// game library resolves this symbol). Owns frame pacing and touch draining.
#[unsafe(no_mangle)]
pub extern "C" fn dusk_drain_host_touches() {
    pace_frame();
    let pending: Vec<[u8; 128]> = {
        let mut queue = TOUCH_QUEUE.lock().unwrap();
        std::mem::take(&mut *queue)
    };
    unsafe {
        ffi::dusk_host_dispatch_sdl_events(
            pending.as_ptr() as *const u8,
            pending.len() as u32,
        );
    }
}

fn inject_key(scancode: u32, down: bool) {
    let mut event = [0u8; 128];
    let event_type = if down { EVENT_KEY_DOWN } else { EVENT_KEY_UP };
    event[0..4].copy_from_slice(&event_type.to_ne_bytes());
    let key = unsafe {
        ffi::SDL_GetKeyFromScancode(scancode as i32, ffi::SDL_GetModState(), true)
    };
    event[24..28].copy_from_slice(&(scancode as i32).to_ne_bytes());
    event[28..32].copy_from_slice(&key.to_ne_bytes());
    event[36] = down as u8;
    unsafe { ffi::SDL_PushEvent(event.as_ptr()) };
}

fn inject_keys(input: &HostInput) {
    const MAPPINGS: [(u32, u32); 9] = [
        (crate::abi::BUTTON_A, 44),
        (crate::abi::BUTTON_B, 5),
        (crate::abi::BUTTON_X, 27),
        (crate::abi::BUTTON_Y, 28),
        (crate::abi::BUTTON_START, 40),
        (crate::abi::BUTTON_DUP, 82),
        (crate::abi::BUTTON_DDOWN, 81),
        (crate::abi::BUTTON_DLEFT, 80),
        (crate::abi::BUTTON_DRIGHT, 79),
    ];
    let mut held = KEYS_HELD.lock().unwrap();
    for (index, (bit, scancode)) in MAPPINGS.iter().enumerate() {
        let is_held = input.focused != 0 && (input.buttons & bit) != 0;
        if held[index] != is_held {
            held[index] = is_held;
            inject_key(*scancode, is_held);
        }
    }
}

extern "C" fn rumble_callback(low_freq: u16, high_freq: u16, duration_ms: u16) {
    #[cfg(target_os = "android")]
    android_vibrate(low_freq, high_freq, duration_ms);
    #[cfg(not(target_os = "android"))]
    let _ = (low_freq, high_freq, duration_ms);
}

#[cfg(target_os = "android")]
fn android_vibrate(low_freq: u16, high_freq: u16, duration_ms: u16) {
    let strength = (low_freq as f32 * 0.6 + high_freq as f32 * 0.4) / 65535.0;
    let amplitude = (strength * 255.0 + 0.5) as i32;
    log::info!("DUSK_HAPTICS rumble {duration_ms} ms amp {amplitude}");
    let Ok(context) = std::panic::catch_unwind(ndk_context::android_context) else {
        return;
    };
    let vm = unsafe { jni::JavaVM::from_raw(context.vm() as *mut jni::sys::JavaVM) };
    let _ = vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
        use jni::objects::{JObject, JValue};
        use jni::sys::jobject;
        let activity = unsafe { JObject::from_raw(env, context.context() as jobject) };
        let service = env.new_string("vibrator")?;
        let vibrator = env
            .call_method(
                &activity,
                jni::jni_str!("getSystemService"),
                jni::jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                &[JValue::Object(&service)],
            )?
            .l()?;
        if vibrator.as_raw().is_null() {
            log::warn!("DUSK_HAPTICS no vibrator service");
            return Ok(());
        }
        if duration_ms == 0 || amplitude < 1 {
            env.call_method(&vibrator, jni::jni_str!("cancel"), jni::jni_sig!("()V"), &[])?;
            return Ok(());
        }
        let effect_class = {
            let env_ptr = env.get_raw();
            let class_name = std::ffi::CString::new("android/os/VibrationEffect").unwrap();
            let class_ptr = unsafe { ((**env_ptr).v1_1.FindClass)(env_ptr, class_name.as_ptr()) };
            if class_ptr.is_null() {
                unsafe { ((**env_ptr).v1_1.ExceptionClear)(env_ptr) };
                return Ok(());
            }
            unsafe { jni::objects::JClass::from_raw(env, class_ptr) }
        };
        let effect = env
            .call_static_method(
                &effect_class,
                jni::jni_str!("createOneShot"),
                jni::jni_sig!("(JI)Landroid/os/VibrationEffect;"),
                &[JValue::Long(duration_ms as i64), JValue::Int(amplitude)],
            )?
            .l()?;
        env.call_method(
            &vibrator,
            jni::jni_str!("vibrate"),
            jni::jni_sig!("(Landroid/os/VibrationEffect;)V"),
            &[JValue::Object(&effect)],
        )?;
        Ok(())
    });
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

pub fn init(width: u32, height: u32) {
    {
        let thread = GAME_THREAD.lock().unwrap();
        if thread.is_some() {
            return;
        }
    }
    #[cfg(target_os = "android")]
    setup_sdl_jni();
    set_env("DUSK_CORE_HIDDEN", "1");
    set_env("DUSK_HOST_HIDDEN", "1");
    unsafe {
        ffi::dusk_host_set_rumble_callback(rumble_callback);
        ffi::dusk_audio_set_host_audio(true);
    }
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
            .unwrap_or_else(|| "auto".to_string());
        let mut args: Vec<String> = vec![
            "dusklight".to_string(),
            "--backend".to_string(),
            backend,
            "--cvar".to_string(),
            "video.rememberWindowSize=true".to_string(),
            "--cvar".to_string(),
            format!("video.lastWindowWidth={width}"),
            "--cvar".to_string(),
            format!("video.lastWindowHeight={height}"),
        ];
        if let Ok(disc) = std::env::var("DUSK_DISC_PATH") {
            if !disc.is_empty() {
                args.push("--dvd".to_string());
                args.push(disc);
            }
        }
        #[allow(clippy::needless_range_loop)]
        let mut argv: Vec<*mut c_char> = args
            .iter_mut()
            .map(|arg| arg.as_mut_ptr() as *mut c_char)
            .collect();
        unsafe { ffi::dusk_host_run_game(argv.len() as i32, argv.as_mut_ptr()) };
        FINISHED.store(true, Ordering::Release);
    });
    *GAME_THREAD.lock().unwrap() = Some(handle);
}

pub fn tick(input: &HostInput) {
    unsafe {
        ffi::dusk_host_set_pad(
            input.buttons,
            input.stick_x as i32,
            input.stick_y as i32,
            input.cstick_x as i32,
            input.cstick_y as i32,
            input.trigger_l as u32,
            input.trigger_r as u32,
            input.focused,
        );
    }
    inject_keys(input);
}

pub fn touch(id: u64, phase: u32, x: f32, y: f32) {
    let mut event = [0u8; 128];
    let event_type = match phase {
        0 => EVENT_FINGER_DOWN,
        1 => EVENT_FINGER_MOTION,
        2 => EVENT_FINGER_UP,
        _ => EVENT_FINGER_CANCELED,
    };
    event[0..4].copy_from_slice(&event_type.to_ne_bytes());
    event[16..24].copy_from_slice(&0u64.to_ne_bytes());
    event[24..32].copy_from_slice(&id.to_ne_bytes());
    event[32..36].copy_from_slice(&x.to_ne_bytes());
    event[36..40].copy_from_slice(&y.to_ne_bytes());
    event[48..52].copy_from_slice(&1.0f32.to_ne_bytes());
    TOUCH_QUEUE.lock().unwrap().push(event);
}

pub fn push_key(scancode: u32, down: bool) {
    inject_key(scancode, down);
}

pub fn pause(paused: bool) {
    unsafe { ffi::dusk_host_set_paused(paused as i32) };
}

pub fn gyro(angular_velocity: glam::Vec3) {
    let data = [angular_velocity.x, angular_velocity.y, angular_velocity.z];
    unsafe { ffi::dusk_host_set_sensor_sample(SENSOR_GYRO, data.as_ptr()) };
}

pub fn accel(acceleration: glam::Vec3) {
    let data = [acceleration.x, acceleration.y, acceleration.z];
    unsafe { ffi::dusk_host_set_sensor_sample(SENSOR_ACCEL, data.as_ptr()) };
}

pub fn resize(width: u32, height: u32) {
    if width == 0 || height == 0 {
        return;
    }
    *SIZE.lock().unwrap() = (width, height);
    unsafe { ffi::dusk_host_set_window_size(width, height) };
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
            unsafe { ffi::dusk_host_request_stop() };
        }
        let _ = handle.join();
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
    unsafe { ffi::dusk_host_set_sensor_orientation(natural, current) };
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
    unsafe { ffi::dusk_host_set_safe_insets(left, top, right, bottom) };
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_dev_twilitrealm_duskhost_DuskCoreActivity_nativeSetPaused(
    env: *mut jni::sys::JNIEnv,
    class: jni::sys::jclass,
    paused: i32,
) {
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

// Kept referenced so the C string / c_void imports stay used on non-Android
// builds where the JNI exports above are compiled out.
#[allow(dead_code)]
fn _unused(_: *const c_char, _: *const c_void) {}
