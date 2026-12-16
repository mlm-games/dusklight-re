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
pub struct LinkedCore {
    width: u32,
    height: u32,
}

#[cfg(feature = "real-core")]
type JsonFn = unsafe extern "C" fn(*mut u8, u32) -> u32;
#[cfg(feature = "real-core")]
type JsonStrFn = unsafe extern "C" fn(*const u8, *mut u8, u32) -> u32;

#[cfg(feature = "real-core")]
fn json_call(get: JsonFn) -> Option<serde_json::Value> {
    let need = unsafe { get(std::ptr::null_mut(), 0) } as usize;
    let mut buf = vec![0u8; need + 1];
    let written = unsafe { get(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    buf.truncate(written);
    serde_json::from_slice(&buf).ok()
}

#[cfg(feature = "real-core")]
fn json_call_str(get: JsonStrFn, arg: &str) -> Option<serde_json::Value> {
    let arg = std::ffi::CString::new(arg).unwrap_or_default();
    let need = unsafe { get(arg.as_ptr() as *const u8, std::ptr::null_mut(), 0) } as usize;
    let mut buf = vec![0u8; need + 1];
    let written = unsafe { get(arg.as_ptr() as *const u8, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    buf.truncate(written);
    serde_json::from_slice(&buf).ok()
}

#[cfg(feature = "real-core")]
fn json_call_once_str(get: JsonStrFn, arg: &str) -> Option<serde_json::Value> {
    let arg = std::ffi::CString::new(arg).unwrap_or_default();
    let mut buf = vec![0u8; 1 << 20];
    let written = unsafe { get(arg.as_ptr() as *const u8, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    buf.truncate(written.min(buf.len()));
    serde_json::from_slice(&buf).ok()
}

#[cfg(feature = "real-core")]
fn cstr(text: &str) -> std::ffi::CString {
    std::ffi::CString::new(text).unwrap_or_default()
}

#[cfg(feature = "real-core")]
impl LinkedCore {
    pub fn new() -> Self {
        Self {
            width: 1,
            height: 1,
        }
    }
}

#[cfg(feature = "real-core")]
impl Default for LinkedCore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "real-core")]
impl Core for LinkedCore {
    fn init(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
        crate::bridge::init(self.width, self.height);
    }

    fn tick(&mut self, input: &HostInput, _dt_secs: f64) {
        log_core_state(input);
        crate::bridge::tick(input);
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        crate::bridge::resize(width, height);
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn frame(&mut self, out: &mut Vec<u8>) -> (u32, u32) {
        let (width, height) = crate::bridge::frame_size();
        if width != 0 && height != 0 {
            self.width = width;
            self.height = height;
        }
        out.resize((self.width as usize) * (self.height as usize) * 4, 0);
        crate::bridge::frame_into(out, self.width, self.height);
        (self.width, self.height)
    }

    fn shutdown(&mut self) {
        crate::audio::stop();
        crate::bridge::shutdown();
    }

    fn ensure_audio(&mut self) {
        crate::audio::bind(
            crate::bridge::ffi::dusk_core_audio_fill,
            crate::bridge::ffi::dusk_core_audio_channels,
        );
        crate::audio::ensure_output();
    }

    fn gyro(&mut self, angular_velocity: glam::Vec3) {
        crate::bridge::gyro(angular_velocity);
    }

    fn accel(&mut self, acceleration: glam::Vec3) {
        crate::bridge::accel(acceleration);
    }

    fn finished(&self) -> bool {
        crate::bridge::finished()
    }

    fn touch(&self, id: u64, phase: u32, x: f32, y: f32) {
        crate::bridge::touch(id, phase, x, y);
    }

    fn toggle_menu(&self) {
        const SDL_SCANCODE_F1: u32 = 58;
        crate::bridge::push_key(SDL_SCANCODE_F1, true);
        crate::bridge::push_key(SDL_SCANCODE_F1, false);
    }

    fn touch_snapshot(&self) -> Option<crate::touch::TouchSnapshot> {
        let mut snapshot = crate::touch::TouchSnapshot::default();
        if unsafe { crate::bridge::ffi::dusk_core_touch_snapshot(&mut snapshot) } {
            Some(snapshot)
        } else {
            None
        }
    }

    fn touch_icon(&self, which: u32) -> Option<(u64, u32, u32, Vec<u8>)> {
        let (mut w, mut h, mut rev) = (0u32, 0u32, 0u64);
        let _ = unsafe {
            crate::bridge::ffi::dusk_core_touch_icon(
                which,
                std::ptr::null_mut(),
                0,
                &mut w,
                &mut h,
                &mut rev,
            )
        };
        if w == 0 || h == 0 {
            return None;
        }
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        if unsafe {
            crate::bridge::ffi::dusk_core_touch_icon(
                which,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut rev,
            )
        } {
            Some((rev, w, h, pixels))
        } else {
            None
        }
    }

    fn touch_layout_begin(&self) {
        unsafe { crate::bridge::ffi::dusk_core_touch_layout_begin() };
    }

    fn touch_layout_all(&self) -> Vec<crate::touch::TouchLayoutEntry> {
        let count =
            unsafe { crate::bridge::ffi::dusk_core_touch_layout_get_all(std::ptr::null_mut(), 0) }
                as usize;
        let mut entries = vec![crate::touch::TouchLayoutEntry::default(); count];
        let filled = unsafe {
            crate::bridge::ffi::dusk_core_touch_layout_get_all(
                entries.as_mut_ptr(),
                count as u32,
            )
        } as usize;
        entries.truncate(filled.min(count));
        entries
    }

    fn touch_layout_set(&self, index: u32, entry: &crate::touch::TouchLayoutEntry) {
        let _ = unsafe {
            crate::bridge::ffi::dusk_core_touch_layout_set(
                index,
                entry.x,
                entry.y,
                entry.w,
                entry.h,
                entry.scale,
                entry.anchor,
            )
        };
    }

    fn touch_layout_commit(&self) {
        unsafe { crate::bridge::ffi::dusk_core_touch_layout_commit() };
    }

    fn touch_layout_cancel(&self) {
        unsafe { crate::bridge::ffi::dusk_core_touch_layout_cancel() };
    }

    fn touch_layout_reset_working(&self) {
        let _ =
            unsafe { crate::bridge::ffi::dusk_core_touch_layout_reset_working() };
    }

    fn settings_snapshot(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_settings_snapshot)
    }

    fn settings_set(&self, name: &str, value: &serde_json::Value) -> bool {
        let name = cstr(name);
        let text = cstr(&value.to_string());
        unsafe {
            crate::bridge::ffi::dusk_settings_set(
                name.as_ptr() as *const u8,
                text.as_ptr() as *const u8,
            )
        }
    }

    fn settings_save(&self) {
        unsafe { crate::bridge::ffi::dusk_settings_save() };
    }

    fn open_data_path(&self) {
        let _ = unsafe { crate::bridge::ffi::dusk_open_data_path() };
    }

    fn restore_window_size(&self) {
        unsafe { crate::bridge::ffi::dusk_restore_window_size() };
    }

    fn prelaunch_info(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_prelaunch_info)
    }

    fn prelaunch_set_disc(&self, path: &str) -> bool {
        let path = cstr(path);
        unsafe { crate::bridge::ffi::dusk_prelaunch_set_disc(path.as_ptr() as *const u8) }
    }

    fn prelaunch_cycle_mode(&self, delta: i32) -> bool {
        unsafe { crate::bridge::ffi::dusk_prelaunch_cycle_mode(delta) }
    }

    fn prelaunch_confirm_mismatch(&self) -> bool {
        unsafe { crate::bridge::ffi::dusk_prelaunch_confirm_mismatch() }
    }

    fn prelaunch_try_play(&self) -> i32 {
        unsafe { crate::bridge::ffi::dusk_prelaunch_try_play() }
    }

    fn mods_snapshot(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_mods_snapshot)
    }

    fn mod_set_enabled(&self, id: &str, on: bool) {
        let id = cstr(id);
        unsafe { crate::bridge::ffi::dusk_mod_set_enabled(id.as_ptr() as *const u8, on) };
    }

    fn mod_uninstall(&self, id: &str) {
        let id = cstr(id);
        let _ = unsafe { crate::bridge::ffi::dusk_mod_uninstall(id.as_ptr() as *const u8) };
    }

    fn mod_install(&self, path: &str) {
        let path = cstr(path);
        let _ = unsafe { crate::bridge::ffi::dusk_mod_install(path.as_ptr() as *const u8) };
    }

    fn mod_reload(&self, id: &str) {
        let id = cstr(id);
        let _ = unsafe { crate::bridge::ffi::dusk_mod_reload(id.as_ptr() as *const u8) };
    }

    fn queue_action(&self, key: &str, action: i32) {
        let key = cstr(key);
        unsafe { crate::bridge::ffi::dusk_queue_action(key.as_ptr() as *const u8, action) };
    }

    fn catalog_fetch(&self, search: &str, category: &str, sort: i32, page: i32) {
        let search = cstr(search);
        let category = cstr(category);
        unsafe {
            crate::bridge::ffi::dusk_catalog_fetch(
                search.as_ptr() as *const u8,
                category.as_ptr() as *const u8,
                sort,
                page,
            )
        };
    }

    fn catalog_poll(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_catalog_poll)
    }

    fn catalog_detail_start(&self, id: &str) {
        let id = cstr(id);
        unsafe { crate::bridge::ffi::dusk_catalog_detail(id.as_ptr() as *const u8) };
    }

    fn catalog_detail_poll(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_catalog_detail_poll)
    }

    fn catalog_install(&self) -> bool {
        unsafe { crate::bridge::ffi::dusk_catalog_install() }
    }

    fn console_exec(&self, cmd: &str) -> Vec<String> {
        let value = json_call_once_str(crate::bridge::ffi::dusk_console_exec, cmd);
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
        let value = json_call(crate::bridge::ffi::dusk_console_history);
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
        let get = crate::bridge::ffi::dusk_logs_tail;
        let need = unsafe { get(count, std::ptr::null_mut(), 0) } as usize;
        let mut buf = vec![0u8; need + 1];
        let written = unsafe { get(count, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf.truncate(written);
        serde_json::from_slice(&buf).ok()
    }

    fn logs_clear(&self) {
        unsafe { crate::bridge::ffi::dusk_logs_clear() };
    }

    fn saves_snapshot(&self) -> Option<serde_json::Value> {
        crate::saves::snapshot(self)
    }

    fn save_delete(&self, name: &str) -> Option<serde_json::Value> {
        crate::saves::delete(self, name)
    }

    fn save_export(&self, name: &str, include_mods: bool, dest: &str) -> Option<serde_json::Value> {
        crate::saves::export(self, name, include_mods, dest)
    }

    fn save_import(&self, name: &str, src: &str, mod_action: i32) -> Option<serde_json::Value> {
        crate::saves::import(self, name, src, mod_action)
    }

    fn save_backup_create(&self, name: &str) -> Option<serde_json::Value> {
        crate::saves::backup_create(self, name)
    }

    fn save_backups(&self, name: &str) -> Option<serde_json::Value> {
        crate::saves::backups(self, name)
    }

    fn save_backup_restore(&self, name: &str, path: &str) -> Option<serde_json::Value> {
        crate::saves::backup_restore(self, name, path)
    }

    fn save_backup_delete(&self, name: &str, path: &str) -> Option<serde_json::Value> {
        crate::saves::backup_delete(self, name, path)
    }

    fn warp_stages(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_warp_stages)
    }

    fn warp_go(&self, file: &str, point: i32, room: i32, layer: i32) -> bool {
        let file = cstr(file);
        unsafe {
            crate::bridge::ffi::dusk_warp_go(file.as_ptr() as *const u8, point, room, layer)
        }
    }

    fn binds_snapshot(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_binds_snapshot)
    }

    fn bind_set(&self, port: i32, action: i32, value: i32) -> bool {
        unsafe { crate::bridge::ffi::dusk_bind_set(port, action, value) }
    }

    fn bind_clear_port(&self, port: i32) -> bool {
        unsafe { crate::bridge::ffi::dusk_bind_clear_port(port) }
    }

    fn toasts_snapshot(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_toasts_snapshot)
    }

    fn achievements_snapshot(&self) -> Option<serde_json::Value> {
        json_call(crate::bridge::ffi::dusk_achievements_snapshot)
    }

    fn achievement_clear(&self, key: &str) {
        let key = cstr(key);
        let _ = unsafe { crate::bridge::ffi::dusk_achievement_clear(key.as_ptr() as *const u8) };
    }

    fn achievements_clear(&self) {
        unsafe { crate::bridge::ffi::dusk_achievements_clear() };
    }

    fn speedrun_active(&self) -> bool {
        unsafe { crate::bridge::ffi::dusk_speedrun_active() }
    }

    fn reset_game(&self) -> bool {
        unsafe { crate::bridge::ffi::dusk_reset_game() }
    }

    fn reset_to_prelaunch(&self) {
        unsafe { crate::bridge::ffi::dusk_reset_to_prelaunch() };
    }

    fn reset_run(&self) {
        let _ = unsafe { crate::bridge::ffi::dusk_reset_run() };
    }

    fn quit_game(&self) {
        unsafe { crate::bridge::ffi::dusk_quit_game() };
    }

    fn sentry_available(&self) -> bool {
        unsafe { crate::bridge::ffi::dusk_sentry_available() }
    }

    fn sentry_get(&self) -> i32 {
        unsafe { crate::bridge::ffi::dusk_sentry_get() }
    }

    fn sentry_set(&self, on: bool) {
        unsafe { crate::bridge::ffi::dusk_sentry_set(on) };
    }

    fn editor_snapshot(&self) -> Option<serde_json::Value> {
        crate::editor::snapshot()
    }

    fn editor_set_string(&self, key: &str, value: &str) -> bool {
        crate::editor::set_string(key, value)
    }

    fn editor_set_number(&self, key: &str, value: i64) -> bool {
        crate::editor::set_number(key, value)
    }

    fn editor_set_bool(&self, key: &str, value: bool) -> bool {
        crate::editor::set_bool(key, value)
    }

    fn editor_toggle_group(&self, group: &str, index: i32, on: bool) -> bool {
        crate::editor::toggle_group(group, index, on)
    }

    fn editor_item_bit(&self, item_id: i32, on: bool) -> bool {
        crate::editor::item_bit(item_id, on)
    }

    fn editor_items_all(&self, owned: bool) {
        crate::editor::items_all(owned);
    }

    fn editor_bug_toggle(&self, species: i32, field: i32, on: bool) -> bool {
        crate::editor::bug_toggle(species, field, on)
    }
}

#[cfg(not(feature = "real-core"))]
pub fn default_core() -> MockCore {
    MockCore::default()
}

#[cfg(feature = "real-core")]
pub fn default_core() -> LinkedCore {
    LinkedCore::new()
}
