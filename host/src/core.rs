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
    fn touch_snapshot(&self) -> Option<crate::touch::TouchSnapshot> { None }
    fn touch_icon(&self, _which: u32) -> Option<(u64, u32, u32, Vec<u8>)> { None }
    fn touch_layout_begin(&self) {}
    fn touch_layout_all(&self) -> Vec<crate::touch::TouchLayoutEntry> { Vec::new() }
    fn touch_layout_set(&self, _index: u32, _entry: &crate::touch::TouchLayoutEntry) {}
    fn touch_layout_commit(&self) {}
    fn touch_layout_cancel(&self) {}
    fn touch_layout_reset_working(&self) {}
    fn settings_snapshot(&self) -> Option<serde_json::Value> { None }
    fn settings_set(&self, _name: &str, _value: &serde_json::Value) -> bool { false }
    fn settings_save(&self) {}
    fn prelaunch_info(&self) -> Option<serde_json::Value> { None }
    fn prelaunch_set_disc(&self, _path: &str) -> bool { false }
    fn prelaunch_cycle_mode(&self, _delta: i32) -> bool { false }
    fn prelaunch_confirm_mismatch(&self) -> bool { false }
    fn prelaunch_try_play(&self) -> i32 { 0 }
    fn reset_run(&self) {}
    fn mods_snapshot(&self) -> Option<serde_json::Value> { None }
    fn mod_set_enabled(&self, _id: &str, _on: bool) {}
    fn mod_uninstall(&self, _id: &str) {}
    fn mod_install(&self, _path: &str) {}
    fn mod_reload(&self, _id: &str) {}
    fn queue_action(&self, _key: &str, _action: i32) {}
    fn catalog_fetch(&self, _search: &str, _category: &str, _sort: i32, _page: i32) {}
    fn catalog_poll(&self) -> Option<serde_json::Value> { None }
    fn catalog_detail_start(&self, _id: &str) {}
    fn catalog_detail_poll(&self) -> Option<serde_json::Value> { None }
    fn catalog_install(&self) -> bool { false }
    fn console_exec(&self, _cmd: &str) -> Vec<String> { Vec::new() }
    fn console_history(&self) -> Vec<String> { Vec::new() }
    fn logs_tail(&self, _count: i32) -> Option<serde_json::Value> { None }
    fn logs_clear(&self) {}
    fn saves_snapshot(&self) -> Option<serde_json::Value> { None }
    fn save_delete(&self, _name: &str) -> Option<serde_json::Value> { None }
    fn save_export(&self, _name: &str, _include_mods: bool, _dest: &str) -> Option<serde_json::Value> { None }
    fn save_import(&self, _name: &str, _src: &str, _mod_action: i32) -> Option<serde_json::Value> { None }
    fn save_backup_create(&self, _name: &str) -> Option<serde_json::Value> { None }
    fn save_backups(&self, _name: &str) -> Option<serde_json::Value> { None }
    fn save_backup_restore(&self, _name: &str, _path: &str) -> Option<serde_json::Value> { None }
    fn save_backup_delete(&self, _name: &str, _path: &str) -> Option<serde_json::Value> { None }
    fn warp_stages(&self) -> Option<serde_json::Value> { None }
    fn warp_go(&self, _file: &str, _point: i32, _room: i32, _layer: i32) -> bool { false }
    fn binds_snapshot(&self) -> Option<serde_json::Value> { None }
    fn bind_set(&self, _port: i32, _action: i32, _value: i32) -> bool { false }
    fn bind_clear_port(&self, _port: i32) -> bool { false }
    fn toasts_snapshot(&self) -> Option<serde_json::Value> { None }
    fn achievements_snapshot(&self) -> Option<serde_json::Value> { None }
    fn achievement_clear(&self, _key: &str) {}
    fn achievements_clear(&self) {}
    fn speedrun_active(&self) -> bool { false }
    fn reset_game(&self) -> bool { false }
    fn reset_to_prelaunch(&self) {}
    fn quit_game(&self) {}
    fn sentry_available(&self) -> bool { false }
    fn sentry_get(&self) -> i32 { -1 }
    fn sentry_set(&self, _on: bool) {}
    fn editor_snapshot(&self) -> Option<serde_json::Value> { None }
    fn editor_set_string(&self, _key: &str, _value: &str) -> bool { false }
    fn editor_set_number(&self, _key: &str, _value: i64) -> bool { false }
    fn editor_set_bool(&self, _key: &str, _value: bool) -> bool { false }
    fn editor_toggle_group(&self, _group: &str, _index: i32, _on: bool) -> bool { false }
    fn editor_item_bit(&self, _item_id: i32, _on: bool) -> bool { false }
    fn editor_items_all(&self, _owned: bool) {}
    fn editor_bug_toggle(&self, _species: i32, _field: i32, _on: bool) -> bool { false }
    fn call_unit_str(&self, _sym: &[u8], _arg: &str) {}
    fn open_data_path(&self) {}
    fn restore_window_size(&self) {}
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

    fn touch_snapshot(&self) -> Option<crate::touch::TouchSnapshot> {
        type Fn = unsafe extern "C" fn(*mut crate::touch::TouchSnapshot) -> bool;
        let get = unsafe { self._library.get::<Fn>(b"dusk_core_touch_snapshot\0").ok()? };
        let mut snapshot = crate::touch::TouchSnapshot::default();
        if unsafe { get(&mut snapshot) } {
            Some(snapshot)
        } else {
            None
        }
    }

    fn touch_icon(&self, which: u32) -> Option<(u64, u32, u32, Vec<u8>)> {
        type Fn = unsafe extern "C" fn(u32, *mut u8, u32, *mut u32, *mut u32, *mut u64) -> bool;
        let get = unsafe { self._library.get::<Fn>(b"dusk_core_touch_icon\0").ok()? };
        let (mut w, mut h, mut rev) = (0u32, 0u32, 0u64);
        let _ = unsafe { get(which, std::ptr::null_mut(), 0, &mut w, &mut h, &mut rev) };
        if w == 0 || h == 0 {
            return None;
        }
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        if unsafe { get(which, pixels.as_mut_ptr(), pixels.len() as u32, &mut w, &mut h, &mut rev) } {
            Some((rev, w, h, pixels))
        } else {
            None
        }
    }

    fn touch_layout_begin(&self) {
        if let Ok(get) = unsafe {
            self._library
                .get::<unsafe extern "C" fn()>(b"dusk_core_touch_layout_begin\0")
        } {
            unsafe { get() };
        }
    }

    fn touch_layout_all(&self) -> Vec<crate::touch::TouchLayoutEntry> {
        let Ok(get) = (unsafe {
            self._library.get::<unsafe extern "C" fn(*mut crate::touch::TouchLayoutEntry, u32) -> u32>(
                b"dusk_core_touch_layout_get_all\0",
            )
        }) else {
            return Vec::new();
        };
        let count = unsafe { get(std::ptr::null_mut(), 0) } as usize;
        let mut entries = vec![crate::touch::TouchLayoutEntry::default(); count];
        let filled = unsafe { get(entries.as_mut_ptr(), count as u32) } as usize;
        entries.truncate(filled.min(count));
        entries
    }

    fn touch_layout_set(&self, index: u32, entry: &crate::touch::TouchLayoutEntry) {
        if let Ok(get) = unsafe {
            self._library.get::<unsafe extern "C" fn(u32, f32, f32, f32, f32, f32, i32) -> bool>(
                b"dusk_core_touch_layout_set\0",
            )
        } {
            let _ = unsafe { get(index, entry.x, entry.y, entry.w, entry.h, entry.scale, entry.anchor) };
        }
    }

    fn touch_layout_commit(&self) {
        if let Ok(get) = unsafe {
            self._library
                .get::<unsafe extern "C" fn()>(b"dusk_core_touch_layout_commit\0")
        } {
            unsafe { get() };
        }
    }

    fn touch_layout_cancel(&self) {
        if let Ok(get) = unsafe {
            self._library
                .get::<unsafe extern "C" fn()>(b"dusk_core_touch_layout_cancel\0")
        } {
            unsafe { get() };
        }
    }

    fn touch_layout_reset_working(&self) {
        if let Ok(get) = unsafe {
            self._library
                .get::<unsafe extern "C" fn() -> bool>(b"dusk_core_touch_layout_reset_working\0")
        } {
            let _ = unsafe { get() };
        }
    }

    fn json_call(&self, sym: &[u8]) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(*mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(sym).ok()? };
        let need = unsafe { get(std::ptr::null_mut(), 0) } as usize;
        let mut buf = vec![0u8; need + 1];
        let written = unsafe { get(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf.truncate(written);
        serde_json::from_slice(&buf).ok()
    }

    fn json_call_str(&self, sym: &[u8], arg: &str) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(*const u8, *mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(sym).ok()? };
        let arg = std::ffi::CString::new(arg).unwrap_or_default();
        let need = unsafe { get(arg.as_ptr() as *const u8, std::ptr::null_mut(), 0) } as usize;
        let mut buf = vec![0u8; need + 1];
        let written = unsafe { get(arg.as_ptr() as *const u8, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf.truncate(written);
        serde_json::from_slice(&buf).ok()
    }

    fn json_call_once_str(&self, sym: &[u8], arg: &str) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(*const u8, *mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(sym).ok()? };
        let arg = std::ffi::CString::new(arg).unwrap_or_default();
        let mut buf = vec![0u8; 1 << 20];
        let written = unsafe { get(arg.as_ptr() as *const u8, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf.truncate(written.min(buf.len()));
        serde_json::from_slice(&buf).ok()
    }

    fn call_str(&self, sym: &[u8], arg: &str) -> bool {
        type Fn = unsafe extern "C" fn(*const u8) -> bool;
        let arg = std::ffi::CString::new(arg).unwrap_or_default();
        match unsafe { self._library.get::<Fn>(sym) } {
            Ok(get) => unsafe { get(arg.as_ptr() as *const u8) },
            Err(_) => false,
        }
    }

    fn call_str2(&self, sym: &[u8], a: &str, on: bool) {
        type Fn = unsafe extern "C" fn(*const u8, bool);
        let a = std::ffi::CString::new(a).unwrap_or_default();
        if let Ok(get) = unsafe { self._library.get::<Fn>(sym) } {
            unsafe { get(a.as_ptr() as *const u8, on) };
        }
    }

    fn call_unit(&self, sym: &[u8]) {
        if let Ok(get) = unsafe { self._library.get::<unsafe extern "C" fn()>(sym) } {
            unsafe { get() };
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

    fn touch_snapshot(&self) -> Option<crate::touch::TouchSnapshot> {
        FfiCore::touch_snapshot(self)
    }

    fn touch_icon(&self, which: u32) -> Option<(u64, u32, u32, Vec<u8>)> {
        FfiCore::touch_icon(self, which)
    }

    fn touch_layout_begin(&self) {
        FfiCore::touch_layout_begin(self)
    }

    fn touch_layout_all(&self) -> Vec<crate::touch::TouchLayoutEntry> {
        FfiCore::touch_layout_all(self)
    }

    fn touch_layout_set(&self, index: u32, entry: &crate::touch::TouchLayoutEntry) {
        FfiCore::touch_layout_set(self, index, entry)
    }

    fn touch_layout_commit(&self) {
        FfiCore::touch_layout_commit(self)
    }

    fn touch_layout_cancel(&self) {
        FfiCore::touch_layout_cancel(self)
    }

    fn touch_layout_reset_working(&self) {
        FfiCore::touch_layout_reset_working(self)
    }

    fn settings_snapshot(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_settings_snapshot\0")
    }

    fn settings_set(&self, name: &str, value: &serde_json::Value) -> bool {
        type Fn = unsafe extern "C" fn(*const u8, *const u8) -> bool;
        let resolved = unsafe { self._library.get::<Fn>(b"dusk_settings_set\0") };
        let Ok(get) = resolved else {
            return false;
        };
        let name = std::ffi::CString::new(name).unwrap_or_default();
        let text = std::ffi::CString::new(value.to_string()).unwrap_or_default();
        unsafe { get(name.as_ptr() as *const u8, text.as_ptr() as *const u8) }
    }

    fn settings_save(&self) {
        self.call_unit(b"dusk_settings_save\0");
    }

    fn open_data_path(&self) {
        self.call_unit(b"dusk_open_data_path\0");
    }

    fn restore_window_size(&self) {
        self.call_unit(b"dusk_restore_window_size\0");
    }

    fn prelaunch_info(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_prelaunch_info\0")
    }

    fn prelaunch_set_disc(&self, path: &str) -> bool {
        self.call_str(b"dusk_prelaunch_set_disc\0", path)
    }

    fn prelaunch_cycle_mode(&self, delta: i32) -> bool {
        type Fn = unsafe extern "C" fn(i32) -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_prelaunch_cycle_mode\0") } {
            Ok(get) => unsafe { get(delta) },
            Err(_) => false,
        }
    }

    fn prelaunch_confirm_mismatch(&self) -> bool {
        type Fn = unsafe extern "C" fn() -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_prelaunch_confirm_mismatch\0") } {
            Ok(get) => unsafe { get() },
            Err(_) => false,
        }
    }

    fn mods_snapshot(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_mods_snapshot\0")
    }

    fn mod_set_enabled(&self, id: &str, on: bool) {
        self.call_str2(b"dusk_mod_set_enabled\0", id, on);
    }

    fn mod_uninstall(&self, id: &str) {
        let _ = self.call_str(b"dusk_mod_uninstall\0", id);
    }

    fn mod_install(&self, path: &str) {
        let _ = self.call_str(b"dusk_mod_install\0", path);
    }

    fn mod_reload(&self, id: &str) {
        let _ = self.call_str(b"dusk_mod_reload\0", id);
    }

    fn queue_action(&self, key: &str, action: i32) {
        type Fn = unsafe extern "C" fn(*const u8, i32);
        let key = std::ffi::CString::new(key).unwrap_or_default();
        if let Ok(get) = unsafe { self._library.get::<Fn>(b"dusk_queue_action\0") } {
            unsafe { get(key.as_ptr() as *const u8, action) };
        }
    }

    fn catalog_fetch(&self, search: &str, category: &str, sort: i32, page: i32) {
        type Fn = unsafe extern "C" fn(*const u8, *const u8, i32, i32);
        let search = std::ffi::CString::new(search).unwrap_or_default();
        let category = std::ffi::CString::new(category).unwrap_or_default();
        if let Ok(get) = unsafe { self._library.get::<Fn>(b"dusk_catalog_fetch\0") } {
            unsafe { get(search.as_ptr() as *const u8, category.as_ptr() as *const u8, sort, page) };
        }
    }

    fn catalog_poll(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_catalog_poll\0")
    }

    fn catalog_detail_start(&self, id: &str) {
        self.call_unit_str(b"dusk_catalog_detail\0", id);
    }

    fn catalog_detail_poll(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_catalog_detail_poll\0")
    }

    fn catalog_install(&self) -> bool {
        type Fn = unsafe extern "C" fn() -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_catalog_install\0") } {
            Ok(get) => unsafe { get() },
            Err(_) => false,
        }
    }

    fn console_exec(&self, cmd: &str) -> Vec<String> {
        let value = self.json_call_once_str(b"dusk_console_exec\0", cmd);
        value
            .and_then(|v| v.get("lines").and_then(|l| l.as_array()).cloned())
            .map(|arr| {
                arr.iter()
                    .filter_map(|line| line.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn console_history(&self) -> Vec<String> {
        let value = self.json_call(b"dusk_console_history\0");
        value
            .and_then(|v| v.as_array().cloned())
            .map(|arr| {
                arr.iter()
                    .filter_map(|line| line.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn logs_tail(&self, count: i32) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(i32, *mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(b"dusk_logs_tail\0").ok()? };
        let need = unsafe { get(count, std::ptr::null_mut(), 0) } as usize;
        let mut buf = vec![0u8; need + 1];
        let written = unsafe { get(count, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf.truncate(written);
        serde_json::from_slice(&buf).ok()
    }

    fn logs_clear(&self) {
        self.call_unit(b"dusk_logs_clear\0");
    }

    fn saves_snapshot(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_saves_snapshot\0")
    }

    fn save_delete(&self, name: &str) -> Option<serde_json::Value> {
        self.json_call_once_str(b"dusk_save_delete\0", name)
    }

    fn save_export(&self, name: &str, include_mods: bool, dest: &str) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(*const u8, bool, *const u8, *mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(b"dusk_save_export\0").ok()? };
        let name = std::ffi::CString::new(name).unwrap_or_default();
        let dest = std::ffi::CString::new(dest).unwrap_or_default();
        let mut buf = vec![0u8; 1 << 16];
        let written = unsafe {
            get(name.as_ptr() as *const u8, include_mods, dest.as_ptr() as *const u8, buf.as_mut_ptr(), buf.len() as u32)
        } as usize;
        buf.truncate(written.min(buf.len()));
        serde_json::from_slice(&buf).ok()
    }

    fn save_import(&self, name: &str, src: &str, mod_action: i32) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(*const u8, *const u8, i32, *mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(b"dusk_save_import\0").ok()? };
        let name = std::ffi::CString::new(name).unwrap_or_default();
        let src = std::ffi::CString::new(src).unwrap_or_default();
        let mut buf = vec![0u8; 1 << 16];
        let written = unsafe {
            get(name.as_ptr() as *const u8, src.as_ptr() as *const u8, mod_action, buf.as_mut_ptr(), buf.len() as u32)
        } as usize;
        buf.truncate(written.min(buf.len()));
        serde_json::from_slice(&buf).ok()
    }

    fn save_backup_create(&self, name: &str) -> Option<serde_json::Value> {
        self.json_call_once_str(b"dusk_save_backup_create\0", name)
    }

    fn save_backups(&self, name: &str) -> Option<serde_json::Value> {
        self.json_call_str(b"dusk_save_backups\0", name)
    }

    fn save_backup_restore(&self, name: &str, path: &str) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(*const u8, *const u8, *mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(b"dusk_save_backup_restore\0").ok()? };
        let name = std::ffi::CString::new(name).unwrap_or_default();
        let path = std::ffi::CString::new(path).unwrap_or_default();
        let mut buf = vec![0u8; 1 << 16];
        let written = unsafe { get(name.as_ptr() as *const u8, path.as_ptr() as *const u8, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf.truncate(written.min(buf.len()));
        serde_json::from_slice(&buf).ok()
    }

    fn save_backup_delete(&self, name: &str, path: &str) -> Option<serde_json::Value> {
        type Fn = unsafe extern "C" fn(*const u8, *const u8, *mut u8, u32) -> u32;
        let get = unsafe { self._library.get::<Fn>(b"dusk_save_backup_delete\0").ok()? };
        let name = std::ffi::CString::new(name).unwrap_or_default();
        let path = std::ffi::CString::new(path).unwrap_or_default();
        let mut buf = vec![0u8; 1 << 16];
        let written = unsafe { get(name.as_ptr() as *const u8, path.as_ptr() as *const u8, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf.truncate(written.min(buf.len()));
        serde_json::from_slice(&buf).ok()
    }

    fn warp_stages(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_warp_stages\0")
    }

    fn warp_go(&self, file: &str, point: i32, room: i32, layer: i32) -> bool {
        type Fn = unsafe extern "C" fn(*const u8, i32, i32, i32) -> bool;
        let file = std::ffi::CString::new(file).unwrap_or_default();
        match unsafe { self._library.get::<Fn>(b"dusk_warp_go\0") } {
            Ok(get) => unsafe { get(file.as_ptr() as *const u8, point, room, layer) },
            Err(_) => false,
        }
    }

    fn binds_snapshot(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_binds_snapshot\0")
    }

    fn bind_set(&self, port: i32, action: i32, value: i32) -> bool {
        type Fn = unsafe extern "C" fn(i32, i32, i32) -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_bind_set\0") } {
            Ok(get) => unsafe { get(port, action, value) },
            Err(_) => false,
        }
    }

    fn bind_clear_port(&self, port: i32) -> bool {
        type Fn = unsafe extern "C" fn(i32) -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_bind_clear_port\0") } {
            Ok(get) => unsafe { get(port) },
            Err(_) => false,
        }
    }

    fn toasts_snapshot(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_toasts_snapshot\0")
    }

    fn achievements_snapshot(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_achievements_snapshot\0")
    }

    fn achievement_clear(&self, key: &str) {
        let _ = self.call_str(b"dusk_achievement_clear\0", key);
    }

    fn achievements_clear(&self) {
        self.call_unit(b"dusk_achievements_clear\0");
    }

    fn speedrun_active(&self) -> bool {
        type Fn = unsafe extern "C" fn() -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_speedrun_active\0") } {
            Ok(get) => unsafe { get() },
            Err(_) => false,
        }
    }

    fn reset_game(&self) -> bool {
        type Fn = unsafe extern "C" fn() -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_reset_game\0") } {
            Ok(get) => unsafe { get() },
            Err(_) => false,
        }
    }

    fn reset_to_prelaunch(&self) {
        self.call_unit(b"dusk_reset_to_prelaunch\0");
    }

    fn reset_run(&self) {
        self.call_unit(b"dusk_reset_run\0");
    }

    fn prelaunch_try_play(&self) -> i32 {
        type Fn = unsafe extern "C" fn() -> i32;
        match unsafe { self._library.get::<Fn>(b"dusk_prelaunch_try_play\0") } {
            Ok(get) => unsafe { get() },
            Err(_) => 0,
        }
    }

    fn quit_game(&self) {
        self.call_unit(b"dusk_quit_game\0");
    }

    fn sentry_available(&self) -> bool {
        type Fn = unsafe extern "C" fn() -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_sentry_available\0") } {
            Ok(get) => unsafe { get() },
            Err(_) => false,
        }
    }

    fn sentry_get(&self) -> i32 {
        type Fn = unsafe extern "C" fn() -> i32;
        match unsafe { self._library.get::<Fn>(b"dusk_sentry_get\0") } {
            Ok(get) => unsafe { get() },
            Err(_) => -1,
        }
    }

    fn sentry_set(&self, on: bool) {
        type Fn = unsafe extern "C" fn(bool);
        if let Ok(get) = unsafe { self._library.get::<Fn>(b"dusk_sentry_set\0") } {
            unsafe { get(on) };
        }
    }

    fn editor_snapshot(&self) -> Option<serde_json::Value> {
        self.json_call(b"dusk_editor_snapshot\0")
    }

    fn editor_set_string(&self, key: &str, value: &str) -> bool {
        type Fn = unsafe extern "C" fn(*const u8, *const u8) -> bool;
        let key = std::ffi::CString::new(key).unwrap_or_default();
        let value = std::ffi::CString::new(value).unwrap_or_default();
        match unsafe { self._library.get::<Fn>(b"dusk_editor_set_string\0") } {
            Ok(get) => unsafe { get(key.as_ptr() as *const u8, value.as_ptr() as *const u8) },
            Err(_) => false,
        }
    }

    fn editor_set_number(&self, key: &str, value: i64) -> bool {
        type Fn = unsafe extern "C" fn(*const u8, i64) -> bool;
        let key = std::ffi::CString::new(key).unwrap_or_default();
        match unsafe { self._library.get::<Fn>(b"dusk_editor_set_number\0") } {
            Ok(get) => unsafe { get(key.as_ptr() as *const u8, value) },
            Err(_) => false,
        }
    }

    fn editor_set_bool(&self, key: &str, value: bool) -> bool {
        type Fn = unsafe extern "C" fn(*const u8, bool) -> bool;
        let key = std::ffi::CString::new(key).unwrap_or_default();
        match unsafe { self._library.get::<Fn>(b"dusk_editor_set_bool\0") } {
            Ok(get) => unsafe { get(key.as_ptr() as *const u8, value) },
            Err(_) => false,
        }
    }

    fn editor_toggle_group(&self, group: &str, index: i32, on: bool) -> bool {
        type Fn = unsafe extern "C" fn(*const u8, i32, bool) -> bool;
        let group = std::ffi::CString::new(group).unwrap_or_default();
        match unsafe { self._library.get::<Fn>(b"dusk_editor_toggle_group\0") } {
            Ok(get) => unsafe { get(group.as_ptr() as *const u8, index, on) },
            Err(_) => false,
        }
    }

    fn editor_item_bit(&self, item_id: i32, on: bool) -> bool {
        type Fn = unsafe extern "C" fn(i32, bool) -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_editor_item_bit\0") } {
            Ok(get) => unsafe { get(item_id, on) },
            Err(_) => false,
        }
    }

    fn editor_items_all(&self, owned: bool) {
        type Fn = unsafe extern "C" fn(bool);
        if let Ok(get) = unsafe { self._library.get::<Fn>(b"dusk_editor_items_all\0") } {
            unsafe { get(owned) };
        }
    }

    fn editor_bug_toggle(&self, species: i32, field: i32, on: bool) -> bool {
        type Fn = unsafe extern "C" fn(i32, i32, bool) -> bool;
        match unsafe { self._library.get::<Fn>(b"dusk_editor_bug_toggle\0") } {
            Ok(get) => unsafe { get(species, field, on) },
            Err(_) => false,
        }
    }

    fn call_unit_str(&self, sym: &[u8], arg: &str) {
        type Fn = unsafe extern "C" fn(*const u8);
        let arg = std::ffi::CString::new(arg).unwrap_or_default();
        if let Ok(get) = unsafe { self._library.get::<Fn>(sym) } {
            unsafe { get(arg.as_ptr() as *const u8) };
        }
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
